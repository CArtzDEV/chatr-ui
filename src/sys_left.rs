use ratatui::{layout::{Rect, Alignment, Constraint, Direction, Layout, Flex}, style::{Color, Modifier, Style}, text::{Line, Span}, widgets::Paragraph, Frame};
use tui_big_text::{BigText, PixelSize};
use chrono::Local;
use sysinfo::{Components, Disks, Networks, System};

pub struct SysLeft;

impl SysLeft {
    pub fn new() -> Self { Self }
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        let rows = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Length(1), Constraint::Length(4), // Clock 1
            Constraint::Length(1), Constraint::Length(2), // Status 3
            Constraint::Length(1), Constraint::Length(2), // Model 5
            Constraint::Length(1), Constraint::Length(11), // Usage 7
            Constraint::Length(1), Constraint::Length(3), // Memory 9
            Constraint::Length(1), Constraint::Length(7), // Processes 11
        ]).split(area);

        divider(f, rows[0]);
        self.clock(f, rows[1]);
        divider(f, rows[2]);
        self.status(f, rows[3]);
        divider(f, rows[4]);
        self.model(f, rows[5]);
        divider(f, rows[6]);
        self.usage(f, rows[7]);
        divider(f, rows[8]);
        // self.memory(f, rows[9]);
        // divider(f, rows[10]);
        // self.processes(f, rows[11]);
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
    fn usage(&mut self, f: &mut Frame, area: Rect) {}
    // fn memory(&mut self, f: &mut Frame, area: Rect) {}
    // fn processes(&mut self, f: &mut Frame, area: Rect) {}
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
