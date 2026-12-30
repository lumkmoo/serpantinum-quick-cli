use std::{env, fs, path::Path};

pub type Rgb = [u8; 3];

const BUILT_IN: [u32; 16] = [
    0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
    0x585b70, 0xf37799, 0x89d88b, 0xebd391, 0x74a8fc, 0xf2aede, 0x6bd7ca, 0xffffff,
];

fn rgb(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

pub fn parse(s: &str) -> Option<Rgb> {
    let h = s.strip_prefix('#')?;
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = match h.len() {
        6 => h.into(),
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        _ => return None,
    };
    u32::from_str_radix(&full, 16).ok().map(rgb)
}

pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    [f(0), f(1), f(2)]
}

pub struct Theme {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Option<Rgb>,
    named: [Rgb; 16],
    custom: Vec<Rgb>,
}

impl Theme {
    pub fn new() -> Self {
        Theme { fg: rgb(0xcdd6f4), bg: rgb(0x1e1e2e), cursor: None, named: BUILT_IN.map(rgb), custom: vec![] }
    }

    /// Redraw any colour with the user's colours, keeping its brightness.
    fn toned(&self, c: Rgb) -> Rgb {
        if self.custom.is_empty() {
            return c;
        }
        let light = (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0;
        let vivid = c.iter().max().unwrap() - c.iter().min().unwrap() > 60;
        let top = if self.custom.len() == 3 && vivid { self.custom[2] } else { self.fg };
        mix(self.bg, top, 0.25 + 0.75 * light)
    }

    pub fn color(&self, color: vt100::Color, default: Rgb) -> Rgb {
        match color {
            vt100::Color::Default => default,
            vt100::Color::Rgb(r, g, b) => self.toned([r, g, b]),
            vt100::Color::Idx(i) if i < 16 => self.named[i as usize],
            vt100::Color::Idx(i) if i < 232 => {
                let n = i - 16;
                let v = |x: u8| if x == 0 { 0 } else { 55 + 40 * x };
                self.toned([v(n / 36), v(n / 6 % 6), v(n % 6)])
            }
            vt100::Color::Idx(i) => self.toned([8 + 10 * (i - 232); 3]),
        }
    }

    /// A kitty config file, a palette from the shell, the user's colours, or the built-in one.
    pub fn from_message(msg: &serde_json::Value) -> Self {
        let mut t = Theme::new();
        let get = |v: &serde_json::Value| v.as_str().and_then(parse);
        let list = |key: &str| -> Vec<Rgb> {
            msg[key].as_array().map(|a| a.iter().filter_map(get).collect()).unwrap_or_default()
        };
        let custom = list("custom");
        if !custom.is_empty() {
            if custom.len() == 1 {
                t.fg = custom[0];
                t.bg = mix([0, 0, 0], custom[0], 0.1);
            } else {
                t.bg = custom[0];
                t.fg = custom[1];
            }
            let accent = if custom.len() == 3 { custom[2] } else { t.fg };
            let levels = [0.3, 0.8, 0.7, 0.9, 0.6, 0.75, 0.85, 0.95];
            for i in 0..16 {
                let top = if (1..7).contains(&(i % 8)) { accent } else { t.fg };
                t.named[i] = mix(t.bg, top, f32::min(1.0, levels[i % 8] + 0.1 * (i / 8) as f32));
            }
            t.custom = custom;
        } else if let Some(file) = msg["file"].as_str() {
            t.read_kitty(Path::new(file), 0);
        } else if msg["palette"].is_array() {
            for (slot, c) in t.named.iter_mut().zip(list("palette")) {
                *slot = c;
            }
            t.fg = get(&msg["fg"]).unwrap_or(t.fg);
            t.bg = get(&msg["bg"]).unwrap_or(t.bg);
        }
        t
    }

    fn read_kitty(&mut self, path: &Path, depth: u8) {
        let Ok(text) = fs::read_to_string(path) else { return };
        for line in text.lines() {
            let Some((key, value)) = line.trim().split_once(char::is_whitespace) else { continue };
            let value = value.trim();
            if key == "include" && depth < 3 {
                let home = env::var("HOME").unwrap_or_default();
                let target = value.replace("${HOME}", &home).replace("$HOME", &home).replacen('~', &home, 1);
                let dir = path.parent().unwrap_or(Path::new("."));
                self.read_kitty(&dir.join(target), depth + 1);
            } else if let Some(c) = parse(value) {
                match key {
                    "foreground" => self.fg = c,
                    "background" => self.bg = c,
                    "cursor" => self.cursor = Some(c),
                    _ => {
                        if let Some(i) = key.strip_prefix("color").and_then(|n| n.parse::<usize>().ok()) {
                            if i < 16 {
                                self.named[i] = c;
                            }
                        }
                    }
                }
            }
        }
    }
}
