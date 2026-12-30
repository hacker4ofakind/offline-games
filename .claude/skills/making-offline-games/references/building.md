# Building a game on `arcade`

## Files

```
games/<name>/
  Cargo.toml         workspace dependencies; package name = the game
  build.rs           include!("../../crates/arcade/embed_sounds.rs");
  assets/sounds/     its own sounds, with a README table
  src/lib.rs         modules, and `pub use app::<Name>;`
  src/main.rs        fn main() -> std::io::Result<()> { arcade::run_game::<name::Name>() }
  src/app.rs         impl arcade::Game, the Screen enum, starting and finishing a match
  src/config.rs      `pub use arcade::tuning::*;` and every number of its own
  src/game/          the rules, pure
  src/bot/           decide(...) -> Action
  src/profile.rs     Profile { progress: Progress, .. } and Stats { tally: Tally, .. }, both flattened,
                     then `arcade::progression!(Profile, Stats);`
  src/save.rs        SaveData, impl arcade::Save
  src/sound.rs       its Sfx constants next to arcade::sfx
  src/badges.rs      the Badge enum, impl arcade::badges::Badge, and when each is earned
  src/daily.rs       the twists, new_match(day, attempt), and the result (impl arcade::daily::Outcome)
  src/recap.rs       notes taken during the match, and its lines for the results screen
  src/screens/       menu, setup, game, results, shop, stats, badges, daily, settings, help
  src/app/snapshots.rs   the walkthrough
```

Start from Yahtzee's versions of these: they're the shortest complete set. Then register it:

1. `Cargo.toml` (root): add it to `[workspace.dependencies]`. The `games/*` member glob finds the crate.
2. `launcher/Cargo.toml`, and one `Card::of::<name::Name>()` line in `launcher/src/games.rs`.
3. The list in `launcher/tests/smoke.rs`, and the `package` lists in `.github/workflows/ci.yml`.
4. The table in the root `README.md`, and a `README.md` of its own with the rules, economy and keys.

`Info::data_dir` is where saves live. Pick it once.

## What `arcade` already does

Don't write these again: frame loop, Ctrl+C handling, screen wipe, window-too-small screen, yes/no dialogs (`Question`),
toasts, autosave, atomic saves, sound thread, the M key, pomodoro and its +10 minutes offer, XP and level-ups, tokens,
Double XP, the menu list, status strip, session panels, break clock, level bar, dice, big text, and headless testing.

- **Badges** (`arcade::badges`, `ui::badges`): keeping, paying once, toasts, career tiers, the emblem and the Badges
  screen. Implement `Badge` for your enum and `Collector` for your profile.
- **Daily challenge** (`arcade::daily`, `ui::daily`): attempts, streak, payout, rollover at midnight, the separate save
  slot and the Daily screen. Implement `Outcome` for your result and `DailySave` for your save.
- **Random numbers** (`arcade::rng`): the saved generator for the engine and the daily's dice.

If a second game needs something only one game has, move it to `arcade` in the same change.

Your `Game` decides: `first_screen` (return straight to a running 5-minute wait), `can_end_session` (turn boundaries
only), `close_for_break`, and `on_leave` or `on_frame` for things like the daily's save slot.

## The engine

- **Pure state.** No UI, no clock, no threads. It always rests at a decision: who must act, and which actions are legal.
  `apply(who, action)` does one decision and everything automatic after it.
- **A serialisable random generator** (`arcade::rng::Rng`), saved with the match, so reloading can't reroll. Save before the dice land.
- **Events.** For anything with animations, record `(Event, View)` pairs, the view being the board right after the event.
  The engine runs ahead at once; the screen plays the events back from their views and always shows a consistent moment.
  Recaps, badges and grudges read the same events.
- For a small game, storing the state and animating the differences (Yahtzee) is enough.

## Mistakes already made once

**Screens**
- *A flash of the future.* The engine had moved but its events were queued a frame later, so for one frame the screen
  looked idle in the new state. Queue the animations in the same call that applies the action.
- *An input box that fights you.* Clamping on every key, or resetting it every frame, undid Backspace. Let a half-typed
  value be wrong, reset only when the thing being edited changes, and check on Enter. If it's too low, say so and fix the
  box; don't silently submit something else.
- *Keys that do nothing.* A log's scrolling took PgUp before the bid box saw it, and arrows toggled a checkbox instead of
  changing the difficulty. The focused control gets the key first, and one key means one thing on a screen.
- *Actions missing when they matter most.* Trading was refused in auctions and debt, which is when players want it. For
  each action, go through every phase and decide.
- *The wrong ending.* A new way to finish (the daily's 20 rounds) showed BANKRUPT, because the banner only knew two
  endings. Match on the ending, with no catch-all, for the banner, sound and results.

**Bots and threads**
- Bots that think longer than a frame run on a worker thread, and only act once the animations are idle.
- A question to the worker that gets dropped as stale must still clear its "Asking ..." and refund what it cost.
- Prove the order of the bots with an ignored release test that plays hundreds of matches, rotating seats. Print the counts.

**Saves and defaults**
- `#[serde(default)]` on every saved struct; a test that loads an old save.
- New defaults for house rules go in the setup screen, not the rules' `Default`, or old saves and dailies change.
- Read the finished match's numbers before clearing it.

**Tests**
- Never touch real files: `App::with_save(save, pomodoro)`.
- In the walkthrough, use `arcade::testing` (`press`, `run_for`, `run_until`, `dump`). Wait for a condition, not a time.
- Cover the rules with money or hidden edge cases, all timers across a restart, XP sums, and every badge.
