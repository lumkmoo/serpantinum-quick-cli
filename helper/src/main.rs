//! Terminal emulator behind the tab: a pty in, rows of positioned text out (JSON lines).
mod blocks;
mod colors;
mod prompt;
mod repeat;

use colors::{hex, Theme};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::ffi::CString;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{env, fs};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(name.into()).filter(|p: &PathBuf| p.is_file());
    }
    env::split_paths(&env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

fn kitty_files() -> Vec<String> {
    // kitty's own order: KITTY_CONFIG_DIRECTORY, then XDG_CONFIG_HOME, then ~/.config
    let var = |name: &str| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = var("KITTY_CONFIG_DIRECTORY").unwrap_or_else(|| {
        var("XDG_CONFIG_HOME")
            .unwrap_or_else(|| var("HOME").unwrap_or_default().join(".config"))
            .join("kitty")
    });
    let mut found = vec![];
    for dir in [base.clone(), base.join("themes")] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "conf") {
                found.push(path.to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

fn set_winsize(fd: i32, cols: u16, rows: u16) {
    let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &size) };
}

/// Writes what the pty has room for and keeps the rest for later. Blocking here would
/// deadlock: the shell stops reading its input until we have read its output.
fn write_some(fd: i32, queue: &mut Vec<u8>) {
    let mut done = 0;
    while done < queue.len() {
        let rest = &queue[done..];
        let n = unsafe { libc::write(fd, rest.as_ptr().cast(), rest.len()) };
        if n > 0 {
            done += n as usize;
        } else if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        } else {
            break; // full; poll tells us when there is room
        }
    }
    queue.drain(..done);
}

fn spawn(shell: &str, settings: &Value, rc_dir: &std::path::Path) -> (libc::pid_t, i32) {
    let (path, args) = prompt::command(shell, settings, rc_dir);
    env::set_var("TERM", "xterm-256color");
    env::set_var("COLORTERM", "truecolor");
    env::set_var("SHELL", &path);
    if let Ok(home) = env::var("HOME") {
        let _ = env::set_current_dir(home);
    }
    let program = CString::new(path.to_string_lossy().as_bytes()).unwrap();
    let args: Vec<CString> = args.iter().filter_map(|a| CString::new(a.as_str()).ok()).collect();
    let mut argv = vec![program.as_ptr()];
    argv.extend(args.iter().map(|a| a.as_ptr()));
    argv.push(std::ptr::null());
    let size = libc::winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 };
    let mut fd = 0;
    let pid = unsafe { libc::forkpty(&mut fd, std::ptr::null_mut(), std::ptr::null(), &size) };
    assert!(pid >= 0, "cannot open a pty");
    if pid == 0 {
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL); // Rust ignores it by default
            libc::execv(program.as_ptr(), argv.as_ptr());
            libc::_exit(127);
        }
    }
    (pid, fd)
}

struct Term {
    parser: vt100::Parser,
    theme: Theme,
}

impl Term {
    fn history_len(&mut self) -> usize {
        self.parser.set_scrollback(usize::MAX);
        let len = self.parser.screen().scrollback();
        self.parser.set_scrollback(0);
        len
    }

    /// Scrollback and screen above the cursor line, without colours.
    fn plain_text(&mut self) -> Vec<String> {
        let len = self.history_len();
        let (rows, cols) = self.parser.screen().size();
        let mut lines = vec![];
        for back in (1..=len.min(500)).rev() {
            self.parser.set_scrollback(back);
            if let Some(line) = self.parser.screen().rows(0, cols).next() {
                lines.push(line.trim_end().to_string());
            }
        }
        self.parser.set_scrollback(0);
        let cursor = self.parser.screen().cursor_position().0.min(rows);
        lines.extend(self.parser.screen().rows(0, cols).take(cursor as usize).map(|l| l.trim_end().to_string()));
        lines.split_off(lines.len().saturating_sub(500))
    }

