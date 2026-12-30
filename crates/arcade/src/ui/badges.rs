//! Every badge as a small emblem: earned ones in their frame colour (new ones
//! catch the light when you open the screen), locked ones greyed out. A
//! career badge is one emblem that takes the name and colour of its highest
//! tier.

use super::{bar, bold, clip, fg, hints, panel, put, put_centered, theme};
use crate::anim::{ease_in_out, elapsed_ms, mix, progress, pulse};
use crate::app::{Game, Save, Services, render_status_strip};
use crate::badges::{Badge, Collector};
use crate::sound::sfx;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::time::Instant;

/// Width of one emblem with its name.
pub const CELL_W: i32 = 15;
/// Height of one emblem with its name and a gap.
pub const CELL_H: i32 = 5;
const SHINE_MS: u64 = 1_100;

/// How to draw one emblem.
pub struct Look {
    pub have: bool,
    /// 0..1: the selection glow.
    pub glow: f32,
    /// 0..1 through the shine that sweeps over a new badge, if it's shining.
    pub shine: Option<f32>,
}

/// A 5-wide emblem centred in a `CELL_W` cell, with the name underneath.
pub fn draw_emblem<B: Badge>(buf: &mut Buffer, x: i32, y: i32, b: B, look: Look) {
    let ex = x + (CELL_W - 5) / 2;
    let mut frame = if look.have { b.frame() } else { theme::FAINT };
    frame = mix(frame, Color::Rgb(255, 255, 255), look.glow);
    let shine = |col: i32| -> Color {
        let Some(p) = look.shine else { return frame };
        let head = ease_in_out(p) * 9.0 - 2.0;
        let k = (1.0 - (head - col as f32).abs() / 1.5).max(0.0);
        mix(frame, Color::Rgb(255, 255, 255), k * 0.85)
    };
    for (row, line) in ["╭───╮", "│   │", "╰───╯"].iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            if ch != ' ' {
                put(buf, ex + col as i32, y + row as i32, &ch.to_string(), fg(shine(col as i32 + row as i32)));
            }
        }
    }
    let (icon, color) = if look.have { (b.icon(), mix(b.frame(), theme::TEXT, 0.35)) } else { ("?", theme::FAINT) };
    put(buf, ex + 2, y + 1, icon, bold(color));
    let name = clip(b.name(), CELL_W as usize);
    let nx = x + (CELL_W - name.chars().count() as i32) / 2;
    let style = if look.glow > 0.0 {
        bold(theme::TEXT)
    } else if look.have {
        fg(theme::TEXT)
    } else {
        fg(theme::DIM)
    };
    put(buf, nx, y + 3, &name, style);
}

/// The badge that stands for a career family: the highest tier earned, or
/// the first while none is.
fn shown_tier<P: Collector>(p: &P, b: P::Badge) -> P::Badge {
    match b.tiers() {
        Some((family, _)) => family.into_iter().rev().find(|&t| p.has(t)).unwrap_or(family[0]),
        None => b,
    }
}

/// The emblems in each section, in order: one per career family.
fn rows<P: Collector>(p: &P) -> Vec<(&'static str, Vec<P::Badge>)> {
    let section = |i: usize| {
        P::Badge::ALL
            .iter()
            .filter(|b| b.section() == i && b.tiers().is_none_or(|(_, tier)| tier == 0))
            .map(|&b| shown_tier(p, b))
            .collect()
    };
    P::Badge::SECTIONS.iter().enumerate().map(|(i, &title)| (title, section(i))).collect()
}

pub struct BadgesScreen<B> {
    opened: Instant,
    /// (section, position in it).
    selected: (usize, usize),
    /// Earned since the last visit: these get the shine.
    fresh: Vec<B>,
}

impl<B: Badge> BadgesScreen<B> {
    pub fn new<G: Game>(s: &Services<G>) -> Self
    where
        <G::Save as Save>::Profile: Collector<Badge = B>,
    {
        let fresh = s.save.profile().earned().iter().filter(|e| !e.seen).map(|e| e.badge).collect();
        BadgesScreen { opened: s.now, selected: (0, 0), fresh }
    }

