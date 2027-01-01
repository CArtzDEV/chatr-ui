use ratatui::{layout::{Rect, Constraint, Layout}, Frame};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, StatefulImage};
use std::collections::HashMap;
use freedesktop_desktop_entry::{default_paths, get_languages_from_env, DesktopEntry, Iter};

pub struct Dock {
    picker: Picker,
    font_data: Vec<u8>,
    buttons: Vec<image::RgbImage>,
    proto: Option<StatefulProtocol>,
    scroll_x: f32,
    target_x: f32, 
    apps: Vec<DesktopEntry>,
    locales: Vec<String>,
    selected: usize,
    focused: bool,
}

impl Dock {
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        let out = std::process::Command::new("fc-match").args(["-f", "%{file}"]).output().unwrap();
        let font_data = std::fs::read(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
        Self { picker, font_data, buttons: Vec::new(), proto: None, scroll_x: 0.0, target_x: 0.0, apps: get_apps(), locales: get_languages_from_env(), selected: 0, focused: false}
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.buttons.clear();
            self.proto = None;
        }
        let h_pad = Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).split(area)[1];
        let inner = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(h_pad)[0];

        if self.buttons.is_empty() && inner.width > 0 && inner.height > 0 && !self.apps.is_empty() { self.add_to_buttons(inner); }
        if !self.buttons.is_empty() { 
            let is_moving = (self.target_x - self.scroll_x).abs() >= 0.5;
            if is_moving || self.proto.is_none() {
                self.scroll_x += (self.target_x - self.scroll_x) * 0.35;
                if (self.target_x - self.scroll_x).abs() < 0.5 {
                    self.scroll_x = self.target_x;
                }

                let (btn_w, btn_h) = self.buttons[0].dimensions();
                let mut canvas = image::RgbImage::new(btn_w * 5, btn_h);

                for (i, button) in self.buttons.iter().enumerate() {
                    let x = (i as i64 * btn_w as i64) + self.scroll_x.round() as i64;
                    if x + (btn_w as i64) <= 0 || x >= (canvas.width() as i64) { continue; }
                    image::imageops::overlay(&mut canvas, button, x, 0);
                }
                self.proto = Some(self.picker.new_resize_protocol(image::DynamicImage::ImageRgb8(canvas)));
            }
            if let Some(proto) = &mut self.proto {
                f.render_stateful_widget(StatefulImage::default(), inner, proto);
            }
        }
    }

    fn add_to_buttons(&mut self, area: Rect) {
        let font = ab_glyph::FontRef::try_from_slice(&self.font_data).unwrap();
        let font_sz = self.picker.font_size();
        let total_w = (area.width as u32 * font_sz.width as u32).max(5);
        let btn_h = (area.height as u32 * font_sz.height as u32).max(1);
        let btn_w = total_w / 5;
        let first_vis = (-self.target_x.round() as i64) / (btn_w as i64);

        for i in 0..self.apps.len() {
            let slot = i as i64 - first_vis;
            let sel = i == self.selected && self.focused;
            let name = self.apps[i].name(&self.locales).unwrap_or_default();
            let kind = match slot { 0 => 2, 4 => 0, _ => 1 };
            self.buttons.push(render_button(btn_w, btn_h, kind, sel, &name, &font));
        }
    }

    pub fn scroll_left(&mut self) {
        if let Some(btn) = self.buttons.first() {
            let w = btn.width() as f32;
            self.selected = self.selected.saturating_sub(1);
            let first_vis = (-self.target_x / w).round() as usize;
            if self.selected < first_vis {
                self.target_x = -(self.selected as f32 * w);
            }
            self.proto = None;
            self.buttons.clear();
        }
    }
    pub fn scroll_right(&mut self) {
        if let Some(btn) = self.buttons.first() {
            let w = btn.width() as f32;
            let len = self.buttons.len();
            if self.selected + 1 < len {
                self.selected += 1;
                let first_vis = (-self.target_x / w).round() as usize;
                if self.selected >= first_vis + 5 {
                    self.target_x = -((self.selected - 4) as f32 * w);
                }
            }
            self.proto = None;
            self.buttons.clear();
        }
    }
    pub fn launch_selected(&self) {
        if let Some(app) = self.apps.get(self.selected) {
            if let Ok(args) = app.parse_exec() {
                if let Some((cmd, rest)) = args.split_first() {
                    let _ = std::process::Command::new(cmd)
                        .args(rest)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                }
            }
        }
    }
}

