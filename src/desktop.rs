#[path = "studio.rs"]
mod studio;
use eframe::egui::{self as eg, *};
use parallax::*;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
};
fn code(src: &str, size: f32, light: bool) -> eg::text::LayoutJob {
    use std::sync::LazyLock;
    static TOKEN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?im)//[^\n]*|#[^\n]*|\brem[ \t][^\n]*|"(?:\\.|[^"\\\n])*"|'[^'\n]*'|%[^%\n]+%|[\w]+|[^\w]"#).unwrap()
    });
    let mut job = eg::text::LayoutJob::default();
    for m in TOKEN.find_iter(src) {
        let t = m.as_str();
        let word = t.to_ascii_lowercase();
        let (dark, day) = if t.starts_with("//") || t.starts_with('#') || word.starts_with("rem ") {
            (0x8b949e, 0x59636e)
        } else if t.starts_with(['"', '\'']) {
            (0xa5d6ff, 0x0a3069)
        } else if matches!(
            word.as_str(),
            "fn" | "async"
                | "await"
                | "let"
                | "pub"
                | "use"
                | "impl"
                | "match"
                | "mut"
                | "if"
                | "else"
                | "elif"
                | "for"
                | "while"
                | "loop"
                | "return"
                | "def"
                | "class"
                | "struct"
                | "enum"
                | "import"
                | "from"
                | "in"
                | "as"
                | "try"
                | "except"
                | "with"
                | "and"
                | "or"
                | "not"
                | "goto"
                | "exit"
                | "call"
                | "exist"
                | "set"
                | "setlocal"
                | "endlocal"
                | "start"
                | "="
                | "!"
                | "&"
                | "|"
                | "+"
                | "-"
                | ">"
                | "<"
        ) {
            (0xff7b72, 0xcf222e)
        } else if t.starts_with('%')
            || t.starts_with(|c: char| c.is_ascii_digit())
            || matches!(word.as_str(), "true" | "false" | "none" | "off" | "on")
        {
            (0x79c0ff, 0x0550ae)
        } else if matches!(
            word.as_str(),
            "echo" | "pause" | "cd" | "chcp" | "mkdir" | "copy"
        ) || src[m.end()..].starts_with('(')
            && t.chars().next().is_some_and(char::is_alphanumeric)
        {
            (0xd2a8ff, 0x8250df)
        } else if t.starts_with(char::is_uppercase) {
            (0xffa657, 0x953800)
        } else {
            (0xe6edf3, 0x1f2328)
        };
        let c = if light { day } else { dark };
        job.append(
            t,
            0.,
            TextFormat {
                font_id: FontId::monospace(size),
                color: Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
                ..Default::default()
            },
        );
    }
    job
}
fn fluid(ui: &mut Ui, key: &str, labels: &[&str], selected: Option<usize>) -> Option<usize> {
    let id = ui.make_persistent_id(key);
    let (bar, _) =
        ui.allocate_exact_size(vec2(82. * labels.len() as f32 + 6., 34.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(bar, 17., Color32::from_gray(46));
    let mut hit = None;
    let mut hover = None;
    let mut cells = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect::from_min_size(bar.min + vec2(3. + 82. * i as f32, 3.), vec2(82., 28.));
        let r = ui
            .interact(rect, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() {
            hit = Some(i)
        }
        if r.hovered() {
            hover = Some(i)
        }
        if r.has_focus() {
            for (k, d) in [(Key::ArrowLeft, labels.len() - 1), (Key::ArrowRight, 1)] {
                if ui.input_mut(|input| input.consume_key(Modifiers::NONE, k)) {
                    ui.memory_mut(|m| m.request_focus(id.with((i + d) % labels.len())))
                }
            }
            p.rect_stroke(
                rect,
                14.,
                Stroke::new(1.0_f32, Color32::WHITE),
                StrokeKind::Outside,
            );
        }
        let press = ui.ctx().animate_bool_with_time(
            r.id.with("down"),
            r.is_pointer_button_down_on(),
            0.075,
        );
        let lift = ui
            .ctx()
            .animate_bool_with_time(r.id.with("lift"), r.hovered(), 0.14);
        cells.push((
            rect.translate(vec2(0., 3. * press - 1.6 * lift))
                .shrink(1.7 * press),
            label,
        ));
    }
    let target = selected.and(hit).or(selected).or(hover).unwrap_or(0);
    let t = ui
        .ctx()
        .animate_value_with_time(id.with("position"), target as f32, 0.22);
    let pill = cells[target]
        .0
        .translate(vec2(82. * (t - target as f32), 0.));
    p.rect_filled(pill.translate(vec2(0., 2.)), 14., Color32::from_gray(15));
    p.rect_filled(pill, 14., Color32::from_gray(235));
    for (i, (rect, label)) in cells.iter().enumerate() {
        let shade = if pill.contains(rect.center()) {
            19
        } else if hover == Some(i) {
            255
        } else {
            203
        };
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.),
            Color32::from_gray(shade),
        );
    }
    hit
}
type Job = thread::JoinHandle<Result<Index>>;
#[derive(Default)]
pub struct Desktop {
    work: studio::Work,
    pub profile: Option<std::time::Instant>,
    frame0: Option<std::time::Instant>,
    ticks: usize,
    pub home: PathBuf,
    pub path: String,
    idx: Index,
    job: Option<Job>,
    cancel: Arc<AtomicBool>,
    count: Arc<AtomicUsize>,
    id: usize,
    query: String,
    status: String,
    source: String,
    pan: Vec2,
    zoom: f32,
    offset: std::collections::HashMap<usize, Vec2>,
    ru: bool,
    plan_view: bool,
    radial: bool,
    opened: Option<std::time::Instant>,
    counter_start: Option<std::time::Instant>,
    reveal: bool,
    history: Vec<usize>,
    impact: Vec<(usize, usize)>,
}
impl Desktop {
    pub fn new(home: PathBuf, path: String) -> Self {
        Self {
            work: studio::Work::load(&home),
            home,
            path,
            ru: true,
            zoom: 1.,
            ..Default::default()
        }
    }
    pub fn start(&mut self) {
        if self.job.is_some() {
            return;
        }
        let path = PathBuf::from(self.path.trim().trim_matches('"'));
        if !path.is_dir() && !path.is_file() {
            self.status = "Файл или папка не найдены / Path not found".into();
            return;
        }
        self.remember();
        let home = self.home.clone();
        self.cancel.store(false, Relaxed);
        self.count.store(0, Relaxed);
        let cancel = self.cancel.clone();
        let count = self.count.clone();
        self.status.clear();
        self.work.reset();
        self.idx = Index::default();
        self.history.clear();
        self.source.clear();
        self.job = Some(thread::spawn(move || {
            let idx = scan(&path, &cancel, |n| count.store(n, Relaxed))?;
            if cancel.load(Relaxed) {
                return Err("Cancelled".into());
            }
            idx.save(&home)?;
            Ok(idx)
        }));
    }
    fn select(&mut self, i: usize) {
        let same = self.script() && self.idx.symbols[self.id].file == self.idx.symbols[i].file;
        if self.opened.is_none() || self.idx.symbols[self.id].file != self.idx.symbols[i].file {
            self.counter_start = Some(std::time::Instant::now())
        }
        self.opened = Some(std::time::Instant::now());
        if self.idx.symbols[self.id].file != self.idx.symbols[i].file {
            self.work.change_file();
        }
        let changed = self.id != i;
        self.id = i;
        self.source = self.idx.source(i).unwrap_or_else(|e| e.to_string());
        if changed {
            self.update_details()
        }
        self.reveal = true;
        self.impact = if self.script() {
            vec![]
        } else {
            self.idx.impact(i)
        };
        if same {
            return;
        }
        self.pan = Vec2::ZERO;
        self.zoom = 1.;
        self.offset.clear();
    }
    fn script(&self) -> bool {
        self.idx
            .symbols
            .get(self.id)
            .is_some_and(|s| matches!(s.kind.as_str(), "bat" | "text"))
    }
    fn flow(&mut self, ui: &mut Ui) -> Option<usize> {
        let file = self.idx.symbols[self.id].file;
        let first = self.idx.symbols.partition_point(|s| s.file < file);
        let last = self.idx.symbols.partition_point(|s| s.file <= file);
        let (canvas, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = canvas.rect;
        if canvas.dragged() {
            self.pan += canvas.drag_delta()
        }
        if canvas.double_clicked() {
            self.pan = Vec2::ZERO;
            self.zoom = 1.;
            self.offset.clear();
            self.reveal = true;
        }
        if ui.rect_contains_pointer(area) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0. {
                let old = self.zoom;
                self.zoom = (old * (wheel / 400.).exp()).clamp(0.25, 2.4);
                let cursor =
                    ui.input(|i| i.pointer.hover_pos()).unwrap_or(area.center()) - area.center();
                self.pan = cursor - (cursor - self.pan) * (self.zoom / old);
            }
        }
        let origin = area.center() + self.pan;
        let bat = self.idx.symbols[self.id].kind == "bat";
        let mut points = std::collections::BTreeMap::<usize, (Vec2, u8)>::new();
        let mut z = self.zoom;
        if self.radial {
            p.rect_filled(area, 0., Color32::from_gray(21));
            let grid = (18. * z).clamp(12., 36.);
            let mut x = area.left() + (origin.x - area.left()).rem_euclid(grid);
            while x < area.right() {
                let mut y = area.top() + (origin.y - area.top()).rem_euclid(grid);
                while y < area.bottom() {
                    p.circle_filled(pos2(x, y), 0.85, Color32::from_gray(49));
                    y += grid
                }
                x += grid
            }

            let root = if bat { first } else { self.id };
            points.insert(root, (Vec2::ZERO, 0));
            let mut groups = Vec::<(usize, Vec<usize>)>::new();
            if bat {
                for i in first + 1..last {
                    if groups.last().is_none_or(|g| g.1.len() >= 2)
                        || self.idx.symbols[i].name.starts_with(':')
                    {
                        groups.push((i, vec![]))
                    } else {
                        groups.last_mut().unwrap().1.push(i)
                    }
                }
            } else {
                let mut adj =
                    std::collections::BTreeMap::<usize, std::collections::BTreeSet<usize>>::new();
                for (a, b, _) in self.idx.edges() {
                    if a != b {
                        adj.entry(a).or_default().insert(b);
                        adj.entry(b).or_default().insert(a);
                    }
                }
                let mut seen = adj.get(&root).cloned().unwrap_or_default();
                seen.insert(root);
                for &i in adj.get(&root).into_iter().flatten() {
                    let children = adj
                        .get(&i)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|j| seen.insert(*j))
                        .collect();
                    groups.push((i, children));
                }
            }

            let total = groups
                .iter()
                .map(|g| g.1.len().max(2))
                .sum::<usize>()
                .max(1) as f32;
            let radius = (total * 17.).max(156.);
            z *= (area.width() / (2. * (1.14 * (radius + 90.) + 82.)))
                .min(area.height() / (2. * (0.84 * (radius + 90.) + 42.)))
                .clamp(0.45, 1.35);
            let mut cursor = 0.;
            for (i, children) in groups {
                let width = children.len().max(2) as f32 / total * std::f32::consts::TAU;
                let a = cursor + width / 2. - std::f32::consts::PI;
                cursor += width;

                let point = |angle: f32, r: f32| vec2(angle.cos() * 1.14, angle.sin() * 0.84) * r;
                points.insert(i, (point(a, radius), 1));
                for (k, &j) in children.iter().enumerate() {
                    let angle =
                        a + ((k as f32 + 0.5) / children.len() as f32 - 0.5) * width.min(1.45);
                    points.insert(j, (point(angle, radius + 90.), 2));
                }
            }
        } else {
            for i in first..last {
                points.insert(i, (vec2((i - first) as f32 * 206., 0.), 0));
            }
        }
        let pos = |i: usize| (points[&i].0 + self.offset.get(&i).copied().unwrap_or_default()) * z;
        let mut center = origin;
        if self.reveal {
            let target = center + pos(self.id);
            if !area.shrink(92. * z).contains(target) || (!self.radial && self.id == first) {
                let desired = if !self.radial && self.id == first {
                    area.left_center() + vec2(110. * z, 0.)
                } else {
                    area.center()
                };
                self.pan += desired - target;
                center += desired - target;
            }
            self.reveal = false;
        }
        let at = |i| center + pos(i);
        let radius = |level: u8| [22., 16., 7.][level as usize] * z;
        let dash = |a: Pos2, b: Pos2, stroke: Stroke| {
            if !Rect::from_two_pos(a, b).intersects(area) {
                return;
            }
            let d = b - a;
            let len = d.length();
            if len < 1. {
                return;
            }
            let axis = d / len;
            let mut t = 0.;
            while t < len.min(5000.) {
                p.line_segment([a + axis * t, a + axis * (t + 4.).min(len)], stroke);
                t += 7.;
            }
        };
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let hover = points
            .keys()
            .find(|&&i| pointer.is_some_and(|q| at(i).distance(q) < 24. * z))
            .copied();
        let focus = hover.unwrap_or(self.id);
        for (a, b, _) in self.idx.edges() {
            if !points.contains_key(&a) || !points.contains_key(&b) || a == b {
                continue;
            }
            let u = at(a);
            let v = at(b);
            let active = a == focus || b == focus;
            let stroke = Stroke::new(
                if active { 1.6_f32 } else { 1.0_f32 },
                Color32::from_gray(if active { 222 } else { 104 }),
            );
            let (end, dir) = if self.radial {
                let d = (v - u).normalized();
                let end = v - d * radius(points[&b].1);
                dash(u + d * radius(points[&a].1), end, stroke);
                (end, d)
            } else if b == a + 1 {
                let start = u + vec2(82. * z, 0.);
                let end = v - vec2(82. * z, 0.);
                p.line_segment([start, end], stroke);
                (end, (end - start).normalized())
            } else {
                let side = if b > a { -1. } else { 1. };
                let y = u.y + side * (74. + (a % 4) as f32 * 28.) * z;
                let end = v + vec2(0., 25. * z * side);
                p.add(Shape::line(
                    vec![u, pos2(u.x, y), pos2(v.x, y), end],
                    stroke,
                ));
                (end, vec2(0., -side))
            };
            if !self.radial || active {
                for sign in [-0.5, 0.5] {
                    p.line_segment(
                        [end, end - dir * 8. * z + dir.rot90() * sign * 8. * z],
                        stroke,
                    );
                }
            }
        }
        let mut hit = None;
        let mut moved = None;
        for (&i, &(_, level)) in &points {
            let c = at(i);
            if !area.expand(150. * z).contains(c) {
                continue;
            }
            let s = &self.idx.symbols[i];
            let name = if bat {
                format!("{} {}", s.start, s.name)
            } else {
                s.name.clone()
            };
            let line = if bat {
                self.idx.previews[&file][s.start - 1].trim()
            } else {
                &name
            };
            let rect = Rect::from_center_size(
                c,
                if self.radial {
                    vec2(45., 45.)
                } else {
                    vec2(164., 50.)
                } * z,
            );
            let r = ui
                .interact(rect, ui.id().with(("diagram", i)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab);
            if r.clicked() {
                hit = Some(i)
            }
            if r.dragged() {
                moved = Some((i, r.drag_delta() / z))
            }
            let active = i == self.id;
            let ink = Color32::from_gray(if active || r.hovered() { 250 } else { 185 });
            if self.radial {
                if level == 1 {
                    p.circle_filled(c, 53. * z, Color32::from_gray(27));
                    for k in 0..42 {
                        let a = k as f32 * std::f32::consts::TAU / 42.;
                        p.line_segment(
                            [
                                c + Vec2::angled(a) * 53. * z,
                                c + Vec2::angled(a + 0.063) * 53. * z,
                            ],
                            Stroke::new(1.0_f32, Color32::from_gray(68)),
                        );
                    }
                }
                let rad = radius(level);
                p.circle(
                    c,
                    rad,
                    Color32::from_gray(if active { 234 } else { 50 }),
                    Stroke::new(1.3_f32, ink),
                );
                if level < 2 {
                    p.rect_filled(
                        Rect::from_center_size(c, Vec2::splat(8. * z)),
                        1.,
                        if active { Color32::DARK_GRAY } else { ink },
                    );
                }
                let mut label = name.chars().take(17).collect::<String>();
                if label.len() < name.len() {
                    label.push('…')
                }
                p.text(
                    c + vec2(0., rad + 6. * z),
                    Align2::CENTER_TOP,
                    label,
                    FontId::monospace(if level == 2 { 11. * z } else { 13. * z }),
                    ink,
                );
            } else {
                p.rect_filled(
                    rect,
                    6.,
                    Color32::from_gray(if active {
                        236
                    } else if r.hovered() {
                        61
                    } else {
                        40
                    }),
                );
                p.text(
                    c - vec2(0., 10. * z),
                    Align2::CENTER_CENTER,
                    format!("L{}", s.start),
                    FontId::monospace(11. * z),
                    if active { Color32::DARK_GRAY } else { ink },
                );
                let mut short = line.chars().take(18).collect::<String>();
                if short.len() < line.len() {
                    short.push('…')
                }
                let g = ui.fonts(|f| f.layout_job(code(&short, 12. * z, active)));
                p.galley(c + vec2(0., 9. * z) - g.size() / 2., g, ink);
            }
            r.on_hover_text(line);
        }
        if let Some((i, d)) = moved {
            *self.offset.entry(i).or_default() += d
        }
        hit
    }
    fn map(&mut self, ui: &mut Ui) -> Option<usize> {
        let (r, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = r.rect;
        if r.dragged() {
            self.pan += r.drag_delta()
        }
        if r.double_clicked() {
            self.pan = Vec2::ZERO;
            self.zoom = 1.;
            self.offset.clear();
            self.reveal = true;
        }
        if r.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (wheel / 400.).exp()).clamp(0.25, 2.4)
        }
        let z = self.zoom;
        let center = area.center() + self.pan
            - if !self.idx.pe.is_empty() && self.id == 0 {
                vec2(106. * z, 0.)
            } else {
                Vec2::ZERO
            };
        let mut positions = vec![(self.id, center)];
        for side in [-1, 1] {
            let ids = self
                .idx
                .edges()
                .filter_map(|(a, b, _)| {
                    if side < 0 && b == self.id && a != b {
                        Some(a)
                    } else if side > 0 && a == self.id && a != b {
                        Some(b)
                    } else {
                        None
                    }
                })
                .collect::<std::collections::BTreeSet<_>>();
            for (k, i) in ids.iter().enumerate() {
                if positions.iter().any(|(j, _)| j == i) {
                    continue;
                }
                positions.push((
                    *i,
                    center
                        + vec2(
                            side as f32 * 212.,
                            (k as f32 - (ids.len() as f32 - 1.) / 2.) * 64.,
                        ) * z,
                ))
            }
        }
        let mut hit = None;
        for (i, pos) in &mut positions {
            let delta = self.offset.entry(*i).or_default();
            *pos += *delta * z;
            let node = Rect::from_center_size(*pos, vec2(156., 40.) * z);
            let res = ui.interact(node, Id::new(("symbol", *i)), Sense::click_and_drag());
            if res.dragged() {
                *delta += res.drag_delta() / z
            }
            if res.clicked() {
                hit = Some(*i)
            }
            res.on_hover_text(&self.idx.symbols[*i].name);
        }
        for (a, b, _) in self
            .idx
            .edges()
            .filter(|(a, b, _)| a != b && (*a == self.id || *b == self.id))
        {
            if let (Some((_, from)), Some((_, to))) = (
                positions.iter().find(|(i, _)| *i == a),
                positions.iter().find(|(i, _)| *i == b),
            ) {
                let v = *to - *from;
                let end = *to - v / (v.x.abs() / (78. * z)).max(v.y.abs() / (20. * z)).max(1.);
                let stroke = Stroke::new(1.3_f32, Color32::from_gray(145));
                let head = v.normalized() * 9. * z;
                p.line_segment([*from, end], stroke);
                for sign in [-0.5, 0.5] {
                    p.line_segment([end, end - head + head.rot90() * sign], stroke);
                }
            }
        }
        for (i, pos) in positions {
            let active = i == self.id;
            let rect = Rect::from_center_size(pos, vec2(156., 40.) * z);
            p.rect_filled(rect, 4., Color32::from_gray(if active { 238 } else { 54 }));
            let node = &self.idx.symbols[i];
            let name = if self.script() {
                format!("L{} {}", node.start, node.name)
            } else {
                node.name.clone()
            };
            let label = if name.chars().count() > 17 {
                format!("{}…", name.chars().take(16).collect::<String>())
            } else {
                name.clone()
            };
            p.text(
                pos,
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(13. * z),
                Color32::from_gray(if active { 18 } else { 238 }),
            );
        }
        hit
    }
}
impl eframe::App for Desktop {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.remember();
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.render(ctx);
        #[cfg(feature = "capture")]
        if let Some(path) = std::env::var_os("PARALLAX_SCREENSHOT") {
            ctx.request_repaint();
            if ctx.cumulative_pass_nr() >= 8 && self.ticks == 0 {
                ctx.send_viewport_cmd(eg::ViewportCommand::Screenshot(Default::default()));
                self.ticks = 1;
            }
            if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|event| match event {
                    eg::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                let mut frame =
                    resvg::tiny_skia::Pixmap::new(image.width() as u32, image.height() as u32)
                        .unwrap();
                for (dest, pixel) in frame.data_mut().chunks_exact_mut(4).zip(&image.pixels) {
                    dest.copy_from_slice(&pixel.to_array());
                }
                frame.save_png(path).expect("save GUI screenshot");
                ctx.send_viewport_cmd(eg::ViewportCommand::Close);
            }
        }
        if let Some(t) = self.profile {
            ctx.request_repaint();
            if self.ticks == 0 {
                println!("first_update_ms={}", t.elapsed().as_millis())
            }
            self.ticks += 1;
            if !self.idx.symbols.is_empty() {
                self.work.overview = true;
                self.work.flow = true;
                if let Some(start) = self.frame0 {
                    if start.elapsed().as_secs_f64() >= 5. {
                        println!(
                            "graph_updates={} seconds={} fps={}",
                            self.ticks,
                            start.elapsed().as_secs_f64(),
                            self.ticks as f64 / start.elapsed().as_secs_f64()
                        );
                        self.profile = None;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                } else {
                    println!("index_ready_ms={}", t.elapsed().as_millis());
                    self.frame0 = Some(std::time::Instant::now());
                    self.ticks = 1;
                }
            } else if self.job.is_none() {
                println!("no graph: {}", self.status);
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        }
    }
}
impl Desktop {
    fn render(&mut self, ctx: &Context) {
        let ru = self.ru;
        let tr = |en, ru_text| if ru { ru_text } else { en };
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            && self.job.is_none()
        {
            self.path = path.display().to_string();
            self.start()
        }
        if self
            .job
            .as_ref()
            .is_some_and(|j| cfg!(feature = "capture") || j.is_finished())
        {
            match self.job.take().unwrap().join() {
                Ok(Ok(idx)) => {
                    self.idx = idx;
                    #[cfg(feature = "capture")]
                    {
                        self.radial = std::env::var_os("PARALLAX_RADIAL").is_some();
                    }
                    self.opened = None;
                    self.query.clear();
                    self.history.clear();
                    self.id = 0;
                    let mut degree = vec![0usize; self.idx.symbols.len()];
                    for (a, b, _) in self.idx.edges() {
                        if a != b {
                            degree[a] += 1;
                            degree[b] += 1;
                        }
                    }
                    if let Some((i, _)) = degree.iter().enumerate().max_by_key(|(_, n)| **n) {
                        self.select(if self.script() || !self.idx.pe.is_empty() {
                            0
                        } else {
                            i
                        });
                        self.plan_view = self.idx.symbols[self.id].kind == "text";
                        self.pan = Vec2::ZERO;
                        self.offset.clear();
                        self.zoom = 1.;
                        self.restore();
                        #[cfg(feature = "capture")]
                        {
                            self.work.overview = std::env::var_os("PARALLAX_STUDIO").is_some();
                            if let Ok(name) = std::env::var("PARALLAX_SYMBOL")
                                && let Some(i) =
                                    self.idx.symbols.iter().position(|v| v.name == name)
                            {
                                self.select(i)
                            }
                            if let Ok(title) = std::env::var("PARALLAX_PANEL") {
                                self.capture_details(&title)
                            }
                        }
                    } else {
                        self.status = tr("No definitions found", "Определения не найдены").into()
                    }
                }
                Ok(Err(e)) => self.status = e.to_string(),
                Err(_) => self.status = "Worker failed".into(),
            }
        }
        let mut next = None;
        #[cfg(windows)]
        if self.job.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O))
            && let Some(path) = rfd::FileDialog::new().pick_file()
        {
            self.path = path.display().to_string();
            self.start()
        }
        eg::TopBottomPanel::top("top")
            .min_height(47.)
            .show(ctx, |ui| {
                ui.add_space(7.);
                ui.horizontal(|ui| {
                    ui.strong("P A R A L L A X");
                    ui.separator();
                    let busy = self.job.is_some();
                    let edit = ui.add_enabled(
                        !busy,
                        TextEdit::singleline(&mut self.path)
                            .desired_width((ui.available_width() - 347.).max(105.))
                            .hint_text(tr("Drop a file or folder", "Путь к файлу или папке")),
                    );
                    let mut open = false;
                    #[cfg(windows)]
                    if !busy {
                        let action = fluid(
                            ui,
                            "actions",
                            &[
                                tr("Choose", "Выбор"),
                                tr("Folder", "Папка"),
                                tr("Open", "Открыть"),
                            ],
                            None,
                        );
                        let picked = match action {
                            Some(0) => rfd::FileDialog::new().pick_file(),
                            Some(1) => rfd::FileDialog::new().pick_folder(),
                            _ => None,
                        };
                        open = action == Some(2);
                        if let Some(path) = picked {
                            self.path = path.display().to_string();
                            self.start()
                        }
                    }
                    #[cfg(not(windows))]
                    if !busy {
                        open = ui.button(tr("Open", "Открыть")).clicked()
                    }
                    if busy {
                        ui.spinner();
                        ui.label(self.count.load(Relaxed).to_string());
                        if ui.button(tr("Cancel", "Отмена")).clicked() {
                            self.cancel.store(true, Relaxed)
                        }
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    } else if open || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.start()
                    }
                    if ui.button(tr("RU", "EN")).clicked() {
                        self.ru = !ru
                    }
                });
                ui.add_space(7.);
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
            });
        self.bar(ctx, &mut next);
        eg::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.idx.pe.is_empty() {
                    ui.label(format!(
                        "{}   /   {} {}",
                        self.idx.analysis[0].label(),
                        self.idx.symbols.len(),
                        tr("nodes", "узлов")
                    ));
                } else {
                    ui.label(format!(
                        "{} {}   /   {} {}   /   {} LOC   /   {} {}",
                        self.idx.files.len(),
                        tr("files", "файлов"),
                        self.idx.symbols.len(),
                        tr("nodes", "узлов"),
                        self.idx.lines,
                        self.idx.edges().count(),
                        tr("links", "связей")
                    ));
                }
                ui.separator();
                ui.label(format!(
                    "{} {}",
                    self.idx.warnings.len(),
                    tr("warnings", "предупреждений")
                ))
                .on_hover_text(self.idx.warnings.join("\n"));
                ui.separator();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = self
                        .idx
                        .symbols
                        .get(self.id)
                        .and_then(|s| self.idx.file_lines.get(s.file));
                    let t = if cfg!(feature = "capture") {
                        1.
                    } else {
                        self.counter_start
                            .map_or(1., |v| (v.elapsed().as_secs_f32() / 0.48).min(1.))
                    };
                    if t < 1. {
                        ctx.request_repaint()
                    }
                    let value = count.map_or_else(
                        || "—".into(),
                        |n| {
                            ((*n as f64 * (1. - (1. - t as f64).powi(3))).round() as usize)
                                .to_string()
                        },
                    );
                    ui.label(
                        RichText::new(format!("{}  {}", tr("File lines", "Строк в файле"), value))
                            .monospace()
                            .strong(),
                    )
                    .on_hover_text(tr(
                        "Including blank lines and comments",
                        "Включая пустые строки и комментарии",
                    ));
                    ui.separator();
                    ui.add(Label::new(self.idx.root.display().to_string()).truncate());
                });
            });
        });
        if self.idx.symbols.is_empty() {
            CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.32);
                    ui.heading("PARALLAX");
                    ui.label(tr(
                        "Drop a file or folder here   ·   EXE · DLL · ELF · Mach-O · ZIP · BAT · Tree-sitter",
                        "Перетащите сюда файл или папку   ·   EXE · DLL · ELF · Mach-O · ZIP · BAT · Tree-sitter",
                    ));
                });
            });
            return;
        }
        SidePanel::left("explorer")
            .default_width(238.)
            .resizable(true)
            .show(ctx, |ui| {
                ui.add_space(10.);
                ui.strong(tr("EXPLORER", "ОБОЗРЕВАТЕЛЬ"));
                ui.add_space(6.);
                let box_ = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text(tr("Search   Ctrl+F", "Поиск   Ctrl+F")),
                );
                if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
                    box_.request_focus()
                }
                let q = self.query.to_lowercase();
                ui.separator();
                if self.idx.symbols.len() > 2000 {
                    let ids = if q.is_empty() {
                        (0..self.idx.symbols.len()).collect::<Vec<_>>()
                    } else {
                        self.idx.search(&q)
                    };
                    ScrollArea::vertical().show_rows(ui, 25., ids.len(), |ui, range| {
                        for row in range {
                            let i = ids[row];
                            let sym = &self.idx.symbols[i];
                            if ui
                                .add(
                                    Button::new(format!(
                                        "{} · {}",
                                        sym.name, self.idx.files[sym.file]
                                    ))
                                    .truncate(),
                                )
                                .on_hover_text(self.idx.analysis[sym.file].label())
                                .clicked()
                            {
                                next = Some(i)
                            }
                        }
                    });
                    return;
                }
                ScrollArea::vertical().show(ui, |ui| {
                    let mut last = None;
                    for (i, s) in self.idx.symbols.iter().enumerate() {
                        let file = &self.idx.files[s.file];
                        if !q.is_empty()
                            && !s.name.to_lowercase().contains(&q)
                            && !file.to_lowercase().contains(&q)
                            && !self
                                .idx
                                .previews
                                .get(&s.file)
                                .is_some_and(|lines| lines[s.start - 1].to_lowercase().contains(&q))
                        {
                            continue;
                        }
                        if last != Some(s.file) {
                            ui.add_space(9.);
                            ui.strong(file);
                            ui.weak(self.idx.analysis[s.file].label());
                            last = Some(s.file)
                        }
                        if ui
                            .selectable_label(
                                i == self.id,
                                if self.idx.previews.contains_key(&s.file) {
                                    format!("L{}   {}", s.start, s.name)
                                } else {
                                    format!("  {}  {}", s.kind, s.name)
                                },
                            )
                            .clicked()
                        {
                            next = Some(i)
                        }
                    }
                });
            });
        SidePanel::right("inspect")
            .default_width(326.)
            .resizable(true)
            .show(ctx, |ui| {
                ui.add_space(10.);
                ui.strong(tr("INSPECTOR", "ИНСПЕКТОР"));
                ui.separator();
                let s = &self.idx.symbols[self.id];
                ScrollArea::vertical().id_salt(self.id).show(ui, |ui| {
                    let t=if cfg!(feature="capture"){1.}else{self.opened.map_or(1.,|v|(v.elapsed().as_secs_f32()/0.2).min(1.))};
if t<1.{ctx.request_repaint();ui.set_opacity(0.35+0.65*t);ui.add_space(12.*(1.-t).powi(2));}
ui.heading(&s.name);if self.work.confirmed.contains(&self.id){ui.strong("SEMANTIC · LSP");}ui.label(self.idx.analysis[s.file].label());if s.kind=="bat"{ui.weak("Частичные переходы BAT");}
                    if !self.idx.pe.is_empty(){
ui.monospace(&self.source);ui.separator();
if self.id!=0&&ui.link(tr("Overview","Обзор файла")).clicked(){next=Some(0)}
for c in &s.calls{if ui.link(&c.name).clicked(){next=c.target}}
return}
ui.monospace(format!("{}:{}–{}", self.idx.files[s.file], s.start, s.end));
                    ui.add_space(8.);
                    if self.script(){ui.label(code(&self.source,14.,false));ui.separator();ui.strong(tr("Incoming","Переходы сюда"));}else{ui.strong(tr("Callers", "Кто вызывает"));}
                    for (a, _, line) in self.idx.edges().filter(|(_, b, _)| *b == self.id) {
                        if ui
                            .link(format!("{}  · L{}", self.idx.symbols[a].name, line))
                            .clicked()
                        {
                            next = Some(a)
                        }
                    }
                    ui.separator();
                    ui.strong(if self.script(){tr("Next steps","Следующие шаги")}else{tr("Calls", "Вызовы")});
                    for c in &s.calls {
                        if let Some(t) = c.target {
                            if ui.link(format!("{}  · L{}", if c.name=="next"&&self.script(){tr("next","далее")}else{&c.name},if self.script(){self.idx.symbols[t].start}else{c.line})).clicked() {
                                next = Some(t)
                            }
                        }
                    }
                    let count = s.calls.iter().filter(|c| c.target.is_none()).count();
                    if count > 0 {
                        ui.collapsing(
                            format!("{} ({count})", tr("Unresolved", "Не определены")),
                            |ui| {
                                for c in s.calls.iter().filter(|c| c.target.is_none()) {
                                    ui.weak(format!("{}  · L{}", c.name, c.line));
                                }
                            },
                        );
                    }
                    ui.separator();
                    if self.script(){ui.weak(tr("Static outline only. Blocks, loops and computed targets can be incomplete.","Статический план. Блоки, циклы и вычисляемые переходы могут быть неполными."));return}
ui.strong(tr("Possible impact", "Возможное влияние"));
                    for &(i, d) in &self.impact {
                        if ui
                            .link(format!(
                                "{}  · {} {}",
                                self.idx.symbols[i].name,
                                tr("depth", "глубина"),
                                d
                            ))
                            .clicked()
                        {
                            next = Some(i)
                        }
                    }
                    ui.separator();
                    ui.strong(tr("Definition", "Определение"));
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.label(code(&self.source,14.,false));
                    });
                });
            });
        CentralPanel::default()
            .frame(
                eg::Frame::NONE
                    .fill(Color32::from_gray(25))
                    .inner_margin(12.),
            )
            .show(ctx, |ui| {
                if self.work.overview {
                    self.studio_graph(ui, &mut next);
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!self.history.is_empty(), Button::new(tr("Back", "Назад")))
                        .clicked()
                        && let Some(i) = self.history.pop()
                    {
                        self.work.forward.push(self.id);
                        self.select(i)
                    }
                    if ui
                        .add_enabled(!self.work.forward.is_empty(), Button::new("›"))
                        .clicked()
                        && let Some(i) = self.work.forward.pop()
                    {
                        self.history.push(self.id);
                        self.select(i)
                    }
                    if self.script() {
                        if let Some(i) = fluid(
                            ui,
                            "views",
                            &[tr("Outline", "План"), tr("Map", "Карта")],
                            Some(usize::from(!self.plan_view)),
                        ) {
                            self.plan_view = i == 0;
                        }
                        if self.plan_view {
                            return;
                        }
                    } else {
                        ui.strong(if self.idx.pe.is_empty() {
                            tr("CALL MAP", "ГРАФ ВЫЗОВОВ")
                        } else {
                            tr("FILE STRUCTURE", "СТРУКТУРА ФАЙЛА")
                        });
                    }
                    ui.separator();
                    if let Some(mode) = fluid(
                        ui,
                        "layout",
                        &[tr("1  Right", "1  Вправо"), tr("2  Radial", "2  Радиус")],
                        Some(usize::from(self.radial)),
                    ) {
                        self.radial = mode == 1;
                        self.pan = Vec2::ZERO;
                        self.zoom = 1.;
                        self.offset.clear();
                        self.reveal = true;
                    }
                    if ui.button("−").clicked() {
                        self.zoom = (self.zoom / 1.2).max(0.25)
                    }
                    if ui.button(format!("{:.0}%", self.zoom * 100.)).clicked() {
                        self.zoom = 1.;
                        self.pan = Vec2::ZERO;
                        self.offset.clear();
                        self.reveal = true;
                    }
                    if ui.button("+").clicked() {
                        self.zoom = (self.zoom * 1.2).min(2.4)
                    }
                });
                if self.script() && self.plan_view {
                    let active = &self.idx.symbols[self.id];
                    ui.add_space(6.);
                    ui.strong(&self.idx.files[active.file]);
                    ui.weak(if active.kind == "bat" {
                        tr(
                            "Static plan in source order · no execution",
                            "План в порядке строк · без запуска команд",
                        )
                    } else {
                        tr(
                            "Text preview · no execution",
                            "Текстовый просмотр · без запуска",
                        )
                    });
                    ui.separator();
                    let lines = &self.idx.previews[&active.file];
                    let range = self.idx.symbols.partition_point(|s| s.file < active.file)
                        ..self.idx.symbols.partition_point(|s| s.file <= active.file);
                    let mut scroll = ScrollArea::both().id_salt(("plan", active.file));
                    if self.reveal {
                        scroll = scroll.vertical_scroll_offset(
                            (self.id - range.start).saturating_sub(5) as f32 * 32.,
                        );
                        self.reveal = false
                    }
                    scroll.show_rows(ui, 26., range.len(), |ui, visible| {
                        for row in visible {
                            let i = range.start + row;
                            let step = &self.idx.symbols[i];
                            ui.horizontal(|ui| {
                                ui.monospace(format!("{:4}", step.start));
                                if ui
                                    .selectable_label(
                                        i == self.id,
                                        code(
                                            &lines[step.start - 1]
                                                .trim()
                                                .chars()
                                                .take(180)
                                                .collect::<String>(),
                                            13.,
                                            false,
                                        ),
                                    )
                                    .clicked()
                                {
                                    next = Some(i)
                                }
                                for c in &step.calls {
                                    if c.name != "next" {
                                        if let Some(t) = c.target {
                                            if ui
                                                .link(format!("> L{}", self.idx.symbols[t].start))
                                                .clicked()
                                            {
                                                next = Some(t)
                                            }
                                        } else {
                                            ui.weak("?");
                                        }
                                    }
                                }
                            });
                        }
                    });
                    return;
                }
                if self.script() {
                    ui.weak(tr(
                        "Possible transitions   ·   Drag to move, scroll to zoom",
                        "Возможные переходы   ·   Перетаскивание и масштаб колесом",
                    ));
                } else if !self.idx.pe.is_empty() {
                    ui.weak(tr(
                        "Static file view · select a node to inspect",
                        "Без запуска файла · выберите узел для просмотра",
                    ));
                } else {
                    ui.weak(tr(
                        "Local declarations and explicit imports   ·   ? unresolved",
                        "Локальные имена и явные импорты   ·   ? нет связи",
                    ));
                }
                if let Some(i) = if self.radial || self.idx.symbols[self.id].kind == "bat" {
                    self.flow(ui)
                } else {
                    self.map(ui)
                } {
                    next = Some(i)
                }
            });
        if let Some(i) = next
            && i != self.id
        {
            if !self.script() || self.idx.symbols[i].file != self.idx.symbols[self.id].file {
                self.plan_view = self.idx.symbols[i].kind == "text"
            }
            self.work.forward.clear();
            self.history.push(self.id);
            self.select(i)
        }
    }
}
#[test]
fn drop_batch_and_render_graph() {
    let home = std::env::temp_dir().join(format!(
        "parallax-test-drop-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&home).unwrap();
    let mut app = Desktop::new(home.clone(), String::new());
    let ctx = Context::default();
    let mut input = RawInput::default();
    input.dropped_files.push(DroppedFile {
        path: Some(PathBuf::from("examples/route.bat")),
        ..Default::default()
    });
    let _ = ctx.run(input, |ctx| app.render(ctx));
    for _ in 0..200 {
        if app.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
    }
    assert!(!app.plan_view, "{}", app.status);
    assert_eq!(app.idx.symbols.len(), 13);
    app.select(2);
    assert_eq!(app.idx.symbols[2].calls.len(), 2);
    app.plan_view = false;
    let out = ctx.run(Default::default(), |ctx| app.render(ctx));
    assert!(!out.shapes.is_empty());
    app.radial = true;
    let out = ctx.run(Default::default(), |ctx| app.render(ctx));
    assert!(!out.shapes.is_empty());
    std::fs::remove_dir_all(home).unwrap();
}
