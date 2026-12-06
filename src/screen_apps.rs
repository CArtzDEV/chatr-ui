use std::thread;
use swayipc::{Connection, Event, EventType, WindowChange};

pub fn spawn_workspace_manager() {
    thread::spawn(|| {
        let Ok(events) = Connection::new().and_then(|c| c.subscribe([EventType::Window])) else {
            return;
        };
        let Ok(mut cmd) = Connection::new() else { return };

        for event in events.flatten() {
            if let Event::Window(w) = event {
                let app = w
                    .container
                    .app_id
                    .clone()
                    .or_else(|| w.container.window_properties.clone().and_then(|p| p.class))
                    .unwrap_or_else(|| "app".into());

                if app == "chatr-ui" {
                    continue;
                }

                match w.change {
                    WindowChange::New => {
                        let ws = format!("{}:{}", w.container.id, app);
                        let _ = cmd.run_command(format!(
                            "[con_id={}] move container to workspace \"{}\"; workspace \"{}\"",
                            w.container.id, ws, ws
                        ));
                    }
                    WindowChange::Close => {
                        let _ = cmd.run_command("[app_id=\"chatr-ui\"] focus");
                    }
                    _ => {}
                }
            }
        }
    });
}
