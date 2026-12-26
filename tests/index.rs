use parallax::*;
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "parallax проект {} {} {}",
            std::process::id(),
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn file(&self, name: &str, s: &str) {
        fs::write(self.0.join(name), s).unwrap()
    }
    fn read(&self) -> Index {
        scan(&self.0, &AtomicBool::new(false), |_| {}).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn chain_and_storage() {
    let f = Fixture::new("chain");
    f.file(
        "код.py",
        "def outer():\n    middle()\n\ndef middle():\n    leaf()\ndef leaf():\n    pass\n",
    );
    f.file("app.rs", "fn leaf() {} fn demo(){leaf();}");
    let idx = f.read();
    assert_eq!(idx.symbols.len(), 5);
    idx.save(&f.0).unwrap();
    let idx = load(&f.0, &f.0).unwrap();
    assert_eq!(idx.edges().count(), 3);
    let id = idx
        .symbols
        .iter()
        .position(|s| s.name == "leaf" && s.start == 6)
        .unwrap();
    let chain = idx.impact(id);
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[1].1, 2);
    assert!(idx.source(chain[1].0).unwrap().contains("2  "));
    assert_eq!(idx.symbols[chain[0].0].calls[0].line, 5);
}
#[test]
fn ambiguous_and_missing() {
    let f = Fixture::new("ambiguity");
    f.file("x.rs", "fn a(){b(); thing.b();} fn b(){}");
    f.file("y.rs", "fn b(){}");
    let idx = f.read();
    assert_eq!(idx.edges().count(), 1);
    assert!(
        idx.edges()
            .all(|(i, j, _)| idx.symbols[i].file == idx.symbols[j].file)
    );
    assert_eq!(idx.symbols.iter().map(|s| s.calls.len()).sum::<usize>(), 2)
}
#[test]
fn cycles() {
    let f = Fixture::new("cycle");
    f.file("a.rs", "fn a(){b();} fn b(){a();}");
    assert_eq!(f.read().impact(0), vec![(1, 1)]);
}
#[test]
fn ignored_and_errors() {
    let f = Fixture::new("warnings");
    f.file(".gitignore", "skip.py\n");
    f.file("skip.py", "def skip(): pass");
    f.file("bad.py", "def ???\n");
    f.file("a.unknown", "fn b(){}");
    let idx = f.read();
    assert_eq!(idx.files, ["bad.py"]);
    assert_eq!(idx.warnings.len(), 1);
    assert!(scan(&f.0, &AtomicBool::new(true), |_| {}).is_err());
}

