//! Every tunable number in the game lives here.

use crate::game::BotKind;
use crate::match_state::Difficulty;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Debug builds only: set `MONOPOLY_FAST_TIMERS=1` to make every timer run
/// 60x faster (minutes become seconds). Release builds ignore it, so it can't
/// be used to skip breaks.
static FAST_TIMERS: LazyLock<bool> = LazyLock::new(|| {
    cfg!(debug_assertions) && std::env::var("MONOPOLY_FAST_TIMERS").is_ok_and(|v| v == "1")
});

const fn minutes(n: u64) -> u64 {
    n * 60 * 1000
}

fn scaled(ms: u64) -> u64 {
    if *FAST_TIMERS {
        (ms / 60).max(1000)
    } else {
        ms
    }
}

// ---- Terminal ---------------------------------------------------------------
pub const MIN_WIDTH: u16 = 160;
pub const MIN_HEIGHT: u16 = 45;

// ---- Pomodoro (shared with the other offline games) ---------------------------
pub fn play_session_ms() -> u64 {
    scaled(minutes(40))
}
pub fn break_ms() -> u64 {
    scaled(minutes(20))
}
/// Being away at least this long counts as having taken the break already.
pub fn absence_reset_ms() -> u64 {
    scaled(minutes(15))
}

// ---- Tokens & shop ------------------------------------------------------------
pub fn wait_token_ms() -> u64 {
    scaled(minutes(5))
}
pub fn double_xp_ms() -> u64 {
    scaled(minutes(20))
}
pub fn extra_time_ms() -> u64 {
    scaled(minutes(10))
}
pub const STARTING_TOKENS: u64 = 0;
pub const DOUBLE_XP_COST: u64 = 30;
pub const EXTRA_TIME_COST: u64 = 100;
pub const HEAD_START_COST: u64 = 25;
pub const HEAD_START_CASH: i64 = 300;
pub const FORCED_TRADE_COST: u64 = 150;
/// A forced trade may give you at most this much face value per unit you give.
pub const FORCED_TRADE_MAX_RATIO: f64 = 1.5;
/// Face value of a Get Out of Jail Free card in trades.
pub const JAIL_CARD_FACE_VALUE: i64 = 50;

/// A piece skin: (symbol, name, colour, cost in tokens).
pub type Skin = (&'static str, &'static str, (u8, u8, u8), u64);

/// Piece skins, cheap to fancy. The colours are kept clear of the bots'
/// amber, jade and rose.
pub const SKINS: &[Skin] = &[
    ("♦", "Violet Diamond", (176, 140, 255), 20),
    ("☂", "Lime Umbrella", (176, 232, 72), 35),
    ("♜", "Steel Rook", (200, 210, 230), 50),
    ("♞", "Silver Knight", (236, 238, 248), 75),
    ("★", "Gold Star", (255, 218, 80), 110),
    ("♛", "Royal Crown", (255, 96, 96), 160),
];

// ---- Rules ----------------------------------------------------------------------
pub const STARTING_CASH: i64 = 1500;
pub const GO_SALARY: i64 = 200;
/// Total paid for landing exactly on GO with the house rule on.
pub const GO_LANDING_SALARY: i64 = 400;
pub const INCOME_TAX: u32 = 200;
pub const LUXURY_TAX: u32 = 100;
pub const JAIL_FINE: i64 = 50;
pub const MAX_JAIL_ATTEMPTS: u8 = 3;
pub const BANK_HOUSES: u8 = 32;
pub const BANK_HOTELS: u8 = 12;
/// Lifting a mortgage costs the mortgage value plus this percentage.
pub const MORTGAGE_INTEREST_PCT: i64 = 10;
/// How many counter-offers a trade may go through, back and forth.
pub const MAX_TRADE_DEPTH: u8 = 8;
/// Bots propose at most this many trades in one turn.
pub const BOT_TRADES_PER_TURN: u8 = 1;
/// And at most this many in each auction or debt (offers to raise cash).
pub const BOT_CRISIS_TRADES: u8 = 2;

