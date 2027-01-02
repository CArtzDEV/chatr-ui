use ratatui::{layout::{Rect, Constraint, Layout}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{Block, BorderType, Borders, Paragraph}, Frame};
use ratatui_image::picker::Picker;
use std::path::PathBuf;
use sysinfo::Disks;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};
use std::collections::HashSet;

#[derive(Clone)]
pub struct FsEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub kind: u8,
}

pub struct FileSystem {
    picker: Picker,
    cwd: PathBuf,
    disks: Disks,
    focused: bool,
    entries: Vec<FsEntry>,
    last_refresh: Instant,
    selected: usize, cols: usize, scroll_row: usize,
    pub filtering: bool, filter: String,
    pub creating: bool, pub renaming: bool, input_buf: String,
    err_msg: Option<(String, Instant)>,
    marked: HashSet<PathBuf>, pub confirming_delete: bool, clipboard: Vec<PathBuf>, clip_cut: bool,

}

impl FileSystem {
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        let cwd = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| "/".into());
        let disks = Disks::new_with_refreshed_list().unwrap();
        let mut s = Self { 
            picker, cwd, disks, focused: false, entries: Vec::new(), last_refresh: Instant::now(), selected: 0, cols: 0, scroll_row: 0,
            filtering: false, filter: String::new(), creating: false, renaming: false, input_buf: String::new(), err_msg: None,
            marked: HashSet::new(), confirming_delete: false, clipboard: Vec::new(), clip_cut: false,
        };
        s.reload();
        s
    }

    pub fn draw(&mut self, f: &mut Frame, area: Rect, focused: bool) {
        self.focused = focused;
        if self.last_refresh.elapsed() >= Duration::from_millis(500) {
            self.reload();
            self.last_refresh = std::time::Instant::now();
        }

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));
        let border_col = if focused { Color::Rgb(148, 244, 245) } else { Color::Rgb(110, 125, 130) };

        let padding =  Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(padding);
        let (free_gb, total_gb) = self.disks.iter().filter(|d| self.cwd.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len()).map(|d| (d.available_space() / 1_073_741_824, d.total_space() / 1_073_741_824)).unwrap_or((0, 0));
        let right_txt = format!("{}  |  {}/{} GB", self.cwd.to_string_lossy(), free_gb, total_gb);
        if self.err_msg.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs() >= 3) {
            self.err_msg = None;
        }
        let title = if self.creating {
            format!("FILESYSTEM  New: {}_ ", self.input_buf)
        } else if self.renaming {
            format!("FILESYSTEM  Rename: {}_ ", self.input_buf)
        } else if let Some((err, _)) = &self.err_msg {
            format!("FILESYSTEM  [!] {} ", err)
        } else if self.filtering {
            format!("FILESYSTEM  /{}_ ", self.filter)
        } else if self.confirming_delete {
            if !self.marked.is_empty() {
                format!("FILESYSTEM  Delete {} Items? [y/N] ", self.marked.len())
            } else if let Some(item) = self.entries.get(self.selected) {
                format!("FILESYSTEM  Delete {:?}? [y/N] ", item.name)
            } else {
                "FILESYSTEM ".to_string()
            }
        } else if !self.marked.is_empty() {
            format!("FILESYSTEM  [{} Selected] ", self.marked.len())
        } else if !self.clipboard.is_empty() {
            let mode = if self.clip_cut { "Cut" } else { "Copied" };
            format!("FILESYSTEM  [{} {}] ", self.clipboard.len(), mode)
        } else if !self.filter.is_empty() {
            format!("FILESYSTEM  /{} ", self.filter)
        } else {
            "FILESYSTEM ".to_string()
        };

        let header = Layout::horizontal([Constraint::Length(title.chars().count() as u16), Constraint::Min(0)]).split(rows[0]);        

        f.render_widget(Paragraph::new(Span::styled(title, bright)), header[0]);
        f.render_widget(Paragraph::new(Line::from(Span::styled(right_txt, dim)).right_aligned()), header[1]);

        let block = Block::default().borders(Borders::ALL).border_type(BorderType::Double).border_style(Style::default().fg(border_col));
        let inner = block.inner(rows[1]);
        f.render_widget(block, rows[1]);

        self.draw_grid(f, inner);
    }

    fn draw_grid(&mut self, f: &mut Frame, inner: Rect) {
        if inner.width < 11 || inner.height < 4 { return; }
        let (cell_w, cell_h): (u16, u16) = (11, 4);
        self.cols = (inner.width / cell_w).max(1) as usize;
        let vis_rows = ((inner.height + 1) / cell_h).max(1) as usize;
        let pad_x = (inner.width - self.cols as u16 * cell_w) / 2;

        let cur_row = self.selected / self.cols;
        if cur_row < self.scroll_row { self.scroll_row = cur_row; }
        if cur_row >= self.scroll_row + vis_rows { self.scroll_row = cur_row + 1 - vis_rows; }

        let font_sz = self.picker.font_size();
        let (iw, ih) = (6 * font_sz.width as i32, 2 * font_sz.height as i32);
        let start = self.scroll_row * self.cols;

        for (slot, item) in self.entries.iter().skip(start).take(vis_rows * self.cols).enumerate() {
            let idx = start + slot;
            let (r, c) = ((slot / self.cols) as u16, (slot % self.cols) as u16);
            let is_sel = idx == self.selected && self.focused;
            
            let is_marked = self.marked.contains(&item.path);
            let is_cut = self.clip_cut && self.clipboard.contains(&item.path);
            let (rgb, mut style) = if is_sel && is_marked {
                (image::Rgb([148, 244, 245]), Style::default().fg(Color::Rgb(148, 244, 245)).add_modifier(Modifier::UNDERLINED).add_modifier(Modifier::BOLD))
            } else if is_sel {
                (image::Rgb([148, 244, 245]), Style::default().fg(Color::Rgb(148, 244, 245)).add_modifier(Modifier::BOLD))
            } else if is_marked {
                (image::Rgb([98, 194, 195]), Style::default().fg(Color::Rgb(98, 194, 195)).add_modifier(Modifier::UNDERLINED))
            } else if is_cut {
                (image::Rgb([38, 134, 135]), Style::default().fg(Color::Rgb(38, 134, 135)))
            } else if item.name.starts_with('.') {
                (image::Rgb([110, 125, 130]), Style::default().fg(Color::Rgb(110, 125, 130)))
            } else {
                (image::Rgb([190, 225, 230]), Style::default().fg(Color::Rgb(190, 225, 230)))
            };
            if is_cut {
                style = style.add_modifier(Modifier::CROSSED_OUT);
            }

            let cell_x = inner.x + pad_x + c * cell_w;
            let cell_y = inner.y + r * cell_h;

            let icon_area = Rect { x: cell_x + (cell_w - 6) / 2, y: cell_y, width: 6, height: 2 };
            let mut img = image::RgbImage::new(iw as u32, ih as u32);
            if item.is_dir {
                draw_folder_icon(&mut img, 2, 4, iw - 4, ih - 6, rgb);
            } else {
                draw_file_icon(&mut img, 8, 2, iw - 16, ih - 4, item.kind, rgb);
            }
            if let Ok(proto) = self.picker.new_protocol(image::DynamicImage::ImageRgb8(img), icon_area.into(), ratatui_image::Resize::Fit(None)) {
                f.render_widget(ratatui_image::Image::new(&proto), icon_area);
            }

            let lbl_area = Rect { x: cell_x, y: cell_y + 2, width: cell_w - 1, height: 1 };
            let max_c = lbl_area.width as usize;
            let mut label: String = item.name.chars().take(max_c).collect();
            if item.name.chars().count() > max_c { label.pop(); label.push('…'); }
            f.render_widget(Paragraph::new(Line::from(Span::styled(label, style)).centered()), lbl_area);
        }
    }
    
    pub fn clear_clipboard(&mut self) { self.clipboard.clear(); self.clip_cut = false; }
    pub fn yank(&mut self, cut: bool) {
        let items: Vec<PathBuf> = if !self.marked.is_empty() {
            self.marked.drain().collect()
        } else if let Some(item) = self.entries.get(self.selected) {
            vec![item.path.clone()]
        } else {
            return;
        };
        self.clipboard = items;
        self.clip_cut = cut;
    }
    pub fn paste(&mut self) {
        if self.clipboard.is_empty() { return; }
        let mut failed = false;

        for src in &self.clipboard {
            let Some(name) = src.file_name() else { continue };
            let mut dst = self.cwd.join(name);

            if dst.exists() {
                if self.clip_cut && dst == *src { continue; }
                let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
                let ext = src.extension().and_then(|s| s.to_str());
                let mut n = 1;
                loop {
                    let cand = match ext {
                        Some(e) if !src.is_dir() => format!("{stem}_copy{n}.{e}"),
                        _ => format!("{}_copy{n}", name.to_string_lossy()),
                    };
                    dst = self.cwd.join(cand);
                    if !dst.exists() { break; }
                    n += 1;
                }
            }

            let ok = if self.clip_cut {
                std::fs::rename(src, &dst).is_ok() || (copy_recursive(src, &dst).is_ok() && (if src.is_dir() { std::fs::remove_dir_all(src) } else { std::fs::remove_file(src) }).is_ok())
            } else {
                copy_recursive(src, &dst).is_ok()
            };
            if !ok { failed = true; }
        }

        if self.clip_cut {
            self.clipboard.clear();
            self.clip_cut = false;
        }
        if failed {
            self.err_msg = Some(("Paste Failed".into(), Instant::now()));
        }
        self.reload();
    }
    pub fn start_delete(&mut self) {
        if !self.marked.is_empty() || self.entries.get(self.selected).is_some() {
            self.confirming_delete = true;
        }
    }
    pub fn confirm_delete(&mut self) {
        self.confirming_delete = false;
        let targets: Vec<PathBuf> = if !self.marked.is_empty() {
            self.marked.drain().collect()
        } else if let Some(item) = self.entries.get(self.selected) {
            vec![item.path.clone()]
        } else {
            return;
        };

        let mut failed = false;
        for path in targets {
            if trash::delete(&path).is_err() { failed = true; }
        }

        if failed {
            self.err_msg = Some(("Delete Failed".into(), Instant::now()));
        }
        self.reload();
        if self.selected >= self.entries.len() && !self.entries.is_empty() {
            self.selected = self.entries.len() - 1;
        }
    }
    pub fn toggle_mark(&mut self) {
        self.clear_clipboard();
        if let Some(item) = self.entries.get(self.selected) {
            if !self.marked.remove(&item.path) {
                self.marked.insert(item.path.clone());
            }
            if self.selected + 1 < self.entries.len() {
                self.selected += 1;
            }
        }
    }
    pub fn clear_marks(&mut self) { self.marked.clear(); }
    pub fn start_rename(&mut self) {
        if let Some(item) = self.entries.get(self.selected) {
            self.renaming = true;
            self.input_buf = item.name.clone();
        }
    }
    pub fn confirm_rename(&mut self) {
        let new_name = self.input_buf.trim().trim_end_matches('/').to_string();
        self.renaming = false;
        self.input_buf.clear();
        let Some(item) = self.entries.get(self.selected).cloned() else { return };
        if new_name.is_empty() || new_name == item.name { return; }

        let target = self.cwd.join(&new_name);
        if target.exists() {
            self.err_msg = Some(("Already Exists".into(), Instant::now()));
            return;
        }
        if std::fs::rename(&item.path, &target).is_ok() {
            self.err_msg = None;
            self.reload();
            if let Some(pos) = self.entries.iter().position(|e| e.name == new_name) {
                self.selected = pos;
            }
        } else {
            self.err_msg = Some(("Rename Failed".into(), Instant::now()));
        }
    }
    pub fn start_create(&mut self) { self.creating = true; self.input_buf.clear(); }
    pub fn input_push(&mut self, c: char) { self.input_buf.push(c); }
    pub fn input_pop(&mut self) { self.input_buf.pop(); }
    pub fn confirm_create(&mut self) {
        let raw = self.input_buf.trim().to_string();
        self.creating = false;
        self.input_buf.clear();
        if raw.is_empty() { return; }

        let is_dir = raw.ends_with('/');
        let name = raw.trim_end_matches('/');
        if name.is_empty() { return; }

        let target = self.cwd.join(name);
        if target.exists() {
            self.err_msg = Some(("Already Exists".into(), Instant::now()));
            return;
        }

        let ok = if is_dir {
            std::fs::create_dir_all(&target).is_ok()
        } else {
            target.parent().map_or(true, |p| std::fs::create_dir_all(p).is_ok())
                && std::fs::File::create(&target).is_ok()
        };

        if ok {
            self.err_msg = None;
            self.reload();
            if let Some(top) = name.split('/').find(|s| !s.is_empty()) {
                if let Some(pos) = self.entries.iter().position(|e| e.name == top) {
                    self.selected = pos;
                }
            }
        } else {
            self.err_msg = Some(("Create Failed".into(), Instant::now()));
        }
    }
    pub fn start_filter(&mut self) { self.filtering = true; }
    pub fn filter_push(&mut self, c: char) { self.filter.push(c); self.selected = 0; self.scroll_row = 0; self.reload(); }
    pub fn filter_pop(&mut self) { self.filter.pop(); self.selected = 0; self.scroll_row = 0; self.reload(); }
    pub fn filter_confirm(&mut self) { self.filtering = false; }
    pub fn filter_clear(&mut self) { self.filtering = false; self.filter.clear(); self.selected = 0; self.scroll_row = 0; self.reload(); }
    pub fn go_home(&mut self) {
        self.clear_actions();
        self.cwd = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| "/".into());
        self.reload();
        self.scroll_row = 0;
        self.selected = 0;
    }
    pub fn go_back(&mut self) {
        let Some(parent) = self.cwd.parent().map(|p| p.to_path_buf()) else { return };
        self.clear_actions();
        let prev_name = self.cwd.file_name().map(|n| n.to_os_string());
        self.cwd = parent.to_path_buf();
        self.reload();
        self.scroll_row = 0;
        self.selected = prev_name.and_then(|name| self.entries.iter().position(|e| e.name.as_str() == name)).unwrap_or(0); 
    }
    pub fn open(&mut self, term: &mut crate::terminal::EmbeddedTerminal) -> bool {
        let Some(item) = self.entries.get(self.selected).cloned() else { return false };
        if item.is_dir {
            self.clear_actions();
            self.cwd = item.path;
            self.selected = 0;
            self.scroll_row = 0;
            self.reload();
            false
        } else if item.kind == 1 {
            term.send_bytes(format!("hx {:?}\r", item.path).as_bytes());
            true
        } else if item.kind == 2 {
            term.send_bytes(format!("{:?}\r", item.path).as_bytes());
            true
        } else {
            let _ = std::process::Command::new("xdg-open").arg(&item.path).spawn();
            false
        }
    }
    pub fn move_left(&mut self) { self.selected = self.selected.saturating_sub(1); }
    pub fn move_right(&mut self) { if self.selected + 1 < self.entries.len() { self.selected += 1; } }
    pub fn move_up(&mut self) { self.selected = self.selected.saturating_sub(self.cols); }
    pub fn move_down(&mut self) { if !self.entries.is_empty() { self.selected = (self.selected + self.cols).min(self.entries.len() - 1); }}

    pub fn reload(&mut self) {
        let doc_exts = ["rs", "txt", "md", "toml", "json", "yaml", "yml", "conf", "cfg", "ini", "sh", "py", "js", "ts", "c", "cpp", "h", "html", "css", "lock", "log"];
        let mut list = Vec::new();

        if let Ok(rd) = std::fs::read_dir(&self.cwd) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let meta = e.metadata().ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let is_exec = !is_dir && meta.map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
                let ext = e.path().extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                let is_doc = !is_dir && (doc_exts.contains(&ext.as_str()) || name.starts_with('.'));
                let kind = if is_exec { 2 } else if is_doc { 1 } else { 0 };

                list.push(FsEntry { name, path: e.path(), is_dir, kind });
            }
        }

        if !self.filter.is_empty() {
            let q = self.filter.to_lowercase();
            list.retain(|e| e.name.to_lowercase().contains(&q));
        }

        list.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.entries = list;
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
    }
    pub fn clear_actions(&mut self) {
        self.creating = false; self.renaming = false; self.input_buf.clear();
        self.filter.clear(); self.filtering = false;
        self.marked.clear(); self.confirming_delete = false; 
    }
}

