# CLAUDE.md

Terminal Monopoly, you against three bots. It's the fullest of the games and the reference for a new one. The shell around it (frame loop, dialogs, toasts, saves, pomodoro, XP) is `crates/arcade`; commands are in the root `CONTRIBUTING.md`.

- The dev profile uses `opt-level = 2` because Monte Carlo rollouts are too slow unoptimised.
- The walkthrough (`src/app/snapshots.rs`) runs in real time against the bot worker thread, so its helpers must call `app.update()` before checking "idle" and must answer bot requests (`play_until_your_turn`), or it gets flaky.

## Architecture

**Engine (`src/game/`)**: pure state, no UI or time. `Game` always rests at a decision point. `actor()` says who must decide (a pending trade's recipient, the auction bidder, the debtor, or the current player), and `apply(who, Action)` performs one decision and runs every automatic step after it (moves, rent, cards, payments) up to the next decision. Payments go through a `queue` plus an `After` continuation. A payment either settles, stops at `Phase::Pay` (the human may skip it with a token), or stops at `Phase::Debt`. With `record` on, every step pushes `(Event, View)`: the event plus a snapshot of the board right after it. All randomness uses the serialisable `game::rng::Rng`, so a save reloads with the same dice.

**Match (`match_state.rs`)**: wraps `Game` with the difficulty and lineup, the event log (stored as `Event`s and rendered with the *current* board's names), the 5-minute token-wait start time, and the XP from bankrupting bots. Seat 0 is always the human (`game::HUMAN`); bots are seats 1-3 (Amber, Jade, Rose).

**Game screen (`src/screens/game/`)**: the engine runs ahead instantly. The screen drains events into a step queue and plays each step as an animation, rendering from the step's `View`, so the board always shows a consistent moment. Durations come from `duration()`, scaled by bot speed or fast-forward for bot turns. Bots decide on a worker thread (`worker.rs`, one `Brain` per seat) and only act once the animations are idle. Your actions go through `GameScreen::act`, which also does the token and item bookkeeping on the profile. The engine's `game.tokens` mirrors `profile.tokens` every frame. Sub-modes: property view, trade editor, pause; the auction and offer overlays draw in the board centre.

**Bots (`src/bot/`)**: `decide(brain, game, me) -> Action`, with `fallback()` as the always-legal safety net.
- **Markov table** (`markov.rs`): landing probabilities.
- **Fast policy** (`fast.rs`): used inside rollouts.
- **Rollouts** (`rollout.rs`): rayon Monte Carlo that plays every variant on the same seeds.
- **Trading** goes through the shared helpers in `common.rs`:
  - `trade_gain` is a portfolio value that moves one-for-one with cash.
  - `make_fair` prices a bot's own offers.
  - `haggle` is the accept-at-break-even / counter-with-a-shrinking-margin / tolerance-once-haggling rule all bots use.
  - Hard feeds `haggle` an MC-fitted break-even that it remembers per deal (`haggle_memo`).

  Keep trade answers deterministic: the same offer must get the same answer.

**App (`app.rs`)**: what makes the shared shell Monopoly: the screens, the questions dialogs ask, starting and finishing matches. A play session may only end where `Screen::can_end_session` allows. In a match that is a turn boundary: the start of your next turn, or straight after your own turn if time ran out during it, or any boundary while spectating after bankruptcy.

**UI (`src/ui/`)**: `arcade::ui` plus the board. `ui/board.rs` holds `BoardLayout::fit`, which grows the board with the terminal, and the cell drawing. Board and badge glyphs must be single-width.

## Conventions

- Tunable numbers live in `src/config.rs` (rules, XP, shop prices, skins, animation timings, bot parameters).
- Adding a sound means a constant in `src/sound.rs`, the file in `assets/sounds/`, and a row in its README.
- New fields in saved structs (`Game`, `Rules`, `Profile`, ...) need `#[serde(default)]` so existing saves still load.
- New house-rule defaults belong in `screens/setup.rs`, not `Rules::default()`: daily challenges and old saves rely on the latter.
- Log lines for the human use second-person verbs: `log.rs` conjugates the first verb after "You".
