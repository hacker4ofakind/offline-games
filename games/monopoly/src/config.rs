//! Every tunable number in the game lives here.

use crate::game::{BotKind, Style};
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
/// The premium Medium and Hard charge, as a fraction of face value, for
/// property sold to a player who may not buy from the bank yet.
pub const LOCKOUT_SQUEEZE: f64 = 0.25;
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
/// Houses turning into a hotel (or back, when it's sold), frame by frame.
pub const HOTEL_ANIM_MS: u64 = 1000;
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

/// Personalities by seat: Amber, Jade, Rose.
pub const BOT_STYLES: [Style; 3] = [Style::Builder, Style::Trader, Style::Hoarder];

/// How a personality bends a bot's play. Every bot type applies what fits it.
pub struct Personality {
    /// Multiplies Medium's and Hard's cash reserve.
    pub reserve: f64,
    /// Multiplies the most it bids in an auction.
    pub auction: f64,
    /// Multiplies the turns between trade proposals to the same player.
    pub trade_cooldown: f64,
    /// Multiplies the margin it asks above break-even when haggling.
    pub haggle_margin: f64,
    /// Extra it charges for what it hands over, as a fraction of face value.
    pub sell_premium: f64,
    /// Fraction of the deal's face value it lets go on a first offer.
    pub first_offer_slack: f64,
    /// Multiplies the small difference it lets go once haggling.
    pub haggle_slack: f64,
    /// Also offers to buy pieces of sets it has a foot in, not just the last
    /// piece of a set.
    pub foothold_trades: bool,
    /// Medium builds up to this level (5 = hotel) with its normal reserve.
    pub medium_houses: u8,
    /// Medium mortgages loose land to pay for houses.
    pub mortgage_to_build: bool,
    /// Easy starts building from this turn.
    pub easy_build_from: u32,
    /// Cash Easy keeps when buying and bidding.
    pub easy_reserve: i64,
    /// Cash Easy keeps when building.
    pub easy_build_spare: i64,
    /// Easy builds every time it can, instead of when it feels like it.
    pub easy_always_builds: bool,
    /// Easy's chance per turn of proposing a trade.
    pub easy_trade_chance: f64,
}

pub fn personality(s: Style) -> Personality {
    let balanced = Personality {
        reserve: 1.0,
        auction: 1.0,
        trade_cooldown: 1.0,
        haggle_margin: 1.0,
        sell_premium: 0.0,
        first_offer_slack: 0.0,
        haggle_slack: 1.0,
        foothold_trades: false,
        medium_houses: MEDIUM_HOUSE_TARGET,
        mortgage_to_build: false,
        easy_build_from: EASY_BUILD_FROM_TURN,
        easy_reserve: EASY_RESERVE,
        easy_build_spare: EASY_BUILD_SPARE,
        easy_always_builds: false,
        easy_trade_chance: EASY_TRADE_CHANCE,
    };
    match s {
        Style::Balanced => balanced,
        Style::Builder => Personality {
            reserve: 0.5,
            auction: 1.1,
            medium_houses: 5,
            mortgage_to_build: true,
            easy_build_from: 0,
            easy_build_spare: 0,
            easy_always_builds: true,
            ..balanced
        },
        Style::Trader => Personality {
            trade_cooldown: 0.5,
            haggle_margin: 0.6,
            first_offer_slack: 0.1,
            haggle_slack: 1.5,
            foothold_trades: true,
            easy_build_from: 12,
            easy_build_spare: 150,
            easy_trade_chance: 0.25,
            ..balanced
        },
        Style::Hoarder => Personality {
            reserve: 2.0,
            auction: 0.85,
            trade_cooldown: 1.25,
            haggle_margin: 1.3,
            sell_premium: 0.2,
            haggle_slack: 0.0,
            easy_reserve: 200,
            easy_build_spare: 500,
            ..balanced
        },
    }
}

/// A bot only speaks up about small things (rent, jail, auctions) when it
/// hasn't said anything for this many rounds.
pub const REMARK_GAP_ROUNDS: u32 = 3;
/// Rent at or above this is worth a remark from payer or owner.
pub const REMARK_RENT: i64 = 150;

