use super::*;
use tree_sitter::Node;
#[derive(Serialize, Deserialize, Debug)]
pub struct Import {
    pub module: String,
    pub original: String,
    pub alias: String,
    pub line: usize,
    pub file: Option<usize>,
}
pub fn imports(root: Node, src: &str, lang: &str) -> Vec<Import> {
    let mut out = vec![];
    let mut cur = root.walk();
    for node in root.named_children(&mut cur) {
        let line = node.start_position().row + 1;
        let text = |n: Node| src[n.byte_range()].trim_matches(['"', '\'']).to_string();
        let mut add = |module: String, original: String, alias: String| {
            out.push(Import {
                module,
                original,
                alias,
                line,
                file: None,
            })
        };
        match node.kind() {
            "import_from_statement" | "import_statement" if lang == "Python" => {
                let module = node.child_by_field_name("module_name").map(text);
                let mut c = node.walk();
                for name in node.children_by_field_name("name", &mut c) {
                    let target = text(name.child_by_field_name("name").unwrap_or(name));
                    let alias = name
                        .child_by_field_name("alias")
                        .map(text)
                        .unwrap_or_else(|| target.clone());
                    if let Some(m) = &module {
                        add(m.clone(), target, alias)
                    } else {
                        add(target, "*".into(), alias)
                    }
                }
            }
            "import_statement" if node.child_by_field_name("source").is_some() => {
                let m = text(node.child_by_field_name("source").unwrap());
                let mut stack = vec![node];
                let mut found = false;
                while let Some(n) = stack.pop() {
                    if n.kind() == "import_specifier"
                        && let Some(f) = n.child_by_field_name("name")
                    {
                        add(
                            m.clone(),
                            text(f),
                            text(n.child_by_field_name("alias").unwrap_or(f)),
                        );
                        found = true;
                    } else if n.kind() == "namespace_import"
                        && let Some(f) = n.named_child(0)
                    {
                        add(m.clone(), "*".into(), text(f));
                        found = true
                    } else if n.kind() == "identifier"
                        && n.parent().is_some_and(|p| p.kind() == "import_clause")
                    {
                        add(m.clone(), "default".into(), text(n));
                        found = true
                    } else {
                        let mut c = n.walk();
                        stack.extend(n.named_children(&mut c))
                    }
                }
                if !found {
                    add(m, String::new(), String::new())
                }
            }
            "use_declaration" if lang == "Rust" => {
                if let Some(arg) = node.child_by_field_name("argument") {
                    let path = if arg.kind() == "use_as_clause" {
                        arg.child_by_field_name("path").unwrap_or(arg)
                    } else {
                        arg
                    };
                    let raw = text(path);
                    if let Some((m, name)) = raw.rsplit_once("::")
                        && !raw.contains(['{', '*'])
                    {
                        add(
                            m.into(),
                            name.into(),
                            arg.child_by_field_name("alias")
                                .map(text)
                                .unwrap_or_else(|| name.into()),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    out
}
fn module_path(path: &str, lang: &str, raw: &str, paths: &HashMap<String, usize>) -> Option<usize> {
    let base = path.rsplit_once('/').map_or("", |p| p.0);
    let (mut parts, tail, endings): (Vec<&str>, String, &[&str]) = match lang {
        "Python" => {
            let dots = raw.chars().take_while(|c| *c == '.').count();
            let mut b: Vec<_> = if dots > 0 && !base.is_empty() {
                base.split('/').collect()
            } else {
                vec![]
            };
            for _ in 1..dots {
                b.pop()?;
            }
            (b, raw[dots..].replace('.', "/"), &[".py", "/__init__.py"])
        }
        "Rust" => {
            let mut b = vec![];
            if raw.starts_with("crate::") {
                if path.starts_with("src/") {
                    b.push("src")
                }
            } else if !base.is_empty() {
                b.extend(base.split('/'))
            }
            (
                b,
                raw.trim_start_matches("crate::")
                    .trim_start_matches("self::")
                    .replace("super::", "../")
                    .replace("::", "/"),
                &[".rs", "/mod.rs"],
            )
        }
        _ if raw.starts_with('.') => (
            base.split('/').filter(|s| !s.is_empty()).collect(),
            raw.into(),
            &[
                "",
                ".ts",
                ".tsx",
                ".js",
                ".jsx",
                ".mjs",
                "/index.ts",
                "/index.js",
                "/index.tsx",
            ],
        ),
        _ => return None,
    };
    let mut owned: Vec<String> = parts.drain(..).map(String::from).collect();
    for p in tail.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                owned.pop()?;
            }
            _ => owned.push(p.into()),
        }
    }
    let key = owned.join("/");
    endings
        .iter()
        .find_map(|e| paths.get(&format!("{key}{e}")).copied())
}
pub fn link(idx: &mut Index) {
    let paths: HashMap<_, _> = idx
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.replace('\\', "/"), i))
        .collect();
    for (i, ir) in idx.analysis.iter_mut().enumerate() {
        for import in &mut ir.imports {
            import.file = module_path(
                &idx.files[i].replace('\\', "/"),
                &ir.language,
                &import.module,
                &paths,
            )
        }
    }
    let mut names = HashMap::new();
    for (i, s) in idx.symbols.iter().enumerate() {
        if !matches!(s.kind.as_str(), "fn" | "class" | "struct") {
            continue;
        }
        names
            .entry((s.file, s.name.clone()))
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    for s in &mut idx.symbols {
        if matches!(s.kind.as_str(), "bat" | "text") {
            continue;
        }
        let ir = &idx.analysis[s.file];
        for c in &mut s.calls {
            let (qualifier, key) = c.name.split_once('.').unwrap_or(("", &c.name));
            if key.is_empty() || c.name.starts_with('.') {
                continue;
            }
            let mut bindings = ir.imports.iter().filter(|x| {
                if qualifier.is_empty() {
                    x.alias == key && x.original != "*"
                } else {
                    x.alias == qualifier && x.original == "*"
                }
            });
            let first = bindings.next();
            let local = names.get(&(s.file, c.name.clone())).copied().flatten();
            c.target = if let Some(b) = first {
                if bindings.next().is_some() || local.is_some() {
                    None
                } else {
                    b.file.and_then(|file| {
                        let name = match b.original.as_str() {
                            "*" => key,
                            "default" => idx.analysis[file].default_export.as_deref()?,
                            v => v,
                        };
                        if matches!(ir.language.as_str(), "JavaScript" | "TypeScript" | "TSX")
                            && !idx.analysis[file].exports.iter().any(|e| e == name)
                        {
                            return None;
                        }
                        names.get(&(file, name.into())).copied().flatten()
                    })
                }
            } else if qualifier.is_empty() {
                local
            } else {
                None
            };
        }
    }
}
