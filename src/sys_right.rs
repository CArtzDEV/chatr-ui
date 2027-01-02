use ratatui::{layout::{Rect, Constraint, Direction, Layout, Flex}, text::{Line, Span}, style::{Color, Modifier, Style}, widgets::Paragraph, Frame};
use std::net::IpAddr;
use std::time::{Duration, Instant};
use sysinfo::Networks;
use image::{Rgb, RgbImage};
use ratatui_image::{picker::Picker, StatefulImage};
use std::sync::{Arc, Mutex};
use std::collections::VecDeque;

#[derive(Clone, Default)]
struct GeoState {
    endpoint: Option<(f64, f64)>,
    iss: Option<(f64, f64)>,
}

pub struct SysRight {
    picker: Picker, spin: f64, geo: Arc<Mutex<GeoState>>, boundaries: country_boundaries::CountryBoundaries, networks: Networks,
    last_refresh: Instant, iface_name: String, ipv4: String, ping_ms: String,
    rx_hist: VecDeque<f64>, tx_hist: VecDeque<f64>, rx_rate: f64, tx_rate: f64, total_rx: u64, total_tx: u64,
}

impl SysRight {
    pub fn new() -> Self {
        let mut networks = Networks::new_with_refreshed_list().unwrap();
        let (iface_name, ipv4, ping_ms) = refresh_net(&mut networks);
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        let geo = Arc::new(Mutex::new(GeoState::default()));
        let boundaries = country_boundaries::CountryBoundaries::from_reader(country_boundaries::BOUNDARIES_ODBL_360X180,).unwrap();

        spawn_geo_worker(Arc::clone(&geo));
        Self {
            picker, spin: 0.0, geo, boundaries, networks,
            last_refresh: Instant::now(), iface_name, ipv4, ping_ms,
            rx_hist: VecDeque::new(), tx_hist: VecDeque::new(), rx_rate: 0.0, tx_rate: 0.0, total_rx: 0, total_tx: 0,
        }
    }
    
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        if self.last_refresh.elapsed() >= Duration::from_millis(500) {
            self.networks.refresh(true);
            let (mut rx_bytes, mut tx_bytes, mut tot_rx, mut tot_tx) = (0u64, 0u64, 0u64, 0u64);
            for (name, data) in self.networks.iter() {
                if name == "lo" { continue; }
                rx_bytes += data.received();
                tx_bytes += data.transmitted();
                tot_rx += data.total_received();
                tot_tx += data.total_transmitted();
            }
            self.rx_rate = rx_bytes as f64 / 1_048_576.0; // MB/s
            self.tx_rate = tx_bytes as f64 / 1_048_576.0;
            self.total_rx = tot_rx;
            self.total_tx = tot_tx;
            if self.rx_hist.len() >= 60 { self.rx_hist.pop_front(); }
            if self.tx_hist.len() >= 60 { self.tx_hist.pop_front(); }
            self.rx_hist.push_back(self.rx_rate);
            self.tx_hist.push_back(self.tx_rate);

            let (iface, ipv4, ping) = refresh_net(&mut self.networks);
            self.iface_name = iface;
            self.ipv4 = ipv4;
            self.ping_ms = ping;
            self.last_refresh = Instant::now();
        }

