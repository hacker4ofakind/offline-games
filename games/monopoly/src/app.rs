//! What makes the shared shell Monopoly: its screens, questions and rewards.

use crate::config;
#[cfg(test)]
use crate::game::{Event, Payee};
use crate::game::{HUMAN, Rules};
use crate::match_state::{Difficulty, Match};
use crate::profile::{MatchReward, ShopItem};
use crate::save::SaveData;
use crate::screens::menu::draw_track;
use crate::screens::{
    badges::{self, BadgesScreen},
    daily::DailyScreen,
    game::GameScreen,
    help::HelpScreen,
    menu::MenuScreen,
    results::ResultsScreen,
    settings::SettingsScreen,
    setup::SetupScreen,
    shop::ShopScreen,
    stats::StatsScreen,
};
use crate::sound::{self, sfx};
use crate::ui::theme;
use arcade::badges::{Badge as _, Collector, announce};
use arcade::daily::DailySave;
use arcade::{Info, Progression, Question};
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub use arcade::app::render_status_strip;

pub struct Monopoly;
pub type App = arcade::App<Monopoly>;
pub type Services = arcade::Services<Monopoly>;
pub type Nav = arcade::Nav<Screen>;

pub fn to_menu(s: &Services) -> Nav {
    Nav::To(Screen::Menu(MenuScreen::new(s)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    WaitToken,
    AbandonMatch(Difficulty, Rules),
    Buy(ShopItem),
}

pub enum Screen {
    Menu(MenuScreen),
    Setup(SetupScreen),
    Game(GameScreen),
    Shop(ShopScreen),
    Stats(StatsScreen),
    Badges(BadgesScreen),
    Daily(DailyScreen),
    Settings(SettingsScreen),
    Help(HelpScreen),
    Results(ResultsScreen),
}

impl arcade::Screen<Monopoly> for Screen {
    fn update(&mut self, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.update(s),
            Screen::Game(x) => x.update(s),
            Screen::Shop(x) => x.update(s),
            Screen::Results(x) => x.update(s),
            // A break started in another game closes these too.
            Screen::Setup(_)
            | Screen::Stats(_)
            | Screen::Badges(_)
            | Screen::Daily(_)
            | Screen::Settings(_)
            | Screen::Help(_) => {
                if s.on_break() {
                    to_menu(s)
                } else {
                    Nav::Stay
                }
            }
        }
    }

    fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.key(k, s),
            Screen::Setup(x) => x.key(k, s),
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
            Screen::Setup(x) => x.render(buf, area, s),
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
            Screen::Game(g) => g.can_end_session(s),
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

    /// M mortgages in a match.
    fn uses_m(&self) -> bool {
        matches!(self, Screen::Game(_))
    }
}

/// Career badges the stats have earned since they were last looked at.
fn award_career(s: &mut Services) {
    let new = s.save.profile.award_career(s.wall);
    announce(s, &new);
}

impl arcade::Game for Monopoly {
    const INFO: Info = Info {
        name: "Monopoly",
        tagline: "you against three bots, to the last coin",
        data_dir: "TerminalMonopoly",
        min_size: (config::MIN_WIDTH, config::MIN_HEIGHT),
        fills: true,
        accent: theme::LOGO_RED,
    };
    type Save = SaveData;
    type Screen = Screen;
    type Ask = ModalKind;
    type Extra = ();

    fn sounds() -> arcade::sound::Bank {
        sound::EMBEDDED_SOUNDS
    }

    fn extra(_persist: bool) {}

    fn menu(s: &Services) -> Screen {
        Screen::Menu(MenuScreen::new(s))
    }

    fn first_screen(s: &Services) -> Screen {
        let waiting = s.save.current_match.as_ref().is_some_and(|m| m.wait_started_at.is_some());
        if waiting { Screen::Game(GameScreen::new(s)) } else { Self::menu(s) }
    }

    fn on_start(s: &mut Services) {
        award_career(s);
    }

    fn on_frame(s: &mut Services, screen: &Screen) {
        if !matches!(screen, Screen::Game(_))
            && let Some(paid) = s.save.daily_rollover(crate::daily::today())
        {
            s.toast(format!("Your last daily challenge paid {paid} tokens."), theme::GOLD);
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
                    "You spent your last token last turn, so once".into(),
                    "this match you can wait 5 minutes for one.".into(),
                    "During the wait nothing at all is possible.".into(),
                ],
                yes: "Start waiting",
                no: "No thanks",
            },
            ModalKind::AbandonMatch(..) => Question {
                title: "Abandon your saved match?",
                lines: vec![
                    "You have an unfinished match.".into(),
                    "Starting a new one throws it away,".into(),
                    "and it counts as a loss.".into(),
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
            ModalKind::AbandonMatch(difficulty, rules) => {
                if let Some(m) = s.save.current_match.take() {
                    let st = &mut s.save.profile.stats.by_difficulty[m.difficulty.index()];
                    st.played += 1;
                    st.losses += 1;
                    st.abandoned += 1;
                    s.save.profile.pay_advice_loss(m.advice.used);
                }
                start_match(app, difficulty, rules);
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
            Some(m) => format!("Saved: {}, round {}", m.difficulty.name(), m.game.human_turns.max(1)),
            None => "No saved match".into(),
        };
        let badges = format!("{} of {} badges", save.profile.badges.len(), crate::badges::Badge::ALL.len());
        vec![game, format!("{wins} won  ·  {badges}")]
    }

    /// The first side of the board, with the pieces hopping along it.
    fn card_art(buf: &mut Buffer, area: Rect, t: f32) {
        let spaces = (area.width / 3).min(12) as u8;
        draw_track(buf, area, area.y as i32 + (area.height as i32 - 3) / 2, t, spaces, None);
    }
}

pub fn start_match(app: &mut App, difficulty: Difficulty, rules: Rules) {
    begin_match(&mut app.s, difficulty, rules);
    let g = GameScreen::new(&app.s);
    app.go(Screen::Game(g));
}

/// Creates and saves a new match, using up a Head Start if one is owned.
pub fn begin_match(s: &mut Services, difficulty: Difficulty, rules: Rules) {
    let p = &mut s.save.profile;
    let head_start = p.head_start_items > 0;
    if head_start {
        p.head_start_items -= 1;
        p.stats.head_starts_used += 1;
    }
    let mut m = Match::new(difficulty, rules, head_start, rand::random::<u64>());
    m.game.grudges.enabled = s.save.settings.grudges;
    if head_start {
        m.game.add_grudge(None, crate::game::grudge::Foul::HeadStart);
    }
    s.save.current_match = Some(m);
    s.persist();
}

/// Called by the game screen when a match ends: stats, win XP, results.
pub fn finish_match(s: &mut Services) -> Option<MatchReward> {
    let m = s.save.current_match.take()?;
    if m.daily.is_some() {
        let reward = finish_daily(s, m);
        s.save.leave_daily();
        s.persist();
        return Some(reward);
    }
    let g = &m.game;
    let d = m.difficulty;
    let won = g.winner == Some(HUMAN);
    let rounds = g.human_turns;
    let net_worth = g.net_worth(HUMAN);
    let bot_peaks = m.bot_peaks();
    let (margin, margin_xp, speed_xp, base_xp) =
        if won { config::win_xp(d, net_worth, &bot_peaks, rounds) } else { (0, 0, 0, 0) };
    let profile = &mut s.save.profile;
    let doubled = won && profile.double_xp_active(s.wall);
    let (start_level, start_xp) = (profile.level, profile.xp);
    let earned = base_xp + margin_xp + speed_xp;
    let advice_xp = if won { m.advice.xp.min(earned) } else { 0 };
    let advice_tokens = if won { 0 } else { profile.pay_advice_loss(m.advice.used) };
    let (win_xp, level_ups) = if won { profile.grant_xp(earned - advice_xp, s.wall) } else { (0, Vec::new()) };
    let mut badges = m.badges.clone();
    let st = &mut profile.stats.by_difficulty[d.index()];
    st.played += 1;
    if won {
        st.wins += 1;
        st.best_margin = st.best_margin.max(margin);
        st.fastest_win = Some(st.fastest_win.map_or(rounds, |f| f.min(rounds)));
    } else {
        st.losses += 1;
    }
    st.best_net_worth = st.best_net_worth.max(g.peak_nw[HUMAN as usize]);
    for b in crate::badges::wins(&m, margin) {
        if profile.award(b, s.wall) {
            badges.push(b);
        }
    }
    badges.extend(profile.award_career(s.wall));
    let mut standings: Vec<(u8, String, i64, bool)> =
        (0..g.players.len() as u8).map(|p| (p, m.name(p), g.net_worth(p), g.players[p as usize].bankrupt)).collect();
    standings.sort_by_key(|(_, _, nw, out)| (*out, std::cmp::Reverse(*nw)));
    let reward = MatchReward {
        difficulty: d,
        won,
        rounds,
        net_worth,
        bot_peaks,
        margin,
        base_xp,
        margin_xp,
        speed_xp,
        doubled,
        win_xp,
        bankrupt_xp: m.bankrupt_xp.iter().map(|(_, xp)| xp).sum(),
        advice_used: m.advice.used,
        advice_xp,
        advice_tokens,
        recap: m.recap.lines(s.save.settings.board, won),
        badges,
        daily: None,
        start_level,
        start_xp,
        level_ups,
        standings,
        currency: s.save.settings.board,
    };
    s.persist();
    Some(reward)
}

/// A finished daily attempt: nothing is paid until you complete the day.
fn finish_daily(s: &mut Services, m: Match) -> MatchReward {
    let g = &m.game;
    let tag = m.daily.expect("a daily");
    let worth: Vec<i64> = (0..g.players.len() as u8).map(|p| g.net_worth(p)).collect();
    let place = 1 + worth.iter().filter(|&&w| w > worth[HUMAN as usize]).count() as u8;
    let bot_peaks = m.bot_peaks();
    let bots_peak = bot_peaks.iter().sum::<i64>() / bot_peaks.len().max(1) as i64;
    let peak = g.peak_nw[HUMAN as usize];
    let result = crate::daily::DailyResult {
        place,
        won: g.winner == Some(HUMAN),
        net_worth: worth[HUMAN as usize],
        peak,
        bots_peak,
        tokens: crate::daily::score_tokens(peak, bots_peak),
    };
    let d = &mut s.save.profile.daily;
    let counts = d.day == tag.day && !d.completed;
    if counts {
        d.result = Some(result);
    }
    let mut standings: Vec<(u8, String, i64, bool)> =
        (0..g.players.len() as u8).map(|p| (p, m.name(p), worth[p as usize], g.players[p as usize].bankrupt)).collect();
    standings.sort_by_key(|(_, _, nw, out)| (*out, std::cmp::Reverse(*nw)));
    let p = &s.save.profile;
    MatchReward {
        difficulty: m.difficulty,
        won: result.won,
        rounds: g.human_turns,
        net_worth: result.net_worth,
        bot_peaks,
        margin: 0,
        base_xp: 0,
        margin_xp: 0,
        speed_xp: 0,
        doubled: false,
        win_xp: 0,
        bankrupt_xp: 0,
        advice_used: 0,
        advice_xp: 0,
        advice_tokens: 0,
        recap: m.recap.lines(s.save.settings.board, result.won),
        badges: Vec::new(),
        daily: Some(crate::profile::DailySummary {
            result,
            twist: crate::daily::Twist::of(tag.day).name(),
            attempt: tag.attempt,
            streak_bonus: p.daily.streak_bonus(),
            counts,
        }),
        start_level: p.level,
        start_xp: p.xp,
        level_ups: Vec::new(),
        standings,
        currency: s.save.settings.board,
    }
}

#[cfg(test)]
mod snapshots;

#[cfg(test)]
mod tests {
    use super::*;
    use arcade::Game;
    use arcade::pomodoro::Pomodoro;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn saved_match() -> SaveData {
        let mut save = SaveData::default();
        let mut m = Match::new(Difficulty::Easy, Rules::default(), false, 7);
        m.rolloff_shown = true;
        save.current_match = Some(m);
        save
    }

    /// Only what was written to disk survives a killed process.
    fn restart(save: &SaveData) -> App {
        let text = serde_json::to_string(save).unwrap();
        let mut save: SaveData = serde_json::from_str(&text).unwrap();
        arcade::Save::loaded(&mut save);
        App::with_save(save, Pomodoro::default())
    }

    #[test]
    fn token_wait_survives_a_restart() {
        let mut save = saved_match();
        let m = save.current_match.as_mut().unwrap();
        m.game.tokens.wait_used = true;
        m.wait_started_at = Some(config::now_ms() - 2 * 60_000);
        let mut app = restart(&save);
        assert!(matches!(app.screen, Screen::Game(_)), "straight back into the wait");
        app.update();
        assert!(app.s.save.current_match.as_ref().unwrap().wait_started_at.is_some(), "3 minutes to go");
        // Nothing gets you out: not Esc, not the menu.
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        app.update();
        assert!(matches!(app.screen, Screen::Game(_)));
        assert!(!app.s.save.current_match.as_ref().unwrap().game.is_over());
        // Five minutes after the original start the token arrives, even
        // though the game was closed for part of it.
        let mut save = app.s.save.clone();
        save.current_match.as_mut().unwrap().wait_started_at = Some(config::now_ms() - config::wait_token_ms());
        let mut app = restart(&save);
        app.update();
        let m = app.s.save.current_match.as_ref().unwrap();
        assert!(m.wait_started_at.is_none());
        assert_eq!(app.s.save.profile.tokens, 1);
        assert!(m.game.tokens.wait_used, "only once per match");
    }

    #[test]
    fn nothing_but_quit_during_a_break() {
        let mut pomodoro = Pomodoro { last_seen: config::now_ms(), ..Default::default() };
        pomodoro.start_break(config::now_ms() - 60_000);
        // (The timer itself lives in the shared file; see pomodoro's tests.)
        let mut app = App::with_save(saved_match(), pomodoro);
        assert!(app.s.on_break(), "the break carries on after a restart");
        for code in [KeyCode::Up, KeyCode::Enter] {
            app.key(KeyEvent::new(code, KeyModifiers::NONE));
            app.update();
        }
        assert!(matches!(app.screen, Screen::Menu(_)), "Continue is blocked");
        app.go(Screen::Shop(ShopScreen::new(&app.s)));
        app.update();
        assert!(matches!(app.screen, Screen::Menu(_)), "the shop is blocked too");
    }

    fn finish_with_advice(tokens: u64, winner: u8, xp: u64) -> (App, MatchReward) {
        let mut save = saved_match();
        save.profile.tokens = tokens;
        let m = save.current_match.as_mut().unwrap();
        m.advice = crate::match_state::AdviceLedger { used: 3, xp };
        m.game.winner = Some(winner);
        let mut app = restart(&save);
        let reward = finish_match(&mut app.s).unwrap();
        (app, reward)
    }

    #[test]
    fn advice_costs_xp_on_a_win_and_tokens_on_a_loss() {
        let (app, r) = finish_with_advice(5, HUMAN, 40);
        assert_eq!(r.advice_xp, 40);
        assert_eq!(r.win_xp, r.base_xp + r.margin_xp + r.speed_xp - 40);
        let level_tokens: u64 = r.level_ups.iter().map(|u| u.tokens).sum();
        let badge_tokens: u64 = r.badges.iter().map(|b| b.tokens()).sum();
        assert_eq!(
            (r.advice_tokens, app.s.save.profile.tokens),
            (0, 5 + level_tokens + badge_tokens),
            "no tokens taken on a win"
        );

        let (app, r) = finish_with_advice(5, 1, 40);
        assert_eq!((r.advice_xp, r.win_xp), (0, 0));
        assert_eq!((r.advice_tokens, app.s.save.profile.tokens), (3, 2));
    }

    #[test]
    fn advice_never_takes_you_below_zero() {
        let (app, r) = finish_with_advice(2, 1, 40);
        assert_eq!((r.advice_tokens, app.s.save.profile.tokens), (2, 0), "stops at 0 tokens");

        let (app, r) = finish_with_advice(5, HUMAN, 1_000_000);
        assert_eq!(r.win_xp, 0, "a win can't pay less than nothing");
        assert_eq!((app.s.save.profile.level, app.s.save.profile.xp), (r.start_level, r.start_xp));
    }

    #[test]
    fn abandoning_after_advice_costs_the_loss_tokens() {
        let mut save = saved_match();
        save.profile.tokens = 5;
        save.current_match.as_mut().unwrap().advice.used = 2;
        let mut app = restart(&save);
        Monopoly::answer(&mut app, ModalKind::AbandonMatch(Difficulty::Hard, Rules::default()), true);
        assert_eq!(app.s.save.profile.tokens, 3);
    }

    /// A finished daily attempt at `place`, played from its own slot.
    fn finish_a_daily(app: &mut App, richest: bool) -> MatchReward {
        let day = app.s.save.profile.daily.day;
        app.s.save.profile.daily.attempts += 1;
        let mut m = crate::daily::new_match(day, app.s.save.profile.daily.attempts);
        m.game.players[0].cash = if richest { 20_000 } else { 100 };
        m.game.peak_nw[0] = m.game.net_worth(0);
        m.game.winner = Some(if richest { HUMAN } else { 1 });
        app.s.save.daily_match = Some(m);
        app.s.save.enter_daily();
        finish_match(&mut app.s).unwrap()
    }

    #[test]
    fn a_daily_keeps_the_regular_match_and_pays_on_complete() {
        let mut app = restart(&saved_match());
        let regular = app.s.save.current_match.as_ref().unwrap().started_at;
        app.s.save.daily_rollover(crate::daily::today());
        let tokens = app.s.save.profile.tokens;
        let xp = app.s.save.profile.xp;

        let r = finish_a_daily(&mut app, false);
        assert!(!app.s.save.playing_daily);
        assert_eq!(app.s.save.current_match.as_ref().unwrap().started_at, regular, "the regular match is back");
        assert_eq!(r.daily.as_ref().unwrap().result.place, 4);
        assert_eq!(app.s.save.profile.tokens, tokens, "nothing paid before Complete");

        // A second, better attempt replaces the first.
        let r = finish_a_daily(&mut app, true);
        let res = r.daily.unwrap().result;
        assert!(res.won && res.tokens == 10);
        assert_eq!(app.s.save.profile.complete_daily(), Some(10 + 1));
        assert_eq!(app.s.save.profile.tokens, tokens + 11);
        assert_eq!(app.s.save.profile.complete_daily(), None, "once a day");
        let st = &app.s.save.profile.stats;
        assert_eq!((st.daily_completed, st.daily_won), (1, 1));
        assert_eq!(app.s.save.profile.xp, xp, "no XP from a daily");
        assert_eq!(st.by_difficulty[Difficulty::Hard.index()].played, 0, "nor match stats");
    }

    #[test]
    fn a_new_day_pays_an_unclaimed_daily_and_drops_an_unfinished_one() {
        let mut app = restart(&saved_match());
        let today = crate::daily::today();
        app.s.save.daily_rollover(today - 1);
        finish_a_daily(&mut app, true);
        let tokens = app.s.save.profile.tokens;
        // An unfinished second attempt.
        app.s.save.daily_match = Some(crate::daily::new_match(today - 1, 2));
        assert_eq!(app.s.save.daily_rollover(today), Some(11));
        assert_eq!(app.s.save.profile.tokens, tokens + 11);
        assert!(app.s.save.daily_match.is_none());
        let d = &app.s.save.profile.daily;
        assert_eq!((d.day, d.attempts, d.completed), (today, 0, false));
        assert_eq!(d.streak_if_completed(), 2, "yesterday counts towards the streak");
    }

    #[test]
    fn abandoning_counts_as_a_loss() {
        let save = saved_match();
        let mut app = restart(&save);
        app.s.open_modal(ModalKind::AbandonMatch(Difficulty::Hard, Rules::default()));
        app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        let st = &app.s.save.profile.stats.by_difficulty[Difficulty::Easy.index()];
        assert_eq!((st.played, st.losses, st.abandoned), (1, 1, 1));
        assert_eq!(app.s.save.current_match.as_ref().unwrap().difficulty, Difficulty::Hard);
    }

    #[test]
    fn bankrupting_a_bot_pays_xp_at_once() {
        let mut save = saved_match();
        save.profile.double_xp_start = Some(config::now_ms());
        save.profile.double_xp_until = Some(config::now_ms() + 60_000);
        let mut app = restart(&save);
        app.go(Screen::Game(GameScreen::new(&app.s)));
        let m = app.s.save.current_match.as_mut().unwrap();
        // Rose (seat 3, Medium on Easy) goes bankrupt to you.
        let v = m.game.view();
        m.game.events.push((Event::Bankrupt { player: 3, creditor: Payee::Player(HUMAN) }, v));
        app.update();
        let p = &app.s.save.profile;
        assert_eq!(p.stats.bots_bankrupted[1], 1);
        assert_eq!(p.xp + 100, 160, "80 XP doubled, crossing level 2 (100 XP)");
        assert_eq!(p.level, 2);
        assert_eq!(app.s.save.current_match.as_ref().unwrap().bankrupt_xp, vec![(3, 160)]);
    }
}
