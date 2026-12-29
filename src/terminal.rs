use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use ratatui::{layout::Rect, style::{Color, Style}, widgets::{Block, Borders}, Frame};
use std::{io::{Read, Write}, sync::{Arc, Mutex}, thread};
use tui_term::{vt100, widget::PseudoTerminal};

pub struct EmbeddedTerminal {
    parser: Arc<Mutex<vt100::Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
}

impl EmbeddedTerminal {
    pub fn new(rows: u16, cols: u16) -> Self {
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .unwrap();

        let mut cmd = CommandBuilder::new("bash");
        cmd.env("TERM", "xterm-256color");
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
                if chunk.windows(6).any(|w| w == b"\x1b]11;?") {
                    let _ = writer_clone.lock().unwrap().write_all(b"\x1b]11;rgb:0000/0000/0000\x07");
                }
                if chunk.windows(3).any(|w| w == b"\x1b[c") || chunk.windows(4).any(|w| w == b"\x1b[0c") {
                    let _ = writer_clone.lock().unwrap().write_all(b"\x1b[?62;c");
                }
                if let Ok(mut p) = parser_clone.lock() {
                    p.process(chunk);
                }
            }
        });

        Self { parser, writer, master: pair.master }
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    pub fn draw(&mut self, f: &mut Frame, area: Rect, focused: bool) {
        let rows = area.height.saturating_sub(2).max(1);
        let cols = area.width.saturating_sub(2).max(1);

        if let Ok(mut p) = self.parser.lock() {
            if p.screen().size() != (rows, cols) {
                p.screen_mut().set_size(rows, cols);
                let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
            }
            let border_color = if focused {
                Color::Rgb(148, 244, 245)
            } else {
                Color::Rgb(80, 80, 80)
            };
            let widget = PseudoTerminal::new(p.screen())
                .block(
                    Block::default()
                        .borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM)
                        .border_style(Style::default().fg(border_color))
                );
            f.render_widget(widget, area);
        }
    }
}
