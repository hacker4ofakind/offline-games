use crate::app::{Nav, Screen, Services, render_status_strip, to_menu};
use crate::config;
use crate::profile::{DailySummary, MatchReward};
use crate::screens::daily::DailyScreen;
use crate::sound::sfx;
use arcade::anim::{self, ease_in_out, ease_out_back, ease_out_cubic, elapsed_ms, mix, progress, pulse};
use arcade::badges::{Badge as _, Collector};
use arcade::daily::Outcome;
use arcade::progress::after_xp;
use arcade::ui::badges::{CELL_W, Look, draw_emblem};
use arcade::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::time::{Duration, Instant};

const COUNT_MS: u64 = 1_200;
const VERDICT_AT: u64 = 1_300;
const LINES_AT: u64 = 1_900;
const XP_AT: u64 = 2_900;
const XP_MS: u64 = 2_400;
const RECAP_AT: u64 = LINES_AT + 1_000;
const BADGES_AT: u64 = LINES_AT + 300;
/// Between one badge appearing and the next.
const BADGE_STEP_MS: u64 = 350;
/// As many as fit in half the window.
const BADGES_SHOWN: usize = 3;

pub struct ResultsScreen {
    r: MatchReward,
    opened: Instant,
    verdict_played: bool,
    levels_played: usize,
    level_flash: Option<Instant>,
}

/// Each recap line's label in the colour that suits it.
fn recap_color(label: &str) -> Color {
    match label {
        "Best turn" => theme::GREEN,
        "Costliest choice" => theme::RED,
        "4th rolls" => theme::GOLD,
        _ => theme::ACCENT,
    }
}

impl ResultsScreen {
    pub fn new(r: MatchReward, s: &Services) -> Self {
        ResultsScreen { r, opened: s.now, verdict_played: false, levels_played: 0, level_flash: None }
    }

    fn end_ms(&self) -> u64 {
        if self.r.xp > 0 { XP_AT + XP_MS + 400 } else { RECAP_AT + 800 }
    }

