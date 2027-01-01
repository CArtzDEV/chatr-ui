use ratatui::{layout::{Rect, Alignment, Constraint, Direction, Layout, Flex}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::{Paragraph, Sparkline}, Frame};
use tui_big_text::{BigText, PixelSize};
use chrono::Local;
use sysinfo::{CpuRefreshKind, RefreshKind, System};
use std::time::{Instant, Duration};
use std::collections::VecDeque;
use ratatui_image::{picker::Picker, StatefulImage};
use image::{Rgb, RgbImage};

pub struct SysLeft {
    picker: Picker,
    sys: System,
    last_refresh: Instant,
    cpu_top: VecDeque<f64>,
    cpu_bot: VecDeque<f64>,
    graph_width: usize,
}

impl SysLeft {
    pub fn new() -> Self { 
        let mut sys = System::new_with_specifics(RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(sysinfo::MemoryRefreshKind::everything())
            .with_processes(sysinfo::ProcessRefreshKind::nothing()),
        ).unwrap();
        sys.refresh_cpu_all();
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        Self { picker, sys, last_refresh: Instant::now(), cpu_top: VecDeque::new(), cpu_bot: VecDeque::new(), graph_width: 0}
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        if self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.sys.refresh_cpu_all();
            self.sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            self.sys.refresh_memory();

            let w = self.graph_width.max(1);
            while self.cpu_top.len() < w { self.cpu_top.push_front(4.0); }
            while self.cpu_top.len() > w { self.cpu_top.pop_front(); }
            while self.cpu_bot.len() < w { self.cpu_bot.push_front(4.0); }
            while self.cpu_bot.len() > w { self.cpu_bot.pop_front(); }
            let cpus = self.sys.cpus();
            let mid = cpus.len() / 2;
            let top_avg = cpus[..mid].iter().map(|c| c.usage() as f64).sum::<f64>() / mid.max(1) as f64;
            let bot_avg = cpus[mid..].iter().map(|c| c.usage() as f64).sum::<f64>() / (cpus.len() - mid).max(1) as f64;
            self.cpu_top.pop_front(); self.cpu_top.push_back(top_avg);
            self.cpu_bot.pop_front(); self.cpu_bot.push_back(bot_avg);
            
            self.last_refresh = Instant::now();
        }
        let padded = Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).split(area)[1];
        let rows = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Length(1), Constraint::Length(4), // Clock 1
            Constraint::Length(1), Constraint::Length(2), // Status 3
            Constraint::Length(1), Constraint::Length(2), // Model 5
            Constraint::Length(1), Constraint::Length(12), // Usage 7
            Constraint::Length(1), Constraint::Length(6), // Memory 9
            Constraint::Length(1), Constraint::Length(9), // Processes 11
        ]).split(padded);

        divider(f, rows[0]); self.clock(f, rows[1]);
        divider(f, rows[2]); self.status(f, rows[3]);
        divider(f, rows[4]); self.model(f, rows[5]);
        divider(f, rows[6]); self.usage(f, rows[7]);
        divider(f, rows[8]); self.memory(f, rows[9]);
        divider(f, rows[10]); self.processes(f, rows[11]);
    }

    fn clock(&mut self, f: &mut Frame, area: Rect) {
        let centered_area = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Min(0),
            Constraint::Length(3),
            Constraint::Min(0),
        ]).split(area);

        let now = Local::now();
        let time = now.format("%H:%M:%S").to_string();
        let big_clock = BigText::builder().pixel_size(PixelSize::Octant).style(Style::default().fg(Color::Rgb(170, 210, 215))).alignment(Alignment::Center).lines(vec![time.into()]).build();
        f.render_widget(big_clock, centered_area[1]);
    }
    fn status(&mut self, f: &mut Frame, area: Rect) {
        let centered_area = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Min(0),
            Constraint::Length(2),
            Constraint::Min(0),
        ]).split(area);
        
        let now = Local::now();
        let year = now.format("%Y").to_string();
        let date = now.format("%b %d").to_string().to_uppercase();

        let up = System::uptime().unwrap_or(0);
        let uptime = format!("{}:{:02}:{:02}", up / 3600, (up % 3600) / 60, up % 60);

        let os_type = System::name().unwrap_or_else(|_| "Linux".into()).split_whitespace().map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().to_string() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        }).collect::<Vec<_>>().join(" ");

        let power = std::fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
            .or_else(|_| std::fs::read_to_string("/sys/class/power_supply/BAT1/capacity"))
            .map(|s| format!("{}%", s.trim()))
            .unwrap_or_else(|_| "AC".into());
        
        let items = [
            (year, date),
            ("UPTIME".into(), uptime),
            ("OS".into(), os_type),
            ("POWER".into(), power),
        ];

        let constraints: Vec<Constraint> = items.iter().map(|(top, bottom)| Constraint::Length(top.len().max(bottom.len()) as u16)).collect();
        let cols = Layout::horizontal(constraints).flex(Flex::SpaceEvenly).split(centered_area[1]);

        let dim = Style::default().fg(Color::Rgb(110, 125, 130));
        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);

        for (i, (top, bottom)) in items.into_iter().enumerate() {
            let p = Paragraph::new(vec![
                Line::from(Span::styled(top, dim)),
                Line::from(Span::styled(bottom, bright)),
            ]);
            f.render_widget(p, cols[i]);
        }
    }
    fn model(&mut self, f: &mut Frame, area: Rect) {
        let centered_area = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Min(0),
            Constraint::Length(2),
            Constraint::Min(0),
        ]).split(area);

        let items: [(String, String); 3] = [
            ("MANUFACTURER".into(), read_dmi("sys_vendor", "Unknown")),
            ("MODEL".into(), read_dmi("product_name", "Unknown")),
            ("CHASSIS".into(), chassis_name()),
        ];

        let constraints: Vec<Constraint> = items.iter().map(|(top, bottom)| Constraint::Length(top.len().max(bottom.len()) as u16)).collect();
        let cols = Layout::horizontal(constraints).flex(Flex::SpaceEvenly).split(centered_area[1]);

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        for (i, (top, bottom)) in items.into_iter().enumerate() {
            let p = Paragraph::new(vec![
                Line::from(Span::styled(top, bright)),
                Line::from(Span::styled(bottom, dim)),
            ]);
            f.render_widget(p, cols[i]);
        }
    }
    fn usage(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(4),
            Constraint::Length(4),
            Constraint::Length(3),
        ]).split(padded);
        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let cpu_name = self.sys.cpus().first().map(|c| c.brand()).unwrap_or("Unknown CPU").split(" with ").next().unwrap();
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(rows[0])[1];
        let header = Layout::horizontal([Constraint::Min(0), Constraint::Length(cpu_name.len() as u16)]).split(padded);
        f.render_widget(Paragraph::new(Span::styled("CPU USAGE", bright)), header[0]);
        f.render_widget(Paragraph::new(Span::styled(cpu_name, dim)), header[1]);

        let mid = self.sys.cpus().len() / 2;
        let total = self.sys.cpus().len();
        self.graph_width = draw_cpu_row(f, rows[1], &format!("# 1 - {mid}"), &self.cpu_top);
        draw_cpu_row(f, rows[2], &format!("# {} - {total}", mid + 1), &self.cpu_bot);

        let freqs: Vec<u64> = self.sys.cpus().iter().map(|c| c.frequency()).collect();
        let min_ghz = freqs.iter().copied().min().unwrap_or(0) as f64 / 1000.0;
        let max_ghz = freqs.iter().copied().max().unwrap_or(0) as f64 / 1000.0;
        let temp = std::fs::read_to_string("/sys/class/hwmon/hwmon0/temp1_input").ok().and_then(|s| s.trim().parse::<f32>().ok()).map(|t| format!("{:.0}°C", t / 1000.0)).unwrap_or_else(|| "--°C".into());
        let tasks = self.sys.processes().len().to_string();
        let items: [(String, String); 4] = [
            ("TEMP".into(), temp),
            ("MIN".into(), format!("{:.2}GHz", min_ghz)),
            ("MAX".into(), format!("{:.2}GHz", max_ghz)),
            ("TASKS".into(), tasks),
        ];
        let constraints: Vec<Constraint> = items.iter().map(|(top, bottom)| Constraint::Length(top.len().max(bottom.len()) as u16)).collect();
        let cols_area = Layout::vertical([Constraint::Min(1), Constraint::Length(2)]).split(rows[3])[1];
        let cols = Layout::horizontal(constraints).flex(Flex::SpaceEvenly).split(cols_area);
        for (i, (top, bottom)) in items.into_iter().enumerate() {
            let p = Paragraph::new(vec![
                Line::from(Span::styled(top, dim)),
                Line::from(Span::styled(bottom, bright)),
            ]);
            f.render_widget(p, cols[i]);
        }
    }
    fn memory(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(4),
            Constraint::Length(1),
        ]).split(padded);
        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let used_gb = self.sys.used_memory() as f64 / 1024.0_f64.powi(3);
        let total_gb = self.sys.total_memory() as f64 / 1024.0_f64.powi(3);
        let usage_str = format!("USING {:.1} OUT OF {:.1} GiB", used_gb, total_gb);
        let header = Layout::horizontal([Constraint::Min(0), Constraint::Length(usage_str.len() as u16)]).split(rows[0]);
        f.render_widget(Paragraph::new(Span::styled("MEMORY", bright)), header[0]);
        f.render_widget(Paragraph::new(Span::styled(usage_str, dim)), header[1]);

        let total_mem = self.sys.total_memory().max(1) as f64;
        let active_ratio = self.sys.used_memory() as f64 / total_mem;
        let cached_bytes = self.sys.total_memory().saturating_sub(self.sys.free_memory() + self.sys.used_memory());
        let cached_ratio = cached_bytes as f64 / total_mem;
        draw_mem_image(&self.picker, f, rows[1], active_ratio, cached_ratio);
        
        let swap_title_txt = format!("SWAP");
        let swap_count_used = self.sys.used_swap() as f64 / 1024.0_f64.powi(3);
        let swap_count_total = self.sys.total_swap() as f64 / 1024.0_f64.powi(3);
        let swap_count_txt = format!(" {:.1}/{:.1} GiB", swap_count_used, swap_count_total);
        let bar = format!("{}", "━".repeat(area.width.into()));
        let swap_cols = Layout::horizontal([Constraint::Length(swap_title_txt.len() as u16 + 1), Constraint::Min(0), Constraint::Length(swap_count_txt.len() as u16)]).split(rows[2]);
        f.render_widget(Paragraph::new(Span::styled(swap_title_txt, bright)), swap_cols[0]);
        f.render_widget(Paragraph::new(Span::styled(bar, dim)), swap_cols[1]);
        f.render_widget(Paragraph::new(Span::styled(swap_count_txt, dim)), swap_cols[2]);
    }
    fn processes(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(8),
        ]).split(padded);

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let cols_label = "PID | NAME | CPU | MEM";
        let header = Layout::horizontal([Constraint::Min(0), Constraint::Length(cols_label.len() as u16)]).split(rows[0]);
        f.render_widget(Paragraph::new(Span::styled("TOP PROCESSES", bright)), header[0]);
        f.render_widget(Paragraph::new(Span::styled(cols_label, dim)), header[1]);

        let total_mem = self.sys.total_memory().max(1) as f64;
        let num_cpus = self.sys.cpus().len().max(1) as f32;
        let mut procs: Vec<_> = self.sys.processes().values().collect();
        procs.sort_by(|a, b| b.cpu_usage().partial_cmp(&a.cpu_usage()).unwrap_or(std::cmp::Ordering::Equal));

        let mut lines = Vec::with_capacity(8);
        for p in procs.into_iter().take(8) {
            let pid = format!("{:<7}", p.pid().as_u32());
            let name = p.name().to_string_lossy();
            let cpu = format!("{:>5.1}%", p.cpu_usage() / num_cpus);
            let mem = format!("{:>5.1}%", p.memory() as f64 / total_mem * 100.0);
            lines.push((pid, name.into_owned(), cpu, mem));
        }

        let proc_rows = Layout::vertical([Constraint::Length(1); 8]).split(rows[1]);
        for (i, (pid, name, cpu, mem)) in lines.into_iter().enumerate() {
            let cols = Layout::horizontal([Constraint::Length(7), Constraint::Min(0), Constraint::Length(6), Constraint::Length(6)]).split(proc_rows[i]);
            f.render_widget(Paragraph::new(Span::styled(pid, dim)), cols[0]);
            f.render_widget(Paragraph::new(Span::styled(name, bright)), cols[1]);
            f.render_widget(Paragraph::new(Span::styled(cpu, dim)), cols[2]);
            f.render_widget(Paragraph::new(Span::styled(mem, dim)), cols[3]);
        }
    }
}

