use crossterm::{event::{self, Event, KeyCode, KeyModifiers}, execute, terminal::{enable_raw_mode, EnterAlternateScreen}};
use ratatui::{backend::CrosstermBackend, style::{Color, Style}, widgets::Block, layout::{Constraint, Direction, Layout}, Terminal};
use std::{io, time::Duration};

mod screen_apps;
mod terminal;
mod dock;
mod sys_left;
mod sys_right;

#[allow(unreachable_code)]
fn main() -> io::Result<()> {
    launch_chatr_ui()?;

    let mut dock = dock::Dock::new();
    let mut sys_left = sys_left::SysLeft::new();
    let mut sys_right = sys_right::SysRight::new();

    enable_raw_mode()?;
    
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    print!("\x1b]11;#000000\x07");
    let mut app = Terminal::new(CrosstermBackend::new(stdout))?;
    let mut term = terminal::EmbeddedTerminal::new(24, 80);
    screen_apps::spawn_workspace_manager();

    let mut terminal_focused = true; 
    
    loop {
        app.draw(|f| {
            f.render_widget( Block::default().style(Style::default().bg(Color::Rgb(0, 0, 0))), f.area(), );
            let interface = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Percentage(35),Constraint::Percentage(65)]).split(f.area());
                let menu = Layout::default().direction(Direction::Vertical).constraints([Constraint::Length(3), Constraint::Min(0)]).split(interface[0]);
                    dock.draw(f, menu[0], !terminal_focused);
                    let systems = Layout::default().direction(Direction::Horizontal).constraints([Constraint::Percentage(50), Constraint::Percentage(50)]).split(menu[1]);
                        sys_left.draw(f, systems[0]);
                        sys_right.draw(f, systems[1]);
                term.draw(f, interface[1], terminal_focused);
        })?;
        keybinds(&mut term, &mut dock, &mut terminal_focused)?;
    }

    Ok(())
}

fn keybinds(term: &mut terminal::EmbeddedTerminal, dock: &mut dock::Dock, terminal_focused: &mut bool) -> io::Result<()> {
    if event::poll(Duration::from_millis(16))? {
        if let Event::Key(key) = event::read()? {
            if key.kind == crossterm::event::KeyEventKind::Release { return Ok(()); }
            if key.code == KeyCode::F(1) { *terminal_focused = !*terminal_focused; }
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                if let KeyCode::Char(c) = key.code {
                    let byte = (c.to_ascii_lowercase() as u8).wrapping_sub(b'a' - 1);
                    term.send_bytes(&[byte]);
                    return Ok(());
                }
            }
            if *terminal_focused {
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
            } else {
                match key.code {
                    KeyCode::Right => dock.scroll_right(), 
                    KeyCode::Left => dock.scroll_left(),
                    KeyCode::Enter => dock.launch_selected(),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
fn launch_chatr_ui() -> io::Result<()> {
    let exe = std::env::current_exe()?;

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let icon_dir = format!("{home}/.icons/invisible");
    let _ = std::fs::create_dir_all(format!("{icon_dir}/cursors"));
    let _ = std::fs::write(format!("{icon_dir}/index.theme"), "[Icon Theme]\nName=invisible\n");

    const BLANK_CURSOR: [u8; 68] = [
        0x58, 0x63, 0x75, 0x72, // "Xcur"
        0x10, 0x00, 0x00, 0x00, // header size = 16
        0x00, 0x00, 0x01, 0x00, // version 1.0
        0x01, 0x00, 0x00, 0x00, // 1 TOC entry
        0x02, 0x00, 0xfd, 0xff, // type = image (0xfffd0002)
        0x01, 0x00, 0x00, 0x00, // subtype = 1px
        0x1c, 0x00, 0x00, 0x00, // position = 28
        0x24, 0x00, 0x00, 0x00, // chunk header = 36
        0x02, 0x00, 0xfd, 0xff, // type = image
        0x01, 0x00, 0x00, 0x00, // subtype = 1px
        0x01, 0x00, 0x00, 0x00, // chunk version = 1
        0x01, 0x00, 0x00, 0x00, // width = 1
        0x01, 0x00, 0x00, 0x00, // height = 1
        0x00, 0x00, 0x00, 0x00, // xhot = 0
        0x00, 0x00, 0x00, 0x00, // yhot = 0
        0x00, 0x00, 0x00, 0x00, // delay = 0
        0x00, 0x00, 0x00, 0x00, // 1x1 transparent ARGB pixel
    ];

    for name in ["xterm", "text", "left_ptr", "default", "pointer"] {
        let _ = std::fs::write(format!("{icon_dir}/cursors/{name}"), BLANK_CURSOR);
    }

    if std::env::var("WAYLAND_DISPLAY").is_err() && std::env::var("DISPLAY").is_err() {
        std::process::Command::new("sway")
            .args(["-c", "/etc/chatr-ui/sway.conf"])
            .spawn()?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        let uid = std::fs::metadata("/proc/self")
            .map(|m| std::os::unix::fs::MetadataExt::uid(&m))
            .unwrap_or(1000);
        unsafe {
            std::env::set_var("WAYLAND_DISPLAY", "wayland-1");
            if let Ok(entries) = std::fs::read_dir(format!("/run/user/{uid}")) {
                if let Some(sock) = entries.flatten()
                    .map(|e| e.path())
                    .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("sway-ipc.")))
                {
                    std::env::set_var("SWAYSOCK", sock);
                }
            }
        }
    }


    if std::env::var("CHATR_IN_FOOT").is_err() {
        let status = std::process::Command::new("foot")
            .env("CHATR_IN_FOOT", "1")
            .env("XCURSOR_PATH", format!("{home}/.icons:/usr/share/icons"))
            .env("XCURSOR_THEME", "invisible")
            .args([
                "--app-id=chatr-ui",
                "-o", "main.font=IBM Plex Mono:size=9",
                "-o", "mouse-bindings.font-increase=none",
                "-o", "mouse-bindings.font-decrease=none",
                "-o", "mouse-bindings.select-begin=none",
                "-o", "mouse-bindings.select-begin-block=none",
                "-o", "mouse-bindings.select-word=none",
                "-o", "mouse-bindings.select-word-whitespace=none",
                "-o", "mouse-bindings.select-row=none",
                "-e",
            ])
            .arg(&exe)
            .status()?;
        std::process::exit(status.code().unwrap_or(0));
    }

    Ok(())
}