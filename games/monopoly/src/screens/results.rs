use crate::anim::{self, ease_in_out, ease_out_back, ease_out_cubic, elapsed_ms, mix, progress, pulse};
use crate::app::{Nav, Services, render_status_strip};
use crate::config;
use crate::profile::MatchReward;
use crate::sound::Sfx;
use crate::ui::board::piece;
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::time::{Duration, Instant};

const VERDICT_AT: u64 = 300;
const TABLE_AT: u64 = 900;
const COUNT_MS: u64 = 1_200;
const LINES_AT: u64 = 2_300;
const XP_AT: u64 = 3_600;
const XP_MS: u64 = 2_400;
const RECAP_AT: u64 = LINES_AT + 1_400;
const BADGES_AT: u64 = TABLE_AT + 600;
/// Between one badge appearing and the next.
const BADGE_STEP_MS: u64 = 350;

pub struct ResultsScreen {
    r: MatchReward,
    opened: Instant,
    verdict_played: bool,
    levels_played: usize,
    level_flash: Option<Instant>,
}

/// Level and XP-within-level after adding `add` XP.
fn simulate(level: u32, xp: u64, add: u64) -> (u32, u64) {
    let (mut l, mut x) = (level, xp + add);
    while x >= config::xp_to_next(l) {
        x -= config::xp_to_next(l);
        l += 1;
    }
    (l, x)
}

/// Each recap category in the colour that suits it.
fn recap_color(label: &str) -> Color {
    match label {
        "Rent earned" => theme::GREEN,
        "Rent paid" => theme::RED,
        "Best trade" | "Only trade" | "Trades" => theme::PLAYER,
        "Worst trade" => theme::BOT,
        _ => theme::ACCENT,
    }
}

impl ResultsScreen {
    pub fn new(r: MatchReward, s: &Services) -> Self {
        ResultsScreen {
            r,
            opened: s.now,
            verdict_played: false,
            levels_played: 0,
            level_flash: None,
        }
    }

    fn end_ms(&self) -> u64 {
        if self.r.daily.is_some() {
            return RECAP_AT + 600;
        }
        if self.r.win_xp > 0 { XP_AT + XP_MS + 400 } else { RECAP_AT + 600 }
    }

    fn gained_so_far(&self, now: Instant) -> u64 {
        let el = elapsed_ms(self.opened, now);
        if el < XP_AT {
            return 0;
        }
        (self.r.win_xp as f32 * ease_in_out((el - XP_AT) as f32 / XP_MS as f32)).round() as u64
    }

    fn render_daily_tokens(&self, buf: &mut Buffer, panel: Rect, d: &crate::profile::DailySummary, s: &Services) {
        let b = self.r.currency;
        let r = &d.result;
        ui::panel(buf, panel, theme::PANEL, Some(("DAILY CHALLENGE", theme::GOLD)), None);
        let (px, py) = (panel.x as i32 + 3, panel.y as i32 + 2);
        let right = panel.right() as i32 - 4;
        let diff = r.peak - r.bots_peak;
        let lines: Vec<(String, String, Color)> = vec![
            (format!("Your peak net worth {}", b.money(r.peak)), String::new(), theme::TEXT),
            (format!("Bots' average peak {}", b.money(r.bots_peak)), String::new(), theme::DIM),
            (
                format!("{} {} {}", if diff >= 0 { "Ahead by" } else { "Behind by" }, b.money(diff.abs()), "(1 token per 500)"),
                format!("{} tokens", r.tokens),
                theme::TEXT,
            ),
            ("Streak bonus, if you complete today".into(), format!("+{}", d.streak_bonus), theme::TEXT),
            ("Paid when you press Complete".into(), format!("{} tokens", r.tokens + d.streak_bonus), theme::GOLD),
        ];
        for (i, (l, v, color)) in lines.iter().enumerate() {
            put(buf, px, py + i as i32, l, fg(*color));
            put_right(buf, right, py + i as i32, v, bold(*color));
        }
        let note = if !d.counts {
            "This attempt doesn't count: that day's daily was already settled."
        } else if d.attempt < config::DAILY.attempts {
            "Enter: back to the daily, where you can complete it or try again."
        } else {
            "That was your last attempt. Enter: back to the daily to complete it."
        };
        put(buf, px, py + 6, note, fg(theme::DIM));
        let _ = s;
    }

