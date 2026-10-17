//! Application state machine: owns the save data, the current screen,
//! modal dialogs, the pomodoro rules and autosaving.

use crate::anim::{self, ease_out_cubic, progress};
use crate::bot::solver::Strategy;
use crate::config;
use crate::game::{Difficulty, Match};
use crate::pomodoro::{Pomodoro, PomodoroEvent, SharedPomodoro};
use crate::profile::{MatchReward, ShopItem};
use crate::save::{self, SaveData};
use crate::screens::{
    difficulty::DifficultyScreen, game::GameScreen, help::HelpScreen, menu::MenuScreen,
    results::ResultsScreen, shop::ShopScreen, stats::StatsScreen,
};
use crate::sound::{Sfx, Sound};
use crate::ui::{self, CANVAS_H, CANVAS_W, bold, fg, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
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
    AbandonGame(Difficulty),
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
    strategy: Arc<OnceLock<Strategy>>,
    solver_progress: Arc<AtomicU32>,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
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

    pub fn toast(&mut self, text: impl Into<String>, color: Color) {
        self.toast = Some(Toast {
            text: text.into(),
            color,
            at: self.now,
        });
    }

    pub fn strategy(&self) -> Option<&Strategy> {
        self.strategy.get()
    }

    /// Hard bot preparation progress, 0..=1.
    pub fn solver_progress(&self) -> f32 {
        self.solver_progress.load(Ordering::Relaxed) as f32 / 1000.0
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
    Difficulty(DifficultyScreen),
    Game(GameScreen),
    Shop(ShopScreen),
    Stats(StatsScreen),
    Help(HelpScreen),
    Results(ResultsScreen),
}

impl Screen {
    fn update(&mut self, s: &mut Services) -> Nav {
        match self {
            Screen::Menu(x) => x.update(s),
            Screen::Difficulty(_) | Screen::Stats(_) | Screen::Help(_) => Nav::Stay,
            Screen::Game(x) => x.update(s),
            Screen::Shop(x) => x.update(s),
            Screen::Results(x) => x.update(s),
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

    /// Whether the play session may end right now. In a match that's only
    /// between turns, so a started turn is always finished first.
    fn can_end_session(&self, s: &Services) -> bool {
        match self {
            Screen::Game(g) => g.between_turns(s),
            Screen::Results(_) => false,
            _ => true,
        }
    }
}

pub struct App {
    pub s: Services,
    screen: Screen,
    screen_at: Instant,
    last_autosave: Instant,
    last_pomodoro_sync: Instant,
    pub quit: bool,
}

impl App {
    pub fn new() -> App {
        App::with_save(save::load(), true)
    }

    pub fn with_save(save: SaveData, persist_enabled: bool) -> App {
        let now = Instant::now();
        let wall = config::now_ms();
        let sound = Sound::new(save.settings.muted, save.settings.volume);

        // Prepare the Hard bot in the background: load the cached table, or
        // solve the game (about a second on a modern CPU) and cache it.
        let strategy = Arc::new(OnceLock::new());
        let solver_progress = Arc::new(AtomicU32::new(0));
        {
            let strategy = strategy.clone();
            let progress = solver_progress.clone();
            std::thread::spawn(move || {
                let path = save::strategy_path();
                let s = match Strategy::load(&path) {
                    Some(s) => s,
                    None => {
                        let s = Strategy::solve(&progress);
                        let _ = std::fs::create_dir_all(save::data_dir());
                        let _ = s.save(&path);
                        s
                    }
                };
                progress.store(1000, Ordering::Relaxed);
                let _ = strategy.set(s);
            });
        }

        let mut s = Services {
            save,
            sound,
            strategy,
            solver_progress,
            modal: None,
            toast: None,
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

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.screen_at = self.s.now;
    }

    fn apply(&mut self, nav: Nav) {
        match nav {
            Nav::Stay => {}
            Nav::To(screen) => self.go(screen),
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
        if self
            .s
            .toast
            .as_ref()
            .is_some_and(|t| self.s.now.duration_since(t.at) > Duration::from_secs(5))
        {
            self.s.toast = None;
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
        if matches!(k.code, KeyCode::Char('m' | 'M')) {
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
            ModalKind::AbandonGame(difficulty) => {
                if yes {
                    if s.save.current_match.take().is_some() {
                        s.save.profile.stats.abandoned += 1;
                    }
                    self.start_match(difficulty);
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

    pub fn start_match(&mut self, difficulty: Difficulty) {
        self.s.save.current_match = Some(Match::new(difficulty));
        self.s.persist();
        let g = GameScreen::new(&self.s);
        self.go(Screen::Game(g));
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let buf = frame.buffer_mut();
        if area.width < CANVAS_W || area.height < CANVAS_H {
            render_too_small(buf, area);
            return;
        }
        let canvas = ui::centered(area, CANVAS_W, CANVAS_H);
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
    let msg1 = "Please make this window a bit bigger";
    let msg2 = format!(
        "need {CANVAS_W} x {CANVAS_H}, currently {} x {}",
        area.width, area.height
    );
    let y = area.y as i32 + area.height as i32 / 2 - 1;
    put_centered(buf, area, y, msg1, bold(theme::GOLD));
    put_centered(buf, area, y + 1, &msg2, fg(theme::DIM));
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
                "You ran out of tokens last turn, so once this".into(),
                "match you can wait 5 minutes for a 4th roll.".into(),
                "During the wait you can't do anything else.".into(),
            ],
            "Start waiting",
            "No thanks",
        ),
        ModalKind::AbandonGame(_) => (
            "Abandon your saved game?",
            vec![
                "You have an unfinished game.".into(),
                "Starting a new one throws it away".into(),
                "(no XP, it's counted as abandoned).".into(),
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
    let w = 58u16;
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
    let xp = if doubled { base_xp * 2 } else { base_xp };
    let level_ups = profile.add_xp(xp);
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

impl Nav {
    pub fn menu(s: &Services) -> Nav {
        Nav::To(Screen::Menu(MenuScreen::new(s)))
    }
}

#[cfg(test)]
mod snapshots;
