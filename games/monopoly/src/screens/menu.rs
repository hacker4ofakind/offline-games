use arcade::anim::{mix, pulse};
use crate::app::{Nav, Screen, Services, render_status_strip};
use crate::game::board::{self, Kind};
use crate::screens::{
    game::GameScreen, help::HelpScreen, settings::SettingsScreen, setup::SetupScreen,
    shop::ShopScreen, stats::StatsScreen, badges::BadgesScreen, daily::DailyScreen,
};
use arcade::app::break_hint;
use crate::ui::board::piece;
use crate::ui::menu::MenuList;
use crate::ui::{self, bigtext, bold, fg, group_color, hints, put, put_centered, session, theme};
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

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
    list: MenuList,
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
        MenuScreen { list: MenuList::new(items(s).len(), s) }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        if self.list.update(items(s).len(), s) { Nav::Quit } else { Nav::Stay }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let list = items(s);
        let Some(i) = self.list.key(k, list.len(), s) else {
            return Nav::Stay;
        };
        Nav::To(match list[i] {
            Item::Continue => Screen::Game(GameScreen::new(s)),
            Item::NewMatch => Screen::Setup(SetupScreen::new(s)),
            Item::Daily => Screen::Daily(DailyScreen::new(s)),
            Item::Shop => Screen::Shop(ShopScreen::new(s)),
            Item::Stats => Screen::Stats(StatsScreen::new(s)),
            Item::Badges => Screen::Badges(BadgesScreen::new(s)),
            Item::Settings => Screen::Settings(SettingsScreen::new(s)),
            Item::Help => Screen::Help(HelpScreen::new(s)),
            Item::Quit => return Nav::Quit,
        })
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let on_break = s.on_break();
        let x0 = c.x as i32;
        let y0 = c.y as i32;
        let fade = self.list.closing(s).unwrap_or(0.0);
        render_status_strip(buf, c, y0, s, "");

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
            session::break_clock(buf, c, top + 9, &s.pomodoro, s.wall, t);
        } else {
            draw_track(buf, c, top + 10, t, 40, s.save.profile.skin);
        }

        session::level_line(buf, c, top + 15, &s.save.profile);

        let labels: Vec<String> = items(s)
            .into_iter()
            .map(|item| match item {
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
                Item::Quit => s.quit_label.into(),
            })
            .collect();
        let my = top + 18 + (7 - labels.len() as i32).max(-2);
        self.list.render(buf, c, my, 56, &labels, s);

        session::panels(buf, c, c.bottom() as i32 - 7, &s.pomodoro, Some(&s.save.profile), s.wall, t);
        let hy = c.bottom() as i32 - 2;
        if on_break {
            break_hint(buf, c, hy, s);
        } else {
            hints(buf, c, hy, &[("↑↓", "choose"), ("Enter", "select"), ("M", "sound on/off")]);
        }
    }
}

/// A miniature board as a strip of the first `spaces` squares, with the
/// pieces going round. Four rows.
pub fn draw_track(buf: &mut Buffer, c: Rect, y: i32, t: f32, spaces: u8, skin: Option<usize>) {
    let cell = 3;
    let x0 = c.x as i32 + (c.width as i32 - spaces as i32 * cell + 1) / 2;
    for pos in 0..spaces {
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
        let phase = t * (2.2 + seat as f32 * 0.37) + seat as f32 * 9.0;
        let pos = (phase as i32).rem_euclid(spaces as i32);
        let lift = t > 0.0 && phase.fract() < 0.35;
        let (glyph, color) = piece(seat, skin);
        put(buf, x0 + pos * cell + (seat as i32 % 2), y + if lift { 0 } else { 1 }, glyph, bold(color));
    }
}
