//! The application shell every game runs in: owns the save, the current
//! screen, modal dialogs, toasts, the pomodoro rules and autosaving. A game
//! implements [`Game`], [`Screen`] and [`Save`] and fills in the rest.

use crate::anim::{self, progress};
use crate::pomodoro::{Pomodoro, PomodoroEvent, SharedPomodoro};
use crate::progress::Progression;
use crate::sound::{Audio, Bank, Sfx, Sound, sfx};
use crate::terminal::Play;
use crate::ui::{self, fg, put, put_centered, theme, toast::Toasts};
use crate::{storage, tuning};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const AUTOSAVE_EVERY: Duration = Duration::from_secs(3);
/// How often the frame loop syncs with the shared pomodoro file. Play time is
/// measured from the shared `last_seen`, so this only affects how quickly a
/// break started in another game shows up here.
const POMODORO_SYNC_EVERY: Duration = Duration::from_millis(250);

/// What a game is called and what it needs.
#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub name: &'static str,
    /// A few words for the launcher's card.
    pub tagline: &'static str,
    /// Folder in the local app-data folder. Never change it once released:
    /// that's where everyone's save is.
    pub data_dir: &'static str,
    /// Smallest window, in characters.
    pub min_size: (u16, u16),
    /// Whether a bigger window gives the game more room, instead of centring
    /// a canvas of `min_size`.
    pub fills: bool,
    pub accent: Color,
}

impl Info {
    pub fn save_path(&self) -> PathBuf {
        storage::data_dir(self.data_dir).join("save.json")
    }

    pub fn fits(&self, width: u16, height: u16) -> bool {
        width >= self.min_size.0 && height >= self.min_size.1
    }
}

/// One game, as the shell sees it.
pub trait Game: Sized + 'static {
    const INFO: Info;
    type Save: Save;
    type Screen: Screen<Self>;
    /// The yes/no questions only this game asks.
    type Ask: Clone + PartialEq;
    /// Anything prepared outside the save, such as a table a bot needs.
    type Extra;

    fn sounds() -> Bank;
    /// `persist` is false in tests, which must not touch real files.
    fn extra(persist: bool) -> Self::Extra;

    fn menu(s: &Services<Self>) -> Self::Screen;
    /// The first screen. A match that blocks everything (a token wait) must
    /// come straight back here, or restarting would skip it.
    fn first_screen(s: &Services<Self>) -> Self::Screen {
        Self::menu(s)
    }

    fn question(ask: &Self::Ask, s: &Services<Self>) -> Question;
    fn answer(app: &mut App<Self>, ask: Self::Ask, yes: bool);

    /// Once, after loading.
    fn on_start(_s: &mut Services<Self>) {}
    /// Every frame, before the screen updates.
    fn on_frame(_s: &mut Services<Self>, _screen: &Self::Screen) {}
    /// Just before moving to `_next`.
    fn on_leave(_s: &mut Services<Self>, _next: &Self::Screen) {}

    /// Two or three short lines for the launcher's card.
    fn card_lines(save: &Self::Save) -> Vec<String>;
    /// The picture on the launcher's card. `t` is the time in seconds;
    /// it stands still while the card isn't selected.
    fn card_art(buf: &mut Buffer, area: Rect, t: f32);
}

/// A game's save file.
pub trait Save: Default + Serialize + DeserializeOwned {
    type Profile: Progression;
    fn profile(&self) -> &Self::Profile;
    fn profile_mut(&mut self) -> &mut Self::Profile;
    fn audio(&self) -> Audio;
    fn audio_mut(&mut self) -> &mut Audio;
    /// Repairs or migrates what was just read from disk.
    fn loaded(&mut self) {}
}

pub trait Screen<G: Game> {
    fn update(&mut self, s: &mut Services<G>) -> Nav<G::Screen>;
    fn key(&mut self, k: KeyEvent, s: &mut Services<G>) -> Nav<G::Screen>;
    fn render(&self, buf: &mut Buffer, area: Rect, s: &Services<G>);

    /// Whether the play session may end right now. In a match that's only at
    /// a turn boundary, so a started turn is always finished first.
    fn can_end_session(&self, _s: &Services<G>) -> bool {
        true
    }
    /// A break is starting. Return true to say goodbye first and go to the
    /// menu yourself; otherwise the shell does it at once.
    fn close_for_break(&mut self, _s: &mut Services<G>) -> bool {
        false
    }
    /// Whether M belongs to this screen instead of toggling the sound.
    fn uses_m(&self) -> bool {
        false
    }
}

