//! The launcher: a card per game and the pomodoro they share. A chosen game
//! runs inside it, and quitting that game comes back here.
//!
//! Time spent here isn't play time, so the launcher never moves the play
//! clock: it only shows the shared timer, and ends breaks that are over.

use arcade::anim::{ease_out_back, ease_out_cubic, elapsed_ms, mix, progress, pulse};
use arcade::pomodoro::{Pomodoro, PomodoroEvent, SharedPomodoro};
use arcade::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, session, theme, toast::Toasts};
use arcade::{Audio, Card, CardStatus, Play, Sound, sfx, storage, tuning};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const NAME: &str = "Offline Games";
const MIN_SIZE: (u16, u16) = (100, 30);
const CARD_W: u16 = 46;
const CARD_H: u16 = 14;
const GAP: u16 = 2;
/// Rows above the cards (strip, toast row, title) and below them (session
/// panel, hints).
const TOP: u16 = 9;
const BOTTOM: u16 = 7;
const SYNC_EVERY: Duration = Duration::from_millis(250);
const CLOSE_MS: u64 = 400;

/// What the launcher itself remembers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    #[serde(flatten)]
    audio: Audio,
    /// The game played last, by name: its card is selected next time.
    last_game: String,
}

/// The real files; `None` in tests.
struct Files {
    settings: PathBuf,
    pomodoro: SharedPomodoro,
}

pub struct Launcher {
    cards: &'static [Card],
    status: Vec<CardStatus>,
    running: Option<Box<dyn Play>>,
    selected: usize,
    moved_at: Instant,
    /// Cards per row at the last drawn size.
    per_row: usize,
    window: (u16, u16),
    pomodoro: Pomodoro,
    last_sync: Option<Instant>,
    files: Option<Files>,
    settings: Settings,
    sound: Sound,
    toasts: Toasts,
    opened: Instant,
    now: Instant,
    wall: u64,
    closing: Option<Instant>,
}

impl Launcher {
    pub fn open(cards: &'static [Card]) -> Launcher {
        let files = Files {
            settings: storage::data_dir("OfflineGames").join("launcher.json"),
            pomodoro: SharedPomodoro::new(SharedPomodoro::default_path()),
        };
        let settings = storage::load(&files.settings);
        let status = cards.iter().map(|c| (c.status)()).collect();
        Launcher::build(cards, status, settings, Some(files))
    }

    fn build(
        cards: &'static [Card],
        status: Vec<CardStatus>,
        settings: Settings,
        files: Option<Files>,
    ) -> Launcher {
        let now = Instant::now();
        let mut l = Launcher {
            cards,
            status,
            running: None,
            selected: cards.iter().position(|c| c.info.name == settings.last_game).unwrap_or(0),
            moved_at: now,
            per_row: 1,
            window: MIN_SIZE,
            pomodoro: Pomodoro::default(),
            last_sync: None,
            files,
            sound: Sound::new(&[], settings.audio),
            settings,
            toasts: Toasts::default(),
            opened: now,
            now,
            wall: tuning::now_ms(),
            closing: None,
        };
        l.sync();
        l
    }

    /// Reads the shared timer. It's only written when a break is over, or
    /// when you've been away so long that a fresh session starts.
    fn sync(&mut self) {
        self.last_sync = Some(self.now);
        let wall = self.wall;
        let mut p = match &self.files {
            Some(f) => f.pomodoro.peek().unwrap_or_default(),
            None => self.pomodoro.clone(),
        };
        // Looking doesn't count as being here: keep the real last_seen.
        let seen = p.last_seen;
        let event = p.on_startup(wall);
        if event.is_none() {
            p.last_seen = seen;
        } else if let Some(f) = &self.files
            && let Ok((shared, _)) = f.pomodoro.update(&p, |p| p.on_startup(wall))
        {
            p = shared;
        }
        self.pomodoro = p;
        match event {
            Some(PomodoroEvent::BreakOver) => {
                self.sound.play(sfx::ALARM);
                self.toasts.push("Your break is over. 40 fresh minutes of play.", theme::GREEN, self.now);
            }
            Some(PomodoroEvent::FreshSession) => {
                self.toasts.push("You were away a while, so a fresh session starts.", theme::GREEN, self.now);
            }
            None => {}
        }
    }

    fn select(&mut self, i: usize) {
        if i != self.selected && i < self.cards.len() {
            self.selected = i;
            self.moved_at = self.now;
        }
    }