    fn save(&mut self, path: &str) {
        if self.parser.screen().alternate_screen() {
            return; // a full-screen program is open
        }
        let text = self.plain_text().join("\n");
        let file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path);
        if let Ok(mut f) = file {
            let _ = f.write_all(text.as_bytes());
        }
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        // Scroll first, so that shrinking keeps the lines near the cursor.
        let cursor = self.parser.screen().cursor_position().0;
        if cursor >= rows && !self.parser.screen().alternate_screen() {
            let drop = cursor - rows + 1;
            self.parser.process(format!("\x1b[{drop}S\x1b[{drop}A").as_bytes());
        }
        self.parser.set_size(rows, cols);
    }

    /// One row as StyledText (ASCII), other characters as [column, text, colour, bold], and rectangles as [column, width, colour, top, height].
    fn render(&self, row: u16, cursor: Option<u16>) -> (String, String, String) {
        let screen = self.parser.screen();
        let theme = &self.theme;
        let mut runs: Vec<(Option<colors::Rgb>, u16)> = vec![];
        let mut drawn: Vec<(f32, f32, colors::Rgb, f32, f32)> = vec![];
        let mut words: Vec<(u16, String, colors::Rgb, bool, bool)> = vec![];
        for x in 0..screen.size().1 {
            let Some(c) = screen.cell(row, x) else { break };
            let mut fg = theme.color(c.fgcolor(), theme.fg);
            let mut bg = match c.bgcolor() {
                vt100::Color::Default => None,
                other => Some(theme.color(other, theme.bg)),
            };
            if c.inverse() != (cursor == Some(x)) {
                (fg, bg) = (bg.unwrap_or(theme.bg), Some(fg));
            }
            if cursor == Some(x) {
                if let Some(color) = theme.cursor {
                    (fg, bg) = (theme.bg, Some(color));
                }
            }
            let mut text = if c.is_wide_continuation() {
                String::new()
            } else if c.has_contents() {
                c.contents()
            } else {
                " ".into()
            };
            // Words of plain ASCII are drawn in one go; every other character gets its own cell.
            let plain = text.len() == 1 && text.as_bytes()[0].is_ascii_graphic();
            let mut chars = text.chars();
            let shapes = match (chars.next(), chars.next()) {
                (Some(ch), None) => blocks::shapes(ch),
                _ => None,
            };
            if let Some(shapes) = shapes {
                for [left, top, width, height] in shapes {
                    let left = x as f32 + left;
                    // join neighbours of the same height into one rectangle
                    match drawn.iter_mut().rev().take(2).find(|d| d.2 == fg && d.3 == top && d.4 == height && d.0 + d.1 == left) {
                        Some(d) => d.1 += width,
                        None => drawn.push((left, width, fg, top, height)),
                    }
                }
                text = " ".into();
            }
            if !text.is_empty() && text != " " {
                match words.last_mut() {
                    Some(w) if plain && w.4 && w.2 == fg && w.3 == c.bold() && w.0 + w.1.len() as u16 == x => {
                        w.1.push_str(&text)
                    }
                    _ => words.push((x, text.clone(), fg, c.bold(), plain)),
                }
            }
            match runs.last_mut() {
                Some(run) if run.0 == bg => run.1 += 1,
                _ => runs.push((bg, 1)),
            }
        }
        let mut backs: Vec<(u16, u16, colors::Rgb)> = vec![];
        let mut x = 0;
        for (bg, cells) in runs {
            if let Some(bg) = bg {
                match backs.last_mut() {
                    Some(b) if b.2 == bg && b.0 + b.1 == x => b.1 += cells,
                    _ => backs.push((x, cells, bg)),
                }
            }
            x += cells;
        }
        // Plain ASCII lines up in a fixed-width font, so one text item per row can draw it (fast).
        // Everything else may have any width and is painted at its own column.
        let (mut html, mut width) = (String::new(), 0);
        for (col, text, fg, bold, _) in words.iter().filter(|w| w.4) {
            html.push_str(&"&nbsp;".repeat((col - width) as usize));
            let body = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let body = if *bold { format!("<b>{body}</b>") } else { body };
            html.push_str(&format!("<font color=\"{}\">{body}</font>", hex(*fg)));
            width = col + text.len() as u16;
        }
        let other: Vec<Value> = words.iter().filter(|w| !w.4).map(|w| json!([w.0, w.1, hex(w.2), w.3])).collect();
        let mut backs: Vec<Value> = backs.iter().map(|b| json!([b.0, b.1, hex(b.2), 0, 1])).collect();
        backs.extend(drawn.iter().map(|d| json!([d.0, d.1, hex(d.2), d.3, d.4])));
        (html, Value::from(other).to_string(), Value::from(backs).to_string())
    }
}

