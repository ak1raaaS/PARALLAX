use super::*;
use crate::tools;
use std::{
    collections::{HashMap, HashSet},
    fs,
    time::Instant,
};
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Tab {
    path: String,
    id: usize,
    zoom: f32,
    pan: [f32; 2],
    radial: bool,
    overview: bool,
    marks: HashSet<usize>,
    offsets: HashMap<usize, [f32; 2]>,
    #[serde(default)]
    scene: Vec<[f32; 2]>,
    #[serde(default)]
    transform: Option<(usize, f32, [f32; 2])>,
}
#[derive(Default)]
pub(super) struct Work {
    tabs: Vec<Tab>,
    pub forward: Vec<usize>,
    marks: HashSet<usize>,
    pub overview: bool,
    panel: String,
    output: String,
    commits: String,
    revisions: Vec<String>,
    from: usize,
    to: usize,
    playing: bool,
    tick: Option<Instant>,
    model: String,
    command: bool,
    filter: String,
    fullscreen: bool,
    shortcuts: Vec<usize>,
    scroll_code: bool,
    watch: bool,
    last: Option<Instant>,
    stamp: Option<std::time::SystemTime>,
    busy: Option<thread::JoinHandle<Result<String>>>,
    semantic: Option<usize>,
    pub confirmed: HashSet<usize>,
    code: String,
    positions: Vec<Vec2>,
    vel: Vec<Vec2>,
    physics: bool,
    focus: bool,
    pub flow: bool,
    colors: bool,
    folded: HashSet<usize>,
    alpha: u8,
    size: f32,
    font: f32,
    source: Option<usize>,
    route: Vec<usize>,

