use super::*;
use std::io::Read;
fn add(idx: &mut Index, parent: Option<usize>, name: String, detail: String) -> usize {
    let id = idx.symbols.len();
    if let Some(p) = parent {
        idx.symbols[p].calls.push(Call {
            name: name.clone(),
            target: Some(id),
            line: 0,
        })
    }
    idx.pe.push(detail);
    idx.symbols.push(Symbol {
        name,
        kind: "PE".into(),
        file: 0,
        start: 0,
        end: 0,
        calls: vec![],
    });
    id
}
pub fn inspect(idx: &mut Index) -> Result<()> {
    let mut bytes = Vec::new();
    const LIMIT: u64 = 256 * 1024 * 1024;
    let file = std::fs::File::open(&idx.root)?;
    if file.metadata()?.len() > LIMIT {
        return Err("EXE > 256 MiB".into());
    }
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("EXE > 256 MiB".into());
    }
    let pe = goblin::pe::PE::parse(&bytes)
        .map_err(|e| format!("Ошибка формата Windows PE / Invalid PE: {e}"))?;
    if pe.header.optional_header.is_none() {
        return Err("Missing PE optional header".into());
    }
    let arch = match pe.header.coff_header.machine {
        0x8664 => "x64",
        0x14c => "x86",
        0xaa64 => "ARM64",
        _ => "Other",
    };
    let name = idx.root.file_name().unwrap().to_string_lossy().to_string();
    idx.files.push(name.clone());
    let summary = format!(
        "{} · {} bit\n{} bytes\nImage base  0x{:X}\nEntry RVA   0x{:X}\nSections    {}\nDLL         {}\nImports     {}\nExports     {}",
        arch,
        if pe.is_64 { 64 } else { 32 },
        bytes.len(),
        pe.image_base,
        pe.entry,
        pe.sections.len(),
        pe.libraries.len(),
        pe.imports.len(),
        pe.exports.len()
    );
    add(idx, None, name, summary);
    let entry = add(
        idx,
        Some(0),
        "Entry point".into(),
        format!("RVA 0x{:X}", pe.entry),
    );
    let sections = add(
        idx,
        Some(0),
        format!("Sections ({})", pe.sections.len()),
        "PE section table".into(),
    );
    for s in pe.sections.iter().take(96) {
        let label = s.name().unwrap_or("?").to_owned();
        let start = u64::from(s.virtual_address);
        if pe.entry != 0
            && (start..start + u64::from(s.virtual_size.max(s.size_of_raw_data)))
                .contains(&(pe.entry as u64))
        {
            idx.pe[entry].push_str(&format!("\nSection {label}"))
        }
        add(
            idx,
            Some(sections),
            label,
            format!(
                "RVA 0x{:X}\nVirtual size {} B\nFile offset 0x{:X}\nRaw size {} B",
                start, s.virtual_size, s.pointer_to_raw_data, s.size_of_raw_data
            ),
        );
    }
    let libs = add(
        idx,
        Some(0),
        format!("DLL ({})", pe.libraries.len()),
        format!("{} imports", pe.imports.len()),
    );
    let mut imports = std::collections::BTreeMap::<String, Vec<String>>::new();
    for item in pe.imports.iter().take(4096) {
        let names = imports
            .entry(
                item.dll
                    .chars()
                    .take(128)
                    .collect::<String>()
                    .to_ascii_lowercase(),
            )
            .or_default();
        if names.len() < 200 {
            names.push(item.name.chars().take(128).collect())
        }
    }
    for dll in pe.libraries.iter().take(256) {
        let label = dll.chars().take(128).collect::<String>();
        let names = imports
            .remove(&label.to_ascii_lowercase())
            .unwrap_or_default();
        add(
            idx,
            Some(libs),
            label,
            format!("Imports (max 200)\n{}", names.join("\n")),
        );
    }
    let exports = pe
        .exports
        .iter()
        .take(200)
        .map(|e| {
            e.name
                .unwrap_or("<ordinal>")
                .chars()
                .take(128)
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    add(
        idx,
        Some(0),
        format!("Exports ({})", pe.exports.len()),
        format!("Exports (max 200)\n{}", exports.join("\n")),
    );
    if pe.sections.len() > 96
        || pe.libraries.len() > 256
        || pe.imports.len() > 4096
        || pe.exports.len() > 200
    {
        idx.warnings.push("PE preview truncated".into())
    }
    Ok(())
}
