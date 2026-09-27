use crate::anim::{
    self, ease_in_out, ease_out_back, ease_out_cubic, elapsed_ms, mix, progress, pulse,
};
use crate::app::{Nav, Services, render_status_strip};
use crate::config;
use crate::profile::MatchReward;
use crate::sound::Sfx;
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, theme};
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
        if self.r.xp > 0 {
            XP_AT + XP_MS + 400
        } else {
            LINES_AT + 600
        }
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
                std::cmp::Ordering::Greater => Sfx::Win,
                std::cmp::Ordering::Less => Sfx::Lose,
                std::cmp::Ordering::Equal => Sfx::Score,
            });
        }
        let (level, _) = simulate(
            self.r.start_level,
            self.r.start_xp,
            self.gained_so_far(s.now),
        );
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
            return Nav::menu(s);
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let now = s.now;
        let t = s.t();
        let el = elapsed_ms(self.opened, now);
        let r = &self.r;
        let (x0, y0) = (c.x as i32, c.y as i32);
        render_status_strip(buf, c, y0, s, " YAHTZEE  ·  Results");

        // Verdict.
        if el >= VERDICT_AT {
            let (text, color) = match r.player.cmp(&r.bot) {
                std::cmp::Ordering::Greater => ("YOU WIN!", theme::GOLD),
                std::cmp::Ordering::Less => ("BOT WINS", theme::BOT),
                std::cmp::Ordering::Equal => ("TIE", theme::DIM),
            };
            let pop = ease_out_back(progress(
                self.opened + Duration::from_millis(VERDICT_AT),
                now,
                400,
            ));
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
        put(buf, lx, y0 + 9, "You", bold(theme::PLAYER));
        put(buf, lx + 5, y0 + 9, &format!("{p:>3}"), bold(theme::TEXT));
        put(buf, lx + 9, y0 + 9, "  ·  ", fg(theme::FAINT));
        put(buf, lx + 14, y0 + 9, &format!("{b:<3}"), bold(theme::TEXT));
        put(
            buf,
            lx + 19,
            y0 + 9,
            &format!("{} bot", r.difficulty.name()),
            bold(theme::BOT),
        );
        if el >= COUNT_MS {
            let margin = r.player.abs_diff(r.bot);
            let txt = match r.player.cmp(&r.bot) {
                std::cmp::Ordering::Greater => format!("You won by {margin} points"),
                std::cmp::Ordering::Less => format!("You lost by {margin} points"),
                std::cmp::Ordering::Equal => "Dead even!".to_string(),
            };
            put_centered(buf, c, y0 + 10, &txt, fg(theme::DIM));
        }

        // XP breakdown.
        let panel = Rect::new(c.x + 20, c.y + 12, 60, 8);
        if el >= LINES_AT {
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
                lines.push((
                    format!("Win vs {} bot", r.difficulty.name()),
                    format!("{base} XP"),
                    theme::TEXT,
                ));
                lines.push((
                    format!("Margin {margin} x {mult}"),
                    format!("+{} XP", r.base_xp - base),
                    theme::TEXT,
                ));
                if r.doubled {
                    lines.push(("Double XP active".into(), "x2".into(), theme::ACCENT));
                }
                lines.push(("Total".into(), format!("{} XP", r.xp), theme::GOLD));
            } else {
                lines.push(("No XP this time.".into(), String::new(), theme::DIM));
                lines.push((
                    "Losing never takes anything away.".into(),
                    String::new(),
                    theme::DIM,
                ));
                lines.push(("Rematch?".into(), String::new(), theme::TEXT));
            }
            for (i, (l, v, color)) in lines.iter().enumerate() {
                let appear = LINES_AT + i as u64 * 220;
                if el < appear {
                    break;
                }
                let slide = 1.0
                    - ease_out_cubic(progress(
                        self.opened + Duration::from_millis(appear),
                        now,
                        250,
                    ));
                let dx = (slide * 6.0) as i32;
                put(buf, px + dx, py + 1 + i as i32, l, fg(*color));
                put_right(buf, right + dx, py + 1 + i as i32, v, bold(*color));
            }
        }

        // Level bar filling up (possibly across several levels).
        if el >= LINES_AT {
            let (level, xp) = simulate(r.start_level, r.start_xp, self.gained_so_far(now));
            let need = config::xp_to_next(level);
            let y = y0 + 22;
            let label = format!("Level {level}");
            let bar_w = 44u16;
            let total_w = label.len() as i32 + 2 + bar_w as i32 + 2 + 15;
            let lx = x0 + (c.width as i32 - total_w) / 2;
            let flash = self
                .level_flash
                .map(|at| progress(at, now, 900))
                .unwrap_or(1.0);
            let lc = mix(Color::Rgb(255, 255, 255), theme::GOLD, flash);
            put(buf, lx, y, &label, bold(lc));
            let bx = lx + label.len() as i32 + 2;
            ui::bar(
                buf,
                bx,
                y,
                bar_w,
                xp as f32 / need as f32,
                theme::ACCENT,
                theme::PLAYER,
            );
            put(
                buf,
                bx + bar_w as i32 + 2,
                y,
                &format!("{xp} / {need} XP"),
                fg(theme::TEXT),
            );

            if self.levels_played > 0 {
                let tokens: u64 = r
                    .level_ups
                    .iter()
                    .take(self.levels_played)
                    .map(|u| u.tokens)
                    .sum();
                let txt = format!("LEVEL UP!  Level {level}  ·  +{tokens} tokens");
                let x = x0 + (c.width as i32 - txt.len() as i32) / 2;
                let lift = if flash < 1.0 {
                    ((1.0 - flash) * 2.0) as i32
                } else {
                    0
                };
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
        hints(
            buf,
            c,
            y0 + 29,
            &[("Enter", if done { "back to menu" } else { "skip" })],
        );
    }
}
