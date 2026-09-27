use crate::anim::{self, ease_out_cubic, elapsed_ms, hash01, mix, progress, pulse};
use crate::app::{ModalKind, Nav, Screen, Services, finish_match, render_status_strip};
use crate::bot::{self, BotAction};
use crate::config::{self, UPPER_BONUS, UPPER_BONUS_THRESHOLD};
use crate::game::{Match, ROUNDS, Side};
use crate::scoring::{Category, is_yahtzee};
use crate::screens::results::ResultsScreen;
use crate::sound::Sfx;
use crate::ui::dice::{DIE_W, DieLook, draw_die, draw_empty, draw_shrunk};
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, theme};
use crossterm::event::{KeyCode, KeyEvent};
use rand::RngExt;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const HOLD_MS: u64 = 450;
const CELEBRATE_MS: u64 = 1_800;
const SCORE_FX_MS: u64 = 900;
const DICE_GAP: i32 = 4;

#[derive(Clone, Copy, Default)]
struct DieAnim {
    tumble_end: Option<Instant>,
    tumble_start: Option<Instant>,
    shown: u8,
    next_flip: Option<Instant>,
    landed_at: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
enum BotStep {
    Roll,
    Decide,
    Toggle(usize),
    Cursor(usize),
    Place(Category),
}

struct ScoreFx {
    side: Side,
    cat: Category,
    value: u32,
    at: Instant,
}

struct Msg {
    text: String,
    color: Color,
    at: Instant,
}

pub struct GameScreen {
    cursor: usize,
    bot_cursor: Option<usize>,
    dice: [DieAnim; 5],
    hold_anim: [Option<(Instant, bool)>; 5],
    land_check: bool,
    celebrate_at: Option<Instant>,
    score_fx: Option<ScoreFx>,
    bonus_fx: Option<(Side, Instant)>,
    upper_disp: [f32; 2],
    total_disp: [f32; 2],
    last_frame: Instant,
    bot_queue: VecDeque<(u64, BotStep)>,
    bot_due: Instant,
    pause: Option<usize>,
    message: Option<Msg>,
    shake_at: Option<Instant>,
    closing: Option<Instant>,
    zero_confirm: Option<(Category, Instant)>,
    game_over_at: Option<Instant>,
    turn_at: Instant,
    last_turn: (Side, u8),
    roll_at: Option<Instant>,
}

fn first_open(m: &Match, from: usize) -> usize {
    let card = m.card(Side::Player);
    (0..13)
        .map(|k| (from + k) % 13)
        .find(|&i| card.scores[i].is_none())
        .unwrap_or(0)
}

impl GameScreen {
    pub fn new(s: &Services) -> Self {
        let now = s.now;
        let m = s.save.current_match.as_ref();
        let mut dice = [DieAnim::default(); 5];
        let (mut upper_disp, mut total_disp) = ([0.0; 2], [0.0; 2]);
        let mut last_turn = (Side::Player, 1);
        let mut cursor = 0;
        if let Some(m) = m {
            for (i, d) in dice.iter_mut().enumerate() {
                d.shown = m.dice[i];
            }
            for side in [Side::Player, Side::Bot] {
                upper_disp[side.index()] = m.card(side).upper_sum() as f32;
                total_disp[side.index()] = m.card(side).total() as f32;
            }
            last_turn = (m.turn, m.round);
            cursor = first_open(m, 0);
        }
        GameScreen {
            cursor,
            bot_cursor: None,
            dice,
            hold_anim: [None; 5],
            land_check: false,
            celebrate_at: None,
            score_fx: None,
            bonus_fx: None,
            upper_disp,
            total_disp,
            last_frame: now,
            bot_queue: VecDeque::new(),
            bot_due: now,
            pause: None,
            message: None,
            shake_at: None,
            closing: None,
            zero_confirm: None,
            game_over_at: None,
            turn_at: now,
            last_turn,
            roll_at: None,
        }
    }

    fn say(&mut self, text: impl Into<String>, color: Color, now: Instant) {
        self.message = Some(Msg {
            text: text.into(),
            color,
            at: now,
        });
    }

    fn nope(&mut self, text: impl Into<String>, now: Instant) {
        self.say(text, theme::RED, now);
        self.shake_at = Some(now);
    }

    fn tumbling(&self, now: Instant) -> bool {
        self.dice
            .iter()
            .any(|d| d.tumble_end.is_some_and(|e| now < e))
    }

    fn celebrating(&self, now: Instant) -> bool {
        self.celebrate_at
            .is_some_and(|at| elapsed_ms(at, now) < CELEBRATE_MS)
    }

    fn animating(&self, now: Instant) -> bool {
        self.tumbling(now) || self.land_check || self.celebrating(now)
    }

    /// True when no turn is in progress, so the play session may end here.
    pub fn between_turns(&self, s: &Services) -> bool {
        let Some(m) = s.save.current_match.as_ref() else {
            return true;
        };
        m.rolls_used == 0
            && m.wait_started_at.is_none()
            && !self.animating(s.now)
            && self.closing.is_none()
            && self.game_over_at.is_none()
            && self
                .score_fx
                .as_ref()
                .is_none_or(|f| elapsed_ms(f.at, s.now) > SCORE_FX_MS)
    }

    pub fn close_for_break(&mut self, s: &mut Services) {
        self.pause = None;
        self.bot_queue.clear();
        self.closing = Some(s.now);
        self.say("Play time is over, saving the game ...", theme::GOLD, s.now);
    }

    pub fn start_wait(&mut self, s: &mut Services) {
        let wall = s.wall;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        if !m.wait_token_eligible(s.save.profile.tokens) {
            return;
        }
        m.start_wait(wall);
        s.save.profile.stats.waits_taken += 1;
        s.persist();
    }

