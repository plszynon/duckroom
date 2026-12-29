#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod net;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SPRITE: [&str; 14] = [
    "................",
    ".......kkkk.....",
    "......kbbbbk....",
    ".....kbbbbbbk...",
    ".....kbbbebbk...",
    ".....kbbbbbbooo.",
    "......kbbbbkoo..",
    ".k....kbbbbk....",
    ".kk..kbbbbbbk...",
    ".kbkkbbbbbbbbk..",
    ".kbbbbwwwwbbbk..",
    "..kbbbbwwbbbbk..",
    "...kbbbbbbbbk...",
    "....kkkkkkkk....",
];
const COLORS: [[u8; 3]; 5] = [[245, 225, 200], [160, 140, 230], [110, 215, 180], [250, 210, 70], [245, 150, 170]];
const HATS: [&str; 4] = ["none", "red cap", "wizard", "mushroom"];
const PX: f32 = 5.0;
const HEIGHT: f32 = 170.0;

#[derive(Clone)]
struct Duck { name: String, color: usize, hat: usize, quack: Option<Instant>, seen: Instant }

struct Net { tx: Sender<Value>, rx: Receiver<Result<Value, String>> }

struct App {
    url: String, key: String, room: String,
    id: String, me: Duck, others: HashMap<String, Duck>,
    net: Option<Net>, status: String, last_hello: Instant, placed: bool,
}

impl App {
    fn new() -> Self {
        // supabase.txt next to the exe: line 1 = project URL, line 2 = publishable key
        let cfg = std::env::current_exe().ok()
            .and_then(|p| std::fs::read_to_string(p.with_file_name("supabase.txt")).ok())
            .unwrap_or_default();
        let mut lines = cfg.lines().map(|l| l.trim().to_string());
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        App {
            url: lines.next().unwrap_or_default(),
            key: lines.next().unwrap_or_default(),
            room: format!("{:04}", nanos % 10000),
            id: format!("{nanos:x}-{}", std::process::id()),
            me: Duck { name: "duck".into(), color: 0, hat: 0, quack: None, seen: Instant::now() },
            others: HashMap::new(), net: None, status: String::new(),
            last_hello: Instant::now(), placed: false,
        }
    }

    fn send(&mut self, kind: &str) {
        if let Some(n) = &self.net {
            let _ = n.tx.send(json!({"kind": kind, "id": self.id, "name": self.me.name,
                "color": self.me.color, "hat": self.me.hat}));
        }
    }

    fn join(&mut self) {
        let (tx, out) = channel();
        let (inc, rx) = channel();
        let (u, k, r) = (self.url.clone(), self.key.clone(), self.room.trim().to_string());
        std::thread::spawn(move || net::run(u, k, r, out, inc));
        self.net = Some(Net { tx, rx });
        self.last_hello = Instant::now() - Duration::from_secs(4);
    }

    fn receive(&mut self) {
        let msgs: Vec<_> = self.net.as_ref().map(|n| n.rx.try_iter().collect()).unwrap_or_default();
        for m in msgs {
            let v = match m {
                Ok(v) => { self.status.clear(); v }
                Err(e) => { self.status = e; continue; }
            };
            let Some(id) = v["id"].as_str().map(String::from) else { continue };
            if v["kind"] == "bye" { self.others.remove(&id); continue; }
            let new = !self.others.contains_key(&id);
            if new && self.others.len() >= 7 { continue; }
            let old_quack = self.others.get(&id).and_then(|d| d.quack);
            self.others.insert(id, Duck {
                name: v["name"].as_str().unwrap_or("?").chars().take(12).collect(),
                color: v["color"].as_u64().unwrap_or(0) as usize % COLORS.len(),
                hat: v["hat"].as_u64().unwrap_or(0) as usize % HATS.len(),
                quack: if v["kind"] == "quack" { Some(Instant::now()) } else { old_quack },
                seen: Instant::now(),
            });
            if new { self.send("hello"); } // so the newcomer sees us right away
        }
    }
}