fn draw_mem_image(picker: &Picker, f: &mut Frame, area: Rect, active_ratio: f64, cached_ratio: f64) {
    let font = picker.font_size();
    let img_w = (area.width as u32 * font.width as u32).max(1);
    let img_h = (area.height as u32 * font.height as u32).max(1);
    let mut img = RgbImage::from_pixel(img_w, img_h, Rgb([0, 0, 0]));

    let step = 6;
    let cols = img_w / step;
    let rows = img_h / step;
    let total = (cols * rows) as usize;
    let active_end = (total as f64 * active_ratio).round() as usize;
    let cached_end = (total as f64 * (active_ratio + cached_ratio)).round() as usize;

    for r in 0..rows {
        for c in 0..cols {
            let mut h = r.wrapping_mul(374761393).wrapping_add(c.wrapping_mul(668265263));
            h = (h ^ (h >> 13)).wrapping_mul(1274126177);
            let idx = ((h ^ (h >> 16)) % total.max(1) as u32) as usize;
            let color = if idx < active_end {
                Rgb([190, 225, 230])
            } else if idx < cached_end {
                Rgb([95, 115, 120])
            } else {
                Rgb([45, 55, 60])
            };

            for dy in 0..2 {
                for dx in 0..2 {
                    img.put_pixel(c * step + dx + 2, r * step + dy + 2, color);
                }
            }
        }
    }

    let mut proto = picker.new_resize_protocol(image::DynamicImage::ImageRgb8(img));
    f.render_stateful_widget(StatefulImage::default(), area, &mut proto);
}
fn draw_cpu_row(f: &mut Frame, area: Rect, label: &str, data: &VecDeque<f64>) -> usize {
    let cols = Layout::horizontal([Constraint::Length(11), Constraint::Min(0)]).split(area);
    let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(Color::Rgb(110, 125, 130));
    let [text_area] = Layout::vertical([Constraint::Length(2)]).flex(Flex::Center).areas(cols[0]);
    let avg = data.back().copied().unwrap_or(0.0);
    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(label, bright)),
            Line::from(Span::styled(format!("Avg. {:.0}%", avg), dim)),
        ]), text_area,
    );
    let values: Vec<u64> = data.iter().map(|&v| v.round() as u64).collect();
    let sparkline = Sparkline::default().data(&values).max(100).style(Style::default().fg(Color::Rgb(170, 210, 215)));
    f.render_widget(sparkline, cols[1]);
    cols[1].width as usize
}
fn divider(f: &mut Frame, area: Rect) {
    if area.width < 2 { return; }
    let line = format!("├{}┤", "─".repeat((area.width - 2) as usize));
    f.render_widget(Paragraph::new(line).style(Style::default().fg(Color::Rgb(110, 125, 130))),area,);
}
fn read_dmi(file: &str, fallback: &str) -> String {
    std::fs::read_to_string(format!("/sys/class/dmi/id/{file}"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.contains("To Be Filled"))
        .unwrap_or_else(|| fallback.into())
}
fn chassis_name() -> String {
    match read_dmi("chassis_type", "").as_str() {
        "3" | "4" | "6" | "7" => "Desktop".into(),
        "8" | "9" | "10" | "14" => "Notebook".into(),
        "11" => "Hand Held".into(),
        "17" | "23" => "Server".into(),
        "30" | "31" | "32" => "Tablet".into(),
        _ => "Unknown".into(),
    }
}
