pub mod flow;
mod formats;
pub mod resolve;
pub mod timeline;
pub use plan::read as read_text;
mod pe;
mod plan;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
pub mod languages;
use languages::{FileIr, Level, Registry};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    pub root: PathBuf,
    #[serde(default)]
    pub pe: Vec<String>,
    #[serde(skip)]
    pub previews: HashMap<usize, Vec<String>>,
    pub files: Vec<String>,
    #[serde(default)]
    pub analysis: Vec<FileIr>,
    pub symbols: Vec<Symbol>,
    pub warnings: Vec<String>,
    pub lines: usize,
    #[serde(default)]
    pub file_lines: Vec<usize>,
}
#[derive(Serialize, Deserialize)]
pub struct Symbol {
    pub file: usize,
    pub name: String,
    pub kind: String,
    pub start: usize,
    pub end: usize,
    pub calls: Vec<Call>,
}
#[derive(Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    pub line: usize,
    pub target: Option<usize>,
}
pub fn scan(path: &Path, cancel: &AtomicBool, progress: impl FnMut(usize)) -> Result<Index> {
    scan_with(&Registry::builtin(), path, cancel, progress)
}
pub fn scan_with(
    registry: &Registry,
    path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Result<Index> {
    let mut idx = Index {
        root: path.canonicalize()?,
        ..Default::default()
    };
    let single = idx.root.is_file();
    if single {
        use std::io::Read;
        let mut magic = [0u8; 4];
        let _ = std::fs::File::open(&idx.root)?.read(&mut magic)?;
        if matches!(
            u32::from_be_bytes(magic),
            0x7f454c46 | 0xfeedface | 0xfeedfacf | 0xcefaedfe | 0xcffaedfe | 0xcafebabe
        ) {
            formats::binary(&mut idx)?;
            progress(1);
            return Ok(idx);
        }
    }
    if single
        && idx
            .root
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
    {
        formats::archive(&mut idx)?;
        idx.analysis.push(FileIr::new("ZIP", Level::Structure));
        progress(1);
        return Ok(idx);
    }
    if single
        && idx
            .root
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("exe") || x.eq_ignore_ascii_case("dll"))
    {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        pe::inspect(&mut idx)?;
        idx.analysis.push(FileIr::new("PE", Level::Structure));
        progress(1);
        return Ok(idx);
    }
    if !single && !idx.root.is_dir() {
        return Err("Expected file or directory".into());
    }
    let walker = ignore::WalkBuilder::new(&idx.root)
        .require_git(false)
        .git_global(false)
        .sort_by_file_path(|a, b| a.cmp(b))
        .filter_entry(|e| {
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some("target" | "node_modules" | "__pycache__" | "venv" | "dist")
                )
        })
        .build();
    for entry in walker {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let e = match entry {
            Ok(e) => e,
            Err(err) => {
                idx.warnings.push(err.to_string());
                continue;
            }
        };
        if !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let p = e.path();
        let ext = p
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bat = matches!(ext.as_str(), "bat" | "cmd");
        if !single && !bat && registry.find(&ext).is_none() && ext != "vbs" {
            continue;
        }
        let file = if single {
            p.file_name().unwrap().to_string_lossy().to_string()
        } else {
            p.strip_prefix(&idx.root)?.to_string_lossy().to_string()
        };
        if !e.metadata().is_ok_and(|m| m.len() <= 2_097_152) {
            if single {
                return Err("Лимит файла 2 MiB / File exceeds 2 MiB".into());
            }
            idx.warnings.push(format!("{file}: size or permissions"));
            continue;
        }
        let src = match plan::read(p) {
            Ok(s) => s,
            Err(err) if single => return Err(err),
            Err(err) => {
                idx.warnings.push(format!("{file}: {err}"));
                continue;
            }
        };
        let before = idx.symbols.len();
        let mut ir = FileIr::new(&ext, Level::Text);
        if let Some(adapter) = registry.find(&ext) {
            let (parsed, items) = adapter.analyze(idx.files.len(), &src)?;
            ir = parsed;
            if ir.syntax_errors > 0 {
                idx.warnings.push(format!("{file}: syntax errors"))
            }
            idx.symbols.extend(items);
        }
        if bat {
            ir = FileIr::new("Batch", Level::Pattern);
        }
        if bat || (before == idx.symbols.len() && (single || ext == "vbs")) {
            if src.lines().count() > 50000 {
                if single {
                    return Err("Лимит 50 000 строк / Too many lines".into());
                }
                idx.warnings.push(format!("{file}: >50000 lines"));
                continue;
            }
            plan::append(&mut idx, &src, bat);
            if bat && single && idx.symbols.is_empty() {
                plan::append(&mut idx, &src, false);
            }
            if single && idx.symbols.is_empty() {
                return Err("Пустой файл / Empty file".into());
            }
            idx.previews
                .insert(idx.files.len(), src.lines().map(String::from).collect());
        }
        if bat
            && idx.symbols[before..].iter().any(|s| {
                s.calls
                    .iter()
                    .any(|c| c.name != "next" && c.target.is_some())
            })
        {
            ir.levels.push(Level::ControlFlow)
        }
        if before == idx.symbols.len() && !src.is_empty() {
            idx.symbols.push(Symbol {
                file: idx.files.len(),
                kind: "file".into(),
                name: file.clone(),
                start: 1,
                end: src.lines().count(),
                calls: vec![],
            })
        }
        idx.analysis.push(ir);
        let count = src.lines().count();
        idx.lines += count;
        idx.file_lines.push(count);
        idx.files.push(file);
        progress(idx.files.len());
    }
    resolve::link(&mut idx);
    Ok(idx)
}
impl Index {
    pub fn refresh(&mut self, file: usize) -> Result<()> {
        if self
            .symbols
            .iter()
            .any(|s| s.kind == "bat" || s.kind == "text")
            || !self.pe.is_empty()
        {
            return Err("Reindex mixed workspace".into());
        }
        let p = self.file_path(file)?;
        let r = Registry::builtin();
        let a = r
            .find(
                &p.extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
            )
            .ok_or("Unsupported")?;
        let src = read_text(&p)?;
        let (ir, mut sym) = a.analyze(file, &src)?;
        if sym.is_empty() && !src.is_empty() {
            sym.push(Symbol {
                file,
                kind: "file".into(),
                name: self.files[file].clone(),
                start: 1,
                end: src.lines().count(),
                calls: vec![],
            })
        }
        let from = self.symbols.partition_point(|s| s.file < file);
        let to = self.symbols.partition_point(|s| s.file <= file);
        self.symbols.splice(from..to, sym);
        self.lines -= self.file_lines[file];
        self.file_lines[file] = src.lines().count();
        self.lines += self.file_lines[file];
        let warning = format!("{}: syntax errors", self.files[file]);
        self.warnings.retain(|w| *w != warning);
        if ir.syntax_errors > 0 {
            self.warnings.push(warning)
        }
        self.analysis[file] = ir;
        resolve::link(self);
        Ok(())
    }
    pub fn search(&self, query: &str) -> Vec<usize> {
        let q = query.to_lowercase();
        self.symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.name.to_lowercase().contains(&q) || self.files[s.file].to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn transfers(&self, id: usize) -> Vec<String> {
        let s = &self.symbols[id];
        let mut result = Vec::new();
        let Some(flow) = self.analysis[s.file]
            .flows
            .iter()
            .find(|f| f.name == s.name && f.line == s.start)
        else {
            return result;
        };
        for c in &s.calls {
            let Some(j) = c.target else { continue };
            let target = &self.symbols[j];
            let Some(other) = self.analysis[target.file]
                .flows
                .iter()
                .find(|f| f.name == target.name && f.line == target.start)
            else {
                continue;
            };
            for step in &flow.nodes {
                if step.line != c.line || step.calls.len() != 1 || step.calls[0] != c.name {
                    continue;
                }
                let label = format!("{}::{}", self.files[target.file], target.name);
                for (v, param) in step.args[0].iter().zip(&other.nodes[0].writes) {
                    result.push(format!("L{} {v} → {label} · {param}", c.line))
                }
                for n in &other.nodes {
                    if matches!(n.kind.as_str(), "return_statement" | "return_expression") {
                        result.push(format!(
                            "{label} L{} → L{} · {}",
                            n.line,
                            c.line,
                            step.writes.first().map_or("result", String::as_str)
                        ))
                    }
                }
            }
        }
        result
    }
    pub fn file_path(&self, file: usize) -> Result<PathBuf> {
        if self.root.is_file() {
            return Ok(self.root.clone());
        }
        let p = self.root.join(&self.files[file]).canonicalize()?;
        if !p.starts_with(&self.root) {
            return Err("Outside workspace".into());
        }
        Ok(p)
    }
    pub fn route(&self, start: usize, end: usize) -> Vec<usize> {
        let mut via = vec![None; self.symbols.len()];
        let mut q = std::collections::VecDeque::from([start]);
        via[start] = Some(start);
        while let Some(i) = q.pop_front() {
            if i == end {
                let mut result = vec![end];
                let mut v = end;
                while v != start {
                    v = via[v].unwrap();
                    result.push(v)
                }
                result.reverse();
                return result;
            }
            for j in self.symbols[i].calls.iter().filter_map(|c| c.target) {
                if via[j].is_none() {
                    via[j] = Some(i);
                    q.push_back(j)
                }
            }
        }
        vec![]
    }
    pub fn edges(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.symbols.iter().enumerate().flat_map(|(i, s)| {
            s.calls
                .iter()
                .filter_map(move |c| Some((i, c.target?, c.line)))
        })
    }
    pub fn impact(&self, id: usize) -> Vec<(usize, usize)> {
        let mut incoming = vec![vec![]; self.symbols.len()];
        for (a, b, _) in self.edges() {
            incoming[b].push(a)
        }
        let mut seen = BTreeSet::from([id]);
        let mut result = vec![(id, 0)];
        let mut k = 0;
        while k < result.len() {
            let (i, d) = result[k];
            for &j in &incoming[i] {
                if seen.insert(j) {
                    result.push((j, d + 1));
                }
            }
            k += 1
        }
        result.remove(0);
        result
    }
    pub fn source(&self, id: usize) -> Result<String> {
        if let Some(detail) = self.pe.get(id) {
            return Ok(detail.clone());
        }
        let s = &self.symbols[id];
        if let Some(lines) = self.previews.get(&s.file) {
            return Ok(format!("{}  {}", s.start, lines[s.start - 1]));
        }
        let p = if self.root.is_file() {
            self.root.clone()
        } else {
            self.root.join(&self.files[s.file]).canonicalize()?
        };
        if !p.starts_with(&self.root) {
            return Err("Path outside project".into());
        }
        Ok(plan::read(&p)?
            .lines()
            .enumerate()
            .skip(s.start - 1)
            .take(s.end - s.start + 1)
            .map(|(i, l)| format!("{:4}  {l}\n", i + 1))
            .collect())
    }
    pub fn save(&self, home: &Path) -> Result<()> {
        let dir = home.join("indexes");
        std::fs::create_dir_all(&dir)?;
        let db = rusqlite::Connection::open(dir.join("projects.sqlite"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects_v1(root TEXT PRIMARY KEY, payload TEXT NOT NULL)",
        )?;
        db.execute(
            "INSERT OR REPLACE INTO projects_v1 VALUES (?1,?2)",
            rusqlite::params![
                self.root.to_str().ok_or("Non Unicode path")?,
                serde_json::to_string(self)?
            ],
        )?;
        Ok(())
    }
}
pub fn load(home: &Path, root: &Path) -> Result<Index> {
    let db = rusqlite::Connection::open_with_flags(
        home.join("indexes/projects.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let json: String = db.query_row(
        "SELECT payload FROM projects_v1 WHERE root=?1",
        [root.canonicalize()?.to_str().ok_or("Non Unicode path")?],
        |r| r.get(0),
    )?;
    Ok(serde_json::from_str(&json)?)
}