    /// The match's badges as emblems, beside the standings and XP.
    fn render_badges(&self, buf: &mut Buffer, c: Rect, top: i32, s: &Services) {
        use crate::screens::badges::{CELL_H, CELL_W, Look, draw_emblem};
        let el = elapsed_ms(self.opened, s.now);
        let per_row = 2;
        let w = per_row * CELL_W + 4;
        let x = c.x as i32 + (c.width as i32 + 70) / 2 + 3;
        if x + w > c.right() as i32 {
            return;
        }
        let max_rows = ((c.bottom() as i32 - 4 - (top + 8) - 2) / CELL_H).max(1) as usize;
        let shown = self.r.badges.len().min(max_rows * per_row as usize);
        let rows = shown.div_ceil(per_row as usize) as i32;
        let tokens: u64 = self.r.badges.iter().map(|b| b.tokens()).sum();
        let title = format!("BADGES  +{tokens} tokens");
        let p = Rect::new(x as u16, (top + 8) as u16, w as u16, (rows * CELL_H + 1) as u16);
        ui::panel(buf, p, theme::GOLD, Some((&title, theme::GOLD)), None);
        for (i, &b) in self.r.badges.iter().take(shown).enumerate() {
            let at = BADGES_AT + i as u64 * BADGE_STEP_MS;
            if el < at {
                break;
            }
            let shine = Some(progress(self.opened + Duration::from_millis(at), s.now, 900));
            let bx = x + 2 + (i as i32 % per_row) * CELL_W;
            let by = top + 9 + (i as i32 / per_row) * CELL_H;
            draw_emblem(buf, bx, by, b, Look { have: true, glow: 0.0, shine });
        }
        if shown < self.r.badges.len() {
            let more = format!("+{} more on the Badges screen", self.r.badges.len() - shown);
            put_centered(buf, p, p.bottom() as i32 - 1, &more, fg(theme::DIM));
        }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let el = elapsed_ms(self.opened, s.now);
        if el >= VERDICT_AT && !self.verdict_played {
            self.verdict_played = true;
            let bankrupt = self.r.standings.iter().any(|(seat, _, _, out)| *seat == 0 && *out);
            s.play(match (&self.r.daily, self.r.won) {
                (_, true) => Sfx::Win,
                (Some(_), false) if !bankrupt => Sfx::Coins,
                _ => Sfx::Lose,
            });
        }
        let (level, _) = simulate(self.r.start_level, self.r.start_xp, self.gained_so_far(s.now));
        let crossed = (level - self.r.start_level) as usize;
        if crossed > self.levels_played {
            self.levels_played = crossed;
            self.level_flash = Some(s.now);
            s.play(Sfx::LevelUp);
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
            s.play(Sfx::Click);
            if self.r.daily.is_some() {
                return Nav::To(crate::app::Screen::Daily(crate::screens::daily::DailyScreen::new(s)));
            }
            return Nav::menu(s);
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let now = s.now;
        let t = s.t();
        let el = elapsed_ms(self.opened, now);
        let r = &self.r;
        let b = r.currency;
        let (x0, y0) = (c.x as i32, c.y as i32);
        let top = y0 + 2 + ((c.height as i32 - 44) / 2).max(0);
        render_status_strip(buf, c, y0, s, " MONOPOLY  ·  Results");

        // Verdict.
        if el >= VERDICT_AT {
            let place = r.daily.as_ref().map(|d| ["1ST PLACE", "2ND PLACE", "3RD PLACE", "4TH PLACE"][d.result.place as usize - 1]);
            let bankrupt = r.standings.iter().any(|(seat, _, _, out)| *seat == 0 && *out);
            let text = match place {
                Some(p) if !bankrupt => p,
                _ if r.won => "YOU WIN!",
                _ => "BANKRUPT",
            };
            let pop = ease_out_back(progress(self.opened + Duration::from_millis(VERDICT_AT), now, 400));
            let w = bigtext::width(text);
            let x = x0 + (c.width as i32 - w) / 2;
            let y = top + ((1.0 - pop) * 3.0) as i32;
            bigtext::draw_shadowed(buf, x, y, text, Color::Rgb(30, 30, 40), |col, row| {
                if r.won {
                    anim::rainbow(t * 0.6 + col as f32 * 0.025 + row as f32 * 0.04)
                } else {
                    mix(theme::RED, theme::FAINT, 0.2 * pulse(t + col as f32 * 0.05, 3.0))
                }
            });
            let sub = if let Some(d) = &r.daily {
                format!(
                    "Daily challenge ({}), attempt {} of {}: worth {} after {} rounds.",
                    d.twist,
                    d.attempt,
                    config::DAILY.attempts,
                    b.money(d.result.net_worth),
                    r.rounds
                )
            } else if r.won {
                format!(
                    "Last one standing after {} rounds on {}, worth {}.",
                    r.rounds,
                    r.difficulty.name(),
                    b.money(r.net_worth)
                )
            } else {
                format!("You went bankrupt in round {}. XP from bankrupting bots is yours to keep.", r.rounds)
            };
            put_centered(buf, c, top + 6, &sub, fg(theme::DIM));
        }

        // Final standings, counting up.
        if el >= TABLE_AT {
            let k = ease_out_cubic((el - TABLE_AT) as f32 / COUNT_MS as f32);
            let tw = 70i32;
            let tx = x0 + (c.width as i32 - tw) / 2;
            let ty = top + 8;
            let pr = Rect::new(tx as u16, ty as u16, tw as u16, r.standings.len() as u16 + 4);
            ui::panel(buf, pr, theme::PANEL, Some(("FINAL NET WORTH", theme::TEXT)), None);
            for (i, (seat, name, nw, out)) in r.standings.iter().enumerate() {
                let y = ty + 2 + i as i32;
                let (glyph, color) = piece(*seat, s.save.profile.skin);
                let place = format!("{}.", i + 1);
                put(buf, tx + 3, y, &place, fg(theme::DIM));
                put(buf, tx + 7, y, glyph, bold(if *out { theme::FAINT } else { color }));
                put(buf, tx + 9, y, name, bold(if *out { theme::FAINT } else { color }));
                if *out {
                    put(buf, tx + 20, y, "bankrupt", fg(theme::RED));
                } else if *seat != 0 {
                    let peak = r.bot_peaks.get(*seat as usize - 1).copied().unwrap_or(0);
                    put(buf, tx + 20, y, &format!("peak {}", b.money(peak)), fg(theme::DIM));
                }
                let shown = (*nw as f32 * k).round() as i64;
                put_right(buf, tx + tw - 4, y, &b.money(shown), bold(theme::TEXT));
            }
        }

        // XP breakdown (for a daily: the tokens it would pay).
        let panel = Rect::new((x0 + (c.width as i32 - 70) / 2) as u16, (top + 16) as u16, 70, 11);
        if el >= LINES_AT && let Some(d) = &r.daily {
            self.render_daily_tokens(buf, panel, d, s);
        } else if el >= LINES_AT {
            ui::panel(buf, panel, theme::PANEL, Some(("XP", theme::ACCENT)), None);
            let (px, py) = (panel.x as i32 + 3, panel.y as i32 + 1);
            let right = panel.right() as i32 - 4;
            let mut lines: Vec<(String, String, Color)> = Vec::new();
            if r.bankrupt_xp > 0 {
                lines.push(("Bankrupting bots (already added)".into(), format!("{} XP", r.bankrupt_xp), theme::DIM));
            }
            if r.won {
                lines.push((format!("Win on {}", r.difficulty.name()), format!("{} XP", r.base_xp), theme::TEXT));
                lines.push((
                    format!("Margin {} ({} per 100)", b.money(r.margin), config::margin_xp_per_100(r.difficulty)),
                    format!("+{} XP", r.margin_xp),
                    theme::TEXT,
                ));
                lines.push((
                    format!("Speed: {} rounds", r.rounds),
                    format!("+{} XP", r.speed_xp),
                    theme::TEXT,
                ));
                if r.advice_used > 0 {
                    lines.push((format!("Advice: {} used", r.advice_used), format!("-{} XP", r.advice_xp), theme::RED));
                }
                if r.doubled {
                    lines.push(("Double XP active".into(), "x2".into(), theme::ACCENT));
                }
                lines.push(("Total for the win".into(), format!("{} XP", r.win_xp), theme::GOLD));
            } else {
                lines.push(("No win XP this time.".into(), String::new(), theme::DIM));
                if r.advice_used > 0 {
                    lines.push((format!("Advice: {} used", r.advice_used), format!("-{} tokens", r.advice_tokens), theme::RED));
                }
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

        // Level bar filling up (possibly across several levels).
        if el >= LINES_AT && r.daily.is_none() {
            let (level, xp) = simulate(r.start_level, r.start_xp, self.gained_so_far(now));
            let need = config::xp_to_next(level);
            let y = top + 29;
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

        // How the match went, in a few lines.
        if el >= RECAP_AT && !r.recap.is_empty() {
            // As wide as the panels above, wrapped, and no taller than the room left.
            let w = 70i32;
            let mut rows: Vec<(usize, String, Option<Color>)> = Vec::new();
            for (i, (label, text)) in r.recap.iter().enumerate() {
                for (j, line) in ui::wrap(&format!("{label}: {text}"), w as usize - 6).into_iter().enumerate() {
                    rows.push((i, line, (j == 0).then(|| recap_color(label))));
                }
            }
            let room = (c.bottom() as i32 - 3 - (top + 32) - 2).max(1) as usize;
            rows.truncate(room);
            let rp = Rect::new((x0 + (c.width as i32 - w) / 2) as u16, (top + 32) as u16, w as u16, rows.len() as u16 + 2);
            ui::panel(buf, rp, theme::PANEL, Some(("RECAP", theme::TEXT)), None);
            for (row, (i, line, label_color)) in rows.iter().enumerate() {
                if el < RECAP_AT + *i as u64 * 160 {
                    break;
                }
                let (x, y) = (rp.x as i32 + 3, rp.y as i32 + 1 + row as i32);
                put(buf, x, y, line, fg(theme::TEXT));
                if let Some(color) = label_color
                    && let Some(end) = line.find(':')
                {
                    put(buf, x, y, &line[..=end], bold(*color));
                }
            }
        }

        if el >= BADGES_AT && !r.badges.is_empty() {
            self.render_badges(buf, c, top, s);
        }

        let done = el >= self.end_ms();
        let back = if r.daily.is_some() { "back to the daily" } else { "back to menu" };
        hints(buf, c, c.bottom() as i32 - 2, &[("Enter", if done { back } else { "skip" })]);
    }
}