fn run(shell: &str, state: &str, mut keep: bool, settings: &str) {
    let settings: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
    let rc_dir = std::path::Path::new(state).parent().unwrap_or(std::path::Path::new("/tmp")).join("prompt");
    let (pid, fd) = spawn(shell, &settings, &rc_dir);
    unsafe { libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    unsafe { libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK) };
    let mut typed: Vec<u8> = vec![]; // input still waiting for the pty
    let mut term = Term { parser: vt100::Parser::new(24, 80, 1000), theme: Theme::new() };
    if keep {
        if let Ok(old) = fs::read_to_string(state) {
            if !old.is_empty() {
                term.parser.process(format!("{}\r\n", old.replace('\n', "\r\n")).as_bytes());
            }
        }
    }

    let (mut visible, mut waiting, mut changed, mut unsaved) = (true, false, true, false);
    let floor_for = |fps: f64| Duration::from_secs_f64(1.0 / fps.clamp(5.0, 120.0));
    let mut floor = floor_for(20.0);
    let mut pause = floor;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut saved_at = Instant::now() - Duration::from_secs(5);
    let mut offset = 0usize;
    let mut sent: HashMap<u16, (String, String, String)> = HashMap::new();
    let mut pending: Vec<u8> = vec![];
    let mut repeat = repeat::Repeat::default();
    let mut buf = [0u8; 65536];

    'main: while !STOP.load(Ordering::SeqCst) {
        if waiting && last.elapsed() > Duration::from_secs(1) {
            waiting = false; // never stall on a lost ack
        }
        let mut wait: i32 = if waiting {
            1000
        } else if changed && visible {
            pause.saturating_sub(last.elapsed()).as_micros().div_ceil(1000) as i32
        } else {
            -1
        };
        if keep && unsaved && (wait < 0 || wait > 2000) {
            wait = 2000;
        }
        let mut fds = [
            libc::pollfd { fd, events: libc::POLLIN | if typed.is_empty() { 0 } else { libc::POLLOUT }, revents: 0 },
            libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 },
        ];
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, wait) } < 0 {
            continue; // interrupted by a signal
        }

        if fds[0].revents & libc::POLLOUT != 0 {
            write_some(fd, &mut typed);
        }

        if fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock {
                continue;
            }
            if n <= 0 {
                break;
            }
            let data = &buf[..n as usize];
            term.parser.process(&repeat.expand(data));
            // vt100 does not answer queries itself
            let has = |q: &[u8]| data.windows(q.len()).any(|w| w == q);
            if has(b"\x1b[6n") {
                let (r, c) = term.parser.screen().cursor_position();
                typed.extend_from_slice(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
            }
            if has(b"\x1b[c") {
                typed.extend_from_slice(b"\x1b[?6c");
            }
            write_some(fd, &mut typed);
            changed = true;
            unsaved = true;
        }

        if fds[1].revents != 0 {
            let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n as usize]);
            while let Some(end) = pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let Ok(msg) = serde_json::from_slice::<Value>(&line) else { continue };
                let number = |key: &str| msg[key].as_i64().unwrap_or(0);
                match msg["k"].as_str().unwrap_or("") {
                    "ack" => {
                        // a slow interface gets fewer frames
                        pause = last.elapsed().mul_f64(1.2).max(floor).min(Duration::from_millis(500));
                        waiting = false;
                        continue;
                    }
                    "close" => {
                        keep = false;
                        let _ = fs::remove_file(state);
                        break 'main;
                    }
                    "keep" => {
                        keep = msg["v"].as_bool().unwrap_or(false);
                        unsaved = keep;
                        if !keep {
                            let _ = fs::remove_file(state);
                        }
                    }
                    "colors" => {
                        term.theme = Theme::from_message(&msg);
                        sent.clear();
                    }
                    "fps" => {
                        floor = floor_for(msg["v"].as_f64().unwrap_or(20.0));
                        pause = floor;
                    }
                    "visible" => {
                        visible = msg["v"].as_bool().unwrap_or(true);
                        waiting = false;
                        sent.clear();
                    }
                    "input" => {
                        let mut data = msg["d"].as_str().unwrap_or("").to_string();
                        let arrow = data.len() == 3 && data.starts_with("\x1b[") && "ABCDHF".contains(&data[2..]);
                        if arrow && term.parser.screen().application_cursor() {
                            data.replace_range(1..2, "O");
                        }
                        typed.extend_from_slice(data.as_bytes());
                        write_some(fd, &mut typed);
                        offset = 0;
                    }
                    "resize" => {
                        let (c, r) = (number("c").clamp(2, 500) as u16, number("r").clamp(2, 300) as u16);
                        term.resize(c, r);
                        set_winsize(fd, c, r);
                        sent.clear();
                    }
                    "scroll" => {
                        let len = term.history_len() as i64;
                        offset = (offset as i64 + number("n")).clamp(0, len) as usize;
                    }
                    _ => {}
                }
                changed = true;
            }
        }

        if keep && unsaved && saved_at.elapsed() > Duration::from_secs(2) {
            term.save(state);
            saved_at = Instant::now();
            unsaved = false;
        }

        if changed && visible && !waiting && last.elapsed() >= pause {
            term.parser.set_scrollback(offset);
            let (lines, _) = term.parser.screen().size();
            let screen = term.parser.screen();
            let cursor = (!screen.hide_cursor() && offset == 0).then(|| screen.cursor_position());
            let mut rows = Map::new();
            for y in 0..lines {
                let row = term.render(y, cursor.filter(|c| c.0 == y).map(|c| c.1));
                if sent.get(&y) != Some(&row) {
                    rows.insert(y.to_string(), json!([row.0, row.1, row.2]));
                    sent.insert(y, row);
                }
            }
            term.parser.set_scrollback(0);
            changed = false;
            if !rows.is_empty() {
                let frame = json!({"v": env!("CARGO_PKG_VERSION"), "n": lines, "rows": rows, "bg": hex(term.theme.bg)});
                let mut out = std::io::stdout().lock();
                if writeln!(out, "{frame}").and_then(|_| out.flush()).is_err() {
                    break;
                }
                waiting = true;
                last = Instant::now();
            }
        }
    }

    if keep {
        term.save(state);
    }
    unsafe { libc::kill(pid, libc::SIGHUP) };
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    match arg(1) {
        "shells" => {
            let found: Vec<PathBuf> = ["bash", "zsh", "fish", "nu", "dash"].iter().filter_map(|n| which(n)).collect();
            println!("{}", json!(found));
        }
        "kitty" => println!("{}", json!(kitty_files())),
        "run" => run(arg(2), arg(3), arg(4) == "1", arg(5)),
        "tools" => println!("{}", prompt::tools()),
        _ => {
            eprintln!("usage: quick-cli-term run SHELL STATEFILE 0|1 [PROMPT] | shells | kitty | tools");
            std::process::exit(2);
        }
    }
}