// ---- Grudges ------------------------------------------------------------------------
// Foul play (mostly using tokens to dodge the bots) earns grudge points. Some
// count against you with one bot, some with all three ("infamy"). A bot's
// mood is its own points plus the infamy. Points last for the match.

/// Moods by points: Wary, Hostile, Nemesis.
pub const GRUDGE_WARY: u32 = 10;
pub const GRUDGE_HOSTILE: u32 = 25;
pub const GRUDGE_NEMESIS: u32 = 45;
/// Infamy at which every bot is at least Hostile.
pub const GRUDGE_HATED: u32 = 30;
/// Skipping rent owed to a bot, from this much: the base points, plus one
/// for every `GRUDGE_RENT_STEP` above it.
pub const GRUDGE_RENT_FROM: i64 = 500;
pub const GRUDGE_RENT_BASE: u32 = 4;
pub const GRUDGE_RENT_STEP: i64 = 125;
/// Skipping a card payment owed to a bot ("pay each player"), per bot.
pub const GRUDGE_CARD_SKIP: u32 = 2;
/// A token re-roll that lands on an unowned dark blue (every bot) ...
pub const GRUDGE_REROLL_DARK_BLUE: u32 = 4;
/// ... or on the last piece of a bot's set: to that bot, and to the rest.
pub const GRUDGE_REROLL_BLOCK: u32 = 8;
pub const GRUDGE_REROLL_BLOCK_OTHERS: u32 = 1;
/// Turning down a bot's offer that Monte Carlo says is good for you.
pub const GRUDGE_DECLINE_GOOD: u32 = 5;
/// How much it must raise your chance of winning to count as good.
pub const GRUDGE_GOOD_TRADE_EDGE: f64 = HARD_TRADE_EDGE;
/// Turning down this many offers in a row from one bot ...
pub const GRUDGE_REJECT_STREAK: u8 = 3;
/// ... costs this much with it.
pub const GRUDGE_REJECT_STREAK_POINTS: u32 = 6;
/// Paid advice, with every bot.
pub const GRUDGE_ADVISOR: u32 = 3;
pub const GRUDGE_ODDS: u32 = 1;
pub const GRUDGE_HINT: u32 = 1;
pub const GRUDGE_HEAD_START: u32 = 3;
/// A Forced Trade, with the bot it was forced on.
pub const GRUDGE_FORCED_TRADE: u32 = 15;
/// While a Trader is at least Wary, this share of the points it gets also
/// goes to infamy: it tells the others.
pub const GRUDGE_GOSSIP: f64 = 0.5;
/// A Trader that is Wary charges you this share of the face value it hands
/// over on top, and haggles this much harder.
pub const GRUDGE_TRADER_PREMIUM: f64 = 0.25;
pub const GRUDGE_TRADER_MARGIN: f64 = 1.5;
/// Auction limits, as a multiple of the price, while you're still bidding:
/// a Hostile Builder, a Nemesis Hoarder.
pub const GRUDGE_BUILDER_DENY: f64 = 1.3;
pub const GRUDGE_HOARDER_DENY: f64 = 1.5;
/// A Nemesis Trader gives the bot it sets up this share of the price.
pub const GRUDGE_KINGMAKER_GIFT: f64 = 0.25;
/// When you're hated, bots let this share of a deal's face value go when
/// trading with each other.
pub const GRUDGE_GANG_UP_SLACK: f64 = 0.1;
/// A Nemesis Builder keeps this share of its usual cash reserve.
pub const GRUDGE_SPITE_RESERVE: f64 = 0.6;

// ---- Paid advice ---------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdviceKind {
    /// The landing odds, for one turn.
    Odds,
    /// How close one trade offer is.
    Hint,
    /// What Hard would do, for one decision.
    Advisor,
}

impl AdviceKind {
    pub fn name(self) -> &'static str {
        match self {
            AdviceKind::Odds => "Landing odds",
            AdviceKind::Hint => "Trade hint",
            AdviceKind::Advisor => "Advisor",
        }
    }

    /// Paid when you use it.
    pub fn tokens(self) -> u64 {
        match self {
            AdviceKind::Odds | AdviceKind::Hint => 2,
            AdviceKind::Advisor => 3,
        }
    }

    /// Taken from your XP if you win, by difficulty.
    pub fn xp(self, d: Difficulty) -> u64 {
        let by_difficulty = match self {
            AdviceKind::Odds => [3, 6, 12, 20],
            AdviceKind::Hint => [5, 9, 18, 30],
            AdviceKind::Advisor => [10, 20, 35, 60],
        };
        by_difficulty[d.index()]
    }
}