    fn speed(&self, s: &Services, ms: u64) -> u64 {
        if s.save.settings.fast_bot {
            ms * 35 / 100
        } else {
            ms
        }
    }

    // ---- actions -----------------------------------------------------------

    fn do_roll(&mut self, s: &mut Services) {
        let now = s.now;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        if !m.can_roll() {
            return;
        }
        let rolled = m.roll();
        let mut rng = rand::rng();
        let mut rank = 0;
        for i in 0..5 {
            if rolled[i] {
                let d = &mut self.dice[i];
                d.tumble_start = Some(now);
                d.tumble_end =
                    Some(now + Duration::from_millis(420 + rank * 115 + rng.random_range(0..70)));
                d.next_flip = Some(now);
                d.shown = rng.random_range(1..=6);
                d.landed_at = None;
                rank += 1;
            }
        }
        self.land_check = true;
        self.roll_at = Some(now);
        self.zero_confirm = None;
        self.message = None;
        s.play(Sfx::Roll);
        // Saved before the dice even land, so quitting can't reroll anything.
        s.persist();
    }

    fn toggle(&mut self, i: usize, s: &mut Services, sound: bool) {
        let now = s.now;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        if m.toggle_hold(i) {
            let held = m.held[i];
            // Reverse smoothly from wherever a running animation currently is.
            let p = self.hold_progress(i, now, !held);
            let back = ((if held { p } else { 1.0 - p }) * HOLD_MS as f32) as u64;
            self.hold_anim[i] = Some((now - Duration::from_millis(back), held));
            if sound {
                s.play(Sfx::Click);
            }
            s.dirty = true;
        }
    }

    fn place(&mut self, cat: Category, s: &mut Services) {
        let now = s.now;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        let side = m.turn;
        let before = m.card(side).upper_sum();
        let Some(value) = m.place(cat) else { return };
        let after = m.card(side).upper_sum();
        let over = m.is_over();
        self.score_fx = Some(ScoreFx {
            side,
            cat,
            value,
            at: now,
        });
        if before < UPPER_BONUS_THRESHOLD && after >= UPPER_BONUS_THRESHOLD {
            self.bonus_fx = Some((side, now));
            s.play(Sfx::Bonus);
            if side == Side::Player {
                s.save.profile.stats.upper_bonuses += 1;
                self.say(
                    format!("Left section bonus! +{UPPER_BONUS}"),
                    theme::GOLD,
                    now,
                );
            } else {
                self.say(
                    format!("The bot got the left section bonus (+{UPPER_BONUS})"),
                    theme::BOT,
                    now,
                );
            }
        } else {
            s.play(Sfx::Score);
        }
        self.zero_confirm = None;
        self.bot_queue.clear();
        self.hold_anim = [None; 5];
        for d in &mut self.dice {
            *d = DieAnim::default();
        }
        if over {
            self.game_over_at = Some(now + Duration::from_millis(1_800));
        }
        s.persist();
    }

    fn use_token(&mut self, s: &mut Services) {
        let now = s.now;
        let save = &mut s.save;
        let Some(m) = save.current_match.as_mut() else {
            return;
        };
        let tokens = save.profile.tokens;
        if m.can_use_token(tokens) {
            save.profile.tokens -= 1;
            save.profile.stats.tokens_spent += 1;
            m.use_token(tokens - 1);
            s.play(Sfx::Coins);
            self.say(
                "Token spent: 4th roll unlocked! Press SPACE to roll.",
                theme::GOLD,
                now,
            );
            s.persist();
        } else if m.token_used_this_turn {
            self.nope("You already used an extra roll this turn.", now);
        } else if tokens == 0 {
            self.nope(
                "You have no tokens. Win games to level up and earn some.",
                now,
            );
        } else if m.rolls_left() > 0 || !m.has_rolled() {
            self.nope("Use your normal rolls first; a token gives you a 4th.", now);
        }
    }

    // ---- per-frame ----------------------------------------------------------

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let now = s.now;
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        if let Some(at) = self.closing {
            return if elapsed_ms(at, now) > 600 {
                Nav::menu(s)
            } else {
                Nav::Stay
            };
        }
        if self.game_over_at.is_some_and(|at| now >= at) {
            return match finish_match(s) {
                Some(reward) => Nav::To(Screen::Results(ResultsScreen::new(reward, s))),
                None => Nav::menu(s),
            };
        }
        let wall = s.wall;
        let Some(m) = s.save.current_match.as_mut() else {
            return Nav::menu(s);
        };

        // The 5-minute token wait.
        if let Some(start) = m.wait_started_at {
            if wall >= start + config::wait_token_ms() {
                m.finish_wait();
                s.play(Sfx::Alarm);
                self.say(
                    "Your token is here: 4th roll unlocked! Press SPACE.",
                    theme::GOLD,
                    now,
                );
                s.persist();
            }
            return Nav::Stay;
        }

        // Dice tumbling: faces flip quickly at first, then slow down.
        let mut rng = rand::rng();
        for i in 0..5 {
            let d = &mut self.dice[i];
            if let (Some(start), Some(end)) = (d.tumble_start, d.tumble_end) {
                if now >= end {
                    d.tumble_end = None;
                    d.tumble_start = None;
                    d.shown = m.dice[i];
                    d.landed_at = Some(now);
                } else if d.next_flip.is_none_or(|f| now >= f) {
                    let p = progress(start, now, elapsed_ms(start, end));
                    d.shown = rng.random_range(1..=6);
                    d.next_flip = Some(now + Duration::from_millis((45.0 + 120.0 * p * p) as u64));
                }
            } else if m.has_rolled() {
                d.shown = m.dice[i];
            }
        }
        if self.land_check && !self.tumbling(now) {
            self.land_check = false;
            if is_yahtzee(&m.dice) {
                self.celebrate_at = Some(now);
                if m.turn == Side::Player {
                    s.save.profile.stats.yahtzees += 1;
                }
                s.play(Sfx::Yahtzee);
            }
        }
        let Some(m) = s.save.current_match.as_ref() else {
            return Nav::menu(s);
        };

