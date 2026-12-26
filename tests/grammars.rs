use parallax::languages::{Level, Registry};
#[test]
fn real_sources() {
    let r = Registry::builtin();
    let mut bad = vec![];
    for ext in [
        "js", "jsx", "ts", "tsx", "c", "cpp", "cs", "java", "go", "lua", "php", "kt", "sh", "ps1",
        "html", "css", "json", "xml", "yaml", "rs", "py",
    ] {
        let src = std::fs::read_to_string(format!("controls/sample.{ext}")).unwrap();
        let (ir, syms) = r.find(ext).unwrap().analyze(0, &src).unwrap();
        let expected = match ext {
            "html" => "div",
            "css" => "body",
            "json" => "\"key\"",
            "yaml" => "name",
            "xml" => "root",
            "tsx" | "jsx" => "Panel",
            _ => "square",
        };
        assert!(
            syms.iter().any(|s| s.name.eq_ignore_ascii_case(expected)),
            "{ext}"
        );
        assert!(!r.find(ext).unwrap().tree(&src).unwrap().is_empty());
        if ir.syntax_errors != 0
            || ir.facts.is_empty()
            || syms.is_empty()
            || !ir.levels.contains(&Level::Syntax)
        {
            bad.push((ext, ir.syntax_errors, ir.nodes, ir.facts.len(), syms.len()))
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn flow_evidence() {
    let r = Registry::builtin();
    let py = r.find("py").unwrap();
    let (ir, _) = py.analyze(0, "x = 42\ny = x\nx = 3\nz = x\n").unwrap();
    assert_eq!(ir.def_use, vec![("x".into(), 1, 2), ("x".into(), 3, 4)]);
    let (ir, _) = py
        .analyze(0, "x = 42\nif condition:\n    x = 1\ny = x\n")
        .unwrap();
    assert!(ir.def_use.is_empty());
}
#[test]
fn archive_limits() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!(
        "parallax-test-{}-{}.zip",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut zip = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
    for name in ["test/x.txt".to_owned(), format!("{}y.txt", "d/".repeat(18))] {
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(b"data").unwrap();
    }
    drop(zip.finish().unwrap());
    let index = parallax::scan(&path, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(index.symbols.len(), 3);
    assert_eq!(index.warnings.len(), 1);
    std::fs::remove_file(path).unwrap()
}
