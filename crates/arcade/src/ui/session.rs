//! The pomodoro and progress widgets shared by every menu and the launcher.

use super::{bar, bold, fg, fmt_mmss, panel, put, put_centered, set_bg, theme};
use crate::anim::{self, hash01, mix, pulse};
use crate::pomodoro::Pomodoro;
use crate::progress::Progress;
use crate::ui::bigtext;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Header strip: `left` as the title, then `mid` and the pomodoro clock.
pub fn strip(buf: &mut Buffer, c: Rect, y: i32, left: &str, mid: &str, pomo: &Pomodoro, wall: u64) {
    set_bg(buf, c.x as i32, y, c.width as i32, theme::HEADER_BG);
    put(buf, c.x as i32 + 1, y, left, bold(theme::GOLD).bg(theme::HEADER_BG));
    let phase = if pomo.on_break() { "Break" } else { "Play" };
    let right = format!("{mid}{phase} {} left", fmt_mmss(pomo.remaining_ms(wall)));
    let bar_w = 12u16;
    let bx = c.right() as i32 - 2 - bar_w as i32;
    put(buf, bx - 1 - right.chars().count() as i32, y, &right, fg(theme::TEXT).bg(theme::HEADER_BG));
    let (e, t) = pomo.progress(wall);
    let (from, to) = if pomo.on_break() { (theme::CALM, theme::GREEN) } else { (theme::GREEN, theme::RED) };
    bar(buf, bx, y, bar_w, e as f32 / t.max(1) as f32, from, to);
}

/// The 4-row PLAY SESSION / BREAK panel, with the DOUBLE XP one next to it
/// while that's active.
pub fn panels(buf: &mut Buffer, c: Rect, y: i32, pomo: &Pomodoro, progress: Option<&Progress>, wall: u64, t: f32) {
    let dxp = progress.and_then(|p| p.double_xp_progress(wall));
    let full_w = (c.width as i32 - 4).min(150);
    let x = c.x as i32 + (c.width as i32 - full_w) / 2;
    let w = if dxp.is_some() { (full_w - 2) / 2 } else { full_w };

    let (e, total) = pomo.progress(wall);
    let left = fmt_mmss(total - e);
    let mins = |ms: u64| ms / 60_000;
    let (title, color, from, to, what) = if pomo.on_break() {
        ("BREAK", theme::CALM, theme::CALM, theme::GREEN, "into your break")
    } else {
        ("PLAY SESSION", theme::GREEN, theme::GREEN, theme::GOLD, "played")
    };
    panel(buf, Rect::new(x as u16, y as u16, w as u16, 4), theme::PANEL, Some((title, color)), None);
    let items = progress.map_or(0, |p| p.extra_time_items);
    if items > 0 && !pomo.on_break() {
        let tag = format!(" +10 min items: {items} ");
        put(buf, x + w - 2 - tag.len() as i32, y, &tag, fg(theme::GOLD));
    }
    bar(buf, x + 2, y + 1, (w - 4) as u16, e as f32 / total.max(1) as f32, from, to);
    let text = format!("{} of {} min {what}  ·  {left} left", mins(e), mins(total));
    put(buf, x + 2, y + 2, &text, fg(theme::TEXT));

    if let Some((de, dt)) = dxp {
        let x2 = x + w + 2;
        let glow = mix(theme::ACCENT, anim::rainbow(t * 0.2), 0.3);
        let r = Rect::new(x2 as u16, y as u16, w as u16, 4);
        panel(buf, r, theme::PANEL, Some(("DOUBLE XP", glow)), None);
        bar(buf, x2 + 2, y + 1, (w - 4) as u16, de as f32 / dt.max(1) as f32, theme::ACCENT, theme::RED);
        let text = format!("{} of {} min used  ·  {} left", mins(de), mins(dt), fmt_mmss(dt - de));
        put(buf, x2 + 2, y + 2, &text, fg(theme::TEXT));
    }
}

/// The big break countdown (6 rows) in a slow "breathing" colour: follow it
/// with your breath if you like.
pub fn break_clock(buf: &mut Buffer, c: Rect, y: i32, pomo: &Pomodoro, wall: u64, t: f32) {
    let clock = fmt_mmss(pomo.remaining_ms(wall));
    let x = c.x as i32 + (c.width as i32 - bigtext::width(&clock)) / 2;
    let breathe = pulse(t, 8.0);
    bigtext::draw(buf, x, y, &clock, |col, _| {
        let shimmer = hash01(col as u32, (t * 2.0) as u32) * 0.08;
        mix(theme::FAINT, theme::CALM, 0.45 + 0.55 * breathe + shimmer)
    });
    let text = if breathe > 0.5 { "breathe in ..." } else { "... breathe out" };
    let color = mix(theme::FAINT, theme::CALM, 0.3 + 0.7 * (breathe - 0.5).abs() * 2.0);
    put_centered(buf, c, y + 5, text, fg(color));
}

/// "Level 3 ▬▬▬ 120 / 466 XP · 42 tokens", centred.
pub fn level_line(buf: &mut Buffer, c: Rect, y: i32, p: &Progress) {
    let need = p.xp_needed();
    let level = format!("Level {}", p.level);
    let xp = format!("{} / {} XP", p.xp, need);
    let tokens = format!("{} tokens", p.tokens);
    let bar_w = 28u16;
    let line_w = level.len() as i32 + 2 + bar_w as i32 + 2 + xp.len() as i32 + 5 + tokens.len() as i32;
    let mut x = c.x as i32 + (c.width as i32 - line_w) / 2;
    put(buf, x, y, &level, bold(theme::GOLD));
    x += level.len() as i32 + 2;
    bar(buf, x, y, bar_w, p.xp as f32 / need as f32, theme::ACCENT, theme::PLAYER);
    x += bar_w as i32 + 2;
    put(buf, x, y, &xp, fg(theme::TEXT));
    x += xp.len() as i32;
    put(buf, x + 2, y, "·", fg(theme::FAINT));
    put(buf, x + 5, y, &tokens, bold(theme::GOLD));
}