#[test]
fn batch_file_only() {
    let f = Fixture::new("batch");
    f.file("план.BAT","@echo off\r\nrem hello\r\nif exist x goto End\r\ncall :sub\r\ngoto :eof\r\n:sub\r\nexit /b\r\n:end\r\necho OK\r\n");
    f.file("other.cmd", ":end\ngoto end");
    let path = f.0.join("план.BAT");
    let idx = scan(&path, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(idx.files, ["план.BAT"]);
    assert_eq!(idx.symbols[1].calls[0].target, Some(6));
    assert_eq!(idx.symbols[1].calls[1].target, Some(2));
    assert_eq!(idx.symbols[2].calls[0].target, Some(4));
    assert!(idx.symbols[3].calls.is_empty());
    assert!(idx.symbols[5].calls.is_empty());
    idx.save(&f.0).unwrap();
    let again = load(&f.0, &path).unwrap();
    assert!(again.source(1).unwrap().contains("goto End"));
    assert!(!serde_json::to_string(&idx).unwrap().contains("echo OK"));
    let all = f.read();
    assert!(
        all.edges()
            .all(|(a, b, _)| all.symbols[a].file == all.symbols[b].file)
    );
}
#[test]
fn encodings_and_binary() {
    let f = Fixture::new("enc");
    for enc in [encoding_rs::WINDOWS_1251, encoding_rs::IBM866] {
        let p = f.0.join("one.cmd");
        fs::write(&p, enc.encode("echo Привет мир").0).unwrap();
        let idx = scan(&p, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(idx.source(0).unwrap().contains("Привет мир"));
    }
    f.file("bad.bin", "MZ\0\0");
    assert!(scan(&f.0.join("bad.bin"), &AtomicBool::new(false), |_| {}).is_err());
}
#[test]
fn loose_files() {
    let f = Fixture::new("files");
    for (file, src, kind) in [
        ("a.PY", "def a(): pass", "fn"),
        ("x.rs", "fn main(){}", "fn"),
        ("b.ps1", "Write-Host hello", "text"),
        ("c.py", "print(42)", "text"),
    ] {
        f.file(file, src);
        let idx = scan(&f.0.join(file), &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(idx.symbols[0].kind, kind);
    }
}
#[test]
#[cfg(windows)]
fn windows_executable() {
    let p = std::env::current_exe().unwrap();
    let idx = scan(&p, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(idx.source(0).unwrap().contains("Entry RVA"));
    assert!(
        idx.symbols
            .iter()
            .any(|s| s.name.to_ascii_lowercase().ends_with(".dll"))
    );
    assert!(idx.symbols.iter().any(|s| s.name == ".text"));
    let f = Fixture::new("bad");
    f.file("broken.EXE", "MZ");
    assert!(scan(&f.0.join("broken.EXE"), &AtomicBool::new(false), |_| {}).is_err());
}
#[test]
fn imports_over_duplicates() {
    let f = Fixture::new("resolve");
    f.file("mathlib.py", "def calc(x):\n    return x + 1\n");
    f.file("shadow.py", "def calc(x):\n    return 0\n");
    f.file(
        "main.py",
        "from mathlib import calc as plus\ndef app(a):\n    result=plus(a)\n    return result\n",
    );
    f.file("missing.py", "def unresolved():\n    calc(2)\n");
    let mut idx = f.read();
    let i = idx.symbols.iter().position(|v| v.name == "app").unwrap();
    assert_eq!(idx.edges().count(), 1);
    let target = idx.symbols[i].calls[0].target.unwrap();
    assert_eq!(idx.files[idx.symbols[target].file], "mathlib.py");
    assert!(idx.transfers(i).iter().any(|s| s.contains("result")));
    let file = idx.symbols[target].file;
    f.file("mathlib.py", "def renamed(x):\n    return x\n");
    idx.refresh(file).unwrap();
    assert_eq!(idx.edges().count(), 0);
}
#[test]
fn ts_and_rust() {
    let f = Fixture::new("ts");
    f.file("dep.ts", "export function run(n:number){return n;}");
    f.file(
        "app.ts",
        "import {run as go} from './dep'; function app(x:number){return go(x);}",
    );
    f.file("lib.rs", "use crate::helper::task; fn main(){ task(); }");
    f.file("helper.rs", "pub fn task(){}");
    let idx = f.read();
    assert_eq!(idx.edges().count(), 2);
    assert!(
        idx.edges()
            .all(|(a, b, _)| idx.symbols[a].file != idx.symbols[b].file)
    );
}
#[test]
fn exception_and_reaching_definitions() {
    let f = Fixture::new("cfg");
    f.file("test.py","def process(flag, items):\n    value=0\n    try:\n        for item in items:\n            if flag:\n                value=read(item)\n            else:\n                continue\n    except ValueError:\n        raise\n    return value\n");
    let idx = f.read();
    let graph = &idx.analysis[0].flows[0];
    for tag in [
        "true",
        "false",
        "catch",
        "continue",
        "return",
        "loop",
        "may throw",
        "raise",
    ] {
        assert!(
            graph.edges.iter().any(|e| e.2 == tag),
            "{tag} {:?}",
            graph.edges
        )
    }
    let lines: Vec<_> = graph
        .data
        .iter()
        .filter(|(_, b, name)| graph.nodes[*b].line == 11 && name == "value")
        .map(|(a, _, _)| graph.nodes[*a].line)
        .collect();
    assert!(lines.contains(&2) && lines.contains(&6), "{lines:?}");
}
#[test]
fn historical_edges_ignore_dirty_worktree() {
    let f = Fixture::new("history");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&f.0)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "--quiet"]);
    for name in ["run", "scale"] {
        f.file("dep.py", &format!("def {name}(x):\n    return x * 2\n"));
        f.file(
            "app.py",
            &format!("from dep import {name}\ndef app(x):\n    return {name}(x)\n"),
        );
        git(&["add", "."]);
        git(&["commit", "-qm", name]);
    }
    f.file("app.py", "unsaved = 1\n");
    let log = timeline::commits(&f.0).unwrap();
    assert_eq!(log.len(), 2);
    let a = timeline::snapshot(&f.0, &log[0][..40]).unwrap();
    let b = timeline::snapshot(&f.0, &log[1][..40]).unwrap();
    let diff = a.diff(&b);
    for marker in ["~ node", "- node", "+ node", "- edge", "+ edge"] {
        assert!(diff.contains(marker), "{diff}");
    }
    assert_eq!(
        fs::read_to_string(f.0.join("app.py")).unwrap(),
        "unsaved = 1\n"
    );
}
#[test]
fn cli_flow_filters_by_function() {
    let dir = Fixture::new("flow");
    dir.file(
        "mod.py",
        "def unrelated():\n    return 0\ndef requested():\n    return 1\n",
    );
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_parallax"))
        .env("PARALLAX_HOME", &dir.0)
        .arg("flow")
        .arg(&dir.0)
        .arg("requested")
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["flow"]["name"], "requested");
}
