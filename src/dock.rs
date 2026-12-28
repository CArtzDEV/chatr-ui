use ratatui::{layout::{Rect, Constraint, Direction, Layout}, Frame};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, Resize, StatefulImage};

pub struct Dock {
    picker: Picker,
    protos: Vec<StatefulProtocol>,
}

impl Dock {
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        Self { picker, protos: Vec::new() }
    }
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        if self.protos.is_empty() && area.width > 0 && area.height > 0 {
            let paths = [
                "assets/dock/button_left.png",
                "assets/dock/button_middle.png",
                "assets/dock/button_middle.png",
                "assets/dock/button_middle.png",
                "assets/dock/button_right.png",
            ];
            for path in paths {
                let rgb_img = image::ImageReader::open(path).expect("Failed to open image").decode().expect("Failed to decode image").to_rgb8();
                let (w, h) = rgb_img.dimensions();
                let mut padded = image::RgbImage::new(w + 4, h + 4);
                image::imageops::overlay(&mut padded, &rgb_img, 2, 2);

                self.protos.push(self.picker.new_resize_protocol(image::DynamicImage::ImageRgb8(padded)));
            }
        }

        if self.protos.len() == 5 {
            let btn_w = area.width / 5;
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(btn_w); 5])
                .split(area);
                
            for (i, proto) in self.protos.iter_mut().enumerate() {
                f.render_stateful_widget(StatefulImage::default().resize(Resize::Fit(Some(image::imageops::FilterType::Triangle))), chunks[i], proto);
            }
        }
    }
}