    fn gained_so_far(&self, now: Instant) -> u64 {
        let el = elapsed_ms(self.opened, now);
        if el < XP_AT {
            return 0;
        }
        (self.r.xp as f32 * ease_in_out((el - XP_AT) as f32 / XP_MS as f32)).round() as u64
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let el = elapsed_ms(self.opened, s.now);
        if el >= VERDICT_AT && !self.verdict_played {
            self.verdict_played = true;
            s.play(match self.r.player.cmp(&self.r.bot) {
                std::cmp::Ordering::Greater => sfx::WIN,
                std::cmp::Ordering::Less => sfx::LOSE,
                std::cmp::Ordering::Equal => sfx::SCORE,
            });
        }
        let (level, _) = after_xp(self.r.start_level, self.r.start_xp, self.gained_so_far(s.now));
        let crossed = (level - self.r.start_level) as usize;
        if crossed > self.levels_played {
            self.levels_played = crossed;
            self.level_flash = Some(s.now);
            s.play(sfx::LEVEL_UP);
        }
        Nav::Stay
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Esc) {
            if elapsed_ms(self.opened, s.now) < self.end_ms() {
                // Skip to the end of the animation.
                self.opened = s.now - Duration::from_millis(self.end_ms());
                return Nav::Stay;
            }
            s.play(sfx::CLICK);
            if self.r.daily.is_some() {
                return Nav::To(Screen::Daily(DailyScreen::new(s)));
            }
            return to_menu(s);
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let now = s.now;
        let t = s.t();
        let el = elapsed_ms(self.opened, now);
        let r = &self.r;
        let (x0, y0) = (c.x as i32, c.y as i32);
        render_status_strip(buf, c, y0, s, "Results");

        // Verdict.
        if el >= VERDICT_AT {
            let (text, color) = match r.player.cmp(&r.bot) {
                std::cmp::Ordering::Greater => ("YOU WIN!", theme::GOLD),
                std::cmp::Ordering::Less => ("BOT WINS", theme::BOT),
                std::cmp::Ordering::Equal => ("TIE", theme::DIM),
            };
            let pop = ease_out_back(progress(self.opened + Duration::from_millis(VERDICT_AT), now, 400));
            let w = bigtext::width(text);
            let x = x0 + (c.width as i32 - w) / 2;
            let y = y0 + 2 + ((1.0 - pop) * 3.0) as i32;
            let won = r.won();
            bigtext::draw_shadowed(buf, x, y, text, Color::Rgb(30, 30, 40), |col, row| {
                if won {
                    anim::rainbow(t * 0.6 + col as f32 * 0.025 + row as f32 * 0.04)
                } else {
                    mix(color, theme::FAINT, 0.2 * pulse(t + col as f32 * 0.05, 3.0))
                }
            });
        }

        // Final scores counting up.
        let k = ease_out_cubic(el as f32 / COUNT_MS as f32);
        let p = (r.player as f32 * k).round() as u32;
        let b = (r.bot as f32 * k).round() as u32;
        let line = format!("You  {p:>3}   ·   {b:<3}  {} bot", r.difficulty.name());
        let lx = x0 + (c.width as i32 - line.chars().count() as i32) / 2;
        put(buf, lx, y0 + 8, "You", bold(theme::PLAYER));
        put(buf, lx + 5, y0 + 8, &format!("{p:>3}"), bold(theme::TEXT));
        put(buf, lx + 9, y0 + 8, "  ·  ", fg(theme::FAINT));
        put(buf, lx + 14, y0 + 8, &format!("{b:<3}"), bold(theme::TEXT));
        put(buf, lx + 19, y0 + 8, &format!("{} bot", r.difficulty.name()), bold(theme::BOT));
        if el >= COUNT_MS {
            let margin = r.player.abs_diff(r.bot);
            let s = if margin == 1 { "" } else { "s" };
            let txt = match r.player.cmp(&r.bot) {
                std::cmp::Ordering::Greater => format!("You won by {margin} point{s}"),
                std::cmp::Ordering::Less => format!("You lost by {margin} point{s}"),
                std::cmp::Ordering::Equal => "Dead even!".to_string(),
            };
            put_centered(buf, c, y0 + 9, &txt, fg(theme::DIM));
        }

        // XP breakdown (for a daily: the tokens it would pay).
        let panel = Rect::new(c.x + 2, c.y + 11, 47, 7);
        if el >= LINES_AT
            && let Some(d) = &r.daily
        {
            render_daily_tokens(buf, Rect { width: 96, ..panel }, d);
        } else if el >= LINES_AT {
            ui::panel(buf, panel, theme::PANEL, Some(("XP", theme::ACCENT)), None);
            let (px, py) = (panel.x as i32 + 3, panel.y as i32 + 1);
            let right = panel.right() as i32 - 4;
            let mut lines: Vec<(String, String, Color)> = Vec::new();
            if r.won() {
                let (base, mult) = match r.difficulty {
                    crate::game::Difficulty::Easy => (25, "0.25"),
                    crate::game::Difficulty::Medium => (50, "0.5"),
                    crate::game::Difficulty::Hard => (100, "1"),
                };
                let margin = r.player - r.bot;
                lines.push((format!("Win vs {} bot", r.difficulty.name()), format!("{base} XP"), theme::TEXT));
                lines.push((format!("Margin {margin} x {mult}"), format!("+{} XP", r.base_xp - base), theme::TEXT));
                if r.doubled {
                    lines.push(("Double XP active".into(), "x2".into(), theme::ACCENT));
                }
                lines.push(("Total".into(), format!("{} XP", r.xp), theme::GOLD));
            } else {
                lines.push(("No XP this time.".into(), String::new(), theme::DIM));
                lines.push(("Losing never takes anything away.".into(), String::new(), theme::DIM));
                lines.push(("Rematch?".into(), String::new(), theme::TEXT));
            }
            for (i, (l, v, color)) in lines.iter().enumerate() {
                let appear = LINES_AT + i as u64 * 220;
                if el < appear {
                    break;
                }
                let slide = 1.0 - ease_out_cubic(progress(self.opened + Duration::from_millis(appear), now, 250));
                let dx = (slide * 6.0) as i32;
                put(buf, px + dx, py + 1 + i as i32, l, fg(*color));
                put_right(buf, right + dx, py + 1 + i as i32, v, bold(*color));
            }
        }

        if el >= BADGES_AT && r.daily.is_none() {
            let side = Rect { x: c.x + 51, ..panel };
            if r.badges.is_empty() { render_next_badges(buf, side, s) } else { self.render_badges(buf, side, s) }
        }

        // How the match went, in a few lines.
        if el >= RECAP_AT && !r.recap.is_empty() {
            let rp = Rect::new(c.x + 2, c.y + 18, 96, r.recap.len() as u16 + 2);
            ui::panel(buf, rp, theme::PANEL, Some(("RECAP", theme::TEXT)), None);
            for (i, (label, text)) in r.recap.iter().enumerate() {
                if el < RECAP_AT + i as u64 * 160 {
                    break;
                }
                let (x, y) = (rp.x as i32 + 3, rp.y as i32 + 1 + i as i32);
                put(buf, x, y, label, bold(recap_color(label)));
                put(buf, x + 18, y, &ui::clip(text, 73), fg(theme::TEXT));
            }
        }

        // Level bar filling up (possibly across several levels).
        if el >= LINES_AT && r.daily.is_none() {
            let (level, xp) = after_xp(r.start_level, r.start_xp, self.gained_so_far(now));
            let need = config::xp_to_next(level);
            let y = y0 + 25;
            let label = format!("Level {level}");
            let bar_w = 44u16;
            let total_w = label.len() as i32 + 2 + bar_w as i32 + 2 + 15;
            let lx = x0 + (c.width as i32 - total_w) / 2;
            let flash = self.level_flash.map(|at| progress(at, now, 900)).unwrap_or(1.0);
            let lc = mix(Color::Rgb(255, 255, 255), theme::GOLD, flash);
            put(buf, lx, y, &label, bold(lc));
            let bx = lx + label.len() as i32 + 2;
            ui::bar(buf, bx, y, bar_w, xp as f32 / need as f32, theme::ACCENT, theme::PLAYER);
            put(buf, bx + bar_w as i32 + 2, y, &format!("{xp} / {need} XP"), fg(theme::TEXT));

            if self.levels_played > 0 {
                let tokens: u64 = r.level_ups.iter().take(self.levels_played).map(|u| u.tokens).sum();
                let txt = format!("LEVEL UP!  Level {level}  ·  +{tokens} tokens");
                let x = x0 + (c.width as i32 - txt.len() as i32) / 2;
                let lift = if flash < 1.0 { ((1.0 - flash) * 2.0) as i32 } else { 0 };
                ui::put_colored(
                    buf,
                    x,
                    y + 2 - lift,
                    &txt,
                    |i| anim::rainbow(t * 0.8 + i as f32 * 0.03),
                    ratatui::style::Modifier::BOLD,
                );
            }
        }

        let done = el >= self.end_ms();
        let back = if r.daily.is_some() { "back to the daily" } else { "back to menu" };
        hints(buf, c, y0 + 29, &[("Enter", if done { back } else { "skip" })]);
    }