        let padded = Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).split(area)[1];
        let rows = Layout::default().direction(Direction::Vertical).constraints([
            Constraint::Length(1), Constraint::Length(3), // Status 1
            Constraint::Length(1), Constraint::Length(21), // Globe 3
            Constraint::Length(1), Constraint::Length(14), // Traffic 5
        ]).split(padded);

        divider(f, rows[0]); self.network_status(f, rows[1]);
        divider(f, rows[2]); self.world_view(f, rows[3]);
        divider(f, rows[4]); self.network_traffic(f, rows[5]);
    }

    fn network_status(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(2),
        ]).split(padded);
        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let iface_txt = format!("Interface: {}", self.iface_name);
        let header = Layout::horizontal([Constraint::Min(0), Constraint::Length(iface_txt.len() as u16)]).split(rows[0]);
        f.render_widget(Paragraph::new(Span::styled("NETWORK STATUS", bright)), header[0]);
        f.render_widget(Paragraph::new(Span::styled(iface_txt, dim)), header[1]);

        let online = self.ipv4 != "--.--.--.--";
        let items = [
            ("STATE", if online { "ONLINE" } else { "OFFLINE" }),
            ("IPv4", self.ipv4.as_str()),
            ("PING", self.ping_ms.as_str()),
        ];
        let constraints: Vec<Constraint> = items.iter().map(|(top, bot)| Constraint::Length(top.len().max(bot.len()) as u16)).collect();
        let cols = Layout::horizontal(constraints).flex(Flex::SpaceBetween).split(rows[1]);
        for (i, (top, bot)) in items.into_iter().enumerate() {
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(Span::styled(top, dim)),
                    Line::from(Span::styled(bot, bright)),
                ]), cols[i],
            );
        }
    }
    fn world_view(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),    
        ]).split(padded);

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let r0 = Layout::horizontal([Constraint::Min(0), Constraint::Length(18)]).split(rows[0]);
        f.render_widget(Paragraph::new(Span::styled("WORLD VIEW", bright)), r0[0]);
        f.render_widget(Paragraph::new(Span::styled("GLOBAL NETWORK MAP", dim)), r0[1]);

        let (endpoint, iss) = self.geo.lock().map(|g| (g.endpoint, g.iss)).unwrap_or((None, None));
        let lat_lon_str = match endpoint { Some((lat, lon)) => format!("{:.4}, {:.4}", lat, lon), None => "UNKNOWN".into() };
        let r1 = Layout::horizontal([Constraint::Min(0), Constraint::Length(lat_lon_str.len() as u16)]).split(rows[1]);
        f.render_widget(Paragraph::new(Span::styled("ENDPOINT LAT/LON", dim)), r1[0]);
        f.render_widget(Paragraph::new(Span::styled(lat_lon_str, bright)), r1[1]);

        let iss_str = match iss {
            Some((lat, lon)) => format!("{:.4}, {:.4}", lat, lon),
            None => "TRACKING...".into(),
        };
        let r2 = Layout::horizontal([Constraint::Min(0), Constraint::Length(iss_str.len() as u16)]).split(rows[2]);
        f.render_widget(Paragraph::new(Span::styled("ISS ORBIT LAT/LON", dim)), r2[0]);
        f.render_widget(Paragraph::new(Span::styled(iss_str, bright)), r2[1]);

        self.spin += 0.03;
        draw_globe(&self.picker, &self.boundaries, f, rows[3], self.spin, endpoint, iss);
    }
    fn network_traffic(&mut self, f: &mut Frame, area: Rect) {
        let padded = Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).split(area)[1];
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ]).split(padded);

        let bright = Style::default().fg(Color::Rgb(190, 225, 230)).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::Rgb(110, 125, 130));

        let r0_right = format!("UP {:.2} DOWN {:.2}", self.tx_rate, self.rx_rate);
        let r0 = Layout::horizontal([Constraint::Min(0), Constraint::Length(r0_right.len() as u16)]).split(rows[0]);
        f.render_widget(Paragraph::new(Span::styled("NETWORK TRAFFIC", bright)), r0[0]);
        f.render_widget(Paragraph::new(Span::styled(r0_right, dim)), r0[1]);

        let r1_right = format!("{} OUT, {} IN", fmt_bytes(self.total_tx), fmt_bytes(self.total_rx));
        let r1 = Layout::horizontal([Constraint::Min(0), Constraint::Length(r1_right.len() as u16)]).split(rows[1]);
        f.render_widget(Paragraph::new(Span::styled("TOTAL", dim)), r1[0]);
        f.render_widget(Paragraph::new(Span::styled(r1_right, dim)), r1[1]);

        draw_traffic_graph(&self.picker, f, rows[2], &self.tx_hist, &self.rx_hist);
    }
}

