use ratatui::{layout::{Rect, Layout, Constraint}, text::{Line, Span}, style::{Color, Modifier, Style}, widgets::Paragraph, Frame};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::{io::{Read, Write}, sync::{Arc, Mutex}, thread};
use tui_term::vt100;
use ratatui_image::picker::Picker;

pub struct EmbeddedTerminal {
    picker: Picker,
    parser: Arc<Mutex<vt100::Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
}

impl EmbeddedTerminal {
    pub fn new(rows: u16, cols: u16) -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        
        let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).unwrap();
        let mut cmd = CommandBuilder::new("bash");
        cmd.env("TERM", "xterm-256color");
        cmd.args(["-c", r#"while true; do bash --rcfile <(echo '[ -f ~/.bashrc ] && source ~/.bashrc; set -o ignoreeof; enable -n exit logout; PS1="\[\e[7;1;38;2;148;244;245m\] \u@NODE \[\e[0;38;2;110;125;130m\]::\[\e[1;38;2;190;225;230m\] \w \[\e[1;38;2;148;244;245m\]»\[\e[0m\] "'); done"#]);
        let _child = pair.slave.spawn_command(cmd).unwrap();

        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let writer_clone = Arc::clone(&writer);
        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 0)));
        let parser_clone = Arc::clone(&parser);

        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 { break; }
                let chunk = &buf[..n];
                if chunk.windows(6).any(|w| w == b"\x1b]11;?") { let _ = writer_clone.lock().unwrap().write_all(b"\x1b]11;rgb:0000/0000/0000\x07"); }
                if chunk.windows(3).any(|w| w == b"\x1b[c") || chunk.windows(4).any(|w| w == b"\x1b[0c") { let _ = writer_clone.lock().unwrap().write_all(b"\x1b[?62;c"); }
                if let Ok(mut p) = parser_clone.lock() { p.process(chunk); }
            }
        });

        Self { picker, parser, writer, master: pair.master }
    }


    pub fn draw(&mut self, f: &mut Frame, area: Rect, focused: bool) {
        let border_color = if focused { Color::Rgb(148, 244, 245) } else { Color::Rgb(80, 80, 80) };
        draw_chamfer_border(&self.picker, f, area, border_color);
        let inner = Rect {
            x: area.x + 1,
            y: area.y,
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };

        let padded = Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).split(inner)[1];
        let sections = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(padded);

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));
        let hdr = Layout::horizontal([Constraint::Min(0), Constraint::Length(11)]).split(sections[0]);
        f.render_widget(Paragraph::new(Span::styled("TERMINAL", bright)), hdr[0]);
        f.render_widget(Paragraph::new(Span::styled("PTY // BASH", dim)), hdr[1]);

        let rows = sections[1].height.max(1);
        let cols = sections[1].width.max(1);
        if let Ok(mut p) = self.parser.lock() {
            if p.screen().size() != (rows, cols) {
                p.screen_mut().set_size(rows, cols);
                let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
            }
            render_terminal(f, sections[1], p.screen(), rows, cols, focused);
        }
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }
}

fn draw_chamfer_border(picker: &Picker, f: &mut Frame, area: Rect, color: Color) {
    if area.width < 4 || area.height < 2 { return; }
    let buf = f.buffer_mut();
    let style = Style::default().fg(color);
    let (x0, x1, y1) = (area.x, area.right() - 1, area.bottom().saturating_sub(2));

    for y in area.y..y1 {
        buf[(x0, y)].set_symbol("│").set_style(style);
        buf[(x1, y)].set_style(style).set_symbol("│");
    }

    let font = picker.font_size();
    let cw = font.width as i32;
    let ch = font.height as i32;
    let w = (area.width as u32 * font.width as u32).max(1);
    let h = (font.height as u32).max(1);
    let mut img = image::RgbImage::new(w, h);
    let rgb = match color { Color::Rgb(r, g, b) => image::Rgb([r, g, b]), _ => image::Rgb([148, 244, 245]) };

    let lx = cw / 2;
    let rx = w as i32 - 1 - (cw / 2);
    let mid_y = ch / 2;
    for i in 0..=mid_y {
        img.put_pixel((lx + i) as u32, i as u32, rgb);
    }
    for x in (lx + mid_y)..=rx {
        img.put_pixel(x as u32, mid_y as u32, rgb);
    }
    for y in 0..=mid_y {
        img.put_pixel(rx as u32, y as u32, rgb);
    }

    let bottom_row = Rect { x: area.x, y: y1, width: area.width, height: 1 };
    let mut proto = picker.new_resize_protocol(image::DynamicImage::ImageRgb8(img));
    f.render_stateful_widget(ratatui_image::StatefulImage::default(), bottom_row, &mut proto);
}
fn render_terminal(f: &mut Frame, area: Rect, screen: &vt100::Screen, rows: u16, cols: u16, focused: bool) {
    let (cur_r, cur_c) = screen.cursor_position();
    let mut lines = Vec::with_capacity(rows as usize);
    for r in 0..rows {
        let mut spans = Vec::with_capacity(cols as usize);
        for c in 0..cols {
            let Some(cell) = screen.cell(r, c) else { continue };
            if cell.is_wide_continuation() { continue; }
            let is_cursor = focused && !screen.hide_cursor() && r == cur_r && c == cur_c;
            let is_inv = cell.inverse() || is_cursor;
            let is_bright = cell.bold() || matches!(cell.fgcolor(),vt100::Color::Idx(7..=15) | vt100::Color::Rgb(_, _, _));
            let fg = if is_inv {Color::Black} else if is_bright || matches!(cell.fgcolor(), vt100::Color::Default) {Color::Rgb(190, 225, 230)} else {Color::Rgb(110, 125, 130)};
            let bg = if is_inv { Color::Rgb(190, 225, 230) } else { Color::Reset };
            let mut style = Style::default().fg(fg).bg(bg);
            if cell.bold() { style = style.add_modifier(Modifier::BOLD); }
            if cell.italic() { style = style.add_modifier(Modifier::ITALIC); }
            if cell.underline() { style = style.add_modifier(Modifier::UNDERLINED); }
            let ch = if cell.has_contents() { cell.contents() } else { " " };
            spans.push(Span::styled(ch, style));
        }
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), area);
}