pub enum Nav<S> {
    Stay,
    To(S),
    Quit,
}

/// How a yes/no dialog reads.
pub struct Question {
    pub title: &'static str,
    pub lines: Vec<String>,
    pub yes: &'static str,
    pub no: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask<A> {
    /// Play time is up and a "+10 minutes" item is owned.
    ExtendSession,
    Game(A),
}

pub struct Modal<A> {
    pub ask: Ask<A>,
    pub yes: bool,
    pub opened: Instant,
}

/// Everything screens need besides themselves.
pub struct Services<G: Game> {
    pub save: G::Save,
    /// This game's copy of the timer shared by all the offline games; the
    /// shared file is the real one.
    pub pomodoro: Pomodoro,
    pub sound: Sound,
    pub extra: G::Extra,
    pub modal: Option<Modal<G::Ask>>,
    toasts: Toasts,
    pub dirty: bool,
    /// Wall-clock ms, refreshed every frame.
    pub wall: u64,
    pub now: Instant,
    pub start: Instant,
    /// The menu's last entry: quits the exe, or goes back to the launcher.
    pub quit_label: &'static str,
    /// Off in tests, so they never touch the real save file.
    persist_enabled: bool,
    /// `None` in tests, where `pomodoro` alone is the timer.
    shared_pomodoro: Option<SharedPomodoro>,
}

impl<G: Game> Services<G> {
    /// Seconds since launch, for looping ambient animations.
    pub fn t(&self) -> f32 {
        self.now.duration_since(self.start).as_secs_f32()
    }

    pub fn play(&self, sfx: Sfx) {
        self.sound.play(sfx);
    }

    /// Turns the sound on or off. Whether it's on now.
    pub fn toggle_sound(&mut self) -> bool {
        let muted = !self.sound.audio.muted;
        self.sound.audio.muted = muted;
        self.save.audio_mut().muted = muted;
        self.dirty = true;
        !muted
    }

    /// Shows a toast (queued behind one that's still fresh).
    pub fn toast(&mut self, text: impl Into<String>, color: Color) {
        self.toasts.push(text, color, self.now);
    }

    /// Saves right now (used for anything anti-cheat relevant).
    pub fn persist(&mut self) {
        if self.persist_enabled {
            let _ = storage::store(&G::INFO.save_path(), &self.save);
        }
        self.dirty = false;
    }

    pub fn open_modal(&mut self, ask: G::Ask) {
        self.ask(Ask::Game(ask));
    }

    fn ask(&mut self, ask: Ask<G::Ask>) {
        self.modal = Some(Modal { ask, yes: false, opened: self.now });
    }

    pub fn on_break(&self) -> bool {
        self.pomodoro.on_break()
    }

    /// Changes the pomodoro: read-modify-write of the shared file, whose
    /// result becomes this game's copy. If the file can't be used, the change
    /// still applies locally so the game keeps working.
    fn pomo<R>(&mut self, mut f: impl FnMut(&mut Pomodoro) -> R) -> R {
        if let Some(shared) = &self.shared_pomodoro
            && let Ok((p, r)) = shared.update(&self.pomodoro, &mut f)
        {
            self.pomodoro = p;
            return r;
        }
        f(&mut self.pomodoro)
    }
}

pub struct App<G: Game> {
    pub s: Services<G>,
    pub screen: G::Screen,
    screen_at: Instant,
    last_autosave: Instant,
    last_pomodoro_sync: Instant,
    pub quit: bool,
}

impl<G: Game> App<G> {
    /// The real thing, with its save and the shared pomodoro. `quit_label`
    /// says where quitting leads.
    pub fn open(quit_label: &'static str) -> App<G> {
        let mut save: G::Save = storage::load(&G::INFO.save_path());
        save.loaded();
        let shared = SharedPomodoro::new(SharedPomodoro::default_path());
        App::build(save, Pomodoro::default(), Some(shared), quit_label)
    }

    /// For tests: nothing is read from or written to disk.
    pub fn with_save(save: G::Save, pomodoro: Pomodoro) -> App<G> {
        App::build(save, pomodoro, None, "Quit")
    }

