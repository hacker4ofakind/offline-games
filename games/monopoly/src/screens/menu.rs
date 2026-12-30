use crate::anim::{self, elapsed_ms, hash01, mix, pulse};
use crate::app::{Nav, Screen, Services, render_status_strip};
use crate::game::board::{self, Kind};
use crate::screens::{
    game::GameScreen, help::HelpScreen, settings::SettingsScreen, setup::SetupScreen,
    shop::ShopScreen, stats::StatsScreen, badges::BadgesScreen, daily::DailyScreen,
};
use crate::sound::Sfx;
use crate::ui::board::piece;
use crate::ui::{self, bigtext, bold, fg, group_color, hints, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Continue,
    NewMatch,
    Daily,
    Shop,
    Stats,
    Badges,
    Settings,
    Help,
    Quit,
}

pub struct MenuScreen {
    selected: usize,
    moved_at: Instant,
    closing: Option<Instant>,
}

fn items(s: &Services) -> Vec<Item> {
    let mut v = Vec::new();
    if s.save.current_match.is_some() {
        v.push(Item::Continue);
    }
    v.extend([
        Item::NewMatch,
        Item::Daily,
        Item::Shop,
        Item::Stats,
        Item::Badges,
        Item::Settings,
        Item::Help,
        Item::Quit,
    ]);
    v
}