fn copy_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        } Ok(())
    } else { std::fs::copy(src, dst).map(|_| ()) }
}

fn put_aa(img: &mut image::RgbImage, x: i32, y: i32, dist: f32, stroke: f32, col: image::Rgb<u8>) {
    let a = (1.0 - (dist - stroke * 0.5).max(0.0)).clamp(0.0, 1.0);
    if a > 0.05 && x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, image::Rgb([(col[0] as f32 * a) as u8, (col[1] as f32 * a) as u8, (col[2] as f32 * a) as u8]));
    }
}
fn draw_folder_icon(img: &mut image::RgbImage, x0: i32, y0: i32, w: i32, h: i32, col: image::Rgb<u8>) {
    let (wf, hf, r, st) = (w as f32, h as f32, h as f32 * 0.14, (h as f32 * 0.065).max(1.4));
    for py in 0..h {
        for px in 0..w {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let t = ((x - wf * 0.35) / (wf * 0.11)).clamp(0.0, 1.0);
            let top = hf * (0.08 + 0.16 * t * t * (3.0 - 2.0 * t));
            let (dx, dy) = ((x - wf * 0.5).abs() - (wf * 0.5 - r), (y - (top + hf) * 0.5).abs() - ((hf - top) * 0.5 - r));
            let d_front = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            let (bx, by) = ((x - wf * 0.65).abs() - (wf * 0.27 - r * 0.7), (y - hf * 0.3).abs() - (hf * 0.16 - r * 0.7));
            let d_back = bx.max(0.0).hypot(by.max(0.0)) + bx.max(by).min(0.0) - r * 0.7;
            let dist = if d_front < 0.0 { d_front.abs() } else { d_front.abs().min(d_back.abs()) };
            put_aa(img, x0 + px, y0 + py, dist, st, col);
        }
    }
}
fn draw_file_icon(img: &mut image::RgbImage, x0: i32, y0: i32, w: i32, h: i32, kind: u8, col: image::Rgb<u8>) {
    let (wf, hf, r, st, fold) = (w as f32, h as f32, h as f32 * 0.14, (h as f32 * 0.075).max(1.5), w as f32 * 0.34);
    let (fx, fy) = (wf - fold, fold);
    let seg = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-5)).clamp(0.0, 1.0);
        (px - (ax + t * dx)).hypot(py - (ay + t * dy))
    };

    for py in 0..h {
        for px in 0..w {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let (dx, dy) = ((x - wf * 0.5).abs() - (wf * 0.5 - r), (y - hf * 0.5).abs() - (hf * 0.5 - r));
            let d_box = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            let d_cut = (x - fx - y) * std::f32::consts::FRAC_1_SQRT_2;
            let d_page = d_box.max(d_cut).abs();

            let d_fold = seg(x, y, fx, 0.0, fx, fy).min(seg(x, y, fx, fy, wf, fy));
            let mut dist = d_page.min(d_fold);

            if kind == 1 {
                dist = dist.min(seg(x, y, wf * 0.24, hf * 0.62, wf * 0.48, hf * 0.62))
                           .min(seg(x, y, wf * 0.24, hf * 0.78, wf * 0.74, hf * 0.78));
            } else if kind == 2 {
                let (cy, d_slash) = (hf * 0.68, seg(x, y, wf * 0.54, hf * 0.55, wf * 0.46, hf * 0.81));
                let d_l = seg(x, y, wf * 0.36, cy - hf * 0.10, wf * 0.24, cy).min(seg(x, y, wf * 0.24, cy, wf * 0.36, cy + hf * 0.10));
                let d_r = seg(x, y, wf * 0.64, cy - hf * 0.10, wf * 0.76, cy).min(seg(x, y, wf * 0.76, cy, wf * 0.64, cy + hf * 0.10));
                dist = dist.min(d_slash).min(d_l).min(d_r);
            }
            put_aa(img, x0 + px, y0 + py, dist, st, col);
        }
    }
}