    fn build(save: G::Save, pomodoro: Pomodoro, shared: Option<SharedPomodoro>, quit_label: &'static str) -> App<G> {
        let now = Instant::now();
        let wall = tuning::now_ms();
        let persist = shared.is_some();
        let mut s = Services {
            sound: Sound::new(G::sounds(), save.audio()),
            save,
            pomodoro,
            extra: G::extra(persist),
            modal: None,
            toasts: Toasts::default(),
            dirty: true,
            wall,
            now,
            start: now,
            quit_label,
            persist_enabled: persist,
            shared_pomodoro: shared,
        };
        match s.pomo(|p| p.on_startup(wall)) {
            Some(PomodoroEvent::BreakOver) => {
                s.toast("Your break is over. A fresh 40-minute session starts now.", theme::GREEN)
            }
            Some(PomodoroEvent::FreshSession) => {
                s.toast("Welcome back! You were away long enough, so a fresh session starts.", theme::GREEN)
            }
            None => {}
        }
        G::on_start(&mut s);
        let screen = G::first_screen(&s);
        s.persist();
        App { s, screen, screen_at: now, last_autosave: now, last_pomodoro_sync: now, quit: false }
    }

    pub fn go(&mut self, screen: G::Screen) {
        self.screen = screen;
        self.screen_at = self.s.now;
    }

    fn apply(&mut self, nav: Nav<G::Screen>) {
        match nav {
            Nav::Stay => {}
            Nav::To(screen) => {
                G::on_leave(&mut self.s, &screen);
                self.go(screen);
            }
            Nav::Quit => {
                self.s.persist();
                self.quit = true;
            }
        }
    }

    pub fn update(&mut self) {
        self.s.now = Instant::now();
        self.s.wall = tuning::now_ms();
        let wall = self.s.wall;
        G::on_frame(&mut self.s, &self.screen);

        if self.s.now.duration_since(self.last_pomodoro_sync) >= POMODORO_SYNC_EVERY {
            self.last_pomodoro_sync = self.s.now;
            match self.s.pomo(|p| p.tick(wall)) {
                Some(PomodoroEvent::BreakOver) => {
                    self.s.play(sfx::ALARM);
                    self.s.toast("Break's over! Welcome back: 40 fresh minutes of play.", theme::GREEN);
                }
                Some(PomodoroEvent::FreshSession) => {
                    self.s.toast("You were away a while, so a fresh 40-minute session starts.", theme::GREEN);
                }
                None => {}
            }
        }

        let nav = self.screen.update(&mut self.s);
        self.apply(nav);

        // The play session ran out: offer a "+10 minutes" item if owned,
        // otherwise start the break.
        if self.s.pomodoro.time_up() && self.s.modal.is_none() && self.screen.can_end_session(&self.s) {
            if self.s.save.profile().progress().extra_time_items > 0 {
                self.s.play(sfx::ALARM);
                self.s.ask(Ask::ExtendSession);
            } else {
                self.begin_break();
            }
        }

        if self.s.dirty || self.s.now.duration_since(self.last_autosave) >= AUTOSAVE_EVERY {
            self.s.persist();
            self.last_autosave = self.s.now;
        }
        self.s.toasts.update(self.s.now);
    }