        // Scores glide towards their real values.
        let k = 1.0 - (-dt * 7.0).exp();
        for side in [Side::Player, Side::Bot] {
            let i = side.index();
            self.upper_disp[i] += (m.card(side).upper_sum() as f32 - self.upper_disp[i]) * k;
            self.total_disp[i] += (m.card(side).total() as f32 - self.total_disp[i]) * k;
        }

        if (m.turn, m.round) != self.last_turn {
            self.last_turn = (m.turn, m.round);
            self.turn_at = now;
            self.bot_cursor = None;
            if m.turn == Side::Player {
                self.cursor = first_open(m, self.cursor);
            }
        }

        if m.turn == Side::Bot && !m.is_over() {
            self.run_bot(s);
        }
        Nav::Stay
    }

    fn run_bot(&mut self, s: &mut Services) {
        let now = s.now;
        if self.animating(now)
            || self.pause.is_some()
            || s.modal.is_some()
            || self.game_over_at.is_some()
        {
            return;
        }
        let Some(m) = s.save.current_match.as_ref() else {
            return;
        };
        if self.bot_queue.is_empty() {
            let step = if m.has_rolled() {
                (self.speed(s, 750), BotStep::Decide)
            } else {
                (self.speed(s, 850), BotStep::Roll)
            };
            self.bot_due = now + Duration::from_millis(step.0);
            self.bot_queue.push_back(step);
        }
        if now < self.bot_due {
            return;
        }
        let Some((_, step)) = self.bot_queue.pop_front() else {
            return;
        };
        match step {
            BotStep::Roll => self.do_roll(s),
            BotStep::Toggle(i) => self.toggle(i, s, false),
            BotStep::Cursor(i) => self.bot_cursor = Some(i),
            BotStep::Place(c) => self.place(c, s),
            BotStep::Decide => match bot::decide(m, s.strategy()) {
                None => {
                    self.bot_queue.push_front((150, BotStep::Decide));
                }
                Some(BotAction::Reroll(held)) => {
                    for i in 0..5 {
                        if held[i] != m.held[i] {
                            self.bot_queue
                                .push_back((self.speed(s, 260), BotStep::Toggle(i)));
                        }
                    }
                    self.bot_queue
                        .push_back((self.speed(s, 500), BotStep::Roll));
                }
                Some(BotAction::Score(c)) => {
                    let from = self.bot_cursor.unwrap_or(0);
                    let target = c.index();
                    let mut i = from;
                    while i != target {
                        i = if target > i { i + 1 } else { i - 1 };
                        self.bot_queue
                            .push_back((self.speed(s, 65), BotStep::Cursor(i)));
                    }
                    if from == target {
                        self.bot_queue
                            .push_back((self.speed(s, 65), BotStep::Cursor(i)));
                    }
                    self.bot_queue
                        .push_back((self.speed(s, 650), BotStep::Place(c)));
                }
            },
        }
        if let Some((delay, _)) = self.bot_queue.front() {
            self.bot_due = now + Duration::from_millis(*delay);
        }
    }