fn render_button(w: u32, h: u32, kind: u8, selected: bool, name: &str, font: &ab_glyph::FontRef) -> image::RgbImage {
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([0, 0, 0]));
    let slant = 8.0_f32;
    let pad = 2.0_f32;
    let top_y = pad;
    let bot_y = (h - 1) as f32 - pad;
    let span_y = (bot_y - top_y).max(1.0);

    let x_left = |y: f32| match kind {
        0 | 1 => pad + slant * ((y - top_y) / span_y),
        _ => pad,
    };
    let x_right = |y: f32| match kind {
        1 | 2 => (w - 1) as f32 - pad - slant * (1.0 - (y - top_y) / span_y),
        _ => (w - 1) as f32 - pad,
    };

    if selected {
        for y in (top_y as u32)..=(bot_y as u32) {
            let yf = y as f32;
            let dist = (yf - top_y).min(bot_y - yf);
            let glow = (1.0 - dist / (span_y * 0.42)).clamp(0.0, 1.0).powf(2.0);
            if glow > 0.01 {
                let c = image::Rgb([(170.0 * glow) as u8, (215.0 * glow) as u8, (220.0 * glow) as u8]);
                for x in (x_left(yf) as u32)..=(x_right(yf) as u32) {
                    img.put_pixel(x, y, c);
                }
            }
        }
    }

    let border = if selected { image::Rgb([200, 240, 245]) } else { image::Rgb([180, 195, 200]) };
    for x in (x_left(top_y) as u32)..=(x_right(top_y) as u32) {
        img.put_pixel(x, top_y as u32, border);
    }
    for x in (x_left(bot_y) as u32)..=(x_right(bot_y) as u32) {
        img.put_pixel(x, bot_y as u32, border);
    }
    let tick = (span_y * 0.24) as u32;
    for dy in 0..=tick {
        for y in [top_y as u32 + dy, (bot_y as u32).saturating_sub(dy)] {
            let yf = y as f32;
            img.put_pixel(x_left(yf) as u32, y, border);
            img.put_pixel(x_right(yf) as u32, y, border);
        }
    }

    let scale = ab_glyph::PxScale::from((h as f32 * 0.42).max(12.0));
    let (tw, th) = imageproc::drawing::text_size(scale, font, name);
    let tx = ((w as i32 - tw as i32) / 2).max(10);
    let ty = ((h as i32 - th as i32) / 2).max(0);
    imageproc::drawing::draw_text_mut(&mut img, image::Rgb([230, 245, 248]), tx, ty, scale, font, name);
    img
}
fn get_apps() -> Vec<DesktopEntry> {
    let locales = get_languages_from_env();
    let mut paths: Vec<std::path::PathBuf> = default_paths().collect();
    paths.push("/var/lib/flatpak/exports/share/applications".into());
    if let Ok(home) = std::env::var("HOME") {
        paths.push(format!("{home}/.local/share/flatpak/exports/share/applications").into());
    }

    let mut apps: Vec<DesktopEntry> = Iter::new(paths.into_iter())
        .entries(Some(&locales))
        .filter(|e| {
            let cats = e.categories().unwrap_or_default();
            let valid = e.type_() == Some("Application")
                && !e.no_display()
                && !e.hidden()
                && !e.terminal()
                && !cats.contains(&"Game")
                && !cats.contains(&"TerminalEmulator");
            valid || e.appid == "steam"
        })
        .map(|e| (e.appid.clone(), e))
        .collect::<HashMap<_, _>>()
        .into_values()
        .collect();

    apps.sort_by_key(|a| a.name(&locales).unwrap_or_default().to_lowercase());
    apps
}

