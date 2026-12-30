//! What makes the shared shell Yahtzee: its screens, questions and rewards.

use crate::badges::{Badge, feats, moments};
use crate::bot::solver::{Solve, Strategy};
use crate::config;
use crate::daily::{DailyResult, Twist};
use crate::game::{Difficulty, Match, ROUNDS};
use crate::profile::{DailySummary, MatchReward, ShopItem};
use crate::save::{self, SaveData};
use crate::screens::{
    badges::{self, BadgesScreen},
    daily::DailyScreen,
    difficulty::DifficultyScreen,
    game::GameScreen,
    help::HelpScreen,
    menu::MenuScreen,
    results::ResultsScreen,
    settings::SettingsScreen,
    shop::ShopScreen,
    stats::StatsScreen,
};
use crate::sound::{self, sfx};
use arcade::badges::{Collector, announce};
use arcade::daily::DailySave;
use arcade::ui::dice::{DIE_W, DieLook, draw_die};
use arcade::ui::theme;
use arcade::{Info, Progression, Question, anim};
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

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

/// Hard's strategies, each worked out in the background the first time it's
/// asked for (about a second on a modern CPU). The one for ordinary Yahtzee is
/// cached on disk; a daily's twist gets its own.
pub struct HardBot {
    brains: Mutex<Vec<Arc<Brain>>>,
    persist: bool,
}

/// One strategy, or how far along it is.
pub struct Brain {
    rules: Solve,
    strategy: OnceLock<Strategy>,
    progress: AtomicU32,
}

impl Brain {
    pub fn strategy(&self) -> Option<&Strategy> {
        self.strategy.get()
    }

    /// Preparation progress, 0..=1.
    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }

    fn prepare(&self, cache: Option<PathBuf>) {
        let cached = cache.as_deref().and_then(Strategy::load);
        let solved = cached.unwrap_or_else(|| {
            let s = Strategy::solve(self.rules, &self.progress);
            if let Some(path) = &cache {
                let _ = path.parent().map(std::fs::create_dir_all);
                let _ = s.save(path);
            }
            s
        });
        self.progress.store(1000, Ordering::Relaxed);
        let _ = self.strategy.set(solved);
    }
}

impl HardBot {
    fn new(persist: bool) -> HardBot {
        let bot = HardBot { brains: Mutex::default(), persist };
        bot.brain(Solve::default());
        bot
    }

    pub fn brain(&self, rules: Solve) -> Arc<Brain> {
        let mut brains = self.brains.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(b) = brains.iter().find(|b| b.rules == rules) {
            return b.clone();
        }
        let brain = Arc::new(Brain { rules, strategy: OnceLock::new(), progress: AtomicU32::new(0) });
        brains.push(brain.clone());
        let cache = (self.persist && rules == Solve::default()).then(save::strategy_path);
        let worker = brain.clone();
        std::thread::spawn(move || worker.prepare(cache));
        brain
    }
}