    // ---- input ----------------------------------------------------------------

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let now = s.now;
        let Some(m) = s.save.current_match.as_ref() else {
            return Nav::menu(s);
        };
        // During the token wait, nothing at all is possible.
        if m.wait_started_at.is_some() || self.closing.is_some() || self.game_over_at.is_some() {
            return Nav::Stay;
        }
        if let Some(sel) = self.pause {
            return self.pause_key(sel, k, s);
        }
        if matches!(k.code, KeyCode::Esc) {
            self.pause = Some(0);
            s.play(Sfx::Click);
            return Nav::Stay;
        }
        if matches!(k.code, KeyCode::Char('f' | 'F')) {
            s.save.settings.fast_bot = !s.save.settings.fast_bot;
            let txt = if s.save.settings.fast_bot {
                "Bot speed: fast"
            } else {
                "Bot speed: normal"
            };
            self.say(txt, theme::DIM, now);
            s.dirty = true;
            return Nav::Stay;
        }
        if m.turn != Side::Player {
            return Nav::Stay;
        }
        let busy = self.animating(now);
        match k.code {
            KeyCode::Char(' ' | 'r' | 'R') => {
                if busy {
                } else if m.can_roll() {
                    self.do_roll(s);
                } else if m.has_rolled() && m.rolls_left() > 0 {
                    self.nope("All dice are held. Release one (1-5) to roll it.", now);
                } else if m.can_use_token(s.save.profile.tokens) {
                    self.nope(
                        "No rolls left. Press T to spend a token on a 4th roll.",
                        now,
                    );
                } else if m.wait_token_eligible(s.save.profile.tokens) {
                    self.nope(
                        "No rolls left. Press W to wait 5 minutes for a 4th roll.",
                        now,
                    );
                } else {
                    self.nope("No rolls left: choose a box and press ENTER.", now);
                }
            }
            KeyCode::Char(c @ '1'..='5') => {
                if !m.has_rolled() {
                    self.nope("Roll first (SPACE), then choose dice to hold.", now);
                } else if !self.tumbling(now) {
                    self.toggle(c as usize - '1' as usize, s, true);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(m, -1),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(m, 1),
            KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => self.switch_section(m),
            KeyCode::Enter => {
                if !m.has_rolled() {
                    self.nope("Roll first (SPACE).", now);
                } else if !busy {
                    let cat = Category::from_index(self.cursor);
                    if !m.card(Side::Player).is_open(cat) {
                        self.nope("That box is already filled.", now);
                    } else if m.preview(cat) == 0
                        && self
                            .zero_confirm
                            .is_none_or(|(c, at)| c != cat || elapsed_ms(at, now) > 5_000)
                    {
                        self.zero_confirm = Some((cat, now));
                        self.say(
                            format!(
                                "That puts 0 in \"{}\". Press ENTER again to confirm.",
                                cat.name()
                            ),
                            theme::GOLD,
                            now,
                        );
                        self.shake_at = Some(now);
                    } else {
                        self.place(cat, s);
                    }
                }
            }
            KeyCode::Char('t' | 'T') if !busy => {
                self.use_token(s);
            }
            KeyCode::Char('w' | 'W') => {
                if m.wait_token_eligible(s.save.profile.tokens) && !busy {
                    s.open_modal(ModalKind::WaitToken);
                } else if m.wait_used {
                    self.nope("You already used the 5-minute wait this match.", now);
                } else {
                    self.nope(
                        "The 5-min wait is only offered the turn after you spend your last token.",
                        now,
                    );
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn move_cursor(&mut self, m: &Match, dir: i32) {
        let card = m.card(Side::Player);
        let mut i = self.cursor as i32;
        for _ in 0..13 {
            i = (i + dir).rem_euclid(13);
            if card.scores[i as usize].is_none() {
                self.cursor = i as usize;
                return;
            }
        }
    }

    fn switch_section(&mut self, m: &Match) {
        let card = m.card(Side::Player);
        let (range, row) = if self.cursor < 6 {
            (6..13, self.cursor.min(6))
        } else {
            (0..6, (self.cursor - 6).min(5))
        };
        let start = range.start + row;
        let best = range
            .clone()
            .filter(|&i| card.scores[i].is_none())
            .min_by_key(|&i| (i as i32 - start as i32).abs());
        if let Some(b) = best {
            self.cursor = b;
        }
    }

    fn pause_key(&mut self, sel: usize, k: KeyEvent, s: &mut Services) -> Nav {
        const N: usize = 3;
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.pause = Some((sel + N - 1) % N),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.pause = Some((sel + 1) % N),
            KeyCode::Esc => self.pause = None,
            KeyCode::Enter | KeyCode::Char(' ') => {
                s.play(Sfx::Click);
                match sel {
                    0 => self.pause = None,
                    1 => {
                        self.pause = None;
                        s.persist();
                        self.closing = Some(s.now);
                        self.say("Game saved.", theme::GREEN, s.now);
                    }
                    _ => {
                        s.save.settings.fast_bot = !s.save.settings.fast_bot;
                        s.dirty = true;
                    }
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    // ---- rendering ----------------------------------------------------------------

    fn hold_progress(&self, i: usize, now: Instant, held_now: bool) -> f32 {
        match self.hold_anim[i] {
            Some((at, to_held)) => {
                let p = progress(at, now, HOLD_MS);
                if to_held { p } else { 1.0 - p }
            }
            None => {
                if held_now {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let Some(m) = s.save.current_match.as_ref() else {
            return;
        };
        let t = s.t();
        let (x0, y0) = (c.x as i32, c.y as i32);

        render_status_strip(
            buf,
            c,
            y0,
            s,
            &format!(" YAHTZEE  ·  vs {} bot", m.difficulty.name()),
        );
        self.render_turn_banner(buf, c, m, s);
        self.render_dice(buf, c, m, s);

        // Roll pips, tokens and what extra-roll options exist.
        let ry = y0 + 10;
        let side_color = if m.turn == Side::Player {
            theme::PLAYER
        } else {
            theme::BOT
        };
        let mut x = x0 + 14;
        put(buf, x, ry, "Rolls", fg(theme::DIM));
        x += 6;
        for k in 0..m.max_rolls.max(3) {
            let used = k < m.rolls_used;
            let color = if k >= 3 {
                theme::GOLD
            } else if used {
                side_color
            } else {
                theme::FAINT
            };
            put(buf, x, ry, if used { "●" } else { "○" }, bold(color));
            x += 2;
        }
        if m.turn == Side::Player {
            let tokens = s.save.profile.tokens;
            let tok = format!("Tokens {tokens}");
            put(buf, x + 2, ry, &tok, bold(theme::GOLD));
            let extra = if m.can_use_token(tokens) {
                Some(("T", "4th roll for 1 token"))
            } else if m.wait_token_eligible(tokens) {
                Some(("W", "wait 5 min for a 4th roll (once per match)"))
            } else {
                None
            };
            if let Some((key, what)) = extra {
                let ex = x + 5 + tok.len() as i32;
                let glow = mix(theme::GOLD, theme::TEXT, pulse(t, 1.4));
                put(buf, ex, ry, &format!("[{key}]"), bold(glow));
                put(buf, ex + 4, ry, what, fg(theme::TEXT));
            }
        }

        self.render_message(buf, c, m, s);

        let left = Rect::new(c.x, c.y + 12, 49, 16);
        let right = Rect::new(c.x + 51, c.y + 12, 49, 16);
        self.render_left(buf, left, m, s);
        self.render_right(buf, right, m, s);

        if m.turn == Side::Player {
            hints(
                buf,
                c,
                y0 + 28,
                &[
                    ("Space", "roll"),
                    ("1-5", "hold"),
                    ("↑↓←→", "choose box"),
                    ("Enter", "score"),
                    ("T", "token roll"),
                    ("Esc", "menu"),
                ],
            );
        } else {
            let speed = if s.save.settings.fast_bot {
                "bot speed: fast"
            } else {
                "bot speed: normal"
            };
            hints(buf, c, y0 + 28, &[("F", speed), ("Esc", "menu")]);
        }

        if let Some(sel) = self.pause {
            self.render_pause(buf, c, sel, s);
        }
        if let Some(start) = m.wait_started_at {
            render_wait(buf, c, start, s);
        }
    }

    fn render_turn_banner(&self, buf: &mut Buffer, c: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let y = c.y as i32 + 2;
        let (text, color) = if m.is_over() || self.game_over_at.is_some() {
            ("GAME OVER".to_string(), theme::GOLD)
        } else if m.turn == Side::Player {
            (
                format!("YOUR TURN  ·  round {} of {ROUNDS}", m.round),
                theme::PLAYER,
            )
        } else {
            (
                format!(
                    "{} BOT'S TURN  ·  round {} of {ROUNDS}",
                    m.difficulty.name().to_uppercase(),
                    m.round
                ),
                theme::BOT,
            )
        };
        let slide = 1.0 - ease_out_cubic(progress(self.turn_at, now, 450));
        let dir = if m.turn == Side::Player { -1.0 } else { 1.0 };
        let w = text.chars().count() as i32 + 8;
        let x = c.x as i32 + (c.width as i32 - w) / 2 + (slide * 40.0 * dir) as i32;
        let glow = mix(color, theme::TEXT, 0.25 * pulse(s.t(), 2.0));
        let faded = mix(glow, theme::HEADER_BG, slide);
        put(buf, x, y, &format!("━━  {text}  ━━"), bold(faded));
    }

    fn render_dice(&self, buf: &mut Buffer, c: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let t = s.t();
        let y = c.y as i32 + 4;
        let total = 5 * DIE_W + 4 * DICE_GAP;
        let dx = c.x as i32 + (c.width as i32 - total) / 2;
        let celebrating = self.celebrating(now);
        let closing = self.closing.map(|at| progress(at, now, 520));
        let frame = elapsed_ms(s.start, now) / 60;

        for i in 0..5 {
            let x = dx + i as i32 * (DIE_W + DICE_GAP);
            let d = &self.dice[i];
            let tumbling = d.tumble_end.is_some_and(|e| now < e);
            if let Some(p) = closing {
                let (face, color) = if m.has_rolled() {
                    (m.dice[i], theme::DIE)
                } else {
                    (0, theme::FAINT)
                };
                draw_shrunk(buf, x, y, face, (p * 5.0) as u8 + 1, color);
                continue;
            }
            if !m.has_rolled() && !tumbling {
                let breathe = pulse(t + i as f32 * 0.3, 2.4);
                draw_empty(buf, x, y, mix(theme::FAINT, theme::DIM, breathe * 0.6));
                continue;
            }
            let mut look = DieLook::plain(if tumbling { d.shown } else { m.dice[i] });
            look.accent_progress = self.hold_progress(i, now, m.held[i]);
            let mut dy = 0;
            if tumbling {
                look.single_line = (frame + i as u64).is_multiple_of(2);
                dy = if (frame / 2 + i as u64).is_multiple_of(2) {
                    -1
                } else {
                    0
                };
                look.pip = mix(theme::DIE, theme::DIM, 0.3);
            } else if let Some(at) = d.landed_at {
                let p = progress(at, now, 300);
                if p < 1.0 {
                    look.border = ui::dice::land_color(theme::DIE, p);
                    look.bold_border = true;
                }
            }
            if celebrating {
                look.border = anim::rainbow(t * 1.3 + i as f32 * 0.2);
                look.accent_progress = 0.0;
                look.bold_border = true;
                look.pip = anim::rainbow(t * 1.3 + i as f32 * 0.2 + 0.5);
            }
            draw_die(buf, x, y + dy, look);

            let label_y = y + 5;
            if m.held[i] {
                let p = self.hold_progress(i, now, true);
                put(
                    buf,
                    x + 3,
                    label_y,
                    "HELD ",
                    bold(mix(theme::FAINT, theme::GREEN, p)),
                );
            } else if m.turn == Side::Player {
                put(
                    buf,
                    x + 4,
                    label_y,
                    &format!("[{}]", i + 1),
                    fg(theme::FAINT),
                );
            }
        }

        // Sparkles around the dice for a Yahtzee.
        if celebrating {
            let bucket = (elapsed_ms(s.start, now) / 90) as u32;
            for n in 0..26u32 {
                let hx = hash01(n, bucket / 3);
                let hy = hash01(n + 100, bucket / 3);
                let sx = dx - 4 + (hx * (total + 8) as f32) as i32;
                let sy = y - 1 + (hy * 7.0) as i32;
                let glyph = ["*", "+", "·", "•"][(hash01(n, bucket) * 4.0) as usize % 4];
                put(buf, sx, sy, glyph, bold(anim::rainbow(hx + t)));
            }
        }
    }

    fn render_message(&self, buf: &mut Buffer, c: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let t = s.t();
        let y = c.y as i32 + 11;
        let shake = self.shake_at.map_or(0, |at| {
            let p = progress(at, now, 350);
            if p < 1.0 {
                ((p * 30.0).sin() * 3.0 * (1.0 - p)) as i32
            } else {
                0
            }
        });

        if self.celebrating(now) {
            let txt = "*  Y A H T Z E E !  *";
            let x = c.x as i32 + (c.width as i32 - txt.len() as i32) / 2;
            ui::put_colored(
                buf,
                x,
                y,
                txt,
                |i| anim::rainbow(t * 1.5 - i as f32 * 0.05),
                Modifier::BOLD,
            );
            return;
        }
        if self.tumbling(now) {
            // The original game's rainbow "Rolling again" text.
            let txt = if m.rolls_used <= 1 {
                "Rolling ..."
            } else {
                "Rolling again ..."
            };
            let x = c.x as i32 + (c.width as i32 - txt.len() as i32) / 2;
            let step = (elapsed_ms(s.start, now) / 150) as usize;
            let palette = [
                theme::RED,
                theme::GOLD,
                theme::GREEN,
                theme::PLAYER,
                theme::ACCENT,
                Color::Rgb(255, 110, 200),
            ];
            ui::put_colored(
                buf,
                x,
                y,
                txt,
                |i| palette[(i + 6 - step % 6) % 6],
                Modifier::BOLD,
            );
            return;
        }
        if let Some(msg) = &self.message
            && elapsed_ms(msg.at, now) < 4_500
        {
            let x = c.x as i32 + (c.width as i32 - msg.text.chars().count() as i32) / 2 + shake;
            put(buf, x, y, &msg.text, bold(msg.color));
            return;
        }
        let (text, color) = if self.game_over_at.is_some() {
            ("Game over! Tallying up ...".to_string(), theme::GOLD)
        } else if m.turn == Side::Bot {
            if m.difficulty == crate::game::Difficulty::Hard && s.strategy().is_none() {
                (
                    format!(
                        "The Hard bot is getting ready ... {:.0}%",
                        s.solver_progress() * 100.0
                    ),
                    theme::BOT,
                )
            } else {
                let dots = ".".repeat(1 + (elapsed_ms(s.start, now) / 400 % 3) as usize);
                (
                    format!(
                        "The {} bot is thinking{dots}",
                        m.difficulty.name().to_lowercase()
                    ),
                    theme::BOT,
                )
            }
        } else if !m.has_rolled() {
            (
                "Press SPACE to roll the dice".to_string(),
                mix(theme::TEXT, theme::PLAYER, pulse(t, 1.6)),
            )
        } else if m.rolls_left() > 0 {
            (
                "Hold dice with 1-5, roll again with SPACE, or pick a box and press ENTER"
                    .to_string(),
                theme::DIM,
            )
        } else {
            (
                "Pick a box with the arrow keys and press ENTER".to_string(),
                theme::DIM,
            )
        };
        put_centered(buf, c, y, &text, fg(color));
    }

    fn row_bg(&self, buf: &mut Buffer, cat: Category, px: i32, y: i32, m: &Match, s: &Services) {
        let now = s.now;
        let player_turn =
            m.turn == Side::Player && self.game_over_at.is_none() && self.closing.is_none();
        if player_turn && self.cursor == cat.index() && m.card(Side::Player).is_open(cat) {
            ui::set_bg(buf, px + 1, y, 47, theme::HILITE_BG);
            let bob = if m.has_rolled() {
                (pulse(s.t(), 1.0) * 1.2) as i32
            } else {
                0
            };
            put(buf, px + 1 + bob, y, "▶", bold(theme::GOLD));
        }
        if m.turn == Side::Bot && self.bot_cursor == Some(cat.index()) {
            ui::set_bg(buf, px + 1, y, 47, Color::Rgb(66, 40, 30));
            put(buf, px + 1, y, "▶", bold(theme::BOT));
        }
        if let Some(fx) = &self.score_fx
            && fx.cat == cat
        {
            let p = progress(fx.at, now, SCORE_FX_MS);
            if p < 1.0 {
                let color = if fx.side == Side::Player {
                    theme::PLAYER
                } else {
                    theme::BOT
                };
                let bg = mix(
                    mix(color, Color::Rgb(20, 22, 30), 0.45),
                    Color::Rgb(20, 22, 30),
                    p,
                );
                ui::set_bg(buf, px + 1, y, 47, bg);
            }
        }
    }

    fn render_row(
        &self,
        buf: &mut Buffer,
        cat: Category,
        px: i32,
        y: i32,
        m: &Match,
        s: &Services,
    ) {
        self.row_bg(buf, cat, px, y, m, s);
        let now = s.now;
        let open_for_player = m.card(Side::Player).is_open(cat);
        let name_color = if open_for_player {
            theme::TEXT
        } else {
            theme::DIM
        };
        put(buf, px + 4, y, cat.name(), fg(name_color));

        let show_preview = m.turn == Side::Player
            && m.has_rolled()
            && open_for_player
            && !self.tumbling(now)
            && self.game_over_at.is_none();
        if show_preview {
            let v = m.preview(cat);
            let st = if v > 0 {
                bold(theme::GOLD)
            } else {
                fg(theme::FAINT)
            };
            put_right(buf, px + 27, y, &v.to_string(), st);
        }

        for (side, right) in [(Side::Player, px + 36), (Side::Bot, px + 45)] {
            let color = if side == Side::Player {
                theme::PLAYER
            } else {
                theme::BOT
            };
            match m.card(side).get(cat) {
                Some(v) => {
                    let shown = match &self.score_fx {
                        Some(fx) if fx.side == side && fx.cat == cat => {
                            (fx.value as f32 * ease_out_cubic(progress(fx.at, now, 500))).round()
                                as u32
                        }
                        _ => v,
                    };
                    let st = if v == 0 {
                        fg(theme::DIM)
                    } else {
                        fg(mix(color, theme::TEXT, 0.35))
                    };
                    put_right(buf, right, y, &shown.to_string(), st);
                }
                None => put_right(buf, right, y, "·", fg(theme::FAINT)),
            }
        }
    }

    fn column_headers(&self, buf: &mut Buffer, px: i32, y: i32) {
        put(buf, px + 4, y, "Box", fg(theme::DIM));
        put_right(buf, px + 27, y, "Roll", fg(theme::DIM));
        put_right(buf, px + 36, y, "You", bold(theme::PLAYER));
        put_right(buf, px + 45, y, "Bot", bold(theme::BOT));
    }

    /// The rule of the box under the cursor, shown under its section.
    fn render_rule(&self, buf: &mut Buffer, px: i32, y: i32, upper: bool, m: &Match) {
        if m.turn == Side::Player && (self.cursor < 6) == upper && self.game_over_at.is_none() {
            let cat = Category::from_index(self.cursor);
            put(
                buf,
                px + 4,
                y,
                &format!("{}: {}", cat.name(), cat.rule()),
                fg(theme::DIM),
            );
        }
    }

    fn render_left(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let t = s.t();
        ui::panel(
            buf,
            r,
            theme::PANEL,
            Some(("LEFT SECTION", theme::TEXT)),
            None,
        );
        let (px, py) = (r.x as i32, r.y as i32);
        self.column_headers(buf, px, py + 1);
        for i in 0..6 {
            self.render_row(buf, Category::from_index(i), px, py + 2 + i as i32, m, s);
        }
        put(buf, px + 2, py + 8, &"─".repeat(45), fg(theme::FAINT));
        put(buf, px + 4, py + 9, "Sum", fg(theme::TEXT));
        put(
            buf,
            px + 4,
            py + 10,
            &format!("Bonus ({UPPER_BONUS_THRESHOLD}+)"),
            fg(theme::TEXT),
        );
        for (side, right) in [(Side::Player, px + 36), (Side::Bot, px + 45)] {
            let card = m.card(side);
            let color = if side == Side::Player {
                theme::PLAYER
            } else {
                theme::BOT
            };
            put_right(
                buf,
                right,
                py + 9,
                &format!("{:.0}", self.upper_disp[side.index()]),
                bold(color),
            );
            let (txt, st) = if card.bonus() > 0 {
                (UPPER_BONUS.to_string(), bold(theme::GOLD))
            } else if card.scores[..6].iter().all(Option::is_some) || !bonus_still_possible(card) {
                ("0".to_string(), fg(theme::DIM))
            } else {
                ("·".to_string(), fg(theme::FAINT))
            };
            put_right(buf, right, py + 10, &txt, st);
        }

        // The two progress bars towards the 63-point bonus.
        for (row, side) in [(12, Side::Player), (13, Side::Bot)] {
            let y = py + row;
            let card = m.card(side);
            let color = if side == Side::Player {
                theme::PLAYER
            } else {
                theme::BOT
            };
            let label = if side == Side::Player { "You" } else { "Bot" };
            put(buf, px + 3, y, label, bold(color));
            let disp = self.upper_disp[side.index()];
            let frac = disp / UPPER_BONUS_THRESHOLD as f32;
            let bar_w = 24u16;
            let bx = px + 8;
            if card.bonus() > 0 {
                let flash = self
                    .bonus_fx
                    .as_ref()
                    .filter(|(sd, _)| *sd == side)
                    .map(|(_, at)| progress(*at, now, 1_600));
                for i in 0..bar_w as i32 {
                    let glint =
                        (1.0 - ((i as f32 - ((t * 14.0) % 40.0 - 8.0)).abs() / 3.0)).max(0.0);
                    let mut col = mix(theme::GOLD, Color::Rgb(255, 250, 220), glint);
                    if let Some(p) = flash.filter(|p| *p < 1.0) {
                        col = mix(anim::rainbow(t * 2.0 + i as f32 * 0.04), col, p);
                    }
                    put(buf, bx + i, y, "█", fg(col));
                }
                put(
                    buf,
                    bx + bar_w as i32 + 2,
                    y,
                    &format!("{}/{UPPER_BONUS_THRESHOLD}", card.upper_sum()),
                    bold(theme::GOLD),
                );
                put(buf, bx + bar_w as i32 + 9, y, "✓ +35", bold(theme::GOLD));
            } else {
                ui::bar(
                    buf,
                    bx,
                    y,
                    bar_w,
                    frac,
                    mix(color, theme::TRACK, 0.55),
                    color,
                );
                put(
                    buf,
                    bx + bar_w as i32 + 2,
                    y,
                    &format!("{:.0}/{UPPER_BONUS_THRESHOLD}", disp),
                    fg(theme::TEXT),
                );
                // How you're doing vs. "three of each" (the pace that hits 63).
                let par: i32 = (0..6)
                    .filter(|&i| card.scores[i].is_some())
                    .map(|i| 3 * (i as i32 + 1))
                    .sum();
                if par > 0 {
                    let diff = card.upper_sum() as i32 - par;
                    let (txt, col) = if diff >= 0 {
                        (format!("+{diff}"), theme::GREEN)
                    } else {
                        (diff.to_string(), theme::RED)
                    };
                    put(buf, bx + bar_w as i32 + 9, y, &format!("({txt})"), fg(col));
                }
            }
        }
        self.render_rule(buf, px, py + 14, true, m);
    }

    fn render_right(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        ui::panel(
            buf,
            r,
            theme::PANEL,
            Some(("RIGHT SECTION", theme::TEXT)),
            None,
        );
        let (px, py) = (r.x as i32, r.y as i32);
        self.column_headers(buf, px, py + 1);
        for i in 6..13 {
            self.render_row(
                buf,
                Category::from_index(i),
                px,
                py + 2 + (i - 6) as i32,
                m,
                s,
            );
        }
        put(buf, px + 2, py + 9, &"─".repeat(45), fg(theme::FAINT));
        put(buf, px + 4, py + 10, "Right section", fg(theme::TEXT));
        put(
            buf,
            px + 4,
            py + 11,
            "Left section + bonus",
            fg(theme::TEXT),
        );
        put(buf, px + 2, py + 12, &"─".repeat(45), fg(theme::FAINT));
        put(buf, px + 4, py + 13, "TOTAL", bold(theme::GOLD));
        let totals = m.totals();
        for (side, right) in [(Side::Player, px + 36), (Side::Bot, px + 45)] {
            let card = m.card(side);
            let color = if side == Side::Player {
                theme::PLAYER
            } else {
                theme::BOT
            };
            put_right(
                buf,
                right,
                py + 10,
                &card.lower_sum().to_string(),
                fg(theme::TEXT),
            );
            put_right(
                buf,
                right,
                py + 11,
                &(card.upper_sum() + card.bonus()).to_string(),
                fg(theme::TEXT),
            );
            let leading = totals[side.index()] > totals[side.other().index()];
            let st = if leading {
                bold(color).add_modifier(Modifier::UNDERLINED)
            } else {
                bold(color)
            };
            put_right(
                buf,
                right,
                py + 13,
                &format!("{:.0}", self.total_disp[side.index()]),
                st,
            );
        }
        self.render_rule(buf, px, py + 14, false, m);
    }

    fn render_pause(&self, buf: &mut Buffer, c: Rect, sel: usize, s: &Services) {
        let r = ui::centered(c, 42, 9);
        ui::panel(
            buf,
            r,
            theme::GOLD,
            Some(("PAUSED", theme::GOLD)),
            Some(theme::MODAL_BG),
        );
        let speed = if s.save.settings.fast_bot {
            "Bot speed: fast"
        } else {
            "Bot speed: normal"
        };
        let items = ["Resume", "Save & exit to main menu", speed];
        for (i, it) in items.iter().enumerate() {
            let y = r.y as i32 + 2 + i as i32;
            if i == sel {
                ui::set_bg(buf, r.x as i32 + 2, y, r.width as i32 - 4, theme::HILITE_BG);
                put(
                    buf,
                    r.x as i32 + 3,
                    y,
                    "▶",
                    bold(theme::GOLD).bg(theme::HILITE_BG),
                );
                put(
                    buf,
                    r.x as i32 + 6,
                    y,
                    it,
                    bold(theme::TEXT).bg(theme::HILITE_BG),
                );
            } else {
                put(buf, r.x as i32 + 6, y, it, fg(theme::DIM));
            }
        }
        put_centered(
            buf,
            r,
            r.bottom() as i32 - 2,
            "Your game is saved automatically",
            fg(theme::FAINT),
        );
    }
}

fn bonus_still_possible(card: &crate::scoring::Scorecard) -> bool {
    let max_rest: u32 = (0..6)
        .filter(|&i| card.scores[i].is_none())
        .map(|i| 5 * (i as u32 + 1))
        .sum();
    card.upper_sum() + max_rest >= UPPER_BONUS_THRESHOLD
}

/// Full block while waiting 5 minutes for a token.
fn render_wait(buf: &mut Buffer, c: Rect, start: u64, s: &Services) {
    let total = config::wait_token_ms();
    let elapsed = s.wall.saturating_sub(start).min(total);
    let r = ui::centered(c, 66, 15);
    ui::panel(
        buf,
        r,
        theme::GOLD,
        Some(("WAITING FOR YOUR TOKEN", theme::GOLD)),
        Some(theme::MODAL_BG),
    );
    let t = s.t();
    let clock = ui::fmt_mmss(total - elapsed);
    let w = bigtext::width(&clock);
    let x = r.x as i32 + (r.width as i32 - w) / 2;
    bigtext::draw(buf, x, r.y as i32 + 2, &clock, |col, row| {
        mix(
            theme::GOLD,
            theme::BOT,
            0.5 + 0.5 * ((t * 2.0 + col as f32 * 0.2 + row as f32 * 0.3).sin()),
        )
    });
    // A little hourglass whose sand shifts as time passes.
    let frac = elapsed as f32 / total as f32;
    let hx = r.x as i32 + 6;
    let hy = r.y as i32 + 2;
    let top = ((1.0 - frac) * 2.0).ceil() as usize;
    let bot = (frac * 2.0).ceil() as usize;
    let sand = |filled: bool| {
        if filled {
            bold(theme::GOLD)
        } else {
            fg(theme::FAINT)
        }
    };
    put(buf, hx, hy, "▁▁▁▁▁", fg(theme::DIM));
    put(buf, hx, hy + 1, "╲███╱", sand(top >= 2));
    put(buf, hx, hy + 2, " ╲█╱ ", sand(top >= 1));
    put(
        buf,
        hx,
        hy + 3,
        " ╱·╲ ",
        sand((elapsed / 500).is_multiple_of(2) && frac < 1.0),
    );
    put(buf, hx, hy + 4, "╱███╲", sand(bot >= 1));
    put(buf, hx, hy + 5, "▔▔▔▔▔", fg(theme::DIM));
    ui::bar(
        buf,
        r.x as i32 + 4,
        r.y as i32 + 8,
        r.width - 8,
        frac,
        theme::BOT,
        theme::GOLD,
    );
    put_centered(
        buf,
        r,
        r.y as i32 + 10,
        "Rest your eyes for a moment. Nothing else is possible",
        fg(theme::TEXT),
    );
    put_centered(
        buf,
        r,
        r.y as i32 + 11,
        "until the token arrives, and closing the game won't skip it.",
        fg(theme::TEXT),
    );
    put_centered(
        buf,
        r,
        r.y as i32 + 13,
        &format!("{} of 5 min waited", ui::fmt_min_floor(elapsed)),
        fg(theme::DIM),
    );
}
