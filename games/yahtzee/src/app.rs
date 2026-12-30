//! What makes the shared shell Yahtzee: its screens, questions and rewards.

use crate::bot::solver::Strategy;
use crate::config;
use crate::game::{Difficulty, Match, ROUNDS};
use crate::profile::{MatchReward, ShopItem};
use crate::save::{self, SaveData};
use crate::screens::{
    difficulty::DifficultyScreen, game::GameScreen, help::HelpScreen, menu::MenuScreen, results::ResultsScreen,
    shop::ShopScreen, stats::StatsScreen,
};
use crate::sound::{self, sfx};
use arcade::ui::dice::{DIE_W, DieLook, draw_die};
use arcade::ui::theme;
use arcade::{Info, Progression, Question, anim};
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub use arcade::app::render_status_strip;

pub struct Yahtzee;
pub type App = arcade::App<Yahtzee>;
pub type Services = arcade::Services<Yahtzee>;
pub type Nav = arcade::Nav<Screen>;

pub fn to_menu(s: &Services) -> Nav {
    Nav::To(Screen::Menu(MenuScreen::new(s)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    WaitToken,
    AbandonGame(Difficulty),
    Buy(ShopItem),
}

/// The Hard bot, prepared in the background: loads the cached table, or
/// solves the game (about a second on a modern CPU) and caches it.
pub struct HardBot {
    strategy: Arc<OnceLock<Strategy>>,
    progress: Arc<AtomicU32>,
}

impl HardBot {
    fn prepare(persist: bool) -> HardBot {
        let bot = HardBot { strategy: Arc::default(), progress: Arc::default() };
        let (strategy, progress) = (bot.strategy.clone(), bot.progress.clone());
        std::thread::spawn(move || {
            let path = save::strategy_path();
            let cached = if persist { Strategy::load(&path) } else { None };
            let solved = cached.unwrap_or_else(|| {
                let s = Strategy::solve(&progress);
                if persist {
                    let _ = path.parent().map(std::fs::create_dir_all);
                    let _ = s.save(&path);
                }
                s
            });
            progress.store(1000, Ordering::Relaxed);
            let _ = strategy.set(solved);
        });
        bot
    }

    pub fn strategy(&self) -> Option<&Strategy> {
        self.strategy.get()
    }

    /// Preparation progress, 0..=1.
    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

pub enum Screen {
    Menu(MenuScreen),
    Difficulty(DifficultyScreen),
    Game(GameScreen),
    Shop(ShopScreen),
    Stats(StatsScreen),
    Help(HelpScreen),
    Results(ResultsScreen),
}

impl arcade::Screen<Yahtzee> for Screen {
    fn update(&mut self, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.update(s),
            Screen::Game(x) => x.update(s),
            Screen::Shop(x) => x.update(s),
            Screen::Results(x) => x.update(s),
            // A break started in another game closes these too.
            Screen::Difficulty(_) | Screen::Stats(_) | Screen::Help(_) if s.on_break() => to_menu(s),
            Screen::Difficulty(_) | Screen::Stats(_) | Screen::Help(_) => Nav::Stay,
        }
    }

    fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.key(k, s),
            Screen::Difficulty(x) => x.key(k, s),
            Screen::Game(x) => x.key(k, s),
            Screen::Shop(x) => x.key(k, s),
            Screen::Stats(x) => x.key(k, s),
            Screen::Help(x) => x.key(k, s),
            Screen::Results(x) => x.key(k, s),
        }
    }

    fn render(&self, buf: &mut Buffer, area: Rect, s: &Services) {
        match self {
            Screen::Menu(x) => x.render(buf, area, s),
            Screen::Difficulty(x) => x.render(buf, area, s),
            Screen::Game(x) => x.render(buf, area, s),
            Screen::Shop(x) => x.render(buf, area, s),
            Screen::Stats(x) => x.render(buf, area, s),
            Screen::Help(x) => x.render(buf, area, s),
            Screen::Results(x) => x.render(buf, area, s),
        }
    }

    fn can_end_session(&self, s: &Services) -> bool {
        match self {
            Screen::Game(g) => g.between_turns(s),
            Screen::Results(_) => false,
            _ => true,
        }
    }

    fn close_for_break(&mut self, s: &mut Services) -> bool {
        if let Screen::Game(g) = self {
            g.close_for_break(s);
            return true;
        }
        false
    }
}

impl arcade::Game for Yahtzee {
    const INFO: Info = Info {
        name: "Yahtzee",
        tagline: "five dice, three rolls, thirteen rounds",
        data_dir: "TerminalYahtzee",
        min_size: (100, 30),
        fills: false,
        accent: Color::Rgb(255, 178, 72),
    };
    type Save = SaveData;
    type Screen = Screen;
    type Ask = ModalKind;
    type Extra = HardBot;

    fn sounds() -> arcade::sound::Bank {
        sound::EMBEDDED_SOUNDS
    }

    fn extra(persist: bool) -> HardBot {
        HardBot::prepare(persist)
    }

    fn menu(s: &Services) -> Screen {
        Screen::Menu(MenuScreen::new(s))
    }

    fn first_screen(s: &Services) -> Screen {
        let waiting = s.save.current_match.as_ref().is_some_and(|m| m.wait_started_at.is_some());
        if waiting { Screen::Game(GameScreen::new(s)) } else { Self::menu(s) }
    }

