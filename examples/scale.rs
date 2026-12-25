use parallax::*;
use std::{fs, path::PathBuf, sync::atomic::AtomicBool, time::Instant};
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let home = PathBuf::from(args.next().ok_or("benchmark directory")?);
    let n = args.next().ok_or("lines")?.parse::<usize>()?;
    assert!([1000, 10000, 100000, 1000000].contains(&n));
    let dir = home.join(format!("project-{n}"));
    fs::create_dir_all(&dir)?;
    for f in 0..n / 1000 {
        let mut src = String::new();
        for i in 0..50 {
            src += &format!("def unit_{f}_{i}(x):\n    value = x\n");
            for k in 0..16 {
                src += &format!("    value = value + {k}\n")
            }
            src += &format!("    return value + {i}\n\n");
        }
        fs::write(dir.join(format!("module_{f:04}.py")), src)?;
    }
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.;
    let t = Instant::now();
    let mut idx = scan(&dir, &AtomicBool::new(false), |_| {})?;
    let scan_ms = ms(t);
    assert_eq!(idx.lines, n);
    assert_eq!(idx.symbols.len(), n / 20);
    let t = Instant::now();
    idx.save(&home)?;
    let save_ms = ms(t);
    let mut search = vec![];
    for i in 0..51 {
        let key = format!("unit_0_{}", i % 50);
        let t = Instant::now();
        let found = idx.search(&key);
        search.push(ms(t));
        assert!(!found.is_empty());
    }
    search.sort_by(f64::total_cmp);
    let p = idx.file_path(0)?;
    let text = fs::read_to_string(&p)?.replacen("unit_0_0(", "revised_function(", 1);
    fs::write(&p, text)?;
    let t = Instant::now();
    idx.refresh(0)?;
    let update_ms = ms(t);
    assert_eq!(idx.search("revised_function").len(), 1);
    println!(
        "{}",
        serde_json::json!({"lines":n,"files":idx.files.len(),"symbols":idx.symbols.len(),"scan_ms":scan_ms,"save_ms":save_ms,"search_median_ms":search[25],"update_ms":update_ms})
    );
    Ok(())
}