    /// The match's badges as emblems, one after the other.
    fn render_badges(&self, buf: &mut Buffer, r: Rect, s: &Services) {
        let badges = &self.r.badges;
        let tokens: u64 = badges.iter().map(|b| b.tokens()).sum();
        ui::panel(buf, r, theme::GOLD, Some((&format!("BADGES  +{tokens} tokens"), theme::GOLD)), None);
        let shown = badges.len().min(BADGES_SHOWN);
        let x = r.x as i32 + (r.width as i32 - shown as i32 * CELL_W) / 2;
        for (i, &b) in badges.iter().take(shown).enumerate() {
            let at = BADGES_AT + i as u64 * BADGE_STEP_MS;
            if elapsed_ms(self.opened, s.now) < at {
                break;
            }
            let shine = Some(progress(self.opened + Duration::from_millis(at), s.now, 900));
            draw_emblem(buf, x + i as i32 * CELL_W, r.y as i32 + 1, b, Look { have: true, glow: 0.0, shine });
        }
        if shown < badges.len() {
            let more = format!("+{} more on the Badges screen", badges.len() - shown);
            put_centered(buf, r, r.bottom() as i32 - 2, &more, fg(theme::DIM));
        }
    }
}

/// No new badge this time: the career tiers you're closest to.
fn render_next_badges(buf: &mut Buffer, r: Rect, s: &Services) {
    ui::panel(buf, r, theme::PANEL, Some(("NEXT BADGES", theme::TEXT)), None);
    let next = s.save.profile.next_tiers();
    let (x, right) = (r.x as i32 + 3, r.right() as i32 - 4);
    if next.is_empty() {
        put(buf, x, r.y as i32 + 2, "Every career badge earned.", fg(theme::GREEN));
    }
    for (i, (b, now, need)) in next.into_iter().take(2).enumerate() {
        let y = r.y as i32 + 1 + i as i32 * 2;
        put(buf, x, y, b.name(), fg(theme::TEXT));
        put_right(buf, right, y, &format!("{now} / {need}"), fg(theme::DIM));
        ui::bar(buf, x, y + 1, (right - x + 1) as u16, now as f32 / need as f32, theme::ACCENT, theme::GOLD);
    }
}

fn render_daily_tokens(buf: &mut Buffer, r: Rect, d: &DailySummary) {
    let title = format!("DAILY CHALLENGE  ·  {}  ·  attempt {}", d.twist, d.attempt);
    ui::panel(buf, r, theme::PANEL, Some((&title, theme::GOLD)), None);
    let (x, y, right) = (r.x as i32 + 3, r.y as i32 + 1, r.right() as i32 - 4);
    let tokens = d.result.tokens();
    let total = tokens + d.streak_bonus;
    let lines = [
        (
            format!(
                "Your result ({} for a tie, 1 more or less per {} points)",
                config::DAILY.base_tokens,
                config::DAILY.points_per_token
            ),
            tokens.to_string(),
            theme::TEXT,
        ),
        ("Streak bonus, if you complete today".into(), format!("+{}", d.streak_bonus), theme::TEXT),
        (
            "Paid when you press Complete".into(),
            format!("{total} token{}", if total == 1 { "" } else { "s" }),
            theme::GOLD,
        ),
    ];
    for (i, (l, v, color)) in lines.iter().enumerate() {
        put(buf, x, y + i as i32, l, fg(*color));
        put_right(buf, right, y + i as i32, v, bold(*color));
    }
    let note = if !d.counts {
        "This attempt doesn't count: that day's daily was already settled."
    } else if d.attempt < config::DAILY.attempts {
        "Enter: back to the daily, where you can complete it or try again."
    } else {
        "That was your last attempt. Enter: back to the daily to complete it."
    };
    put(buf, x, y + 4, note, fg(theme::DIM));
}