fn refresh_net(networks: &mut Networks) -> (String, String, String) {
    networks.refresh(true);
    let mut iface = "lo".to_string();
    let mut ipv4 = "--.--.--.--".to_string();
    for (name, data) in networks.iter() {
        if name == "lo" { continue; }
        if let Some(ip) = data.ip_networks().iter().find(|n| matches!(n.addr, IpAddr::V4(_))) {
            iface = name.to_string_lossy().into_owned();
            ipv4 = ip.addr.to_string();
            break;
        }
    }
    let start = Instant::now();
    let ping = match std::net::TcpStream::connect_timeout(
        &"1.1.1.1:53".parse().unwrap(),
        Duration::from_millis(300),
    ) {
        Ok(_) => format!("{}ms", start.elapsed().as_millis()),
        Err(_) => "--".into(),
    };
    (iface, ipv4, ping)
}
fn divider(f: &mut Frame, area: Rect) {
    if area.width < 2 { return; }
    let line = format!("├{}┤", "─".repeat((area.width - 2) as usize));
    f.render_widget(Paragraph::new(line).style(Style::default().fg(Color::Rgb(110, 125, 130))),area,);
}

fn draw_globe(picker: &Picker, boundaries: &country_boundaries::CountryBoundaries, f: &mut Frame, area: Rect, spin: f64, endpoint: Option<(f64, f64)>, iss: Option<(f64, f64)>) {
    let font = picker.font_size();
    let img_w = (area.width as u32 * font.width as u32).max(1);
    let img_h = (area.height as u32 * font.height as u32).max(1);
    let mut img = RgbImage::from_pixel(img_w, img_h, Rgb([0, 0, 0]));

    let cx = img_w as f64 / 2.0;
    let cy = img_h as f64 / 2.0;
    let radius = (img_w.min(img_h) as f64 * 0.43).max(1.0);

    let mut lat_deg: f64 = 87.5;
    while lat_deg >= -87.5 {
        let lat = lat_deg.to_radians();
        let mut lon_deg = -180.0;
        while lon_deg < 180.0 {
            let land = is_land(boundaries, lat_deg, lon_deg);
            let ocean_grid = !land
                && (lat_deg.rem_euclid(10.0) == 0.0)
                && (lon_deg.rem_euclid(10.0) == 0.0);

            if land || ocean_grid {
                let lon = lon_deg.to_radians() + spin;
                let x = lat.cos() * lon.sin();
                let y = -lat.sin();
                let z = lat.cos() * lon.cos();

                if z > 0.0 {
                    let px = (cx + x * radius) as i32;
                    let py = (cy + y * radius) as i32;

                    if land {
                        let shade = (0.20 + 0.80 * z).clamp(0.0, 1.0);
                        let color = Rgb([
                            (190.0 * shade) as u8,
                            (225.0 * shade) as u8,
                            (230.0 * shade) as u8,
                        ]);
                        put_dot(&mut img, px, py, 2, color);
                    } else {
                        let shade = (0.12 + 0.25 * z).clamp(0.0, 1.0);
                        let color = Rgb([
                            (110.0 * shade) as u8,
                            (125.0 * shade) as u8,
                            (130.0 * shade) as u8,
                        ]);
                        put_dot(&mut img, px, py, 1, color);
                    }
                }
            }
            lon_deg += 2.5;
        }
        lat_deg -= 2.5;
    }
    if let Some((elat, elon)) = endpoint {
        let lat = elat.to_radians();
        let lon = elon.to_radians() + spin;
        let x = lat.cos() * lon.sin();
        let y = -lat.sin();
        let z = lat.cos() * lon.cos();
        if z > 0.0 {
            let epx = (cx + x * radius) as i32;
            let epy = (cy + y * radius) as i32;
            put_dot(&mut img, epx - 1, epy - 1, 6, Rgb([190, 225, 230]));
        }
    }

    let (sat_lat, sat_lon) = match iss {
        Some((ilat, ilon)) => (ilat.to_radians(), ilon.to_radians() + spin),
        None => ((spin * 0.6).sin() * 0.45, spin * 1.4),
    };
    let sx = sat_lat.cos() * sat_lon.sin();
    let sy = -sat_lat.sin();
    let sz = sat_lat.cos() * sat_lon.cos();
    if sz > -0.2 {
        let spx = (cx + sx * radius * 1.18) as i32;
        let spy = (cy + sy * radius * 1.18) as i32;
        put_dot(&mut img, spx, spy, 3, Rgb([190, 225, 230]));
        put_dot(&mut img, spx + 3, spy + 5, 3, Rgb([190, 225, 230]));
        put_dot(&mut img, spx - 5, spy + 3, 3, Rgb([190, 225, 230]));
        put_dot(&mut img, spx + 5, spy - 3, 3, Rgb([190, 225, 230]));
        put_dot(&mut img, spx - 3, spy - 5, 3, Rgb([190, 225, 230]));
    }

    let mut proto = picker.new_resize_protocol(image::DynamicImage::ImageRgb8(img));
    f.render_stateful_widget(StatefulImage::default(), area, &mut proto);
}
fn is_land(b: &country_boundaries::CountryBoundaries, lat: f64, lon: f64) -> bool {
    country_boundaries::LatLon::new(lat, lon).map(|p| !b.ids(p).is_empty()).unwrap_or(false)
}
fn put_dot(img: &mut RgbImage, px: i32, py: i32, size: i32, color: Rgb<u8>) {
    for dy in 0..size {
        for dx in 0..size {
            let x = px + dx;
            let y = py + dy;
            if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
                img.put_pixel(x as u32, y as u32, color);
            }
        }
    }
}
fn spawn_geo_worker(geo: Arc<Mutex<GeoState>>) {
    std::thread::spawn(move || {
        if let Ok(out) = std::process::Command::new("curl").args(["-s", "--max-time", "4", "https://ipinfo.io/loc"]).output(){
            let text = String::from_utf8_lossy(&out.stdout);
            let mut parts = text.trim().split(',');
            if let (Some(lat), Some(lon)) = (parts.next().and_then(|s| s.parse::<f64>().ok()),parts.next().and_then(|s| s.parse::<f64>().ok())) {
                if let Ok(mut g) = geo.lock() {
                    g.endpoint = Some((lat, lon));
                }
            }
        }
        loop {
            if let Ok(out) = std::process::Command::new("curl").args(["-s", "--max-time", "4", "https://api.wheretheiss.at/v1/satellites/25544"]).output() {
                let json = String::from_utf8_lossy(&out.stdout);
                if let (Some(lat), Some(lon)) = (extract_json_f64(&json, "\"latitude\":"), extract_json_f64(&json, "\"longitude\":")) {
                    if let Ok(mut g) = geo.lock() {
                        g.iss = Some((lat, lon));
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}
fn extract_json_f64(json: &str, key: &str) -> Option<f64> {
    let start = json.find(key)? + key.len();
    let rest = json[start..].trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-').unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

fn draw_traffic_graph(picker: &Picker, f: &mut Frame, area: Rect, tx: &VecDeque<f64>, rx: &VecDeque<f64>) {
    let font = picker.font_size();
    let w = (area.width as u32 * font.width as u32).max(1);
    let h = (area.height as u32 * font.height as u32).max(1);
    let mut img = RgbImage::from_pixel(w, h, Rgb([0, 0, 0]));
    let mid_y = h as i32 / 2;
    let grid_col = Rgb([45, 55, 60]);
    let line_col = Rgb([190, 225, 230]);
    for x in 0..w {
        img.put_pixel(x, 0, grid_col);
        img.put_pixel(x, mid_y as u32, grid_col);
        img.put_pixel(x, h - 1, grid_col);
    }
    for i in 1..4 {
        let gx = w * i / 4;
        for y in 0..h { img.put_pixel(gx, y, grid_col); }
    }
    let peak = tx.iter().chain(rx.iter()).copied().fold(0.10_f64, f64::max);
    let half_h = (mid_y - 2).max(1) as f64;
    let n = tx.len().max(2);
    for i in 1..tx.len() {
        let x0 = ((i - 1) as f64 / (n - 1) as f64 * (w - 1) as f64) as i32;
        let x1 = (i as f64 / (n - 1) as f64 * (w - 1) as f64) as i32;

        let ty0 = mid_y - ((tx[i - 1] / peak).clamp(0.0, 1.0) * half_h) as i32;
        let ty1 = mid_y - ((tx[i] / peak).clamp(0.0, 1.0) * half_h) as i32;
        draw_seg(&mut img, x0, ty0, x1, ty1, line_col);

        let ry0 = mid_y + ((rx[i - 1] / peak).clamp(0.0, 1.0) * half_h) as i32;
        let ry1 = mid_y + ((rx[i] / peak).clamp(0.0, 1.0) * half_h) as i32;
        draw_seg(&mut img, x0, ry0, x1, ry1, line_col);
    }
    draw_scale_labels(&mut img, peak);
    let mut proto = picker.new_resize_protocol(image::DynamicImage::ImageRgb8(img));
    f.render_stateful_widget(StatefulImage::default(), area, &mut proto);
}
fn fmt_bytes(b: u64) -> String {
    const GB: f64 = 1_073_741_824.0;
    const MB: f64 = 1_048_576.0;
    if b as f64 >= GB { format!("{:.1} GB", b as f64 / GB) } else { format!("{:.0} MB", b as f64 / MB) }
}
fn draw_seg(img: &mut RgbImage, x0: i32, y0: i32, x1: i32, y1: i32, col: Rgb<u8>) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for s in 0..=steps {
        let x = x0 + (x1 - x0) * s / steps;
        let y = y0 + (y1 - y0) * s / steps;
        put_dot(img, x, y, 2, col);
    }
}
fn draw_scale_labels(img: &mut RgbImage, peak: f64) {
    let col = Rgb([130, 150, 155]);
    let top_txt = format!("{:.2}", peak);
    let mid_txt = "0.00";
    let bot_txt = format!("-{:.2}", peak);
    let w = img.width() as i32;
    let h = img.height() as i32;
    draw_mini_str(img, w - (top_txt.len() as i32 * 5) - 3, 3, &top_txt, col);
    draw_mini_str(img, w - (mid_txt.len() as i32 * 5) - 3, (h / 2) - 8, mid_txt, col);
    draw_mini_str(img, w - (bot_txt.len() as i32 * 5) - 3, h - 9, &bot_txt, col);
}
fn draw_mini_str(img: &mut RgbImage, mut x: i32, y: i32, s: &str, col: Rgb<u8>) {
    const GLYPHS: [(char, [u8; 6]); 12] = [
        ('0', [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110]),
        ('1', [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0111]),
        ('2', [0b0110, 0b1001, 0b0001, 0b0010, 0b0100, 0b1111]),
        ('3', [0b1110, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110]),
        ('4', [0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001]),
        ('5', [0b1111, 0b1000, 0b1110, 0b0001, 0b0001, 0b1110]),
        ('6', [0b0110, 0b1000, 0b1110, 0b1001, 0b1001, 0b0110]),
        ('7', [0b1111, 0b0001, 0b0010, 0b0100, 0b0100, 0b0100]),
        ('8', [0b0110, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110]),
        ('9', [0b0110, 0b1001, 0b0111, 0b0001, 0b0001, 0b0110]),
        ('.', [0b0000, 0b0000, 0b0000, 0b0000, 0b0110, 0b0110]),
        ('-', [0b0000, 0b0000, 0b0111, 0b0000, 0b0000, 0b0000]),
    ];
    for ch in s.chars() {
        if let Some((_, rows)) = GLYPHS.iter().find(|(c, _)| *c == ch) {
            for (dy, bits) in rows.iter().enumerate() {
                for dx in 0..4 {
                    if (bits >> (3 - dx)) & 1 == 1 {
                        put_dot(img, x + dx, y + dy as i32, 1, col);
                    }
                }
            }
        }
        x += 5;
    }
}
