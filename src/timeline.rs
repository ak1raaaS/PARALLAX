use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
fn git(path: &Path) -> Command {
    let mut c = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.current_dir(if path.is_file() {
        path.parent().unwrap()
    } else {
        path
    })
    .args(["--no-pager", "-c", "core.fsmonitor=false"])
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_TERMINAL_PROMPT", "0");
    c
}
fn validate(s: &str) -> Result<()> {
    if !matches!(s.len(), 40 | 64) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Expected full commit ID".into());
    }
    Ok(())
}
fn run(path: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut child = git(path).args(args).stdout(Stdio::piped()).spawn()?;
    let mut data = vec![];
    child
        .stdout
        .take()
        .unwrap()
        .take(16_777_217)
        .read_to_end(&mut data)?;
    if !child.wait()?.success() || data.len() > 16_777_216 {
        return Err("Git history unavailable or exceeds limit".into());
    }
    Ok(data)
}
pub fn commits(path: &Path) -> Result<Vec<String>> {
    let mut log = String::from_utf8(run(
        path,
        &["log", "-120", "--format=%H %cs %s", "HEAD", "--", "."],
    )?)?
    .lines()
    .map(String::from)
    .collect::<Vec<_>>();
    log.reverse();
    Ok(log)
}
#[derive(Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub commit: String,
    pub files: usize,
    pub skipped: usize,
    pub nodes: BTreeMap<String, String>,
    pub edges: BTreeSet<String>,
}
impl Snapshot {
    pub fn diff(&self, new: &Self) -> String {
        let mut text = format!(
            "{} → {}\nFiles {} → {} · skipped {} → {}\nNodes {} → {} · edges {} → {}\n",
            self.commit,
            new.commit,
            self.files,
            new.files,
            self.skipped,
            new.skipped,
            self.nodes.len(),
            new.nodes.len(),
            self.edges.len(),
            new.edges.len()
        );
        for (k, v) in &self.nodes {
            match new.nodes.get(k) {
                None => text += &format!("- node {k}\n"),
                Some(w) if v != w => text += &format!("~ node {k}\n"),
                _ => {}
            }
        }
        for k in new.nodes.keys() {
            if !self.nodes.contains_key(k) {
                text += &format!("+ node {k}\n")
            }
        }
        for e in self.edges.difference(&new.edges) {
            text += &format!("- edge {e}\n")
        }
        for e in new.edges.difference(&self.edges) {
            text += &format!("+ edge {e}\n")
        }
        text
    }
}
pub fn snapshot(path: &Path, hash: &str) -> Result<Snapshot> {
    validate(hash)?;
    let list = run(path, &["ls-tree", "-rlz", hash, "--", "."])?;
    let mut child = git(path)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let result = (|| -> Result<Snapshot> {
        let mut snap = Snapshot {
            commit: hash.to_owned(),
            ..Default::default()
        };
        let mut index = Index::default();
        let adapters = Registry::builtin();
        let mut total = 0usize;
        let mut keys = vec![];
        let mut counts = HashMap::new();
        for row in list.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let Ok(entry) = std::str::from_utf8(row) else {
                snap.skipped += 1;
                continue;
            };
            let Some((head, name)) = entry.split_once('\t') else {
                continue;
            };
            let fields: Vec<_> = head.split_whitespace().collect();
            if fields.len() != 4 || !fields[0].starts_with("100") {
                continue;
            }
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            let Some(adapter) = adapters.find(&ext) else {
                continue;
            };
            let size: usize = fields[3].parse()?;
            if size > 2_097_152 || total + size > 32 * 1024 * 1024 || index.files.len() >= 5000 {
                snap.skipped += 1;
                continue;
            }
            validate(fields[2])?;
            writeln!(input, "{}", fields[2])?;
            input.flush()?;
            let mut reply = String::new();
            reader.read_line(&mut reply)?;
            if reply.trim() != format!("{} blob {}", fields[2], size) {
                return Err("Git object mismatch".into());
            }
            let mut bytes = vec![0; size + 1];
            reader.read_exact(&mut bytes)?;
            bytes.pop();
            total += size;
            let Ok(src) = String::from_utf8(bytes) else {
                snap.skipped += 1;
                continue;
            };
            let (ir, syms) = adapter.analyze(index.files.len(), &src)?;
            for s in &syms {
                let base = format!("{name}::{} {}", s.kind, s.name);
                let seq = counts.entry(base.clone()).or_insert(0);
                *seq += 1;
                let key = format!("{base} #{seq}");
                let mut digest = 14695981039346656037u64;
                for l in src.lines().skip(s.start - 1).take(s.end - s.start + 1) {
                    for b in l.bytes().chain([10]) {
                        digest = (digest ^ u64::from(b)).wrapping_mul(1099511628211)
                    }
                }
                snap.nodes.insert(key.clone(), format!("{digest:016x}"));
                keys.push(key)
            }
            index.files.push(name.into());
            index.analysis.push(ir);
            index.symbols.extend(syms);
        }
        resolve::link(&mut index);
        snap.files = index.files.len();
        for (a, b, _) in index.edges() {
            snap.edges.insert(format!("{} → {}", keys[a], keys[b]));
        }
        for (file, ir) in index.analysis.iter().enumerate() {
            for imp in &ir.imports {
                if let Some(target) = imp.file {
                    snap.edges.insert(format!(
                        "{} imports {}",
                        index.files[file], index.files[target]
                    ));
                }
            }
        }
        Ok(snap)
    })();
    drop(input);
    drop(reader);
    let _ = child.wait();
    result
}
