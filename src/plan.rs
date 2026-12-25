use super::*;
pub fn read(p: &Path) -> Result<String> {
    let data = std::fs::read(p)?;
    if data.len() > 2_097_152 {
        return Err("Лимит файла 2 MiB / File exceeds 2 MiB".into());
    }
    let text = if let Some((enc, bom)) = encoding_rs::Encoding::for_bom(&data) {
        enc.decode_without_bom_handling(&data[bom..]).0.into_owned()
    } else if let Ok(s) = std::str::from_utf8(&data) {
        s.to_owned()
    } else {
        let w = encoding_rs::WINDOWS_1251.decode(&data).0;
        let d = encoding_rs::IBM866.decode(&data).0;
        let score = |s: &str| {
            s.chars()
                .map(|c| match c {
                    'а'..='я' => 3,
                    'А'..='Я' => 2,
                    '─'..='╿' => -4,
                    _ => 0,
                })
                .sum::<i32>()
        };
        if score(&d) > score(&w) {
            d.into_owned()
        } else {
            w.into_owned()
        }
    };
    if text.chars().any(|c| c == '\0')
        || text
            .chars()
            .filter(|c| c.is_control() && !c.is_whitespace())
            .count()
            > text.len() / 100
    {
        return Err("Двоичный файл / Binary file".into());
    }
    Ok(text)
}
pub fn append(idx: &mut Index, src: &str, bat: bool) {
    let file = idx.files.len();
    let base = idx.symbols.len();
    let mut labels = HashMap::new();
    let mut steps = vec![];
    for (i, line) in src.lines().enumerate() {
        let line = line.trim().trim_start_matches('@').trim_start();
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else { continue };
        if bat && (first.eq_ignore_ascii_case("rem") || first.starts_with("::")) {
            continue;
        }
        let op = first.to_ascii_lowercase();
        let mut jump = None;
        let mut next = false;
        let name = if !bat {
            format!("L{}", i + 1)
        } else if op.starts_with(':') {
            labels
                .entry(op.clone())
                .and_modify(|v| *v = None)
                .or_insert(Some(idx.symbols.len()));
            next = true;
            first.to_owned()
        } else {
            let tokens: Vec<_> = line.split_whitespace().collect();
            let conditional = op == "if";
            let branch = if conditional {
                tokens.iter().position(|v| {
                    ["goto", "call", "exit"]
                        .iter()
                        .any(|k| v.eq_ignore_ascii_case(k))
                })
            } else {
                Some(0)
            };
            let cmd = branch
                .map(|b| tokens[b].to_ascii_lowercase())
                .unwrap_or_default();
            let target = branch
                .and_then(|b| tokens.get(b + 1))
                .copied()
                .unwrap_or("");
            let complex = line.contains(['&', '|', '^'])
                || line.ends_with('(')
                || line.starts_with(')')
                || op == "for";
            if complex {
                idx.warnings
                    .push(format!("L{} · Составная команда / Complex command", i + 1));
            } else {
                next = conditional || !matches!(cmd.as_str(), "goto" | "exit");
                if cmd == "goto" || (cmd == "call" && target.starts_with(':')) {
                    let key = format!(":{}", target.trim_start_matches(':').to_ascii_lowercase());
                    if key != ":eof" {
                        jump = Some((cmd.clone(), key))
                    }
                }
            }
            match op.as_str() {
                "goto" | "call" if target.starts_with(':') || op == "goto" => {
                    format!("{op} {target}")
                }
                "echo" | "if" | "set" | "call" | "exit" | "setlocal" | "endlocal" | "pause"
                | "cd" | "pushd" | "popd" | "start" | "for" | "copy" | "move" | "mkdir" | "del"
                | "chcp" | "title" | "timeout" => op,
                _ => "command".to_string(),
            }
        };
        idx.symbols.push(Symbol {
            file,
            kind: if bat { "bat" } else { "text" }.into(),
            name,
            start: i + 1,
            end: i + 1,
            calls: vec![],
        });
        steps.push((jump, next));
    }
    for (offset, (jump, next)) in steps.into_iter().enumerate() {
        let id = base + offset;
        let more = id + 1 < idx.symbols.len();
        let s = &mut idx.symbols[id];
        if let Some((cmd, key)) = jump {
            let target = labels.get(&key).copied().flatten();
            if target.is_none() {
                idx.warnings.push(format!("L{} · ? {key}", s.start))
            }
            s.calls.push(Call {
                name: format!("{cmd} {key}"),
                line: s.start,
                target,
            });
        }
        if next && more {
            s.calls.push(Call {
                name: "next".into(),
                line: s.start,
                target: Some(id + 1),
            })
        }
    }
}