    /// Returns true when it's time to go back to the menu.
    pub fn key<G: Game>(&mut self, k: KeyEvent, s: &mut Services<G>) -> bool
    where
        <G::Save as Save>::Profile: Collector<Badge = B>,
    {
        let rows = rows(s.save.profile());
        let (mut row, mut col) = self.selected;
        match k.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace => {
                for e in s.save.profile_mut().earned_mut() {
                    e.seen = true;
                }
                s.persist();
                s.play(sfx::CLICK);
                return true;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                col += 1;
                if col >= rows[row].1.len() {
                    (row, col) = ((row + 1) % rows.len(), 0);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if col == 0 {
                    row = (row + rows.len() - 1) % rows.len();
                    col = rows[row].1.len() - 1;
                } else {
                    col -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => row = (row + 1) % rows.len(),
            KeyCode::Up | KeyCode::Char('k') => row = (row + rows.len() - 1) % rows.len(),
            _ => return false,
        }
        self.selected = (row, col.min(rows[row].1.len() - 1));
        s.play(sfx::CLICK);
        false
    }

    fn is_fresh(&self, b: B) -> bool {
        // A career family shines when any of its tiers is new.
        match b.tiers() {
            Some((family, _)) => family.iter().any(|t| self.fresh.contains(t)),
            None => self.fresh.contains(&b),
        }
    }

    /// `amount` writes a career total, which may be money.
    pub fn render<G: Game>(&self, buf: &mut Buffer, c: Rect, s: &Services<G>, amount: impl Fn(B, i64) -> String)
    where
        <G::Save as Save>::Profile: Collector<Badge = B>,
    {
        let p = s.save.profile();
        render_status_strip(buf, c, c.y as i32, s, &format!("Badges  ({} of {})", p.earned().len(), B::ALL.len()));
        // A small window has no room for gaps between the rows.
        let small = c.height < 40;
        let per_row = ((c.width as i32 - 10) / CELL_W).min(9);
        let (cell_h, gap) = if small { (CELL_H - 1, 0) } else { (CELL_H, 1) };
        let w = per_row * CELL_W + 4;
        let x0 = c.x as i32 + (c.width as i32 - w) / 2;
        let mut y = c.y as i32 + if small { 2 } else { 3 + (c.height as i32 - 40) / 2 };
        let rows = rows(p);
        let (srow, scol) = self.selected;
        let glow = 0.25 + 0.2 * pulse(s.t(), 1.4);
        for (ri, (title, list)) in rows.iter().enumerate() {
            put(buf, x0 + 2, y, title, bold(theme::DIM));
            y += 1;
            for (i, &b) in list.iter().enumerate() {
                let x = x0 + 2 + (i as i32 % per_row) * CELL_W;
                let yy = y + (i as i32 / per_row) * cell_h;
                let look = Look {
                    have: p.has(b),
                    glow: if (ri, i) == (srow, scol) { glow } else { 0.0 },
                    shine: self.is_fresh(b).then(|| progress(self.opened, s.now, SHINE_MS)),
                };
                draw_emblem(buf, x, yy, b, look);
            }
            y += cell_h * list.len().div_ceil(per_row as usize) as i32 + gap;
        }
        let sel = rows[srow].1[scol.min(rows[srow].1.len() - 1)];
        self.details(buf, Rect::new(x0 as u16, y as u16, w as u16, 7), sel, p, s.now, amount);
        let hy = c.bottom() as i32 - if small { 1 } else { 2 };
        hints(buf, c, hy, &[("←→↑↓", "choose"), ("Esc", "back")]);
    }

    fn details<P: Collector<Badge = B>>(
        &self,
        buf: &mut Buffer,
        r: Rect,
        b: B,
        p: &P,
        now: Instant,
        amount: impl Fn(B, i64) -> String,
    ) {
        let have = p.has(b);
        panel(buf, r, theme::PANEL, Some((b.name(), if have { b.frame() } else { theme::DIM })), None);
        let (x, mut y) = (r.x as i32 + 3, r.y as i32 + 1);
        // For a career family, the next tier is what's left to aim for.
        let (aim, family) = match b.tiers() {
            Some((family, tier)) if have => (family.get(tier + 1).copied(), Some(family)),
            Some((family, _)) => (Some(b), Some(family)),
            None => (if have { None } else { Some(b) }, None),
        };
        if let Some(family) = family {
            let mut px = x;
            for t in family {
                let earned = p.has(t);
                let label = format!("{} {}", if earned { "●" } else { "○" }, t.name());
                put(buf, px, y, &label, fg(if earned { t.frame() } else { theme::DIM }));
                px += label.chars().count() as i32 + 4;
            }
            y += 2;
        }
        match aim {
            Some(a) => {
                let next = if family.is_some() && have { "Next: " } else { "" };
                put(buf, x, y, &format!("{next}{}", a.about()), fg(theme::TEXT));
                put(buf, x, y + 1, &format!("Reward: {} tokens", a.tokens()), bold(theme::GOLD));
                if let Some((total, need)) = a.target(p.career_stats()) {
                    let total = total.min(need);
                    bar(buf, x + 22, y + 1, 40, total as f32 / need as f32, theme::ACCENT, theme::GOLD);
                    put(buf, x + 64, y + 1, &format!("{} / {}", amount(a, total), amount(a, need)), fg(theme::TEXT));
                }
            }
            None => {
                let done = if family.is_some() { "Every tier earned." } else { "Earned." };
                put(buf, x, y, &b.about(), fg(theme::TEXT));
                put(buf, x, y + 1, &format!("{done}  {} tokens collected.", b.tokens()), fg(theme::GREEN));
            }
        }
        if self.is_fresh(b) && have && elapsed_ms(self.opened, now) < 4_000 {
            put_centered(buf, r, r.bottom() as i32 - 2, "New!", bold(theme::GOLD));
        }
    }
}