pub enum Screen {
    Menu(MenuScreen),
    Difficulty(DifficultyScreen),
    Game(GameScreen),
    Shop(ShopScreen),
    Stats(StatsScreen),
    Badges(BadgesScreen),
    Daily(DailyScreen),
    Settings(SettingsScreen),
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
            _ if s.on_break() => to_menu(s),
            Screen::Difficulty(_)
            | Screen::Stats(_)
            | Screen::Badges(_)
            | Screen::Daily(_)
            | Screen::Settings(_)
            | Screen::Help(_) => Nav::Stay,
        }
    }

    fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.key(k, s),
            Screen::Difficulty(x) => x.key(k, s),
            Screen::Game(x) => x.key(k, s),
            Screen::Shop(x) => x.key(k, s),
            Screen::Stats(x) => x.key(k, s),
            Screen::Badges(x) => {
                if x.key(k, s) {
                    to_menu(s)
                } else {
                    Nav::Stay
                }
            }
            Screen::Daily(x) => x.key(k, s),
            Screen::Settings(x) => x.key(k, s),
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
            Screen::Badges(x) => badges::render(x, buf, area, s),
            Screen::Daily(x) => x.render(buf, area, s),
            Screen::Settings(x) => x.render(buf, area, s),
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
        HardBot::new(persist)
    }

    fn menu(s: &Services) -> Screen {
        Screen::Menu(MenuScreen::new(s))
    }

    fn first_screen(s: &Services) -> Screen {
        let waiting = s.save.current_match.as_ref().is_some_and(|m| m.wait_started_at.is_some());
        if waiting { Screen::Game(GameScreen::new(s)) } else { Self::menu(s) }
    }

    fn on_start(s: &mut Services) {
        // Wins and totals from before there were badges count.
        award_career(s);
    }

    fn on_frame(s: &mut Services, screen: &Screen) {
        if !matches!(screen, Screen::Game(_))
            && let Some(paid) = s.save.daily_rollover(arcade::daily::today())
        {
            let plural = if paid == 1 { "" } else { "s" };
            s.toast(format!("Your last daily challenge paid {paid} token{plural}."), theme::GOLD);
            award_career(s);
            s.persist();
        }
    }

    fn on_leave(s: &mut Services, next: &Screen) {
        // Anywhere but the match itself, the regular match is back in its
        // place.
        if !matches!(next, Screen::Game(_)) {
            s.save.leave_daily();
        }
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

/// Badges the statistics have earned since they were last looked at.
fn award_career(s: &mut Services) {
    let new = s.save.profile.award_career(s.wall);
    announce(s, &new);
}

/// Badges the match in progress has earned so far, called whenever something
/// happened in it. A daily gives none.
pub fn award_in_match(s: &mut Services) {
    let Some(m) = s.save.current_match.as_mut().filter(|m| m.daily.is_none()) else {
        return;
    };
    let profile = &mut s.save.profile;
    let mut new: Vec<Badge> = moments(m).into_iter().filter(|&b| profile.award(b, s.wall)).collect();
    new.extend(profile.award_career(s.wall));
    m.badges.extend(&new);
    announce(s, &new);
}

/// Called by the game screen when a match ends.
pub fn finish_match(s: &mut Services) -> Option<MatchReward> {
    let m = s.save.current_match.take()?;
    if m.daily.is_some() {
        let reward = finish_daily(s, &m);
        s.save.leave_daily();
        s.persist();
        return Some(reward);
    }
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
    let (base_xp, doubled) =
        if player > bot { (config::win_xp(d, player - bot), profile.double_xp_active(s.wall)) } else { (0, false) };
    let (xp, level_ups) = profile.grant_xp(base_xp, s.wall);
    let mut badges = m.badges.clone();
    badges.extend(profile.award_career(s.wall));
    badges.extend(moments(&m).into_iter().chain(feats(&m)).filter(|&b| profile.award(b, s.wall)));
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
        recap: m.recap.lines(),
        badges,
        daily: None,
    })
}

/// A finished daily attempt: nothing is paid until you complete the day.
fn finish_daily(s: &mut Services, m: &Match) -> MatchReward {
    let tag = m.daily.expect("a daily");
    let [player, bot] = m.totals();
    let result = DailyResult { player, bot };
    let p = &mut s.save.profile;
    let counts = p.daily.day == tag.day && !p.daily.completed;
    if counts {
        p.daily.result = Some(result);
    }
    MatchReward {
        difficulty: m.difficulty,
        player,
        bot,
        base_xp: 0,
        doubled: false,
        xp: 0,
        start_level: p.level,
        start_xp: p.xp,
        level_ups: Vec::new(),
        recap: m.recap.lines(),
        badges: Vec::new(),
        daily: Some(DailySummary {
            result,
            twist: Twist::of(tag.day).name(),
            attempt: tag.attempt,
            streak_bonus: p.daily.streak_bonus(),
            counts,
        }),
    }
}

