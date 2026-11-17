//! Application state machine: owns the save data, the current screen,
//! modal dialogs, the pomodoro rules and autosaving.

use crate::anim::{self, ease_out_cubic, progress};
use crate::config;
use crate::game::{HUMAN, Rules};
#[cfg(test)]
use crate::game::{Event, Payee};
use crate::match_state::{Difficulty, Match};
use crate::pomodoro::{Pomodoro, PomodoroEvent, SharedPomodoro};
use crate::profile::{MatchReward, ShopItem};
use crate::save::{self, SaveData};
use crate::screens::{
    badges::BadgesScreen, daily::DailyScreen, game::GameScreen, help::HelpScreen, menu::MenuScreen, results::ResultsScreen,
    settings::SettingsScreen, setup::SetupScreen, shop::ShopScreen, stats::StatsScreen,
};
use crate::sound::{Sfx, Sound};
use crate::ui::{self, bold, fg, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::time::{Duration, Instant};

const AUTOSAVE_EVERY: Duration = Duration::from_secs(3);
/// How often the frame loop syncs with the shared pomodoro file. Play time is
/// measured from the shared `last_seen`, so this only affects how quickly a
/// break started in another game shows up here.
const POMODORO_SYNC_EVERY: Duration = Duration::from_millis(250);

pub struct Toast {
    pub text: String,
    pub color: Color,
    pub at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    /// Play time is up and a "+10 minutes" item is owned.
    ExtendSession,
    WaitToken,
    AbandonMatch(Difficulty, Rules),
    Buy(ShopItem),
}

pub struct Modal {
    pub kind: ModalKind,
    pub yes: bool,
    pub opened: Instant,
}

/// Everything screens need besides themselves.
pub struct Services {
    pub save: SaveData,
    pub sound: Sound,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
    /// Toasts waiting their turn.
    toasts: Vec<(String, Color)>,
    pub dirty: bool,
    /// Wall-clock ms, refreshed every frame.
    pub wall: u64,
    pub now: Instant,
    pub start: Instant,
    /// Off in tests, so they never touch the real save file.
    persist_enabled: bool,
    /// The pomodoro file shared with the other offline games; `None` in
    /// tests, where `save.pomodoro` alone is the timer.
    shared_pomodoro: Option<SharedPomodoro>,
}

impl Services {
    /// Seconds since launch, for looping ambient animations.
    pub fn t(&self) -> f32 {
        self.now.duration_since(self.start).as_secs_f32()
    }

    pub fn play(&self, sfx: Sfx) {
        self.sound.play(sfx);
    }

    /// Shows a toast (queued behind one that's still fresh).
    pub fn toast(&mut self, text: impl Into<String>, color: Color) {
        let text = text.into();
        match &self.toast {
            Some(t) if self.now.duration_since(t.at) < Duration::from_millis(1_500) => {
                self.toasts.push((text, color));
            }
            _ => {
                self.toast = Some(Toast {
                    text,
                    color,
                    at: self.now,
                })
            }
        }
    }

    /// Saves right now (used for anything anti-cheat relevant).
    pub fn persist(&mut self) {
        if self.persist_enabled {
            let _ = save::store(&self.save);
        }
        self.dirty = false;
    }

    pub fn open_modal(&mut self, kind: ModalKind) {
        self.modal = Some(Modal {
            kind,
            yes: false,
            opened: self.now,
        });
    }

    pub fn on_break(&self) -> bool {
        self.save.pomodoro.on_break()
    }

    /// Changes the pomodoro: read-modify-write of the shared file, whose
    /// result becomes this game's copy. If the file can't be used, the change
    /// still applies locally so the game keeps working.
    pub fn pomo<R>(&mut self, mut f: impl FnMut(&mut Pomodoro) -> R) -> R {
        if let Some(shared) = &self.shared_pomodoro
            && let Ok((p, r)) = shared.update(&self.save.pomodoro, &mut f)
        {
            self.save.pomodoro = p;
            return r;
        }
        f(&mut self.save.pomodoro)
    }
}

pub enum Nav {
    Stay,
    To(Screen),
    Quit,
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

impl Screen {
    fn update(&mut self, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.update(s),
            Screen::Game(x) => x.update(s),
            Screen::Shop(x) => x.update(s),
            Screen::Results(x) => x.update(s),
            Screen::Setup(_) | Screen::Stats(_) | Screen::Badges(_) | Screen::Daily(_) | Screen::Settings(_) | Screen::Help(_) => {
                if s.on_break() {
                    Nav::menu(s)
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
            Screen::Badges(x) => x.key(k, s),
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
            Screen::Badges(x) => x.render(buf, area, s),
            Screen::Daily(x) => x.render(buf, area, s),
            Screen::Settings(x) => x.render(buf, area, s),
            Screen::Help(x) => x.render(buf, area, s),
            Screen::Results(x) => x.render(buf, area, s),
        }
    }

    /// Whether the play session may end right now. In a match that's only at
    /// a turn boundary, so a started turn is always finished first.
    fn can_end_session(&self, s: &Services) -> bool {
        match self {
            Screen::Game(g) => g.can_end_session(s),
            Screen::Results(_) => false,
            _ => true,
        }
    }
}

pub struct App {
    pub s: Services,
    pub(crate) screen: Screen,
    screen_at: Instant,
    last_autosave: Instant,
    last_pomodoro_sync: Instant,
    pub quit: bool,
}

impl App {
    pub fn new() -> App {
        App::with_save(save::load(), true)
    }

    pub fn with_save(mut save: SaveData, persist_enabled: bool) -> App {
        if let Some(m) = &mut save.current_match {
            m.game.record = true;
        }
        let now = Instant::now();
        let wall = config::now_ms();
        let sound = Sound::new(save.settings.muted, save.settings.volume);
        let mut s = Services {
            save,
            sound,
            modal: None,
            toast: None,
            toasts: Vec::new(),
            dirty: true,
            wall,
            now,
            start: now,
            persist_enabled,
            shared_pomodoro: persist_enabled
                .then(|| SharedPomodoro::new(SharedPomodoro::default_path())),
        };
        match s.pomo(|p| p.on_startup(wall)) {
            Some(PomodoroEvent::BreakOver) => s.toast(
                "Your break is over. A fresh 40-minute session starts now.",
                theme::GREEN,
            ),
            Some(PomodoroEvent::FreshSession) => s.toast(
                "Welcome back! You were away long enough, so a fresh session starts.",
                theme::GREEN,
            ),
            None => {}
        }

        // Career badges the stats already earned (from before there were
        // badges, or a tier crossed at the end of the last session).
        let wall = s.wall;
        for b in s.save.profile.award_career(wall) {
            s.toast(format!("Badge earned: {} {}  ·  +{} tokens", b.icon(), b.name(), b.tokens()), theme::GOLD);
        }

        // A 5-minute token wait that was running when the game closed takes
        // you straight back to it; nothing else is possible until it's done.
        let waiting = s
            .save
            .current_match
            .as_ref()
            .is_some_and(|m| m.wait_started_at.is_some());
        let screen = if waiting {
            Screen::Game(GameScreen::new(&s))
        } else {
            Screen::Menu(MenuScreen::new(&s))
        };
        s.persist();
        App {
            s,
            screen,
            screen_at: now,
            last_autosave: now,
            last_pomodoro_sync: now,
            quit: false,
        }
    }

    pub(crate) fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.screen_at = self.s.now;
    }

    fn apply(&mut self, nav: Nav) {
        match nav {
            Nav::Stay => {}
            Nav::To(screen) => {
                // Anywhere but the match itself, the regular match is back in
                // its place.
                if !matches!(screen, Screen::Game(_)) {
                    self.s.save.leave_daily();
                }
                self.go(screen)
            }
            Nav::Quit => {
                self.s.persist();
                self.quit = true;
            }
        }
    }

    pub fn update(&mut self) {
        self.s.now = Instant::now();
        self.s.wall = config::now_ms();
        let wall = self.s.wall;
        if !matches!(self.screen, Screen::Game(_))
            && let Some(paid) = self.s.save.daily_rollover(crate::daily::today())
        {
            self.s.toast(format!("Your last daily challenge paid {paid} tokens."), theme::GOLD);
            for b in self.s.save.profile.award_career(wall) {
                self.s.toast(format!("Badge earned: {} {}  ·  +{} tokens", b.icon(), b.name(), b.tokens()), theme::GOLD);
            }
            self.s.persist();
        }

        let event = if self.s.now.duration_since(self.last_pomodoro_sync) >= POMODORO_SYNC_EVERY {
            self.last_pomodoro_sync = self.s.now;
            self.s.pomo(|p| p.tick(wall))
        } else {
            None
        };
        match event {
            Some(PomodoroEvent::BreakOver) => {
                self.s.play(Sfx::Alarm);
                self.s.toast(
                    "Break's over! Welcome back: 40 fresh minutes of play.",
                    theme::GREEN,
                );
                self.s.dirty = true;
            }
            Some(PomodoroEvent::FreshSession) => {
                self.s.toast(
                    "You were away a while, so a fresh 40-minute session starts.",
                    theme::GREEN,
                );
                self.s.dirty = true;
            }
            None => {}
        }

        let nav = self.screen.update(&mut self.s);
        self.apply(nav);

        // The play session ran out: offer a "+10 minutes" item if owned,
        // otherwise start the break.
        if self.s.save.pomodoro.time_up()
            && self.s.modal.is_none()
            && self.screen.can_end_session(&self.s)
        {
            if self.s.save.profile.extra_time_items > 0 {
                self.s.play(Sfx::Alarm);
                self.s.open_modal(ModalKind::ExtendSession);
            } else {
                self.begin_break();
            }
        }

        if self.s.dirty || self.s.now.duration_since(self.last_autosave) >= AUTOSAVE_EVERY {
            self.s.persist();
            self.last_autosave = self.s.now;
        }
        let expired = self
            .s
            .toast
            .as_ref()
            .is_some_and(|t| self.s.now.duration_since(t.at) > Duration::from_secs(5));
        let next_due = self
            .s
            .toast
            .as_ref()
            .is_none_or(|t| self.s.now.duration_since(t.at) > Duration::from_millis(1_500));
        if expired || (!self.s.toasts.is_empty() && next_due) {
            self.s.toast = None;
            if !self.s.toasts.is_empty() {
                let (text, color) = self.s.toasts.remove(0);
                self.s.toast = Some(Toast {
                    text,
                    color,
                    at: self.s.now,
                });
            }
        }
    }

    fn begin_break(&mut self) {
        let wall = self.s.wall;
        self.s.pomo(|p| p.start_break(wall));
        self.s.play(Sfx::Alarm);
        self.s.persist();
        match &mut self.screen {
            Screen::Game(g) => g.close_for_break(&mut self.s),
            _ => {
                let menu = MenuScreen::new(&self.s);
                self.go(Screen::Menu(menu));
            }
        }
    }

    pub fn key(&mut self, k: KeyEvent) {
        // Ctrl+C (and every other Ctrl combo) does nothing, by design.
        if k.modifiers.contains(KeyModifiers::CONTROL) {
            return;
        }
        if self.s.modal.is_some() {
            self.modal_key(k);
            return;
        }
        if matches!(k.code, KeyCode::Char('m' | 'M')) && !matches!(self.screen, Screen::Game(_)) {
            let muted = !self.s.sound.muted;
            self.s.sound.muted = muted;
            self.s.save.settings.muted = muted;
            self.s
                .toast(if muted { "Sound off" } else { "Sound on" }, theme::DIM);
            self.s.dirty = true;
            return;
        }
        let nav = self.screen.key(k, &mut self.s);
        self.apply(nav);
    }

    fn modal_key(&mut self, k: KeyEvent) {
        let Some(modal) = self.s.modal.as_mut() else {
            return;
        };
        let answer = match k.code {
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::Char('h' | 'l') => {
                modal.yes = !modal.yes;
                None
            }
            KeyCode::Char('y' | 'Y') => Some(true),
            KeyCode::Char('n' | 'N') => Some(false),
            // Esc must not accidentally throw away a +10 minutes decision.
            KeyCode::Esc if modal.kind != ModalKind::ExtendSession => Some(false),
            KeyCode::Enter | KeyCode::Char(' ') => Some(modal.yes),
            _ => None,
        };
        let Some(yes) = answer else { return };
        let kind = modal.kind;
        self.s.modal = None;
        self.s.play(Sfx::Click);
        self.modal_answer(kind, yes);
    }

    fn modal_answer(&mut self, kind: ModalKind, yes: bool) {
        let s = &mut self.s;
        match kind {
            ModalKind::ExtendSession => {
                if yes && s.save.profile.extra_time_items > 0 {
                    s.save.profile.extra_time_items -= 1;
                    s.save.profile.stats.extra_time_used += 1;
                    s.pomo(|p| p.extend());
                    s.play(Sfx::Coins);
                    s.toast("+10 minutes added to this session.", theme::GOLD);
                    s.persist();
                } else {
                    self.begin_break();
                }
            }
            ModalKind::WaitToken => {
                if yes && let Screen::Game(g) = &mut self.screen {
                    g.start_wait(s);
                }
            }
            ModalKind::AbandonMatch(difficulty, rules) => {
                if yes {
                    if let Some(m) = s.save.current_match.take() {
                        let st = &mut s.save.profile.stats.by_difficulty[m.difficulty.index()];
                        st.played += 1;
                        st.losses += 1;
                        st.abandoned += 1;
                        s.save.profile.pay_advice_loss(m.advice.used);
                    }
                    self.start_match(difficulty, rules);
                }
            }
            ModalKind::Buy(item) => {
                if yes && s.save.profile.buy(item, s.wall) {
                    s.play(Sfx::Coins);
                    s.toast(format!("Bought: {}", item.name()), theme::GOLD);
                    s.persist();
                }
            }
        }
    }

    pub fn start_match(&mut self, difficulty: Difficulty, rules: Rules) {
        begin_match(&mut self.s, difficulty, rules);
        let g = GameScreen::new(&self.s);
        self.go(Screen::Game(g));
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let buf = frame.buffer_mut();
        if area.width < config::MIN_WIDTH || area.height < config::MIN_HEIGHT {
            render_too_small(buf, area);
            return;
        }
        let canvas = area;
        self.screen.render(buf, canvas, &self.s);
        render_reveal(buf, area, canvas, self.screen_at, self.s.now);
        if let Some(modal) = &self.s.modal {
            render_modal(buf, canvas, modal, &self.s);
        }
        if let Some(toast) = &self.s.toast {
            render_toast(buf, canvas, toast, self.s.now);
        }
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

/// Screens wipe in from the top when they appear.
fn render_reveal(buf: &mut Buffer, area: Rect, canvas: Rect, since: Instant, now: Instant) {
    let p = ease_out_cubic(progress(since, now, 260));
    if p >= 1.0 {
        return;
    }
    let shown = (canvas.height as f32 * p) as u16;
    let edge = canvas.y + shown;
    for y in edge..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                if y == edge {
                    cell.set_fg(theme::FAINT);
                } else {
                    cell.reset();
                }
            }
        }
    }
}

fn render_too_small(buf: &mut Buffer, area: Rect) {
    ui::clear(buf, area, None);
    let msg1 = "Please enlarge the window";
    let msg2 = format!(
        "Monopoly needs at least {} x {} characters, this one is {} x {}",
        config::MIN_WIDTH,
        config::MIN_HEIGHT,
        area.width,
        area.height
    );
    let msg3 = "(maximise it, or zoom out with Ctrl and -)";
    let y = area.y as i32 + area.height as i32 / 2 - 1;
    put_centered(buf, area, y, msg1, bold(theme::GOLD));
    put_centered(buf, area, y + 1, &msg2, fg(theme::DIM));
    put_centered(buf, area, y + 2, msg3, fg(theme::FAINT));
}

/// A one-line pill that slides in under the header (a row every screen
/// leaves empty), then fades.
fn render_toast(buf: &mut Buffer, canvas: Rect, toast: &Toast, now: Instant) {
    let age = anim::elapsed_ms(toast.at, now);
    let slide = 1.0 - ease_out_cubic(age as f32 / 320.0);
    let fade = if age > 4_400 {
        (age - 4_400) as f32 / 600.0
    } else {
        0.0
    };
    let text = format!("  {}  ", toast.text);
    let w = text.chars().count() as i32;
    let x = canvas.right() as i32 - w - 1 + (slide * (w + 1) as f32) as i32;
    let bg = anim::mix(toast.color, theme::HEADER_BG, fade);
    let style = ratatui::style::Style::new()
        .fg(theme::MODAL_BG)
        .bg(bg)
        .add_modifier(ratatui::style::Modifier::BOLD);
    put(buf, x, canvas.y as i32 + 1, &text, style);
}

fn render_modal(buf: &mut Buffer, canvas: Rect, modal: &Modal, s: &Services) {
    let (title, lines, yes, no): (&str, Vec<String>, &str, &str) = match modal.kind {
        ModalKind::ExtendSession => (
            "Play time is up",
            vec![
                "Your 40-minute play session has ended.".into(),
                format!(
                    "Use one \"+10 minutes of play\" item? You own {}.",
                    s.save.profile.extra_time_items
                ),
                "Choosing No starts your 20-minute break.".into(),
            ],
            "Use +10 min",
            "Take my break",
        ),
        ModalKind::WaitToken => (
            "Wait for a token?",
            vec![
                "You spent your last token last turn, so once".into(),
                "this match you can wait 5 minutes for one.".into(),
                "During the wait nothing at all is possible.".into(),
            ],
            "Start waiting",
            "No thanks",
        ),
        ModalKind::AbandonMatch(..) => (
            "Abandon your saved match?",
            vec![
                "You have an unfinished match.".into(),
                "Starting a new one throws it away,".into(),
                "and it counts as a loss.".into(),
            ],
            "Abandon it",
            "Keep it",
        ),
        ModalKind::Buy(item) => (
            "Confirm purchase",
            vec![
                format!("Buy \"{}\"", item.name()),
                format!("for {} tokens?", item.cost()),
                format!("You have {} tokens.", s.save.profile.tokens),
            ],
            "Buy",
            "Cancel",
        ),
    };
    let w = 60u16;
    let h = lines.len() as u16 + 6;
    let p = anim::ease_out_back(progress(modal.opened, s.now, 220));
    let full = ui::centered(canvas, w, h);
    let grow_w = ((w as f32) * (0.6 + 0.4 * p)).round() as u16;
    let r = ui::centered(full, grow_w.min(w), h);
    ui::panel(
        buf,
        r,
        theme::GOLD,
        Some((title, theme::GOLD)),
        Some(theme::MODAL_BG),
    );
    if p < 0.9 {
        return;
    }
    for (i, line) in lines.iter().enumerate() {
        put_centered(buf, r, r.y as i32 + 2 + i as i32, line, ui::fg(theme::TEXT));
    }
    let by = r.bottom() as i32 - 2;
    let yes_s = format!("  {yes}  ");
    let no_s = format!("  {no}  ");
    let total = yes_s.chars().count() as i32 + no_s.chars().count() as i32 + 4;
    let bx = r.x as i32 + (r.width as i32 - total) / 2;
    let style = |on: bool| {
        if on {
            ratatui::style::Style::new()
                .fg(theme::MODAL_BG)
                .bg(theme::GOLD)
                .add_modifier(ratatui::style::Modifier::BOLD)
        } else {
            fg(theme::DIM)
        }
    };
    put(buf, bx, by, &yes_s, style(modal.yes));
    put(
        buf,
        bx + yes_s.chars().count() as i32 + 4,
        by,
        &no_s,
        style(!modal.yes),
    );
}

/// Shared header strip: level, tokens, and the pomodoro clock.
pub fn render_status_strip(buf: &mut Buffer, canvas: Rect, y: i32, s: &Services, left: &str) {
    ui::set_bg(
        buf,
        canvas.x as i32,
        y,
        canvas.width as i32,
        theme::HEADER_BG,
    );
    put(
        buf,
        canvas.x as i32 + 1,
        y,
        left,
        bold(theme::GOLD).bg(theme::HEADER_BG),
    );
    let p = &s.save.profile;
    let pomo = &s.save.pomodoro;
    let mut right = format!("Lv {}  ·  {} tokens  ·  ", p.level, p.tokens);
    if p.double_xp_active(s.wall) {
        right.push_str("2x XP  ·  ");
    }
    let clock = if pomo.on_break() {
        format!("Break {} left", ui::fmt_mmss(pomo.remaining_ms(s.wall)))
    } else {
        format!("Play {} left", ui::fmt_mmss(pomo.remaining_ms(s.wall)))
    };
    right.push_str(&clock);
    let bar_w = 12u16;
    let rx = canvas.right() as i32 - 2 - bar_w as i32 - 1 - right.chars().count() as i32;
    put(buf, rx, y, &right, fg(theme::TEXT).bg(theme::HEADER_BG));
    let (e, t) = pomo.progress(s.wall);
    let (from, to) = if pomo.on_break() {
        (theme::CALM, theme::GREEN)
    } else {
        (theme::GREEN, theme::RED)
    };
    ui::bar(
        buf,
        canvas.right() as i32 - 2 - bar_w as i32,
        y,
        bar_w,
        e as f32 / t.max(1) as f32,
        from,
        to,
    );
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
    let (margin, margin_xp, speed_xp, base_xp) = if won {
        config::win_xp(d, net_worth, &bot_peaks, rounds)
    } else {
        (0, 0, 0, 0)
    };
    let profile = &mut s.save.profile;
    let doubled = won && profile.double_xp_active(s.wall);
    let (start_level, start_xp) = (profile.level, profile.xp);
    let earned = base_xp + margin_xp + speed_xp;
    let advice_xp = if won { m.advice.xp.min(earned) } else { 0 };
    let advice_tokens = if won { 0 } else { profile.pay_advice_loss(m.advice.used) };
    let (win_xp, level_ups) = if won {
        profile.grant_xp(earned - advice_xp, s.wall)
    } else {
        (0, Vec::new())
    };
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
    let mut standings: Vec<(u8, String, i64, bool)> = (0..g.players.len() as u8)
        .map(|p| (p, m.name(p), g.net_worth(p), g.players[p as usize].bankrupt))
        .collect();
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
    let mut standings: Vec<(u8, String, i64, bool)> = (0..g.players.len() as u8)
        .map(|p| (p, m.name(p), worth[p as usize], g.players[p as usize].bankrupt))
        .collect();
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

impl Nav {
    pub fn menu(s: &Services) -> Nav {
        Nav::To(Screen::Menu(MenuScreen::new(s)))
    }
}

#[cfg(test)]
mod snapshots;

#[cfg(test)]
mod tests {
    use super::*;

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
        App::with_save(serde_json::from_str(&text).unwrap(), false)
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
        let mut save = saved_match();
        save.pomodoro.start_break(config::now_ms() - 60_000);
        save.pomodoro.last_seen = config::now_ms();
        // (The timer itself lives in the shared file; see pomodoro's tests.)
        let mut app = App::with_save(save, false);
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
        app.s.open_modal(ModalKind::AbandonMatch(Difficulty::Hard, Rules::default()));
        app.modal_answer(ModalKind::AbandonMatch(Difficulty::Hard, Rules::default()), true);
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