    fn launch(&mut self) {
        if self.pomodoro.on_break() {
            return;
        }
        let card = &self.cards[self.selected];
        let (w, h) = self.window;
        if !card.info.fits(w, h) {
            let (nw, nh) = card.info.min_size;
            let text = format!("{} needs a {nw} x {nh} window, this one is {w} x {h}.", card.info.name);
            self.toasts.push(text, theme::RED, self.now);
            return;
        }
        self.sound.play(sfx::CLICK);
        self.settings.last_game = card.info.name.into();
        self.persist();
        self.running = Some((card.open)("Back to all games"));
    }

    /// Back from a game: its level, tokens and saved match have changed.
    fn returned(&mut self) {
        self.running = None;
        self.moved_at = self.now;
        self.status[self.selected] = (self.cards[self.selected].status)();
        self.sync();
    }

    fn t(&self) -> f32 {
        self.now.duration_since(self.opened).as_secs_f32()
    }

    fn draw(&mut self, buf: &mut Buffer, c: Rect) {
        let t = self.t();
        let on_break = self.pomodoro.on_break();
        let (x0, y0) = (c.x as i32, c.y as i32);
        let fade = self.closing.map_or(0.0, |at| progress(at, self.now, CLOSE_MS));
        session::strip(buf, c, y0, " OFFLINE GAMES ", "", &self.pomodoro, self.wall);

        if on_break {
            session::break_clock(buf, c, y0 + 2, &self.pomodoro, self.wall, t);
        } else {
            let title = "OFFLINE GAMES";
            let x = x0 + (c.width as i32 - bigtext::width(title)) / 2;
            let sweep = (t * 24.0) % 130.0 - 25.0;
            bigtext::draw(buf, x, y0 + 2, title, |col, row| {
                let base = mix(theme::PLAYER, theme::ACCENT, col as f32 / bigtext::width(title) as f32);
                let glint = (1.0 - (col as f32 - sweep + row as f32).abs() / 4.0).max(0.0);
                mix(mix(base, theme::TEXT, glint * 0.8), theme::HEADER_BG, fade)
            });
        }

        self.draw_cards(buf, Rect { y: c.y + TOP, height: c.height - TOP - BOTTOM, ..c });

        session::panels(buf, c, c.bottom() as i32 - 6, &self.pomodoro, None, self.wall, t);
        let hy = c.bottom() as i32 - 1;
        if on_break {
            put_centered(buf, c, hy, "Every game waits until your break is over.  Esc quits.", fg(theme::DIM));
        } else {
            hints(buf, c, hy, &[("←→↑↓", "choose"), ("Enter", "play"), ("M", "sound on/off"), ("Esc", "quit")]);
        }
    }

    fn draw_cards(&mut self, buf: &mut Buffer, area: Rect) {
        let n = self.cards.len();
        let fit = |space: u16, size: u16| ((space + GAP) / (size + GAP)).max(1) as usize;
        self.per_row = fit(area.width - 4, CARD_W).min(n);
        let rows = n.div_ceil(self.per_row);
        let visible = ((area.height + 1) / (CARD_H + 1)).max(1) as usize;
        // Scroll by whole rows, keeping the selected card in sight.
        let first = (self.selected / self.per_row).saturating_sub(visible - 1);
        let shown = visible.min(rows);
        let block_h = shown as u16 * (CARD_H + 1) - 1;
        let top = area.y + (area.height.saturating_sub(block_h)) / 2;
        let block_w = self.per_row as u16 * (CARD_W + GAP) - GAP;
        let left = area.x + (area.width - block_w) / 2;
        for i in first * self.per_row..((first + shown) * self.per_row).min(n) {
            let (row, col) = ((i / self.per_row - first) as u16, (i % self.per_row) as u16);
            let r = Rect::new(left + col * (CARD_W + GAP), top + row * (CARD_H + 1), CARD_W, CARD_H);
            self.draw_card(buf, r, i);
        }
        // In the blank rows above and below the cards.
        let more = |buf: &mut Buffer, y: u16, arrow| put_right(buf, area.right() as i32 - 3, y as i32, arrow, bold(theme::GOLD));
        if first > 0 {
            more(buf, area.y - 1, "▲ more");
        }
        if first + shown < rows {
            more(buf, area.bottom(), "▼ more");
        }
    }