    scale: f32,
    shift: Vec2,
    svg: String,
    fit: bool,
    graph_start: usize,
}
impl Work {
    pub(super) fn change_file(&mut self) {
        self.stamp = None;
        self.panel.clear();
        self.code.clear();
        self.commits.clear();
        self.revisions.clear();
        self.playing = false;
    }
    pub fn load(home: &std::path::Path) -> Self {
        let tabs = fs::read(home.join("workspace.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            tabs,
            shortcuts: fs::read(home.join("keys.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<usize>>(&b).ok())
                .filter(|v| v.len() == 4 && v.iter().all(|i| *i < 6))
                .unwrap_or_else(|| vec![0, 1, 2, 3]),
            alpha: 155,
            size: 1.,
            font: 13.,
            scale: 1.,
            colors: true,
            model: "qwen2.5-coder:3b".into(),
            ..Default::default()
        }
    }
    pub fn reset(&mut self) {
        self.positions.clear();
        self.forward.clear();
        self.marks.clear();
        self.route.clear();
        self.source = None;
        self.folded.clear();
        self.busy = None;
        self.panel.clear();
        self.semantic = None;
        self.confirmed.clear();
        self.code.clear();
        self.commits.clear();
        self.stamp = None;
        self.last = None;
        self.fit = true;
        self.graph_start = 0;
        self.svg.clear();
        self.overview = false;
    }
}
impl Desktop {
    pub(super) fn remember(&mut self) {
        if self.idx.symbols.is_empty() {
            return;
        }
        let w = &mut self.work;
        let path = self.idx.root.display().to_string();
        w.tabs.retain(|t| t.path != path);
        w.tabs.insert(
            0,
            Tab {
                path,
                id: self.id,
                zoom: self.zoom,
                pan: self.pan.into(),
                radial: self.radial,
                overview: w.overview,
                marks: w.marks.clone(),
                scene: w.positions.iter().map(|p| (*p).into()).collect(),
                transform: Some((w.graph_start, w.scale, w.shift.into())),
                offsets: self.offset.iter().map(|(i, d)| (*i, (*d).into())).collect(),
            },
        );
        w.tabs.truncate(16);
        if !cfg!(feature = "capture") {
            let _ = fs::create_dir_all(&self.home);
            if let Ok(bytes) = serde_json::to_vec(&w.tabs) {
                let _ = fs::write(self.home.join("workspace.json"), bytes);
            }
        }
    }
    pub(super) fn restore(&mut self) {
        if !cfg!(feature = "capture")
            && let Some(i) = self
                .work
                .tabs
                .iter()
                .position(|t| PathBuf::from(&t.path) == self.idx.root)
        {
            let t = self.work.tabs.remove(i);
            self.select(t.id.min(self.idx.symbols.len() - 1));
            self.zoom = t.zoom.clamp(0.25, 2.4);
            self.pan = t.pan.into();
            self.radial = t.radial;
            self.work.overview = t.overview;
            if let Some((start, scale, shift)) = t.transform
                && t.scene.len() == self.idx.symbols.len().min(180)
                && start <= self.idx.symbols.len() - t.scene.len()
            {
                self.work.positions = t.scene.into_iter().map(Into::into).collect();
                self.work.vel = vec![Vec2::ZERO; self.work.positions.len()];
                self.work.graph_start = start;
                self.work.scale = scale.clamp(0.03, 3.);
                self.work.shift = shift.into();
                self.work.fit = false;
            }
            self.work.marks = t
                .marks
                .into_iter()
                .filter(|i| *i < self.idx.symbols.len())
                .collect();
            self.offset = t.offsets.into_iter().map(|(i, d)| (i, d.into())).collect();
            self.reveal = false;
        }
        self.remember();
    }
    fn current(&self) -> Result<PathBuf> {
        self.idx.file_path(self.idx.symbols[self.id].file)
    }
    fn summary(&self) -> String {
        let s = &self.idx.symbols[self.id];
        let ir = &self.idx.analysis[s.file];
        let branches = ir
            .facts
            .iter()
            .filter(|v| v.role == "branch" && v.start >= s.start && v.end <= s.end)
            .count();
        let mut msg = format!(
            "{} · {}\n{}\n\n{} узлов AST, {} ошибок синтаксиса.\n",
            self.idx.files[s.file],
            s.name,
            ir.label(),
            ir.nodes,
            ir.syntax_errors
        );
        if s.start > 0 {
            msg += &format!(
                "Строки {}–{}. Ветвлений и циклов в диапазоне: {branches}.\n",
                s.start, s.end
            )
        }
        if s.kind == "bat" {
            msg += match s.name.split_whitespace().next() {
                Some("if") => "Условная проверка. Ветка зависит от результата условия.\n",
                Some("goto") => "Переход к метке без возврата.\n",
                Some("call") => "Вызов подпрограммы с возможным возвратом.\n",
                Some("exit") => "Завершение текущего сценария или подпрограммы.\n",
                _ => "Статический шаг сценария.\n",
            }
        }
        msg += &format!(
            "Исходящих записей: {}. Обратная достижимость: {} узлов.\n",
            s.calls.len(),
            self.idx.impact(self.id).len()
        );
        for (name, a, b) in &ir.def_use {
            msg += &format!("DATA FLOW · {name}  L{a} → L{b}\n")
        }
        for c in s.calls.iter().take(100) {
            msg += &format!(
                "{} → {}\n",
                c.name,
                c.target
                    .map(|i| self.idx.symbols[i].name.clone())
                    .unwrap_or_else(|| "?".into())
            )
        }
        msg
    }
    fn action(&mut self, title: &str) -> Result<String> {
        let s = &self.idx.symbols[self.id];
        if !self.idx.pe.is_empty() && matches!(title, "AST" | "Git" | "Сравнить" | "Дубли")
        {
            return Err("Только для текстовых файлов".into());
        }
        let file = s.file;
        match title {
            "Код" => {
                if !self.idx.pe.is_empty() {
                    return Ok(self.source.clone());
                }
                let text = read_text(&self.current()?)?;
                self.work.code = text;
                self.work.scroll_code = true;
                Ok(String::new())
            }
            "AST" => {
                let ir = &self.idx.analysis[file];
                let src = read_text(&self.current()?)?;
                let adapter = parallax::languages::Registry::builtin();
                let ext = self.idx.files[file]
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let mut tree = ir.label() + "\n";
                if let Some(a) = adapter.find(&ext) {
                    tree += &a.tree(&src)?
                } else {
                    tree += "Нет грамматики";
                }
                Ok(tree)
            }
            "Связи" => {
                let mut text = String::new();
                for (i, ir) in self.idx.analysis.iter().enumerate() {
                    for m in &ir.imports {
                        text += &format!(
                            "{} L{} · {} {} as {} → {}\n",
                            self.idx.files[i],
                            m.line,
                            m.module,
                            m.original,
                            m.alias,
                            m.file.map(|j| self.idx.files[j].as_str()).unwrap_or("?")
                        );
                    }
                }
                for (a, b, l) in self.idx.edges() {
                    let src = &self.idx.symbols[a];
                    let dst = &self.idx.symbols[b];
                    if src.file != dst.file {
                        text += &format!(
                            "{}::{} L{} → {}::{} L{}\n",
                            self.idx.files[src.file],
                            src.name,
                            l,
                            self.idx.files[dst.file],
                            dst.name,
                            dst.start
                        )
                    }
                }
                if text.is_empty() {
                    text = "Нет обнаруженных межфайловых связей".into()
                }
                Ok(text)
            }
            "CFG" | "DFG" => {
                let f = self.idx.analysis[file]
                    .flows
                    .iter()
                    .find(|f| f.name == s.name && f.line == s.start)
                    .ok_or("Выберите поддерживаемую функцию с телом")?;
                let mut text = format!(
                    "{} · {} · {}\n",
                    self.idx.files[file],
                    f.name,
                    if f.partial {
                        "Частичный граф"
                    } else {
                        "Статическая модель"
                    }
                );
                if title == "CFG" {
                    for (a, b, label) in &f.edges {
                        let x = &f.nodes[*a];
                        let y = &f.nodes[*b];
                        text += &format!(
                            "#{a} L{} {} {} ── {label} → #{b} L{} {}\n",
                            x.line,
                            x.kind,
                            x.calls.join(", "),
                            y.line,
                            y.kind
                        )
                    }
                } else {
                    for (i, x) in f.nodes.iter().enumerate() {
                        if !x.reads.is_empty() || !x.writes.is_empty() {
                            text += &format!(
                                "#{i} L{}   R [{}]   W [{}]\n",
                                x.line,
                                x.reads.join(", "),
                                x.writes.join(", ")
                            )
                        }
                    }
                    for (a, b, label) in &f.data {
                        text += &format!(
                            "#{a} L{} ── {label} → #{b} L{}\n",
                            f.nodes[*a].line, f.nodes[*b].line
                        )
                    }
                    text += &self.idx.transfers(self.id).join("\n")
                }
                Ok(text)
            }
            "История" => {
                let rev = timeline::commits(&self.idx.root)?;
                if rev.is_empty() {
                    return Err("Нет коммитов".into());
                }
                self.work.to = rev.len() - 1;
                self.work.from = self.work.to.saturating_sub(1);
                self.work.revisions = rev;
                Ok("Выберите два коммита и нажмите «Сравнить»".into())
            }
            "Разбор" => Ok(self.summary()),
            "Файлы" => Ok(self
                .idx
                .files
                .iter()
                .enumerate()
                .map(|(i, f)| format!("{f}   {}\n", self.idx.analysis[i].label()))
                .collect()),
            "Отчёт" => {
                let mut msg = format!("# PARALLAX\n\n{}\n", self.summary());
                for (i, f) in self.idx.files.iter().enumerate() {
                    msg += &format!("\n## {} · {}\n", f, self.idx.analysis[i].label());
                    for sym in self.idx.symbols.iter().filter(|s| s.file == i) {
                        msg += &format!("- {} {} ({}–{})\n", sym.kind, sym.name, sym.start, sym.end)
                    }
                }
                tools::report(&self.home, "md", msg.as_bytes())
            }
            "Дубли" => {
                let mut seen = HashMap::new();
                let mut result = String::new();
                for i in 0..self.idx.files.len() {
                    if let Ok(path) = self.idx.file_path(i)
                        && let Ok(src) = read_text(&path)
                    {
                        let lines = src.lines().collect::<Vec<_>>();
                        for (j, l) in lines.windows(5).enumerate() {
                            if l.iter().filter(|t| !t.trim().is_empty()).count() < 4 {
                                continue;
                            }
                            let key = l.join("\n");
                            if let Some((a, b)) = seen.get(&key) {
                                result += &format!(
                                    "{}:{} = {}:{}\n",
                                    self.idx.files[*a],
                                    b,
                                    self.idx.files[i],
                                    j + 1
                                )
                            } else {
                                seen.insert(key, (i, j + 1));
                            }
                            if seen.len() > 100000 || result.len() > 60000 {
                                return Ok(result + "\nЛимит просмотра");
                            }
                        }
                    }
                }
                Ok(format!("Совпадающие блоки из 5 строк\n{result}"))
            }
            "Git" => {
                self.work.commits = tools::git(&self.current()?, None)?;
                Ok("Выберите снимок для сравнения с рабочим файлом".into())
            }
            #[cfg(windows)]
            "Сравнить" => {
                let Some(p) = rfd::FileDialog::new().pick_file() else {
                    return Ok("Отменено".into());
                };
                Ok(tools::diff(&read_text(&self.current()?)?, &read_text(&p)?))
            }
            "LSP" => {
                let text = read_text(&self.current()?)?;
                let name = s.name.clone();
                let lang = self.idx.analysis[file].language.clone();
                let line = s.start;
                self.work.semantic = Some(self.id);
                self.work.busy = Some(thread::spawn(move || {
                    tools::semantic(text, &lang, &name, line)
                }));
                Ok(format!("L{line} …"))
            }
            "Ollama" => {
                let text = self.source.clone();
                let model = self.work.model.clone();
                self.work.busy = Some(thread::spawn(move || tools::ollama(&text, &model)));
                Ok("localhost …".into())
            }
            "SVG" | "PNG" | "PDF" => {
                tools::export(&self.home, &self.work.svg, &title.to_lowercase())
            }
            _ => Err("Unsupported".into()),
        }
    }
    pub(super) fn update_details(&mut self) {
        let title = self.work.panel.clone();
        if self.work.busy.is_some() {
            self.work.panel.clear();
            self.work.busy = None;
            self.work.semantic = None
        } else if matches!(title.as_str(), "CFG" | "DFG" | "Разбор" | "Код") {
            self.show_action(&title)
        } else if title == "LSP" {
            self.work.panel.clear()
        }
    }
    #[cfg(feature = "capture")]
    pub(super) fn capture_details(&mut self, title: &str) {
        if !matches!(
            title,
            "История" | "Связи" | "DFG" | "CFG" | "Разбор" | "AST" | "Код" | "Файлы"
        ) {
            return;
        }
        self.show_action(title);
        if title == "История" && self.work.revisions.len() > 1 {
            let rev = &self.work.revisions;
            if let (Ok(a), Ok(b)) = (
                timeline::snapshot(&self.idx.root, &rev[0][..40]),
                timeline::snapshot(&self.idx.root, &rev[1][..40]),
            ) {
                self.work.output = a.diff(&b)
            }
        }
    }
    fn show_action(&mut self, title: &str) {
        self.work.panel = title.into();
        self.work.output = self.action(title).unwrap_or_else(|e| e.to_string());
    }
    pub(super) fn bar(&mut self, ctx: &Context, next: &mut Option<usize>) {
        let loaded = !self.idx.symbols.is_empty();
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            self.work.fullscreen = !self.work.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.work.fullscreen))
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.work.command = !self.work.command
        }
        if self.work.busy.as_ref().is_some_and(|j| j.is_finished()) {
            let value = self.work.busy.take().unwrap().join();
            self.work.output = match value {
                Ok(Ok(v)) => {
                    if self.work.panel == "LSP" {
                        if let Some(id) = self.work.semantic.take() {
                            self.work.confirmed.insert(id);
                        }
                        format!("SEMANTIC · один символ, виртуальный файл\n{v}")
                    } else {
                        v
                    }
                }
                Ok(Err(e)) => e.to_string(),
                _ => "Worker failed".into(),
            };
        }
        if self.work.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100))
        }
        if loaded && self.work.watch {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            if self.work.last.is_none_or(|t| t.elapsed().as_secs() >= 2) {
                self.work.last = Some(Instant::now());
                let stamp = self
                    .current()
                    .ok()
                    .and_then(|p| fs::metadata(p).ok()?.modified().ok());
                if self.work.stamp.is_some() && stamp != self.work.stamp {
                    self.path = self.idx.root.display().to_string();
                    let file = self.idx.symbols[self.id].file;
                    let old = self.id;
                    if self.idx.refresh(file).is_ok() && !self.idx.symbols.is_empty() {
                        let overview = self.work.overview;
                        self.work.reset();
                        self.work.overview = overview;
                        self.history.clear();
                        self.id = 0;
                        self.select(old.min(self.idx.symbols.len() - 1));
                        self.work.stamp = stamp;
                        self.work.marks.clear();
                        self.status = "Обновлено в памяти".into();
                    } else {
                        self.start()
                    }
                    return;
                }
                self.work.stamp = stamp;
            }
        }
        let mut open = None;
        let mut close = None;
        let mut action = None;
        let commands = ["Код", "Разбор", "Файлы", "AST", "Дубли", "Git"];
        if loaded {
            for (i, key) in [Key::F5, Key::F6, Key::F7, Key::F8].into_iter().enumerate() {
                if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                    action = Some(commands[self.work.shortcuts[i]])
                }
            }
        }
        TopBottomPanel::top("studio")
            .min_height(if loaded { 66. } else { 30. })
            .show(ctx, |ui| {
                ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.weak(if loaded {
                            "Вкладки"
                        } else {
                            "Недавние"
                        });
                        for (i, t) in self.work.tabs.iter().enumerate() {
                            let p = PathBuf::from(&t.path);
                            if ui
                                .selectable_label(
                                    p == self.idx.root,
                                    p.file_name().unwrap_or_default().to_string_lossy(),
                                )
                                .on_hover_text(&t.path)
                                .clicked()
                            {
                                open = Some(t.path.clone())
                            }
                            if ui.small_button("×").clicked() {
                                close = Some(i)
                            }
                            ui.separator();
                        }
                    })
                });
                if !loaded {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Ctrl K").clicked() {
                        self.work.command = !self.work.command
                    }
                    if ui
                        .selectable_label(self.work.overview, "3 · Обзор")
                        .clicked()
                    {
                        self.work.overview = !self.work.overview;
                        self.work.fit = true;
                    }
                    for a in [
                        "Код",
                        "Разбор",
                        "Файлы",
                        "AST",
                        "Связи",
                        "CFG",
                        "DFG",
                        "История",
                        "Дубли",
                        "Git",
                        "Сравнить",
                        "Отчёт",
                    ] {
                        if ui.button(a).clicked() {
                            action = Some(a)
                        }
                    }
                    let lang = &self.idx.analysis[self.idx.symbols[self.id].file].language;
                    if ["JavaScript", "TypeScript", "TSX"].contains(&lang.as_str())
                        && ui.button("LSP").clicked()
                    {
                        action = Some("LSP")
                    }
                    ui.toggle_value(&mut self.work.watch, "Автообновление");
                    if ui
                        .button(if self.work.marks.contains(&self.id) {
                            "Открепить"
                        } else {
                            "Закрепить"
                        })
                        .clicked()
                        && !self.work.marks.remove(&self.id)
                    {
                        self.work.marks.insert(self.id);
                    }
                    for &id in &self.work.marks {
                        if ui.link(&self.idx.symbols[id].name).clicked() {
                            *next = Some(id)
                        }
                    }
                });
            });
        if let Some(i) = close {
            let t = self.work.tabs.remove(i);
            if PathBuf::from(&t.path) == self.idx.root {
                self.idx = Index::default();
                self.path.clear();
                self.work.reset();
            }
            let _ = fs::write(
                self.home.join("workspace.json"),
                serde_json::to_vec(&self.work.tabs).unwrap(),
            );
            return;
        }
        if let Some(p) = open
            && self.job.is_none()
        {
            self.path = p;
            self.start();
            return;
        }
        if !loaded {
            return;
        }
        if self.work.command {
            Window::new("Команды · Esc").show(ctx, |ui| {
                ui.text_edit_singleline(&mut self.work.filter)
                    .request_focus();
                for a in [
                    "Код",
                    "Разбор",
                    "Файлы",
                    "AST",
                    "Связи",
                    "CFG",
                    "DFG",
                    "История",
                    "Дубли",
                    "Git",
                    "Сравнить",
                    "Отчёт",
                ] {
                    if a.to_lowercase().contains(&self.work.filter.to_lowercase())
                        && ui.button(a).clicked()
                    {
                        action = Some(a)
                    }
                }
                ui.label("F11 · полный экран    Ctrl+O · файл    Ctrl+F · поиск");
                ui.collapsing("Назначения F5–F8", |ui| {
                    for i in 0..4 {
                        eg::ComboBox::from_label(format!("F{}", i + 5)).show_index(
                            ui,
                            &mut self.work.shortcuts[i],
                            commands.len(),
                            |n| commands[n],
                        );
                    }
                    if ui.button("Сохранить клавиши").clicked() {
                        if let Err(e) = fs::write(
                            self.home.join("keys.json"),
                            serde_json::to_vec(&self.work.shortcuts).unwrap(),
                        ) {
                            self.status = e.to_string()
                        }
                    }
                });
                ui.label("Локальная модель · 127.0.0.1:11434");
                ui.text_edit_singleline(&mut self.work.model);
                if ui.button("Отправить выбранный фрагмент в Ollama").clicked()
                {
                    action = Some("Ollama")
                }
                ui.add(Slider::new(&mut self.work.font, 10.0..=24.0).text("Код"));
            });
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.work.command = false
            }
        }
        if let Some(a) = action
            && self.work.busy.is_none()
        {
            self.work.command = false;
            self.show_action(a)
        }
        if self.work.panel.is_empty() {
            return;
        }
        let mut visible = true;
        let title = self.work.panel.clone();
        Window::new(&title)
            .id(Id::new("details05"))
            .default_pos(pos2(285., 155.))
            .default_size(vec2(670., 460.))
            .open(&mut visible)
            .show(ctx, |ui| {
                if title == "История" && !self.work.revisions.is_empty() {
                    let w = &mut self.work;
                    let max = w.revisions.len() - 1;
                    ui.add(Slider::new(&mut w.from, 0..=max).text("A"));
                    ui.label(&w.revisions[w.from]);
                    ui.add(Slider::new(&mut w.to, 0..=max).text("B"));
                    ui.label(&w.revisions[w.to]);
                    let mut run = false;
                    ui.horizontal(|ui| {
                        run = ui
                            .add_enabled(w.busy.is_none(), Button::new("Сравнить"))
                            .clicked();
                        if ui
                            .button(if w.playing {
                                "Стоп"
                            } else {
                                "▶ По коммитам"
                            })
                            .clicked()
                        {
                            w.playing = !w.playing;
                            w.tick = None;
                            if w.to >= max {
                                w.to = 0
                            }
                        }
                    });
                    if w.playing && w.busy.is_none() {
                        if w.to >= max {
                            w.playing = false
                        } else if w.tick.is_none_or(|v| v.elapsed().as_secs_f32() > 1.4) {
                            w.tick = Some(Instant::now());
                            w.from = w.to;
                            w.to += 1;
                            run = true
                        }
                        ctx.request_repaint_after(std::time::Duration::from_millis(100))
                    }
                    if run && w.busy.is_none() {
                        let root = self.idx.root.clone();
                        let a = w.revisions[w.from]
                            .split_whitespace()
                            .next()
                            .unwrap()
                            .to_string();
                        let b = w.revisions[w.to]
                            .split_whitespace()
                            .next()
                            .unwrap()
                            .to_string();
                        w.output = "Чтение объектов Git…".into();
                        w.busy =
                            Some(thread::spawn(move || {
                                Ok(timeline::snapshot(&root, &a)?
                                    .diff(&timeline::snapshot(&root, &b)?))
                            }));
                        ctx.request_repaint();
                    }
                }
                if title == "Git" {
                    ui.horizontal(|ui| {
                        let mut rev = None;
                        eg::ComboBox::from_id_salt("commits")
                            .width(420.)
                            .selected_text("История файла")
                            .show_ui(ui, |ui| {
                                for l in self.work.commits.lines() {
                                    if ui
                                        .selectable_label(false, l.get(41..).unwrap_or(l))
                                        .clicked()
                                    {
                                        rev = l.split_whitespace().next().map(str::to_string)
                                    }
                                }
                            });
                        if let Some(h) = rev {
                            self.work.output = self
                                .current()
                                .and_then(|p| {
                                    Ok(format!(
                                        "{h}\n{}",
                                        tools::diff(&tools::git(&p, Some(&h))?, &read_text(&p)?)
                                    ))
                                })
                                .unwrap_or_else(|e| e.to_string());
                        }
                    });
                }
                if matches!(title.as_str(), "CFG" | "DFG")
                    && let Some(s) = self.idx.symbols.get(self.id)
                    && let Some(f) = self.idx.analysis[s.file]
                        .flows
                        .iter()
                        .find(|f| f.name == s.name && f.line == s.start)
                {
                    flow_view(ui, f, title == "CFG");
                }
                if title == "Код" && self.work.output.is_empty() {
                    let lines = self.work.code.lines().collect::<Vec<_>>();
                    let mut viewer = ScrollArea::both();
                    if self.work.scroll_code {
                        viewer = viewer.vertical_scroll_offset(
                            self.idx.symbols[self.id].start.saturating_sub(4) as f32
                                * (self.work.font + 3. + ui.spacing().item_spacing.y),
                        );
                        self.work.scroll_code = false
                    }
                    viewer.show_rows(ui, self.work.font + 3., lines.len(), |ui, range| {
                        for i in range {
                            ui.horizontal(|ui| {
                                ui.weak(format!("{:5}", i + 1));
                                ui.add(Label::new(code(lines[i], self.work.font, false)).extend());
                            });
                        }
                    });
                } else {
                    ScrollArea::both().show(ui, |ui| {
                        for l in self.work.output.lines() {
                            let c = if l.starts_with('+') {
                                Color32::LIGHT_GREEN
                            } else if l.starts_with('-') {
                                Color32::LIGHT_RED
                            } else {
                                Color32::LIGHT_GRAY
                            };
                            ui.label(RichText::new(l).monospace().color(c));
                        }
                    });
                }
            });
        if !visible {
            self.work.playing = false;
            self.work.panel.clear()
        }
    }
}
impl Desktop {
    pub(super) fn studio_graph(&mut self, ui: &mut Ui, next: &mut Option<usize>) {
        let id = self.id;
        let idx = &self.idx;
        let w = &mut self.work;
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Вписать").clicked() {
                w.fit = true
            }
            if ui.button("Разложить").clicked() {
                w.positions.clear();
                w.fit = true
            }
            ui.toggle_value(&mut w.physics, "Физика");
            ui.toggle_value(&mut w.focus, "Фокус");
            ui.toggle_value(&mut w.flow, "Поток");
            ui.toggle_value(&mut w.colors, "Цвет");
            if ui.button("Отсюда").clicked() {
                w.source = Some(id);
                w.route.clear()
            }
            if let Some(start) = w.source {
                if ui.button("Путь сюда").clicked() {
                    w.route = idx.route(start, id);
                    w.output = if w.route.is_empty() {
                        "Нет направленного пути".into()
                    } else {
                        w.route
                            .iter()
                            .map(|&j| idx.symbols[j].name.clone())
                            .collect::<Vec<_>>()
                            .join(" → ")
                    };
                    w.panel = "Путь".into()
                }
            }
            for ext in ["SVG", "PNG", "PDF"] {
                if ui.button(ext).clicked() {
                    export = Some(ext)
                }
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 90.;
            ui.add(Slider::new(&mut w.alpha, 15..=255).text("Связи"));
            ui.add(Slider::new(&mut w.size, 0.6..=1.6).text("Узлы"));
        });
        let total = idx.symbols.len();
        let n = total.min(180);
        if id < w.graph_start || id >= w.graph_start + n {
            w.graph_start = id.saturating_sub(60).min(total - n);
            w.positions.clear();
        }
        let first = w.graph_start;
        ui.weak(format!(
            "{}–{} / {}   ·   ПКМ по узлу   ·   Поток показывает направление связей",
            first + 1,
            first + n,
            total
        ));
        let cols = (n as f32).sqrt().ceil() as usize;
        if w.positions.len() != n {
            w.positions = (0..n)
                .map(|k| vec2((k % cols) as f32 * 178., (k / cols) as f32 * 89.))
                .collect();
            w.vel = vec![Vec2::ZERO; n];
            w.fit = true;
        }
        let edges: Vec<_> = idx
            .edges()
            .filter(|(a, b, _)| (*a >= first && *a < first + n) && (*b >= first && *b < first + n))
            .map(|(a, b, _)| (a - first, b - first))
            .collect();
        if w.physics {
            let mut forces = vec![Vec2::ZERO; n];
            for a in 0..n {
                for b in 0..a {
                    let d = w.positions[a] - w.positions[b];
                    let push = d.normalized() * (17000. / d.length_sq().max(80.));
                    forces[a] += push;
                    forces[b] -= push;
                }
            }
            for &(a, b) in &edges {
                let d = w.positions[a] - w.positions[b];
                let f = d.normalized() * (d.length() - 160.) * 0.022;
                forces[b] += f;
                forces[a] -= f
            }
            for (i, f) in forces.iter().enumerate() {
                w.vel[i] = (w.vel[i] + *f) * 0.77;
                w.positions[i] += w.vel[i] / (w.vel[i].length() / 9.).max(1.);
            }
        }
        let (r, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = r.rect.intersect(ui.clip_rect());
        let mut bounds = Rect::NOTHING;
        for &v in &w.positions {
            bounds.extend_with(v.to_pos2())
        }
        bounds = bounds.expand2(vec2(90., 48.));
        if w.fit {
            w.scale = (area.width() / bounds.width())
                .min(area.height() / bounds.height())
                .clamp(0.03, 1.3);
            w.shift = -bounds.center().to_vec2() * w.scale;
            w.fit = false;
        }
        let mini = Rect::from_min_size(area.right_bottom() - vec2(151., 99.), vec2(145., 93.));
        if r.dragged() {
            w.shift += r.drag_delta()
        }
        if ui.rect_contains_pointer(area) {
            let old = w.scale;
            w.scale = (old * (ui.input(|i| i.smooth_scroll_delta.y) / 400.).exp()).clamp(0.03, 3.);
            if old != w.scale {
                let d =
                    ui.input(|i| i.pointer.hover_pos()).unwrap_or(area.center()) - area.center();
                w.shift = d - (d - w.shift) * (w.scale / old)
            }
        }
        let z = w.scale;
        let points: Vec<_> = w
            .positions
            .iter()
            .map(|v| area.center() + w.shift + *v * z)
            .collect();
        let mut visible = vec![true; n];
        for &(a, b) in &edges {
            if w.folded.contains(&(a + first)) && b + first != id {
                visible[b] = false
            }
        }
        let mut near = HashSet::from([id]);
        for &(a, b) in &edges {
            if a + first == id || b + first == id {
                near.extend([a + first, b + first]);
            }
        }
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><rect width="100%" height="100%" fill="#191919"/>"##,
            bounds.width().ceil() as u32,
            bounds.height().ceil() as u32
        );
        let local = |v: Vec2| v - bounds.min.to_vec2();
        for &(a, b) in &edges {
            if !visible[a] || !visible[b] || w.folded.contains(&(first + a)) {
                continue;
            }
            let (x, y) = (points[a], points[b]);
            let bright = w.route.windows(2).any(|p| p == [first + a, first + b]);
            let ink = if bright {
                Color32::GOLD
            } else {
                Color32::from_gray(if w.focus && a + first != id && b + first != id {
                    48
                } else {
                    w.alpha
                })
            };
            p.line_segment(
                [x, y],
                Stroke::new(if bright { 3.0_f32 } else { 1.3_f32 }, ink),
            );
            let (u, v) = (local(w.positions[a]), local(w.positions[b]));
            svg += &format!(
                r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#aaa"/>"##,
                u.x, u.y, v.x, v.y
            );
            if w.flow {
                let t = ui.input(|i| (i.time * 0.55).fract() as f32);
                p.circle_filled(x + (y - x) * t, 3., Color32::WHITE);
            }
        }
        if w.flow || w.physics {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(32))
        }
        for (k, &c) in points.iter().enumerate() {
            if !visible[k] {
                continue;
            }
            let i = k + first;
            let s = &idx.symbols[i];
            let rect = Rect::from_center_size(c, vec2(140., 38.) * z * w.size);
            let resp = ui.interact(rect, ui.id().with(("free", i)), Sense::click_and_drag());
            if resp.clicked() {
                *next = Some(i)
            }
            if resp.dragged() {
                w.positions[k] += resp.drag_delta() / z;
                w.vel[k] = Vec2::ZERO
            }
            resp.context_menu(|ui| {
                if ui.button("Выбрать").clicked() {
                    *next = Some(i);
                    ui.close_menu()
                }
                if ui.button("Свернуть / развернуть связи").clicked() {
                    if !w.folded.remove(&i) {
                        w.folded.insert(i);
                    }
                    ui.close_menu()
                }
                if ui.button("Начало пути").clicked() {
                    w.source = Some(i);
                    ui.close_menu()
                }
                if ui.button("Закрепить / открепить").clicked() {
                    if !w.marks.remove(&i) {
                        w.marks.insert(i);
                    }
                    ui.close_menu()
                }
            });
            resp.on_hover_text(format!("{} · {}", s.name, idx.files[s.file]));
            let stroke = if !w.colors {
                Color32::GRAY
            } else {
                match s.kind.as_str() {
                    "fn" => Color32::LIGHT_BLUE,
                    "class" | "struct" => Color32::GOLD,
                    "bat" if s.name == "if" => Color32::LIGHT_RED,
                    "PE" | "ZIP" => Color32::LIGHT_GREEN,
                    _ => Color32::GRAY,
                }
            };
            let dim = w.focus && !near.contains(&i);
            p.rect_filled(rect, 5., Color32::from_gray(if id == i { 232 } else { 41 }));
            p.rect_stroke(
                rect,
                5.,
                Stroke::new(1.0_f32, if dim { Color32::DARK_GRAY } else { stroke }),
                StrokeKind::Inside,
            );
            let name = s.name.chars().take(17).collect::<String>();
            p.text(
                c,
                Align2::CENTER_CENTER,
                &name,
                FontId::monospace((12. * z * w.size).max(3.)),
                if id == i {
                    Color32::BLACK
                } else if dim {
                    Color32::GRAY
                } else {
                    Color32::WHITE
                },
            );
            let v = local(w.positions[k]);
            let escaped = name
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            svg += &format!(
                r##"<rect x="{}" y="{}" width="140" height="38" rx="5" stroke="#aaa" fill="#292929"/><text x="{}" y="{}" text-anchor="middle" fill="white" font-family="Consolas" font-size="12">{escaped}</text>"##,
                v.x - 70.,
                v.y - 19.,
                v.x,
                v.y + 4.
            );
        }
        svg += "</svg>";
        w.svg = svg;
        p.rect_filled(mini, 4., Color32::from_gray(37));
        let project = |v: Pos2| mini.min + (v - bounds.min) / bounds.size() * mini.size();
        for (k, v) in w.positions.iter().enumerate() {
            p.circle_filled(
                project(v.to_pos2()),
                2.,
                if first + k == id {
                    Color32::WHITE
                } else {
                    Color32::GRAY
                },
            );
        }
        let to_world = |x: Pos2| ((x - area.center() - w.shift) / z).to_pos2();
        p.rect_stroke(
            Rect::from_two_pos(project(to_world(area.min)), project(to_world(area.max)))
                .intersect(mini),
            1.,
            Stroke::new(1.0_f32, Color32::WHITE),
            StrokeKind::Inside,
        );
        let nav = ui.interact(mini, ui.id().with("mini"), Sense::click_and_drag());
        if (nav.clicked() || nav.dragged())
            && let Some(x) = nav.interact_pointer_pos()
        {
            w.shift = -(bounds.min.to_vec2() + (x - mini.min) / mini.size() * bounds.size()) * z
        }
        if let Some(ext) = export {
            self.show_action(ext)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_selected_flow() {
        let home = std::env::temp_dir().join(format!("parallax-selection-{}", std::process::id()));
        std::fs::create_dir(&home).unwrap();
        let path = home.join("functions.py");
        std::fs::write(
            &path,
            "def first(x):\n    return x\n\ndef second(y):\n    z = y + 1\n    return z\n",
        )
        .unwrap();
        let mut a = Desktop::new(home.clone(), String::new());
        a.idx = scan(&path, &AtomicBool::new(false), |_| {}).unwrap();
        for panel in ["CFG", "DFG"] {
            a.select(0);
            a.show_action(panel);
            let first = a.work.output.clone();
            a.select(1);
            assert_ne!(a.work.output, first);
            let expected = a.action(panel).unwrap();
            assert_eq!(a.work.output, expected);
        }
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn studio_workspace() {
        let home = std::env::temp_dir().join(format!(
            "studio-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut a = Desktop::new(home.clone(), String::new());
        a.idx = scan(
            std::path::Path::new("examples/route.bat"),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        a.select(2);
        a.work.marks.insert(2);
        a.work.overview = true;
        a.work.physics = true;
        a.work.flow = true;
        a.work.focus = true;
        assert!(!a.idx.route(0, 5).is_empty());
        a.remember();
        let ctx = Context::default();
        for _ in 0..3 {
            let _ = ctx.run(RawInput::default(), |ctx| a.render(ctx));
        }
        assert!(a.work.svg.contains("<line"));
        for ext in ["SVG", "PNG", "PDF", "Отчёт"] {
            let p = a.action(ext).unwrap();
            assert!(std::fs::metadata(&p).unwrap().len() > 80);
            println!("{p}");
        }
        assert!(a.action("Разбор").unwrap().contains("CONTROL FLOW"));
        a.action("Код").unwrap();
        assert_eq!(a.work.code.lines().count(), 13);
        let mut b = Desktop::new(home.clone(), String::new());
        b.idx = a.idx;
        b.restore();
        assert_eq!(b.id, 2);
        assert!(b.work.marks.contains(&2));
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn compare_git() {
        let p = std::path::Path::new(".local/control/gitdemo/sample.ts");
        if p.exists() {
            let file = p.canonicalize().unwrap();
            let log = tools::git(&file, None).unwrap();
            let old = tools::git(&file, Some(&log[..40])).unwrap();
            assert!(tools::diff(&old, &read_text(&file).unwrap()).contains("+const answer"))
        }
    }
}
fn flow_view(ui: &mut Ui, f: &parallax::flow::Flow, cfg: bool) {
    let edges = if cfg { &f.edges } else { &f.data };
    if edges.is_empty() {
        return;
    }
    let mut order = (0..f.nodes.len()).collect::<Vec<_>>();
    order.sort_by_key(|i| match *i {
        0 => (0, 0),
        1 | 2 => (usize::MAX, *i),
        _ => (f.nodes[*i].line, usize::MAX - *i),
    });
    order.truncate(100);
    let rows = order
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, i))
        .collect::<HashMap<_, _>>();
    ScrollArea::vertical()
        .id_salt("flow-view")
        .max_height(246.)
        .show(ui, |ui| {
            let (r, p) =
                ui.allocate_painter(vec2(640., order.len() as f32 * 36. + 8.), Sense::hover());
            let mut labels = vec![Vec::new(); order.len()];
            let at = |row: usize| r.rect.min + vec2(131., row as f32 * 36. + 21.);
            for (e, (a, b, tag)) in edges.iter().enumerate() {
                let (Some(&ai), Some(&bi)) = (rows.get(a), rows.get(b)) else {
                    continue;
                };
                let u = at(ai) + vec2(124., -3.);
                let v = at(bi) + vec2(124., 4.);
                let x = u.x + 18. + (e % 7) as f32 * 19.;
                labels[ai].push(format!("{tag} → #{b}"));
                let ink = match tag.as_str() {
                    "true" | "loop" => Color32::LIGHT_GREEN,
                    "raise" | "false" | "may throw" => Color32::LIGHT_RED,
                    _ => Color32::from_gray(154),
                };
                let stroke = Stroke::new(1.0_f32, ink);
                p.add(Shape::line(vec![u, pos2(x, u.y), pos2(x, v.y), v], stroke));
                for sign in [-1., 1.] {
                    p.line_segment([v, v + vec2(6., 3. * sign)], stroke);
                }
            }
            for (row, id) in order.iter().enumerate() {
                let n = &f.nodes[*id];
                let pt = at(row);
                let label = labels[row].join(" · ");
                let short = if label.chars().count() > 32 {
                    format!("{}…", label.chars().take(31).collect::<String>())
                } else {
                    label.clone()
                };
                let bounds = p.text(
                    pt + vec2(273., 0.),
                    Align2::LEFT_CENTER,
                    short,
                    FontId::monospace(11.),
                    Color32::from_gray(196),
                );
                if !label.is_empty() {
                    ui.interact(bounds, ui.id().with(("flow-tag", id)), Sense::hover())
                        .on_hover_text(label);
                }
                let rect = Rect::from_center_size(pt, vec2(248., 26.));
                p.rect_filled(rect, 4., Color32::from_gray(45));
                p.text(
                    rect.left_center() + vec2(7., 0.),
                    Align2::LEFT_CENTER,
                    format!("#{id} L{} {}", n.line, n.kind),
                    FontId::monospace(12.),
                    Color32::from_gray(227),
                );
            }
        });
    if f.nodes.len() > 100 {
        ui.label("Первые 100 узлов. Полный список рёбер ниже.");
    }
    ui.separator();
}
