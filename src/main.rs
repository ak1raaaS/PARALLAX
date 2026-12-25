mod desktop;
mod tools;
use eframe::egui::*;
use parallax::*;
use std::{env, path::PathBuf, sync::atomic::AtomicBool};
fn main() -> Result<()> {
    let launch = std::time::Instant::now();
    let mut args: Vec<_> = env::args().skip(1).collect();
    let home = if args.first().is_some_and(|s| s == "--home") {
        if args.len() < 2 {
            return Err("Missing --home directory".into());
        }
        args.remove(0);
        PathBuf::from(args.remove(0))
    } else if let Some(h) = env::var_os("PARALLAX_HOME") {
        PathBuf::from(h)
    } else if let Some(dir) = env::current_exe()?
        .parent()
        .filter(|d| d.join("Start.cmd").is_file())
    {
        dir.join("data")
    } else {
        directories::ProjectDirs::from("", "", "PARALLAX")
            .ok_or("Set PARALLAX_HOME")?
            .data_local_dir()
            .to_owned()
    };
    if home.as_os_str().is_empty() {
        return Err("Empty home".into());
    }
    if args.len() == 1 && (PathBuf::from(&args[0]).is_file() || PathBuf::from(&args[0]).is_dir()) {
        args.insert(0, "gui".into())
    }
    let cmd = args.first().map(String::as_str).unwrap_or("gui");
    let path = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("."));
    match cmd {
        "gui" | "graph" | "profile-gui" => {
            let mut app = desktop::Desktop::new(home, args.get(1).cloned().unwrap_or_default());
            if cmd == "profile-gui" {
                app.profile = Some(launch);
            }
            if cmd == "graph" || args.len() > 1 {
                if args.len() == 1 {
                    app.path = ".".into()
                }
                app.start()
            }
            eframe::run_native(
                "PARALLAX",
                eframe::NativeOptions {
                    viewport: ViewportBuilder::default()
                        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                            "../assets/parallax.png"
                        ))?)
                        .with_drag_and_drop(true)
                        .with_inner_size([1440., 870.])
                        .with_min_inner_size([1060., 600.]),
                    ..Default::default()
                },
                Box::new(move |cc| {
                    let mut v = Visuals::dark();
                    v.panel_fill = Color32::from_gray(21);
                    v.selection.bg_fill = Color32::from_gray(52);
                    v.hyperlink_color = Color32::from_gray(215);
                    v.override_text_color = Some(Color32::from_gray(227));
                    cc.egui_ctx.set_visuals(v);
                    cc.egui_ctx.style_mut(|s| {
                        s.spacing.item_spacing = vec2(8., 6.);
                        s.spacing.button_padding = vec2(9., 5.);
                    });
                    Ok(Box::new(app))
                }),
            )
            .map_err(|e| e.to_string())?;
        }
        "history" => {
            for c in parallax::timeline::commits(&path)? {
                println!("{c}")
            }
        }
        "diff" => {
            let a = parallax::timeline::snapshot(&path, args.get(2).ok_or("Specify old commit")?)?;
            let b = parallax::timeline::snapshot(&path, args.get(3).ok_or("Specify new commit")?)?;
            println!("{}", a.diff(&b));
        }
        "flow" => {
            let name = args.get(2).ok_or("flow PATH SYMBOL")?;
            let idx = scan(&path, &AtomicBool::new(false), |_| {})?;
            let mut rows = Vec::new();
            for (i, s) in idx
                .symbols
                .iter()
                .enumerate()
                .filter(|(_, s)| &s.name == name)
            {
                if let Some(flow) = idx.analysis[s.file]
                    .flows
                    .iter()
                    .find(|f| f.name == s.name && f.line == s.start)
                {
                    rows.push(serde_json::json!({"file":idx.files[s.file],"flow":flow,"transfers":idx.transfers(i)}));
                }
            }
            if rows.is_empty() {
                return Err("No supported function with this name".into());
            }
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        "lsp" => {
            let idx = scan(&path, &AtomicBool::new(false), |_| {})?;
            let sym = idx
                .symbols
                .iter()
                .find(|s| Some(&s.name) == args.get(2))
                .ok_or("Select a symbol")?;
            println!(
                "{}",
                tools::semantic(
                    read_text(&path)?,
                    &idx.analysis[sym.file].language,
                    &sym.name,
                    sym.start
                )?
            )
        }
        "doctor" | "config" => println!(
            "Home  {}\nIndex {}",
            home.display(),
            home.join("indexes/projects.sqlite").display()
        ),
        "index" | "analyze" | "metrics" | "show" | "impact" | "context" => {
            let root = if matches!(cmd, "impact" | "context") {
                PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."))
            } else {
                path
            };
            let idx = if cmd == "show" {
                load(&home, &root)?
            } else {
                scan(&root, &AtomicBool::new(false), |_| {})?
            };
            match cmd {
                "impact" | "context" => {
                    let name = args.get(1).ok_or("Specify a symbol")?;
                    let mut found = false;
                    for (i, s) in idx
                        .symbols
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.name == *name)
                    {
                        found = true;
                        println!("{}:{} {}", idx.files[s.file], s.start, s.name);
                        if cmd == "context" {
                            print!("{}", idx.source(i)?);
                        }
                        for (j, d) in idx.impact(i) {
                            let t = &idx.symbols[j];
                            println!(
                                "possible depth={d} {}:{} {}",
                                idx.files[t.file], t.start, t.name
                            )
                        }
                    }
                    if !found {
                        return Err("No such symbol".into());
                    }
                }
                "show" | "analyze" => println!("{}", serde_json::to_string_pretty(&idx)?),
                _ => {
                    if cmd == "index" {
                        idx.save(&home)?;
                    }
                    println!(
                        "{} files, {} lines, {} nodes, {} links, {} warnings",
                        idx.files.len(),
                        idx.lines,
                        idx.symbols.len(),
                        idx.edges().count(),
                        idx.warnings.len()
                    );
                }
            }
        }
        "help" | "--help" | "-h" => println!(
            "parallax [--home DIR] gui|graph|index|metrics|analyze|show [PATH]\nparallax impact|context NAME [PATH]\nparallax doctor\nparallax history PATH\nparallax diff PATH OLD_HASH NEW_HASH\nparallax flow PATH SYMBOL\nparallax lsp PATH SYMBOL\nparallax profile-gui PATH"
        ),
        _ => return Err("Unknown command. Try --help".into()),
    }
    Ok(())
}
