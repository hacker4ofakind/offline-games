//! Helpers for headless walkthroughs: drive a game without a terminal and
//! dump its screens as text.

use crate::terminal::Play;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::{Terminal, backend::TestBackend};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(5);

pub fn press(play: &mut dyn Play, c: KeyCode) {
    play.key(KeyEvent::new(c, KeyModifiers::NONE));
}

fn draw(play: &mut dyn Play, (w, h): (u16, u16)) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| play.render(f)).unwrap();
    term.backend().buffer().clone()
}

/// The screen as text, one line per row.
pub fn screen_text(play: &mut dyn Play, (w, h): (u16, u16)) -> String {
    let buf = draw(play, (w, h));
    let row = |y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string();
    (0..h).map(row).collect::<Vec<_>>().join("\n")
}

/// Appends the screen to `out` under a heading, and takes a [`shot`] of it.
pub fn dump(play: &mut dyn Play, name: &str, out: &mut String, size: (u16, u16)) {
    shot(play, &name.replace(|c: char| !c.is_ascii_alphanumeric(), "-"), size);
    writeln!(out, "===== {name} ({}x{}) {}", size.0, size.1, "=".repeat(60)).unwrap();
    for line in screen_text(play, size).lines() {
        writeln!(out, "|{line}").unwrap();
    }
}

/// The screen as a picture, colours included: text dumps can't show those.
/// Block characters are drawn as shapes, so they join up in any viewer.
pub fn screen_svg(play: &mut dyn Play, (w, h): (u16, u16)) -> String {
    const CW: f32 = 9.0;
    const CH: f32 = 18.0;
    let buf = draw(play, (w, h));
    let hex = |c: Color, default: &str| match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => default.to_string(),
    };
    let (pw, ph) = (w as f32 * CW, h as f32 * CH);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {pw} {ph}\" width=\"{pw}\" height=\"{ph}\" \
         font-family=\"Cascadia Mono, Consolas, Menlo, monospace\" font-size=\"15\" shape-rendering=\"crispEdges\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#0c0c0c\"/>\n"
    );
    for y in 0..h {
        for x in 0..w {
            let cell = &buf[(x, y)];
            let (px, py) = (x as f32 * CW, y as f32 * CH);
            let mut rect = |dx: f32, dy: f32, rw: f32, rh: f32, fill: &str| {
                let (rx, ry, rw, rh) = (px + dx * CW, py + dy * CH, rw * CW, rh * CH);
                writeln!(out, "<rect x=\"{rx}\" y=\"{ry}\" width=\"{rw}\" height=\"{rh}\" fill=\"{fill}\"/>").unwrap();
            };
            if cell.bg != Color::Reset {
                rect(0.0, 0.0, 1.0, 1.0, &hex(cell.bg, "#0c0c0c"));
            }
            let fill = hex(cell.fg, "#cccccc");
            let ch = cell.symbol().chars().next().unwrap_or(' ');
            match ch {
                ' ' => {}
                '█' => rect(0.0, 0.0, 1.0, 1.0, &fill),
                '▀' => rect(0.0, 0.0, 1.0, 0.5, &fill),
                '▐' => rect(0.5, 0.0, 0.5, 1.0, &fill),
                // ▁▂▃▄▅▆▇ grow from the bottom, ▉▊▋▌▍▎▏ shrink from the left.
                '▁'..='▇' => {
                    let k = (ch as u32 - '▁' as u32 + 1) as f32 / 8.0;
                    rect(0.0, 1.0 - k, 1.0, k, &fill);
                }
                '▉'..='▏' => rect(0.0, 0.0, ('▏' as u32 - ch as u32 + 1) as f32 / 8.0, 1.0, &fill),
                _ => {
                    let weight = if cell.modifier.contains(Modifier::BOLD) { " font-weight=\"bold\"" } else { "" };
                    let text = match ch {
                        '&' => "&amp;".to_string(),
                        '<' => "&lt;".to_string(),
                        _ => ch.to_string(),
                    };
                    let (tx, ty) = (px + CW / 2.0, py + CH * 0.76);
                    writeln!(
                        out,
                        "<text x=\"{tx}\" y=\"{ty}\" text-anchor=\"middle\" fill=\"{fill}\"{weight}>{text}</text>"
                    )
                    .unwrap();
                }
            }
        }
    }
    out.push_str("</svg>\n");
    out
}

/// Saves a picture of the screen as `<name>.svg` in the folder `SHOTS_OUT`,
/// if that's set.
pub fn shot(play: &mut dyn Play, name: &str, size: (u16, u16)) {
    if let Some(dir) = std::env::var_os("SHOTS_OUT").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.svg")), screen_svg(play, size)).unwrap();
    }
}

/// Lets real time pass.
pub fn run_for(play: &mut dyn Play, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        play.update();
        std::thread::sleep(STEP);
    }
    play.update();
}

/// Lets time pass until `done`, at most `max_ms`. Whether it got there.
pub fn run_until<P: Play>(play: &mut P, max_ms: u64, done: impl Fn(&P) -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(max_ms);
    play.update();
    while Instant::now() < end && !done(play) {
        std::thread::sleep(STEP);
        play.update();
    }
    done(play)
}

/// Writes a walkthrough to `SNAPSHOT_OUT`, or `snapshots.txt`.
pub fn write_snapshots(out: &str) {
    let path = std::env::var("SNAPSHOT_OUT").unwrap_or_else(|_| "snapshots.txt".into());
    std::fs::write(path, out).unwrap();
}