/// Tokens a lost match costs per piece of advice used in it.
pub const ADVICE_LOSS_TOKENS: u64 = 1;
/// How long a first press waits for the second one that confirms the price.
pub const ADVICE_CONFIRM_MS: u64 = 4_000;
/// A counter this near your offer reads as "close": a fraction of the deal's
/// face value, with a floor for small deals.
pub const ADVICE_HINT_CLOSE: f64 = 0.15;
pub const ADVICE_HINT_CLOSE_MIN: f64 = 60.0;

// ---- Daily challenge -----------------------------------------------------------------
pub struct DailyConfig {
    pub rounds: u32,
    pub attempts: u8,
    /// Score tokens: the base, one more or less per `tokens_step` your peak
    /// net worth beats or trails the bots' average peak, up to the max.
    pub base_tokens: u64,
    pub tokens_step: i64,
    pub max_score_tokens: u64,
    /// +1 per day in a row, up to this.
    pub max_streak_bonus: u64,
    pub deep_pockets_cash: i64,
    pub head_start_props: usize,
    pub crisis_houses: u8,
    pub crisis_hotels: u8,
    pub shoestring_cash: i64,
    pub jackpot_pot: i64,
    pub empire_cash: i64,
}

pub const DAILY: DailyConfig = DailyConfig {
    rounds: 20,
    attempts: 3,
    base_tokens: 2,
    tokens_step: 500,
    max_score_tokens: 10,
    max_streak_bonus: 7,
    deep_pockets_cash: 3_000,
    head_start_props: 3,
    crisis_houses: 12,
    crisis_hotels: 4,
    shoestring_cash: 800,
    jackpot_pot: 1_500,
    empire_cash: 500,
};

// ---- Badges --------------------------------------------------------------------------
pub fn badge_tokens(b: crate::badges::Badge) -> u64 {
    use crate::badges::Badge::*;
    match b {
        Rookie => 3,
        Contender => 7,
        Elite => 15,
        Unreal => 30,
        Speedrun => 10,
        Blitz => 30,
        Landslide => 10,
        WireToWire => 10,
        Comeback => 15,
        LoneWolf => 10,
        Unassisted => 15,
        SoloWipe => 20,
        Tycoon => 15,
        Hotelier => 10,
        Logistician => 3,
        Jackpot => 5,
        Antisocial => 5,
        Veteran1 => 5,
        Veteran2 => 15,
        Veteran3 => 35,
        Landlord1 | Developer1 => 3,
        Landlord2 | Developer2 => 10,
        Landlord3 | Developer3 => 20,
        Regular1 => 3,
        Regular2 => 10,
        Regular3 => 20,
        Champion1 => 5,
        Champion2 => 15,
        Champion3 => 30,
    }
}

pub const BADGE_SPEEDRUN_ROUNDS: u32 = 40;
pub const BADGE_BLITZ_ROUNDS: u32 = 25;
pub const BADGE_LANDSLIDE_MARGIN: i64 = 3_000;
/// Your turns in a row spent behind before a win counts as a comeback.
pub const BADGE_COMEBACK_ROUNDS: u32 = 20;
pub const BADGE_TYCOON_SETS: usize = 4;
pub const BADGE_HOTELIER_SETS: usize = 2;
pub const BADGE_JACKPOT: i64 = 750;
pub const BADGE_ANTISOCIAL_REJECTS: u32 = 5;
/// Career tiers: wins, rent collected, houses and hotels built.
pub const BADGE_VETERAN: [i64; 3] = [10, 50, 100];
pub const BADGE_LANDLORD: [i64; 3] = [10_000, 50_000, 200_000];
pub const BADGE_DEVELOPER: [i64; 3] = [50, 250, 1_000];
/// Daily challenges completed, and won.
pub const BADGE_REGULAR: [i64; 3] = [5, 25, 100];
pub const BADGE_CHAMPION: [i64; 3] = [1, 10, 50];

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
