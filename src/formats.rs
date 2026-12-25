use super::*;
pub fn binary(idx: &mut Index) -> Result<()> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(&idx.root)?
        .take(268435457)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 268435456 {
        return Err("Binary > 256 MiB".into());
    }
    let (kind, info, sections) = match goblin::Object::parse(&bytes)? {
        goblin::Object::Elf(e) => (
            "ELF",
            format!(
                "ELF · {} bit\nMachine {}\nEntry 0x{:X}\n{}",
                if e.is_64 { 64 } else { 32 },
                e.header.e_machine,
                e.entry,
                e.libraries.join("\n")
            ),
            e.section_headers
                .iter()
                .take(256)
                .map(|s| {
                    (
                        e.shdr_strtab.get_at(s.sh_name).unwrap_or("?").to_owned(),
                        s.sh_size,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        goblin::Object::Mach(goblin::mach::Mach::Binary(m)) => (
            "Mach-O",
            format!(
                "Mach-O · {} bit\nCPU {}\nEntry 0x{:X}\n{}",
                if m.is_64 { 64 } else { 32 },
                m.header.cputype,
                m.entry,
                m.libs.join("\n")
            ),
            m.segments
                .iter()
                .flat_map(|seg| seg.into_iter())
                .take(256)
                .filter_map(|s| {
                    s.ok()
                        .map(|(sec, _)| (sec.name().unwrap_or("?").to_owned(), sec.size))
                })
                .collect(),
        ),
        goblin::Object::Mach(goblin::mach::Mach::Fat(m)) => (
            "Mach-O",
            format!("Universal · {} architectures", m.narches),
            m.arches()?
                .iter()
                .map(|a| (format!("CPU {}", a.cputype), a.size as u64))
                .collect(),
        ),
        _ => return Err("Expected ELF or Mach-O".into()),
    };
    let name = idx.root.file_name().unwrap().to_string_lossy().to_string();
    idx.files.push(name.clone());
    idx.analysis.push(FileIr::new(kind, Level::Structure));
    idx.pe.push(info);
    idx.symbols.push(Symbol {
        file: 0,
        name,
        kind: kind.into(),
        start: 0,
        end: 0,
        calls: vec![],
    });
    for (name, size) in sections {
        if name.is_empty() {
            continue;
        }
        let target = Some(idx.symbols.len());
        idx.symbols[0].calls.push(Call {
            name: name.clone(),
            line: 0,
            target,
        });
        idx.pe.push(format!("{size} B"));
        idx.symbols.push(Symbol {
            file: 0,
            name,
            kind: kind.into(),
            start: 0,
            end: 0,
            calls: vec![],
        });
    }
    Ok(())
}
pub fn archive(idx: &mut Index) -> Result<()> {
    let f = std::fs::File::open(&idx.root)?;
    if f.metadata()?.len() > 256 * 1024 * 1024 {
        return Err("ZIP > 256 MiB".into());
    }
    let mut zip = zip::ZipArchive::new(f)?;
    let name = idx.root.file_name().unwrap().to_string_lossy().to_string();
    idx.files.push(name.clone());
    idx.pe.push(format!("ZIP · {} entries", zip.len()));
    idx.symbols.push(Symbol {
        file: 0,
        name,
        kind: "ZIP".into(),
        start: 0,
        end: 0,
        calls: vec![],
    });
    let mut folders = HashMap::new();
    folders.insert(String::new(), 0);
    for i in 0..zip.len().min(5000) {
        let entry = zip.by_index_raw(i)?;
        let Some(path) = entry.enclosed_name() else {
            idx.warnings.push("Unsafe path skipped".into());
            continue;
        };
        if path.components().count() > 16
            || entry.size() > 128 * 1024 * 1024
            || idx.symbols.len() > 10000
        {
            idx.warnings.push("ZIP limit: skipped entry".into());
            continue;
        }
        let mut prefix = PathBuf::new();
        let mut parent = 0;
        for part in path.iter().take(40) {
            prefix.push(part);
            let key = prefix.to_string_lossy().into_owned();
            if let Some(&j) = folders.get(&key) {
                parent = j;
                continue;
            }
            let id = idx.symbols.len();
            let name = part.to_string_lossy().into_owned();
            idx.pe.push(if path == prefix {
                format!(
                    "{key}\n{} B · {} B compressed",
                    entry.size(),
                    entry.compressed_size()
                )
            } else {
                key.clone()
            });
            folders.insert(key, id);
            idx.symbols[parent].calls.push(Call {
                name: name.clone(),
                line: 0,
                target: Some(id),
            });
            idx.symbols.push(Symbol {
                file: 0,
                name,
                kind: "ZIP".into(),
                start: 0,
                end: 0,
                calls: vec![],
            });
            parent = id;
        }
    }
    if zip.len() > 5000 {
        idx.warnings.push("ZIP: first 5000 entries".into())
    }
    Ok(())
}