// ---- Leverage in trades -----------------------------------------------------------
// Indexed [0] = owes money it can still raise, [1] = can't raise it even by
// selling everything to the bank.
/// What a dollar is worth to a bot in debt (it gives way a little for cash).
pub const DEBT_CASH_WEIGHT: [f64; 2] = [1.3, 1.8];
/// How far below a fair price a bot in debt offers its property, as a
/// fraction of face value.
pub const DEBT_OFFER_DISCOUNT: [f64; 2] = [0.1, 0.2];
/// The discount Medium and Hard demand, as a fraction of the face value of
/// what a player in debt hands over (they know you need the money).
pub const DEBT_SQUEEZE: [f64; 2] = [0.2, 0.35];
/// Safety cap on build/sell/mortgage actions a bot may take in one turn.
pub const BOT_MANAGE_CAP: u32 = 40;

// ---- XP & levels ------------------------------------------------------------------
/// XP for bankrupting a bot (it goes bankrupt owing you), by its type.
pub fn bankrupt_xp(kind: BotKind) -> u64 {
    match kind {
        BotKind::Easy => 40,
        BotKind::Medium => 80,
        BotKind::Hard => 160,
    }
}

pub fn win_base_xp(d: Difficulty) -> u64 {
    match d {
        Difficulty::Easy => 150,
        Difficulty::Medium => 300,
        Difficulty::Hard => 600,
        Difficulty::ExtraHard => 1000,
    }
}

/// XP for each full 100 of margin.
pub fn margin_xp_per_100(d: Difficulty) -> u64 {
    match d {
        Difficulty::Easy => 5,
        Difficulty::Medium => 10,
        Difficulty::Hard => 20,
        Difficulty::ExtraHard => 35,
    }
}

pub const SPEED_BONUS_ROUNDS: u64 = 100;
pub fn speed_bonus_mult(d: Difficulty) -> u64 {
    match d {
        Difficulty::Easy => 1,
        Difficulty::Medium => 2,
        Difficulty::Hard => 3,
        Difficulty::ExtraHard => 4,
    }
}

/// (margin, margin XP, speed XP, base XP) for a win.
pub fn win_xp(d: Difficulty, my_net_worth: i64, bot_peaks: &[i64], rounds: u32) -> (i64, u64, u64, u64) {
    let mean = if bot_peaks.is_empty() {
        0.0
    } else {
        bot_peaks.iter().sum::<i64>() as f64 / bot_peaks.len() as f64
    };
    let margin = (my_net_worth as f64 - mean).max(0.0).floor() as i64;
    let margin_xp = (margin as u64 / 100) * margin_xp_per_100(d);
    let speed_xp = SPEED_BONUS_ROUNDS.saturating_sub(rounds as u64) * speed_bonus_mult(d);
    (margin, margin_xp, speed_xp, win_base_xp(d))
}

/// XP needed to go from `level` to `level + 1`.
pub fn xp_to_next(level: u32) -> u64 {
    (100.0 * (level.max(1) as f64).powf(1.4)).round() as u64
}

/// Tokens awarded for reaching `level`.
pub fn tokens_for_reaching(level: u32) -> u64 {
    5 + 2 * level as u64
}

// ---- Animation (ms at Normal speed) ------------------------------------------------
pub const DICE_TUMBLE_MS: u64 = 700;
pub const HOP_MS: u64 = 120;
pub const CARD_FLIP_MS: u64 = 520;
pub const CARD_READ_MS: u64 = 2600;
pub const BEAT_MS: u64 = 260;
pub const SET_SWEEP_MS: u64 = 1400;
pub const BUILD_POP_MS: u64 = 600;
pub const BANKRUPT_FADE_MS: u64 = 1200;
pub const GO_FLASH_MS: u64 = 700;
/// A piece flying across the board to jail.
pub const JAIL_FLIGHT_MS: u64 = 1_400;
pub const ROLLOFF_ROUND_MS: u64 = 1600;
/// Delay before each bot action at Normal speed.
pub const BOT_THINK_MS: u64 = 650;
/// Bot speed multipliers for animations and delays.
pub const FAST_FACTOR: f32 = 0.4;

