use crate::anim::{self, elapsed_ms, hash01, mix, pulse};
use crate::app::{Nav, Screen, Services, render_status_strip};
use crate::game::ROUNDS;
use crate::screens::{
    difficulty::DifficultyScreen, game::GameScreen, help::HelpScreen, shop::ShopScreen,
    stats::StatsScreen,
};
use crate::sound::Sfx;
use crate::ui::dice::{DIE_W, DieLook, draw_die, draw_shrunk};
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent};
use rand::RngExt;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Continue,
    NewGame,
    Shop,
    Stats,
    Help,
    Quit,
}

#[derive(Clone, Copy)]
struct DecoDie {
    face: u8,
    shown: u8,
    tumble_end: Instant,
    next_flip: Instant,
}

pub struct MenuScreen {
    selected: usize,
    moved_at: Instant,
    dice: [DecoDie; 5],
    next_roll: Instant,
    closing: Option<Instant>,
}

fn items(s: &Services) -> Vec<Item> {
    let mut v = Vec::new();
    if s.save.current_match.is_some() {
        v.push(Item::Continue);
    }
    v.extend([
        Item::NewGame,
        Item::Shop,
        Item::Stats,
        Item::Help,
        Item::Quit,
    ]);
    v
}

impl MenuScreen {
    pub fn new(s: &Services) -> Self {
        let mut rng = rand::rng();
        let now = s.now;
        let dice = std::array::from_fn(|i| {
            let f = rng.random_range(1..=6);
            DecoDie {
                face: f,
                shown: f,
                tumble_end: now + Duration::from_millis(350 + 110 * i as u64),
                next_flip: now,
            }
        });
        let list = items(s);
        let selected = if s.on_break() { list.len() - 1 } else { 0 };
        MenuScreen {
            selected,
            moved_at: now,
            dice,
            next_roll: now + Duration::from_secs(5),
            closing: None,
        }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let now = s.now;
        if let Some(at) = self.closing {
            return if elapsed_ms(at, now) > 520 {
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
        let mut rng = rand::rng();
        if now >= self.next_roll {
            self.next_roll = now + Duration::from_millis(rng.random_range(4500..7000));
            for (i, d) in self.dice.iter_mut().enumerate() {
                d.face = rng.random_range(1..=6);
                d.tumble_end =
                    now + Duration::from_millis(300 + 110 * i as u64 + rng.random_range(0..80));
            }
        }
        for d in &mut self.dice {
            if now < d.tumble_end {
                if now >= d.next_flip {
                    d.shown = rng.random_range(1..=6);
                    d.next_flip = now + Duration::from_millis(70);
                }
            } else {
                d.shown = d.face;
            }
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
                if on_break && item != Item::Quit {
                    return Nav::Stay;
                }
                s.play(Sfx::Click);
                return match item {
                    Item::Continue => Nav::To(Screen::Game(GameScreen::new(s))),
                    Item::NewGame => Nav::To(Screen::Difficulty(DifficultyScreen::new(s))),
                    Item::Shop => Nav::To(Screen::Shop(ShopScreen::new(s))),
                    Item::Stats => Nav::To(Screen::Stats(StatsScreen::new(s))),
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

        render_status_strip(buf, c, y0, s, " YAHTZEE ");

        // Title with a shimmering gradient and a light sweep.
        let title = "YAHTZEE";
        let tw = bigtext::width(title);
        let tx = x0 + (c.width as i32 - tw) / 2;
        let sweep = (t * 22.0) % 90.0 - 20.0;
        let fade = closing.unwrap_or(0.0);
        bigtext::draw_shadowed(
            buf,
            tx,
            y0 + 2,
            title,
            Color::Rgb(40, 34, 20),
            |col, row| {
                let base = if on_break {
                    mix(
                        theme::CALM,
                        theme::FAINT,
                        0.35 + 0.25 * pulse(t + col as f32 * 0.05, 4.0),
                    )
                } else {
                    anim::hsv(
                        0.09 + 0.05 * ((t * 1.3 + col as f32 * 0.18 + row as f32 * 0.3).sin()),
                        0.72,
                        1.0,
                    )
                };
                let glint = (1.0 - ((col as f32 - sweep).abs() / 4.0)).max(0.0);
                mix(
                    mix(base, Color::Rgb(255, 255, 240), glint * 0.8),
                    theme::HEADER_BG,
                    fade,
                )
            },
        );
        let sub = if on_break {
            "~ break time ~"
        } else {
            "five dice  ·  three rolls  ·  thirteen rounds"
        };
        put_centered(
            buf,
            c,
            y0 + 8,
            sub,
            fg(if on_break { theme::CALM } else { theme::DIM }),
        );

        if on_break {
            self.render_break_clock(buf, c, s);
        } else {
            let gap = 3;
            let total = 5 * DIE_W + 4 * gap;
            let dx = x0 + (c.width as i32 - total) / 2;
            for (i, d) in self.dice.iter().enumerate() {
                let x = dx + i as i32 * (DIE_W + gap);
                let tumbling = s.now < d.tumble_end;
                let bob =
                    if tumbling && (elapsed_ms(s.start, s.now) / 70 + i as u64).is_multiple_of(2) {
                        -1
                    } else {
                        0
                    };
                if let Some(p) = closing {
                    let stage = (p * 5.0) as u8 + 1;
                    draw_shrunk(buf, x, y0 + 10, d.shown, stage, theme::DIE);
                    continue;
                }
                let all_same = self.dice.iter().all(|o| o.face == d.face) && !tumbling;
                let mut look = DieLook::plain(d.shown);
                look.single_line = tumbling && (elapsed_ms(s.start, s.now) / 90).is_multiple_of(2);
                look.border = if all_same {
                    anim::rainbow(t * 0.8 + i as f32 * 0.2)
                } else {
                    mix(theme::DIE, theme::DIM, 0.35)
                };
                look.pip = mix(theme::DIE, theme::DIM, 0.2);
                draw_die(buf, x, y0 + 10 + bob, look);
            }
        }

        // Level & XP.
        let p = &s.save.profile;
        let need = p.xp_needed();
        let level = format!("Level {}", p.level);
        let xp = format!("{} / {} XP", p.xp, need);
        let tokens = format!("{} tokens", p.tokens);
        let bar_w = 28u16;
        let line_w =
            level.len() as i32 + 2 + bar_w as i32 + 2 + xp.len() as i32 + 5 + tokens.len() as i32;
        let mut lx = x0 + (c.width as i32 - line_w) / 2;
        put(buf, lx, y0 + 16, &level, bold(theme::GOLD));
        lx += level.len() as i32 + 2;
        ui::bar(
            buf,
            lx,
            y0 + 16,
            bar_w,
            p.xp as f32 / need as f32,
            theme::ACCENT,
            theme::PLAYER,
        );
        lx += bar_w as i32 + 2;
        put(buf, lx, y0 + 16, &xp, fg(theme::TEXT));
        lx += xp.len() as i32;
        put(buf, lx + 2, y0 + 16, "·", fg(theme::FAINT));
        put(buf, lx + 5, y0 + 16, &tokens, bold(theme::GOLD));

        // Menu items.
        let list = items(s);
        let mw = 44;
        let mx = x0 + (c.width as i32 - mw) / 2;
        let my = y0 + 18 + (6 - list.len() as i32);
        for (i, item) in list.iter().enumerate() {
            let y = my + i as i32;
            let sel = i == self.selected;
            let disabled = on_break && *item != Item::Quit;
            let label = match item {
                Item::Continue => {
                    let m = s.save.current_match.as_ref().unwrap();
                    format!(
                        "Continue  (vs {} bot, round {}/{})",
                        m.difficulty.name(),
                        m.round.min(ROUNDS),
                        ROUNDS
                    )
                }
                Item::NewGame => "New game".into(),
                Item::Shop => "Shop".into(),
                Item::Stats => "Stats".into(),
                Item::Help => "How to play".into(),
                Item::Quit => "Quit".into(),
            };
            if sel {
                let grow = anim::ease_out_cubic(anim::progress(self.moved_at, s.now, 180));
                let w = (mw as f32 * (0.4 + 0.6 * grow)) as i32;
                ui::set_bg(buf, mx + (mw - w) / 2, y, w, theme::HILITE_BG);
                let bob = (pulse(t, 1.2) * 1.5) as i32;
                put(
                    buf,
                    mx + 2 + bob,
                    y,
                    "▶",
                    bold(theme::GOLD).bg(theme::HILITE_BG),
                );
            }
            let style = if disabled {
                Style::new()
                    .fg(theme::FAINT)
                    .add_modifier(Modifier::CROSSED_OUT)
            } else if sel {
                bold(theme::TEXT)
            } else {
                fg(theme::DIM)
            };
            put(buf, mx + 6, y, &label, style);
        }

        self.render_sessions(buf, c, s);

        if on_break {
            put_centered(
                buf,
                c,
                y0 + 29,
                "Only Quit is available during your break.",
                fg(theme::DIM),
            );
        } else {
            hints(
                buf,
                c,
                y0 + 29,
                &[("↑↓", "choose"), ("Enter", "select"), ("M", "sound on/off")],
            );
        }
    }

    fn render_break_clock(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let left = s.save.pomodoro.remaining_ms(s.wall);
        let clock = ui::fmt_mmss(left);
        let w = bigtext::width(&clock);
        let x = c.x as i32 + (c.width as i32 - w) / 2;
        // Slow "breathing" colour: follow it with your breath if you like.
        let breathe = pulse(t, 8.0);
        bigtext::draw(buf, x, c.y as i32 + 10, &clock, |col, _| {
            let shimmer = hash01(col as u32, (t * 2.0) as u32) * 0.08;
            mix(theme::FAINT, theme::CALM, 0.45 + 0.55 * breathe + shimmer)
        });
        put_centered(
            buf,
            c,
            c.y as i32 + 15,
            if breathe > 0.5 {
                "breathe in ..."
            } else {
                "... breathe out"
            },
            fg(mix(
                theme::FAINT,
                theme::CALM,
                0.3 + 0.7 * (breathe - 0.5).abs() * 2.0,
            )),
        );
    }

    fn render_sessions(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let pomo = &s.save.pomodoro;
        let dxp = s.save.profile.double_xp_progress(s.wall);
        let y = c.y as i32 + 25;
        let full_w = c.width as i32 - 4;
        let w = if dxp.is_some() {
            (full_w - 2) / 2
        } else {
            full_w
        };
        let x = c.x as i32 + 2;

        let (e, total) = pomo.progress(s.wall);
        let remaining = total - e;
        let mins = |ms: u64| ms / 60_000;
        let (title, color, from, to, text) = if pomo.on_break() {
            (
                "BREAK",
                theme::CALM,
                theme::CALM,
                theme::GREEN,
                format!(
                    "{} of {} min into your break  ·  {} left",
                    mins(e),
                    mins(total),
                    ui::fmt_mmss(remaining)
                ),
            )
        } else {
            (
                "PLAY SESSION",
                theme::GREEN,
                theme::GREEN,
                theme::GOLD,
                format!(
                    "{} of {} min played  ·  {} left",
                    mins(e),
                    mins(total),
                    ui::fmt_mmss(remaining)
                ),
            )
        };
        let r = Rect::new(x as u16, y as u16, w as u16, 4);
        ui::panel(buf, r, theme::PANEL, Some((title, color)), None);
        let items = s.save.profile.extra_time_items;
        if items > 0 && !pomo.on_break() {
            let tag = format!(" +10 min items: {items} ");
            put(buf, x + w - 2 - tag.len() as i32, y, &tag, fg(theme::GOLD));
        }
        ui::bar(
            buf,
            x + 2,
            y + 1,
            (w - 4) as u16,
            e as f32 / total.max(1) as f32,
            from,
            to,
        );
        put(buf, x + 2, y + 2, &text, fg(theme::TEXT));

        if let Some((de, dt)) = dxp {
            let x2 = x + w + 2;
            let r = Rect::new(x2 as u16, y as u16, w as u16, 4);
            let glow = anim::rainbow(s.t() * 0.2);
            ui::panel(
                buf,
                r,
                theme::PANEL,
                Some(("DOUBLE XP", mix(theme::ACCENT, glow, 0.3))),
                None,
            );
            ui::bar(
                buf,
                x2 + 2,
                y + 1,
                (w - 4) as u16,
                de as f32 / dt.max(1) as f32,
                theme::ACCENT,
                theme::RED,
            );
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
