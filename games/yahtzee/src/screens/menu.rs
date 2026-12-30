use arcade::anim::{self, elapsed_ms, mix, pulse};
use crate::app::{Nav, Screen, Services, render_status_strip};
use crate::game::ROUNDS;
use crate::screens::{
    difficulty::DifficultyScreen, game::GameScreen, help::HelpScreen, shop::ShopScreen,
    stats::StatsScreen,
};
use arcade::ui::dice::{DIE_W, DieLook, draw_die, draw_shrunk};
use arcade::app::break_hint;
use arcade::ui::menu::MenuList;
use arcade::ui::{bigtext, fg, hints, put_centered, session, theme};
use crossterm::event::KeyEvent;
use rand::RngExt;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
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
    list: MenuList,
    dice: [DecoDie; 5],
    next_roll: Instant,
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
        MenuScreen {
            list: MenuList::new(items(s).len(), s),
            dice,
            next_roll: now + Duration::from_secs(5),
        }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let now = s.now;
        if self.list.update(items(s).len(), s) {
            return Nav::Quit;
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
        let list = items(s);
        let Some(i) = self.list.key(k, list.len(), s) else {
            return Nav::Stay;
        };
        Nav::To(match list[i] {
            Item::Continue => Screen::Game(GameScreen::new(s)),
            Item::NewGame => Screen::Difficulty(DifficultyScreen::new(s)),
            Item::Shop => Screen::Shop(ShopScreen::new(s)),
            Item::Stats => Screen::Stats(StatsScreen::new(s)),
            Item::Help => Screen::Help(HelpScreen::new(s)),
            Item::Quit => return Nav::Quit,
        })
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let on_break = s.on_break();
        let x0 = c.x as i32;
        let y0 = c.y as i32;
        let closing = self.list.closing(s);

        render_status_strip(buf, c, y0, s, "");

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
            session::break_clock(buf, c, y0 + 10, &s.pomodoro, s.wall, t);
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

        session::level_line(buf, c, y0 + 16, &s.save.profile);

        let labels: Vec<String> = items(s)
            .into_iter()
            .map(|item| match item {
                Item::Continue => {
                    let m = s.save.current_match.as_ref().unwrap();
                    format!("Continue  (vs {} bot, round {}/{ROUNDS})", m.difficulty.name(), m.round.min(ROUNDS))
                }
                Item::NewGame => "New game".into(),
                Item::Shop => "Shop".into(),
                Item::Stats => "Stats".into(),
                Item::Help => "How to play".into(),
                Item::Quit => s.quit_label.into(),
            })
            .collect();
        self.list.render(buf, c, y0 + 18 + (6 - labels.len() as i32), 44, &labels, s);

        session::panels(buf, c, y0 + 25, &s.pomodoro, Some(&s.save.profile), s.wall, t);
        if on_break {
            break_hint(buf, c, y0 + 29, s);
        } else {
            hints(buf, c, y0 + 29, &[("↑↓", "choose"), ("Enter", "select"), ("M", "sound on/off")]);
        }
    }
}