    fn question(ask: &ModalKind, s: &Services) -> Question {
        match ask {
            ModalKind::WaitToken => Question {
                title: "Wait for a token?",
                lines: vec![
                    "You ran out of tokens last turn, so once this".into(),
                    "match you can wait 5 minutes for a 4th roll.".into(),
                    "During the wait you can't do anything else.".into(),
                ],
                yes: "Start waiting",
                no: "No thanks",
            },
            ModalKind::AbandonGame(_) => Question {
                title: "Abandon your saved game?",
                lines: vec![
                    "You have an unfinished game.".into(),
                    "Starting a new one throws it away".into(),
                    "(no XP, it's counted as abandoned).".into(),
                ],
                yes: "Abandon it",
                no: "Keep it",
            },
            ModalKind::Buy(item) => Question {
                title: "Confirm purchase",
                lines: vec![
                    format!("Buy \"{}\"", item.name()),
                    format!("for {} tokens?", item.cost()),
                    format!("You have {} tokens.", s.save.profile.tokens),
                ],
                yes: "Buy",
                no: "Cancel",
            },
        }
    }

    fn answer(app: &mut App, ask: ModalKind, yes: bool) {
        if !yes {
            return;
        }
        let s = &mut app.s;
        match ask {
            ModalKind::WaitToken => {
                if let Screen::Game(g) = &mut app.screen {
                    g.start_wait(s);
                }
            }
            ModalKind::AbandonGame(difficulty) => {
                if s.save.current_match.take().is_some() {
                    s.save.profile.stats.abandoned += 1;
                }
                start_match(app, difficulty);
            }
            ModalKind::Buy(item) => {
                if s.save.profile.buy(item, s.wall) {
                    s.play(sfx::COINS);
                    s.toast(format!("Bought: {}", item.name()), theme::GOLD);
                    s.persist();
                }
            }
        }
    }

    fn card_lines(save: &SaveData) -> Vec<String> {
        let wins: u32 = save.profile.stats.by_difficulty.iter().map(|d| d.wins).sum();
        let game = match &save.current_match {
            Some(m) => format!("Saved: vs {} bot, round {} of {ROUNDS}", m.difficulty.name(), m.round.min(ROUNDS)),
            None => "No saved game".into(),
        };
        vec![game, format!("{wins} won  ·  {} Yahtzees rolled", save.profile.stats.yahtzees)]
    }

    /// Three dice that keep tumbling and landing, one after the other.
    fn card_art(buf: &mut Buffer, area: Rect, t: f32) {
        let gap = 1;
        let w = 3 * DIE_W + 2 * gap;
        let x = area.x as i32 + (area.width as i32 - w) / 2;
        let y = area.y as i32 + (area.height as i32 - 5) / 2;
        for i in 0..3 {
            // Each round lasts 3 s; die `i` tumbles for its first part.
            let (round, at) = ((t / 3.0) as u32, t % 3.0);
            let tumbling = t > 0.0 && at < 0.5 + 0.25 * i as f32;
            let flip = if tumbling { 1 + (t * 14.0) as u32 } else { 0 };
            let face = 1 + (anim::hash01(round * 31 + flip, i as u32 + 7) * 5.99) as u8;
            let mut look = DieLook::plain(face);
            look.single_line = tumbling && flip % 2 == 0;
            let settled = if t == 0.0 || tumbling { 1.0 } else { (at - 0.5) / 0.8 };
            look.border = anim::mix(theme::GOLD, theme::DIE, settled);
            draw_die(buf, x + i * (DIE_W + gap), y, look);
        }
    }
}

pub fn start_match(app: &mut App, difficulty: Difficulty) {
    app.s.save.current_match = Some(Match::new(difficulty));
    app.s.persist();
    let g = GameScreen::new(&app.s);
    app.go(Screen::Game(g));
}

/// Called by the game screen when a match ends.
pub fn finish_match(s: &mut Services) -> Option<MatchReward> {
    let m = s.save.current_match.take()?;
    let [player, bot] = m.totals();
    let d = m.difficulty;
    let profile = &mut s.save.profile;
    let st = &mut profile.stats.by_difficulty[d.index()];
    st.played += 1;
    st.best_score = st.best_score.max(player);
    st.total_score += player as u64;
    match player.cmp(&bot) {
        std::cmp::Ordering::Greater => {
            st.wins += 1;
            st.best_margin = st.best_margin.max(player - bot);
        }
        std::cmp::Ordering::Less => st.losses += 1,
        std::cmp::Ordering::Equal => st.ties += 1,
    }
    let (start_level, start_xp) = (profile.level, profile.xp);
    let (base_xp, doubled) = if player > bot {
        (
            config::win_xp(d, player - bot),
            profile.double_xp_active(s.wall),
        )
    } else {
        (0, false)
    };
    let (xp, level_ups) = profile.grant_xp(base_xp, s.wall);
    s.persist();
    Some(MatchReward {
        difficulty: d,
        player,
        bot,
        base_xp,
        doubled,
        xp,
        start_level,
        start_xp,
        level_ups,
    })
}

#[cfg(test)]
mod snapshots;