impl MenuScreen {
    pub fn new(s: &Services) -> Self {
        let list = items(s);
        let selected = if s.on_break() { list.len() - 1 } else { 0 };
        MenuScreen {
            selected,
            moved_at: s.now,
            closing: None,
        }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        if let Some(at) = self.closing {
            return if elapsed_ms(at, s.now) > 520 {
                Nav::Quit
            } else {
                Nav::Stay
            };
        }
        if s.on_break() {
            self.selected = items(s).len() - 1;
        } else {
            self.selected = self.selected.min(items(s).len() - 1);
        }
        Nav::Stay
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        if self.closing.is_some() {
            return Nav::Stay;
        }
        let list = items(s);
        let on_break = s.on_break();
        match k.code {
            KeyCode::Up | KeyCode::Char('k') if !on_break => {
                self.selected = (self.selected + list.len() - 1) % list.len();
                self.moved_at = s.now;
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab if !on_break => {
                self.selected = (self.selected + 1) % list.len();
                self.moved_at = s.now;
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let item = list[self.selected];
                // A break blocks everything except quitting.
                if on_break && item != Item::Quit {
                    return Nav::Stay;
                }
                s.play(Sfx::Click);
                return match item {
                    Item::Continue => Nav::To(Screen::Game(GameScreen::new(s))),
                    Item::NewMatch => Nav::To(Screen::Setup(SetupScreen::new(s))),
                    Item::Daily => Nav::To(Screen::Daily(DailyScreen::new(s))),
                    Item::Shop => Nav::To(Screen::Shop(ShopScreen::new(s))),
                    Item::Stats => Nav::To(Screen::Stats(StatsScreen::new(s))),
                    Item::Badges => Nav::To(Screen::Badges(BadgesScreen::new(s))),
                    Item::Settings => Nav::To(Screen::Settings(SettingsScreen::new(s))),
                    Item::Help => Nav::To(Screen::Help(HelpScreen::new(s))),
                    Item::Quit => {
                        s.persist();
                        self.closing = Some(s.now);
                        Nav::Stay
                    }
                };
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let on_break = s.on_break();
        let x0 = c.x as i32;
        let y0 = c.y as i32;
        let closing = self.closing.map(|at| anim::progress(at, s.now, 500));
        let fade = closing.unwrap_or(0.0);
        render_status_strip(buf, c, y0, s, " MONOPOLY ");

        let block = 27;
        let top = y0 + 2 + ((c.height as i32 - 2 - block - 9) / 2).max(0);

        // Title on the classic red band, with a light sweep.
        let title = "MONOPOLY";
        let tw = bigtext::width(title);
        let band_w = tw + 10;
        let bx = x0 + (c.width as i32 - band_w) / 2;
        let band = if on_break {
            mix(theme::CALM, theme::HEADER_BG, 0.65)
        } else {
            theme::LOGO_RED
        };
        for row in 0..7 {
            ui::set_bg(buf, bx, top + row, band_w, mix(band, theme::HEADER_BG, fade));
        }
        let sweep = (t * 20.0) % 110.0 - 25.0;
        bigtext::draw(buf, bx + 5, top + 1, title, |col, row| {
            let base = if on_break {
                mix(theme::CALM, theme::TEXT, 0.35 + 0.25 * pulse(t + col as f32 * 0.05, 4.0))
            } else {
                Color::Rgb(250, 246, 236)
            };
            let glint = (1.0 - ((col as f32 - sweep + row as f32).abs() / 4.0)).max(0.0);
            mix(mix(base, theme::GOLD, glint * 0.85), theme::HEADER_BG, fade)
        });
        let sub = if on_break {
            "~ break time ~".to_string()
        } else {
            format!("you vs three bots  ·  {} board", s.save.settings.board.title())
        };
        put_centered(buf, c, top + 8, &sub, fg(if on_break { theme::CALM } else { theme::DIM }));

        if on_break {
            self.render_break_clock(buf, c, top + 10, s);
        } else {
            render_ring(buf, c, top + 10, s);
        }

        // Level & XP.
        let p = &s.save.profile;
        let need = p.xp_needed();
        let level = format!("Level {}", p.level);
        let xp = format!("{} / {} XP", p.xp, need);
        let tokens = format!("{} tokens", p.tokens);
        let bar_w = 28u16;
        let line_w = level.len() as i32 + 2 + bar_w as i32 + 2 + xp.len() as i32 + 5 + tokens.len() as i32;
        let mut lx = x0 + (c.width as i32 - line_w) / 2;
        let ly = top + 15;
        put(buf, lx, ly, &level, bold(theme::GOLD));
        lx += level.len() as i32 + 2;
        ui::bar(buf, lx, ly, bar_w, p.xp as f32 / need as f32, theme::ACCENT, theme::PLAYER);
        lx += bar_w as i32 + 2;
        put(buf, lx, ly, &xp, fg(theme::TEXT));
        lx += xp.len() as i32;
        put(buf, lx + 2, ly, "·", fg(theme::FAINT));
        put(buf, lx + 5, ly, &tokens, bold(theme::GOLD));

        // Menu items.
        let list = items(s);
        let mw = 56;
        let mx = x0 + (c.width as i32 - mw) / 2;
        let my = top + 17 + (7 - list.len() as i32).max(-2);
        for (i, item) in list.iter().enumerate() {
            let y = my + i as i32 + 1;
            let sel = i == self.selected;
            let disabled = on_break && *item != Item::Quit;
            let label = match item {
                Item::Continue => {
                    let m = s.save.current_match.as_ref().unwrap();
                    format!(
                        "Continue  ({}, round {}, {} cash)",
                        m.difficulty.name(),
                        m.game.human_turns.max(1),
                        s.save.settings.board.money(m.game.players[0].cash)
                    )
                }
                Item::NewMatch => "New match".into(),
                Item::Daily => {
                    let d = &s.save.profile.daily;
                    let twist = crate::daily::Twist::of(crate::daily::today()).name();
                    let state = if d.completed {
                        "done for today".to_string()
                    } else if d.attempts == 0 {
                        "new".to_string()
                    } else {
                        format!("{} of {} tries", d.attempts, crate::config::DAILY.attempts)
                    };
                    format!("Daily challenge  ({twist} · {state})")
                }
                Item::Shop => "Shop".into(),
                Item::Stats => "Stats".into(),
                Item::Badges => {
                    let p = &s.save.profile;
                    let new = p.badges.iter().filter(|e| !e.seen).count();
                    let mut l = format!("Badges  ({} of {})", p.badges.len(), crate::badges::Badge::ALL.len());
                    if new > 0 {
                        l.push_str(&format!("  ·  {new} new"));
                    }
                    l
                }
                Item::Settings => "Settings".into(),
                Item::Help => "How to play".into(),
                Item::Quit => "Quit".into(),
            };
            if sel {
                let grow = anim::ease_out_cubic(anim::progress(self.moved_at, s.now, 180));
                let w = (mw as f32 * (0.4 + 0.6 * grow)) as i32;
                ui::set_bg(buf, mx + (mw - w) / 2, y, w, theme::HILITE_BG);
                let bob = (pulse(t, 1.2) * 1.5) as i32;
                put(buf, mx + 2 + bob, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
            }
            let style = if disabled {
                Style::new().fg(theme::FAINT).add_modifier(Modifier::CROSSED_OUT)
            } else if sel {
                bold(theme::TEXT)
            } else {
                fg(theme::DIM)
            };
            put(buf, mx + 6, y, &label, style);
        }

        self.render_sessions(buf, c, s);

        let hy = c.bottom() as i32 - 2;
        if on_break {
            put_centered(buf, c, hy, "Only Quit is available during your break.", fg(theme::DIM));
        } else {
            hints(buf, c, hy, &[("↑↓", "choose"), ("Enter", "select"), ("M", "sound on/off")]);
        }
    }

    fn render_break_clock(&self, buf: &mut Buffer, c: Rect, y: i32, s: &Services) {
        let t = s.t();
        let left = s.save.pomodoro.remaining_ms(s.wall);
        let clock = ui::fmt_mmss(left);
        let w = bigtext::width(&clock);
        let x = c.x as i32 + (c.width as i32 - w) / 2;
        // Slow "breathing" colour: follow it with your breath if you like.
        let breathe = pulse(t, 8.0);
        bigtext::draw(buf, x, y - 1, &clock, |col, _| {
            let shimmer = hash01(col as u32, (t * 2.0) as u32) * 0.08;
            mix(theme::FAINT, theme::CALM, 0.45 + 0.55 * breathe + shimmer)
        });
        put_centered(
            buf,
            c,
            y + 4,
            if breathe > 0.5 { "breathe in ..." } else { "... breathe out" },
            fg(mix(theme::FAINT, theme::CALM, 0.3 + 0.7 * (breathe - 0.5).abs() * 2.0)),
        );
    }

    fn render_sessions(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let pomo = &s.save.pomodoro;
        let dxp = s.save.profile.double_xp_progress(s.wall);
        let y = c.bottom() as i32 - 7;
        let full_w = (c.width as i32 - 4).min(150);
        let x = c.x as i32 + (c.width as i32 - full_w) / 2;
        let w = if dxp.is_some() { (full_w - 2) / 2 } else { full_w };

        let (e, total) = pomo.progress(s.wall);
        let remaining = total - e;
        let mins = |ms: u64| ms / 60_000;
        let (title, color, from, to, text) = if pomo.on_break() {
            (
                "BREAK",
                theme::CALM,
                theme::CALM,
                theme::GREEN,
                format!("{} of {} min into your break  ·  {} left", mins(e), mins(total), ui::fmt_mmss(remaining)),
            )
        } else {
            (
                "PLAY SESSION",
                theme::GREEN,
                theme::GREEN,
                theme::GOLD,
                format!("{} of {} min played  ·  {} left", mins(e), mins(total), ui::fmt_mmss(remaining)),
            )
        };
        let r = Rect::new(x as u16, y as u16, w as u16, 4);
        ui::panel(buf, r, theme::PANEL, Some((title, color)), None);
        let items = s.save.profile.extra_time_items;
        if items > 0 && !pomo.on_break() {
            let tag = format!(" +10 min items: {items} ");
            put(buf, x + w - 2 - tag.len() as i32, y, &tag, fg(theme::GOLD));
        }
        ui::bar(buf, x + 2, y + 1, (w - 4) as u16, e as f32 / total.max(1) as f32, from, to);
        put(buf, x + 2, y + 2, &text, fg(theme::TEXT));

        if let Some((de, dt)) = dxp {
            let x2 = x + w + 2;
            let r = Rect::new(x2 as u16, y as u16, w as u16, 4);
            let glow = anim::rainbow(s.t() * 0.2);
            ui::panel(buf, r, theme::PANEL, Some(("DOUBLE XP", mix(theme::ACCENT, glow, 0.3))), None);
            ui::bar(buf, x2 + 2, y + 1, (w - 4) as u16, de as f32 / dt.max(1) as f32, theme::ACCENT, theme::RED);
            let text = format!(
                "{} of {} min used  ·  {} left",
                de / 60_000,
                dt / 60_000,
                ui::fmt_mmss(dt - de)
            );
            put(buf, x2 + 2, y + 2, &text, fg(theme::TEXT));
        }
    }
}

/// A miniature board as a strip of 40 squares with the pieces going round.
fn render_ring(buf: &mut Buffer, c: Rect, y: i32, s: &Services) {
    let t = s.t();
    let cell = 3;
    let w = 40 * cell;
    let x0 = c.x as i32 + (c.width as i32 - w) / 2;
    for pos in 0..40u8 {
        let sp = board::space(pos);
        let color = match (sp.kind, sp.group) {
            (Kind::Street, Some(g)) => group_color(g),
            (Kind::Railroad, _) => theme::DIM,
            (Kind::Chance | Kind::Chest, _) => theme::PANEL,
            (Kind::Go | Kind::Jail | Kind::FreeParking | Kind::GoToJail, _) => theme::GOLD,
            _ => theme::TRACK,
        };
        let shimmer = 0.75 + 0.25 * pulse(t * 0.8 + pos as f32 * 0.15, 3.0);
        put(buf, x0 + pos as i32 * cell, y + 2, "▀▀", fg(mix(theme::HEADER_BG, color, shimmer)));
    }
    // Four pieces hopping round at slightly different paces.
    for seat in 0..4u8 {
        let speed = 2.2 + seat as f32 * 0.37;
        let phase = t * speed + seat as f32 * 9.0;
        let pos = (phase as i32).rem_euclid(40);
        let lift = phase.fract() < 0.35;
        let (glyph, color) = piece(seat, s.save.profile.skin);
        let px = x0 + pos * cell + (seat as i32 % 2);
        put(buf, px, y + if lift { 0 } else { 1 }, glyph, bold(color));
    }
}