    fn begin_break(&mut self) {
        let wall = self.s.wall;
        self.s.pomo(|p| p.start_break(wall));
        self.s.play(sfx::ALARM);
        self.s.persist();
        if !self.screen.close_for_break(&mut self.s) {
            let menu = G::menu(&self.s);
            self.go(menu);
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
        if matches!(k.code, KeyCode::Char('m' | 'M')) && !self.screen.uses_m() {
            let text = if self.s.toggle_sound() { "Sound on" } else { "Sound off" };
            self.s.toast(text, theme::DIM);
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
            KeyCode::Esc if modal.ask != Ask::ExtendSession => Some(false),
            KeyCode::Enter | KeyCode::Char(' ') => Some(modal.yes),
            _ => None,
        };
        let Some(yes) = answer else { return };
        let ask = modal.ask.clone();
        self.s.modal = None;
        self.s.play(sfx::CLICK);
        match ask {
            Ask::Game(ask) => G::answer(self, ask, yes),
            Ask::ExtendSession if yes && self.s.save.profile_mut().use_extra_time() => {
                self.s.pomo(|p| p.extend());
                self.s.play(sfx::COINS);
                self.s.toast("+10 minutes added to this session.", theme::GOLD);
                self.s.persist();
            }
            Ask::ExtendSession => self.begin_break(),
        }
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let buf = frame.buffer_mut();
        let info = G::INFO;
        if !info.fits(area.width, area.height) {
            ui::too_small(buf, area, info.name, info.min_size);
            return;
        }
        let canvas = if info.fills { area } else { ui::centered(area, info.min_size.0, info.min_size.1) };
        self.screen.render(buf, canvas, &self.s);
        ui::reveal(buf, area, canvas, self.screen_at, self.s.now);
        if let Some(modal) = &self.s.modal {
            render_modal(buf, canvas, modal, &self.s);
        }
        self.s.toasts.render(buf, canvas, self.s.now);
    }
}

impl<G: Game> Play for App<G> {
    fn title(&self) -> &str {
        G::INFO.name
    }
    fn update(&mut self) {
        App::update(self);
    }
    fn key(&mut self, k: KeyEvent) {
        App::key(self, k);
    }
    fn render(&mut self, frame: &mut Frame) {
        App::render(self, frame);
    }
    fn done(&self) -> bool {
        self.quit
    }
    fn persist(&mut self) {
        self.s.persist();
    }
}

fn render_modal<G: Game>(buf: &mut Buffer, canvas: Rect, modal: &Modal<G::Ask>, s: &Services<G>) {
    let q = match &modal.ask {
        Ask::ExtendSession => Question {
            title: "Play time is up",
            lines: vec![
                "Your 40-minute play session has ended.".into(),
                format!(
                    "Use one \"+10 minutes of play\" item? You own {}.",
                    s.save.profile().progress().extra_time_items
                ),
                "Choosing No starts your 20-minute break.".into(),
            ],
            yes: "Use +10 min",
            no: "Take my break",
        },
        Ask::Game(ask) => G::question(ask, s),
    };
    let w = 60u16;
    let h = q.lines.len() as u16 + 6;
    let p = anim::ease_out_back(progress(modal.opened, s.now, 220));
    let full = ui::centered(canvas, w, h);
    let grow_w = ((w as f32) * (0.6 + 0.4 * p)).round() as u16;
    let r = ui::centered(full, grow_w.min(w), h);
    ui::panel(buf, r, theme::GOLD, Some((q.title, theme::GOLD)), Some(theme::MODAL_BG));
    if p < 0.9 {
        return;
    }
    for (i, line) in q.lines.iter().enumerate() {
        put_centered(buf, r, r.y as i32 + 2 + i as i32, line, fg(theme::TEXT));
    }
    let by = r.bottom() as i32 - 2;
    let yes_s = format!("  {}  ", q.yes);
    let no_s = format!("  {}  ", q.no);
    let yes_w = yes_s.chars().count() as i32;
    let total = yes_w + no_s.chars().count() as i32 + 4;
    let bx = r.x as i32 + (r.width as i32 - total) / 2;
    let style = |on: bool| {
        if on {
            Style::new().fg(theme::MODAL_BG).bg(theme::GOLD).add_modifier(Modifier::BOLD)
        } else {
            fg(theme::DIM)
        }
    };
    put(buf, bx, by, &yes_s, style(modal.yes));
    put(buf, bx + yes_w + 4, by, &no_s, style(!modal.yes));
}

/// The strip at the top of every screen: where you are, level, tokens, and
/// the pomodoro clock.
pub fn render_status_strip<G: Game>(buf: &mut Buffer, canvas: Rect, y: i32, s: &Services<G>, place: &str) {
    let title = G::INFO.name.to_uppercase();
    let left = if place.is_empty() { format!(" {title} ") } else { format!(" {title}  ·  {place}") };
    let p = s.save.profile().progress();
    let mut mid = format!("Lv {}  ·  {} tokens  ·  ", p.level, p.tokens);
    if p.double_xp_active(s.wall) {
        mid.push_str("2x XP  ·  ");
    }
    ui::session::strip(buf, canvas, y, &left, &mid, &s.pomodoro, s.wall);
}

/// Shown at the bottom of a menu during a break.
pub fn break_hint<G: Game>(buf: &mut Buffer, canvas: Rect, y: i32, s: &Services<G>) {
    let text = format!("Only \"{}\" is available during your break.", s.quit_label);
    put_centered(buf, canvas, y, &text, fg(theme::DIM));
}