// ---- Bots ----------------------------------------------------------------------------
pub const EASY_RANDOM_CHOICE: f64 = 0.25;
pub const EASY_RESERVE: i64 = 40;
/// Easy only starts building from this round on, and only with spare cash.
pub const EASY_BUILD_FROM_TURN: u32 = 40;
pub const EASY_BUILD_SPARE: i64 = 350;
pub const EASY_TRADE_CHANCE: f64 = 0.03;

pub const MEDIUM_BASE_RESERVE: i64 = 150;
pub const MEDIUM_MAX_RESERVE: i64 = 500;
pub const MEDIUM_HOUSE_TARGET: u8 = 3;
/// Medium builds past 3 houses only with this much spare cash.
pub const MEDIUM_RICH: i64 = 1000;
/// Turns between Medium trade proposals to the same player.
pub const MEDIUM_TRADE_COOLDOWN: u32 = 12;

/// Monte Carlo rollouts per evaluation (each runs every variant with the same
/// dice, so differences come from the deal, not luck).
pub const HARD_ROLLOUTS: usize = 256;
/// How many player-turns each rollout simulates before scoring by net worth.
pub const ROLLOUT_TURNS: u32 = 120;
/// Acceptable chance of not being able to pay next turn's rent.
pub const HARD_RISK: f64 = 0.08;
pub const HARD_MIN_RESERVE: i64 = 60;
/// A deal must raise the Hard bot's win chance by this much.
pub const HARD_TRADE_EDGE: f64 = 0.01;
pub const HARD_TRADE_COOLDOWN: u32 = 8;
/// Bank houses at or below this count trigger the housing-shortage strategy.
pub const HARD_SHORTAGE_HOUSES: u8 = 14;
/// Unowned properties above this count = early game (leave jail quickly).
pub const HARD_EARLY_UNOWNED: usize = 7;

/// Wall-clock time in milliseconds since the Unix epoch. Everything that must
/// survive a restart is stored in this unit.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_curve_matches_design() {
        assert_eq!(xp_to_next(1), 100);
        assert_eq!(xp_to_next(2), 264);
        assert_eq!(xp_to_next(5), 952);
        assert_eq!(xp_to_next(10), 2512);
        assert!((1..100).all(|l| xp_to_next(l + 1) > xp_to_next(l)));
        assert_eq!(tokens_for_reaching(2), 9);
        assert_eq!(tokens_for_reaching(10), 25);
    }

    #[test]
    fn win_xp_math() {
        // Margin 2,450 over the mean of the bots' peaks, 40 rounds, Hard.
        let (margin, mxp, sxp, base) = win_xp(Difficulty::Hard, 5000, &[2000, 3000, 2650], 40);
        assert_eq!(margin, 2450);
        assert_eq!(mxp, 24 * 20);
        assert_eq!(sxp, 60 * 3);
        assert_eq!(base, 600);
        // Margin never goes below 0, and slow games get no speed bonus.
        let (margin, mxp, sxp, _) = win_xp(Difficulty::Easy, 100, &[4000, 4000, 4000], 150);
        assert_eq!((margin, mxp, sxp), (0, 0, 0));
        let (_, mxp, sxp, base) = win_xp(Difficulty::ExtraHard, 1099, &[0, 0, 0], 99);
        assert_eq!((mxp, sxp, base), (10 * 35, 4, 1000));
        assert_eq!(bankrupt_xp(BotKind::Easy), 40);
        assert_eq!(bankrupt_xp(BotKind::Medium), 80);
        assert_eq!(bankrupt_xp(BotKind::Hard), 160);
    }
}
