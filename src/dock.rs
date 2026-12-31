use ratatui::{layout::Rect, Frame};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, Resize, StatefulImage};
use std::collections::HashMap;
use freedesktop_desktop_entry::{default_paths, get_languages_from_env, DesktopEntry, Iter};

pub struct Dock {
    picker: Picker,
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
        Self { picker, buttons: Vec::new(), proto: None, scroll_x: 0.0, target_x: 0.0, apps: get_apps(), locales: get_languages_from_env(), selected: 0, focused: false}
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect, focused: bool) {
        if self.focused != focused {
            self.focused = focused;
            self.buttons.clear();
            self.proto = None;
        }

        if self.buttons.is_empty() && area.width > 0 && area.height > 0 && !self.apps.is_empty() { self.add_to_buttons(); }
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
                f.render_stateful_widget(StatefulImage::default().resize(Resize::Fit(Some(image::imageops::FilterType::Triangle))), area, proto);
            }
        }
    }

    fn add_to_buttons(&mut self) {
        for i in 0..self.apps.len() {
            let path = if i == self.selected && self.focused {
                match i {
                    x if x as i64 == -(self.target_x.round() as i64) / 404 => "assets/dock/button_left_selected.png",
                    x if x as i64 == (-(self.target_x.round() as i64) / 404) + 4 => "assets/dock/button_right_selected.png",
                    _ => "assets/dock/button_middle_selected.png",
                }
            } else {
                match i {
                    x if x as i64 == -(self.target_x.round() as i64) / 404 => "assets/dock/button_left.png",
                    x if x as i64 == (-(self.target_x.round() as i64) / 404) + 4 => "assets/dock/button_right.png",
                    _ => "assets/dock/button_middle.png",
                }
            };

            let bytes = match path {
                "assets/dock/button_left.png" => include_bytes!("../assets/dock/button_left.png").as_slice(),
                "assets/dock/button_right.png" => include_bytes!("../assets/dock/button_right.png").as_slice(),
                "assets/dock/button_middle.png" => include_bytes!("../assets/dock/button_middle.png").as_slice(),
                "assets/dock/button_left_selected.png" => include_bytes!("../assets/dock/button_left_selected.png").as_slice(),
                "assets/dock/button_right_selected.png" => include_bytes!("../assets/dock/button_right_selected.png").as_slice(),
                _ => include_bytes!("../assets/dock/button_middle_selected.png").as_slice(),
            };
            let rgba_img = image::load_from_memory(bytes).expect("Failed to decode image").to_rgba8();
            let (w, h) = rgba_img.dimensions();
            let mut padded_rgba = image::RgbaImage::from_pixel(w + 4, h + 4, image::Rgba([0, 0, 0, 255]));
            image::imageops::overlay(&mut padded_rgba, &rgba_img, 2, 2);
            let mut padded = image::DynamicImage::ImageRgba8(padded_rgba).to_rgb8();

            let output = std::process::Command::new("fc-match")
                .args(["-f", "%{file}"])
                .output()
                .expect("fc-match failed");
            let font_path = String::from_utf8_lossy(&output.stdout);
            let font_data = std::fs::read(font_path.trim()).expect("Failed to read font");

            let font = ab_glyph::FontRef::try_from_slice(&font_data).unwrap();
            let name = self.apps[i].name(&self.locales).unwrap_or_default();
            let scale = ab_glyph::PxScale::from((h as f32 * 0.45).max(12.0));
            let (tw, th) = imageproc::drawing::text_size(scale, &font, &name);
            let tx = ((padded.width() as i32 - tw as i32) / 2).max(4);
            let ty = ((padded.height() as i32 - th as i32) / 2).max(0);
            imageproc::drawing::draw_text_mut(&mut padded, image::Rgb([255, 255, 255]), tx, ty, scale, &font, &name);

            self.buttons.push(padded);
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

