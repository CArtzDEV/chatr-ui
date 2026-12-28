use crossterm::{event::{self, Event, KeyCode, KeyModifiers}, execute, terminal::{enable_raw_mode, EnterAlternateScreen}};
use ratatui::{backend::CrosstermBackend, style::{Color, Style}, widgets::Block, layout::{Constraint, Direction, Layout}, Frame, Terminal};
use std::{io, time::Duration};

mod screen_apps;
mod terminal;
mod dock;

#[allow(unreachable_code)]
fn main() -> io::Result<()> {
    let mut dock = dock::Dock::new();
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    print!("\x1b]11;#000000\x07");
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let mut term = terminal::EmbeddedTerminal::new(24, 80);

    screen_apps::spawn_workspace_manager();

    loop {
        terminal.draw(|f| {
            draw(f, &mut term, &mut dock);
        })?;

        if event::poll(Duration::from_millis(16))? {
            if let Event::Key(key) = event::read()? {
                if key.modifiers.contains(KeyModifiers::CONTROL) {
                    if let KeyCode::Char(c) = key.code {
                        let byte = (c.to_ascii_lowercase() as u8).wrapping_sub(b'a' - 1);
                        term.send_bytes(&[byte]);
                        continue;
                    }
                }
                match key.code {
                    KeyCode::Char(c) => term.send_bytes(c.to_string().as_bytes()),
                    KeyCode::Enter => term.send_bytes(b"\r"),
                    KeyCode::Backspace => term.send_bytes(&[0x7f]),
                    KeyCode::Tab => term.send_bytes(b"\t"),
                    KeyCode::Esc => term.send_bytes(&[0x1b]),
                    KeyCode::Up => term.send_bytes(b"\x1b[A"),
                    KeyCode::Down => term.send_bytes(b"\x1b[B"),
                    KeyCode::Right => term.send_bytes(b"\x1b[C"),
                    KeyCode::Left => term.send_bytes(b"\x1b[D"),
                    _ => {}
                }
            }
        }
    }

    Ok(())
}

pub fn draw(f: &mut Frame, term: &mut terminal::EmbeddedTerminal, dock: &mut dock::Dock) {
    f.render_widget(
        Block::default().style(Style::default().bg(Color::Rgb(0, 0, 0))),
        f.area(),
    );

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(35),
            Constraint::Percentage(65),
        ])
        .split(f.area());

    let left_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(0),
        ])
        .split(cols[0]);

    term.draw(f, cols[1]);
    dock.draw(f, left_rows[0]);
}