#[cfg(test)]
mod snapshots;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::badges::Badge;
    use crate::daily;
    use arcade::pomodoro::Pomodoro;

    /// Only what was written to disk survives a killed process.
    fn restart(save: &SaveData) -> App {
        let mut save: SaveData = serde_json::from_str(&serde_json::to_string(save).unwrap()).unwrap();
        arcade::Save::loaded(&mut save);
        App::with_save(save, Pomodoro::default())
    }

    /// A finished match worth 208 to 203.
    fn finished(difficulty: Difficulty) -> Match {
        let mut m = Match::new(difficulty);
        m.cards[0].scores = [3, 6, 9, 12, 15, 18, 20, 15, 25, 30, 0, 0, 20].map(Some);
        m.cards[1].scores = [3, 6, 9, 12, 15, 18, 20, 0, 25, 30, 0, 0, 30].map(Some);
        m.tokens_spent = 1;
        m
    }

    #[test]
    fn badges_pay_once() {
        let mut app = restart(&SaveData { current_match: Some(finished(Difficulty::Hard)), ..Default::default() });
        let r = finish_match(&mut app.s).unwrap();
        assert_eq!(r.badges, [Badge::Elite, Badge::PhotoFinish]);
        let level_tokens: u64 = r.level_ups.iter().map(|u| u.tokens).sum();
        assert_eq!(app.s.save.profile.tokens, level_tokens + 8 + 5);
        app.s.save.current_match = Some(finished(Difficulty::Hard));
        assert_eq!(finish_match(&mut app.s).unwrap().badges, []);
    }

    #[test]
    fn older_wins_and_totals_earn_their_badges_at_the_start() {
        let mut save = SaveData::default();
        save.profile.stats.by_difficulty[Difficulty::Hard.index()].wins = 12;
        save.profile.stats.yahtzees = 30;
        let app = restart(&save);
        let p = &app.s.save.profile;
        let got: Vec<Badge> = p.badges.iter().map(|e| e.badge).collect();
        assert_eq!(got, [Badge::Elite, Badge::Veteran1, Badge::HotHand1, Badge::HotHand2]);
        assert_eq!(p.tokens, 8 + 3 + 2 + 5);
        assert_eq!(restart(&app.s.save).s.save.profile.tokens, p.tokens, "and only once");
    }

    #[test]
    fn moments_are_kept_for_the_results_screen() {
        let mut m = finished(Difficulty::Easy);
        m.cards[0].scores[12] = None;
        m.note_yahtzee(1);
        let mut app = restart(&SaveData { current_match: Some(m), ..Default::default() });
        award_in_match(&mut app.s);
        award_in_match(&mut app.s);
        assert_eq!(app.s.save.current_match.as_ref().unwrap().badges, [Badge::Natural]);
        app.s.save.current_match.as_mut().unwrap().cards[0].scores[12] = Some(30);
        assert_eq!(finish_match(&mut app.s).unwrap().badges, [Badge::Natural, Badge::Rookie]);
    }

    /// A finished attempt at today's daily, played from its own slot.
    fn finish_a_daily(app: &mut App, any: u32) -> MatchReward {
        let d = &mut app.s.save.profile.daily;
        d.attempts += 1;
        let mut m = daily::new_match(d.day, d.attempts);
        m.rules = Default::default();
        m.cards = finished(Difficulty::Hard).cards;
        m.cards[0].scores[12] = Some(any);
        m.note_yahtzee(1);
        app.s.save.daily_match = Some(m);
        app.s.save.enter_daily();
        award_in_match(&mut app.s);
        finish_match(&mut app.s).unwrap()
    }

    #[test]
    fn a_daily_keeps_the_regular_match_and_pays_on_complete() {
        let mut app = restart(&SaveData { current_match: Some(Match::new(Difficulty::Easy)), ..Default::default() });
        app.s.save.daily_rollover(arcade::daily::today());
        let r = finish_a_daily(&mut app, 0);
        assert!(!app.s.save.playing_daily);
        assert_eq!(
            app.s.save.current_match.as_ref().unwrap().difficulty,
            Difficulty::Easy,
            "the regular match is back"
        );
        assert!(r.badges.is_empty() && r.xp == 0 && r.daily.unwrap().counts);
        assert_eq!(app.s.save.profile.tokens, 0, "nothing paid before Complete");
        // A second, better attempt replaces the first.
        let r = finish_a_daily(&mut app, 60).daily.unwrap().result;
        assert_eq!((r.player, r.bot), (248, 203));
        assert_eq!(app.s.save.complete_daily(), Some(1 + 2 + 1));
        assert_eq!(app.s.save.complete_daily(), None, "once a day");
        let p = &app.s.save.profile;
        assert_eq!((p.tokens, p.xp, p.stats.daily_completed, p.stats.daily_won), (4, 0, 1, 1));
        assert_eq!(p.stats.by_difficulty[Difficulty::Hard.index()].played, 0, "no match statistics");
        assert!(p.badges.is_empty(), "no match badges");
    }

    #[test]
    fn a_new_day_pays_an_unclaimed_daily_and_drops_an_unfinished_one() {
        let mut app = restart(&SaveData::default());
        let today = arcade::daily::today();
        app.s.save.daily_rollover(today - 1);
        finish_a_daily(&mut app, 60);
        app.s.save.daily_match = Some(daily::new_match(today - 1, 2));
        assert_eq!(app.s.save.daily_rollover(today), Some(4));
        assert!(app.s.save.daily_match.is_none());
        let d = &app.s.save.profile.daily;
        assert_eq!((d.day, d.attempts, d.completed, d.streak_if_completed()), (today, 0, false, 2));
    }
}