fn draw(p: &egui::Painter, at: Pos2, d: &Duck) {
    let cell = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        p.rect_filled(Rect::from_min_size(at + Vec2::new(x, y) * PX, Vec2::new(w, h) * PX), 0.0, c);
    };
    let [r, g, b] = COLORS[d.color];
    for (y, row) in SPRITE.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let c = match ch {
                'k' => Color32::from_rgb(50, 30, 40),
                'e' => Color32::BLACK,
                'b' => Color32::from_rgb(r, g, b),
                'w' => Color32::WHITE,
                'o' => Color32::from_rgb(240, 140, 30),
                _ => continue,
            };
            cell(x as f32, y as f32, 1.0, 1.0, c);
        }
    }
    let red = Color32::from_rgb(200, 45, 50);
    let purple = Color32::from_rgb(90, 55, 150);
    match d.hat {
        1 => { cell(6.0, 1.0, 6.0, 2.0, red); cell(12.0, 2.0, 2.0, 1.0, red); }
        2 => { cell(5.0, 2.0, 8.0, 1.0, purple); cell(7.0, 0.0, 4.0, 2.0, purple); cell(8.0, -2.0, 2.0, 2.0, purple); }
        3 => { cell(4.0, 1.0, 10.0, 2.0, red); cell(6.0, -1.0, 6.0, 2.0, red);
               cell(6.0, 1.0, 1.0, 1.0, Color32::WHITE); cell(10.0, 0.0, 1.0, 1.0, Color32::WHITE); }
        _ => {}
    }
    let font = egui::FontId::proportional(13.0);
    let name = p.layout_no_wrap(d.name.clone(), font.clone(), Color32::WHITE);
    let pos = at + Vec2::new(8.0 * PX - name.size().x / 2.0, 14.0 * PX + 2.0);
    p.rect_filled(Rect::from_min_size(pos, name.size()).expand(2.0), 3.0, Color32::from_black_alpha(170));
    p.galley(pos, name, Color32::WHITE);
    if d.quack.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
        p.text(at + Vec2::new(14.0 * PX, -8.0), egui::Align2::CENTER_CENTER, "QUACK!", egui::FontId::proportional(18.0), Color32::YELLOW);
    }
}

/// Mouse position relative to the window, even while clicks pass through.
#[cfg(windows)]
fn global_mouse(ctx: &egui::Context) -> Option<Pos2> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } == 0 { return None; }
    let origin = ctx.input(|i| i.viewport().inner_rect)?.min;
    let s = ctx.pixels_per_point();
    Some(Pos2::new(pt.x as f32 / s - origin.x, pt.y as f32 / s - origin.y))
}
#[cfg(not(windows))]
fn global_mouse(_: &egui::Context) -> Option<Pos2> { None }

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.0; 4] }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if !self.placed {
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(m.x, HEIGHT)));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(0.0, m.y - HEIGHT - 48.0)));
                self.placed = true;
            }
        }
        self.receive();
        self.others.retain(|_, d| d.seen.elapsed() < Duration::from_secs(16));
        if self.net.is_some() && self.last_hello.elapsed() > Duration::from_secs(5) {
            self.send("hello");
            self.last_hello = Instant::now();
        }

        let mut hot: Vec<Rect> = Vec::new();
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let menu = egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.net.is_none() {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut self.me.name).char_limit(12).desired_width(80.0));
                        ui.label("Room");
                        ui.add(egui::TextEdit::singleline(&mut self.room).desired_width(50.0));
                        let ready = !self.url.is_empty() && !self.key.is_empty();
                        if ui.add_enabled(ready, egui::Button::new("Join")).clicked() { self.join(); }
                        if !ready { ui.label("supabase.txt missing"); }
                    } else {
                        ui.label(format!("Room {}", self.room));
                        if ui.button("Leave").clicked() {
                            self.send("bye");
                            self.net = None;
                            self.others.clear();
                        }
                    }
                    let mut changed = false;
                    if ui.button("Color").clicked() { self.me.color = (self.me.color + 1) % COLORS.len(); changed = true; }
                    if ui.button(format!("Hat: {}", HATS[self.me.hat])).clicked() { self.me.hat = (self.me.hat + 1) % HATS.len(); changed = true; }
                    if changed { self.send("hello"); }
                    if ui.button("X").clicked() {
                        self.send("bye");
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                if !self.status.is_empty() { ui.colored_label(Color32::LIGHT_RED, &self.status); }
            });
            hot.push(menu.response.rect);

            let mut ids: Vec<&String> = self.others.keys().collect();
            ids.sort();
            let y = HEIGHT - 14.0 * PX - 24.0;
            let mine = Rect::from_min_size(Pos2::new(20.0, y), Vec2::new(16.0, 14.0) * PX);
            hot.push(mine);
            draw(ui.painter(), mine.min, &self.me);
            for (i, id) in ids.iter().enumerate() {
                draw(ui.painter(), Pos2::new(20.0 + (i + 1) as f32 * 110.0, y), &self.others[*id]);
            }
            if ui.interact(mine, ui.id().with("me"), egui::Sense::click()).clicked() {
                self.me.quack = Some(Instant::now());
                self.send("quack");
            }
        });

        // let clicks fall through everywhere except the menu and your duck
        if let Some(m) = global_mouse(ctx) {
            let over = hot.iter().any(|r| r.contains(m));
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(!over));
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false).with_transparent(true).with_always_on_top()
            .with_inner_size([900.0, HEIGHT]),
        ..Default::default()
    };
    eframe::run_native("Duck Room", options, Box::new(|_| Ok(Box::new(App::new()))))
}