    fn draw_card(&self, buf: &mut Buffer, r: Rect, i: usize) {
        let (card, status) = (&self.cards[i], &self.status[i]);
        let info = &card.info;
        let on_break = self.pomodoro.on_break();
        let sel = i == self.selected && !on_break;
        let glow = if sel { ease_out_cubic(progress(self.moved_at, self.now, 220)) } else { 0.0 };
        let border = mix(theme::PANEL, mix(info.accent, theme::TEXT, 0.35 * pulse(self.t(), 1.4)), glow);
        let title = info.name.to_uppercase();
        let title_color = if sel { info.accent } else { mix(info.accent, theme::DIM, 0.6) };
        ui::panel(buf, r, border, Some((&title, title_color)), None);

        // The picture moves on the selected card only.
        let stage = Rect::new(r.x + 1, r.y + 1, r.width - 2, 6);
        let t = if sel { self.now.duration_since(self.moved_at).as_secs_f32() } else { 0.0 };
        (card.art)(buf, stage, t);

        let (x, right) = (r.x as i32 + 3, r.right() as i32 - 4);
        let y = r.y as i32 + 7;
        let text = |on: Color| if on_break { fg(theme::FAINT) } else { fg(on) };
        put(buf, x, y, info.tagline, text(if sel { theme::TEXT } else { theme::DIM }));
        for (j, line) in status.lines.iter().take(2).enumerate() {
            let room = (right - x + 1) as usize;
            put(buf, x, y + 1 + j as i32, &ui::clip(line, room), text(theme::DIM));
        }

        let p = &status.progress;
        let ly = y + 4;
        let level = format!("Level {}", p.level);
        let tokens = format!("{} tokens", p.tokens);
        put(buf, x, ly, &level, bold(theme::GOLD));
        put_right(buf, right, ly, &tokens, bold(theme::GOLD));
        let bx = x + level.len() as i32 + 2;
        let bar_w = right - tokens.len() as i32 - 1 - bx;
        ui::bar(buf, bx, ly, bar_w.max(0) as u16, p.xp as f32 / p.xp_needed() as f32, theme::ACCENT, theme::PLAYER);

        if sel {
            let (w, h) = self.window;
            let (tag, color) = if info.fits(w, h) {
                (" ENTER to play ▶ ".to_string(), theme::GOLD)
            } else {
                (format!(" needs {} x {} ", info.min_size.0, info.min_size.1), theme::RED)
            };
            let slide = ((1.0 - ease_out_back(progress(self.moved_at, self.now, 260))) * 6.0) as i32;
            put_right(buf, right - slide.max(0), r.bottom() as i32 - 1, &tag, bold(color));
        }
    }
}

impl Play for Launcher {
    fn title(&self) -> &str {
        self.running.as_ref().map_or(NAME, |g| g.title())
    }

    fn update(&mut self) {
        self.now = Instant::now();
        self.wall = tuning::now_ms();
        if let Some(game) = &mut self.running {
            game.update();
            if game.done() {
                self.returned();
            }
            return;
        }
        if self.last_sync.is_none_or(|at| self.now.duration_since(at) >= SYNC_EVERY) {
            self.sync();
        }
        self.toasts.update(self.now);
    }

    fn key(&mut self, k: KeyEvent) {
        if let Some(game) = &mut self.running {
            game.key(k);
            return;
        }
        // Ctrl+C (and every other Ctrl combo) does nothing, by design.
        if k.modifiers.contains(KeyModifiers::CONTROL) || self.closing.is_some() {
            return;
        }
        let (i, n) = (self.selected, self.cards.len());
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => self.select((i + n - 1) % n),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => self.select((i + 1) % n),
            KeyCode::Up | KeyCode::Char('k') if i >= self.per_row => self.select(i - self.per_row),
            KeyCode::Down | KeyCode::Char('j') => self.select(i + self.per_row),
            KeyCode::Enter | KeyCode::Char(' ') => self.launch(),
            KeyCode::Char('m' | 'M') => {
                let audio = &mut self.settings.audio;
                audio.muted = !audio.muted;
                self.sound.audio = *audio;
                let text = if audio.muted { "Launcher sound off" } else { "Launcher sound on" };
                self.toasts.push(text, theme::DIM, self.now);
                self.persist();
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => {
                self.sound.play(sfx::CLICK);
                self.persist();
                self.closing = Some(self.now);
            }
            _ => {}
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        if let Some(game) = &mut self.running {
            game.render(frame);
            return;
        }
        let area = frame.area();
        self.window = (area.width, area.height);
        let buf = frame.buffer_mut();
        if area.width < MIN_SIZE.0 || area.height < MIN_SIZE.1 {
            ui::too_small(buf, area, NAME, MIN_SIZE);
            return;
        }
        self.draw(buf, area);
        ui::reveal(buf, area, area, self.opened, self.now);
        self.toasts.render(buf, area, self.now);
    }

    fn done(&self) -> bool {
        self.running.is_none() && self.closing.is_some_and(|at| elapsed_ms(at, self.now) > CLOSE_MS)
    }

    fn persist(&mut self) {
        if let Some(game) = &mut self.running {
            game.persist();
        }
        if let Some(f) = &self.files {
            let _ = storage::store(&f.settings, &self.settings);
        }
    }
}

#[cfg(test)]
mod tests;
