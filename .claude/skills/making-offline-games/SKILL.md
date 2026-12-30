---
name: making-offline-games
description: Use when adding a new game to this repo (bridge, chess, cards, anything), or when designing or extending one - bots, XP and token economy, badges, daily challenges, shop, animation, sound, screens or playtest feedback. Covers what makes the existing games good, the design to settle first, how to build on the arcade crate, and the mistakes already made once.
---

# Making Offline Games

The bar is a game someone would rather play than scroll: real rules, opponents that are actually good, tasteful motion
and sound, and reasons to come back tomorrow, in a terminal with no network. Everything here comes from building and
playtesting the two games in this repo.

## Look at the examples first

Read the code before designing. Run the walkthrough of the closest game and look at its screens (`SHOTS_OUT`, below).

| | Yahtzee | Monopoly |
|---|---|---|
| Copy it for | A small game: one opponent, one board, everything in `screens/game.rs` | Anything with several bots, long turns, negotiation or a big board |
| Hard bot | Solves the game exactly, cached on disk | Probability table, plus Monte Carlo playouts on a worker thread |
| Both have | Levels, tokens, shop, stats, settings, badges, a daily challenge, a match recap | The same |
| Only here | A recap that names your costliest choice; dailies that change the rules, with Hard solving each twist | Bot personalities with remarks in a log, grudges, paid advice, house rules, cosmetic skins |

A new game should launch with everything in "Both have", and with what fits it from the last row. Yahtzee has no
personalities, advice or skins because nobody has added them, not because a small game shouldn't.

## Work in this order

1. **Settle the design in one short interview.** Go through [design.md](references/design.md), decide everything with a
   sensible default yourself, and ask the rest as one numbered list with your recommendation for each. Rules variants,
   opponents, match length, economy and the minimum window size are the ones that matter. Write the answers down as a
   spec before coding.
2. **Build the engine and its tests, with no UI.** Then the bots, with a test that proves their order.
3. **Build the screens** on `crates/arcade`, following [building.md](references/building.md).
4. **Animate and add sound** once the game is correct (below).
5. **Verify** headlessly, then ask for a playtest. Say what you couldn't check.
6. **Add what brings people back**: badges, daily challenge, recap. One at a time, each with its own short round of
   questions and its own playtest.

Small fixes and polish skip all of that: just do them well.

## What makes them good

- **Official rules by default, house rules as switches** on the setup screen. People have strong habits; let them play theirs.
- **Hard is really hard.** It searches, solves or simulates. A list of rules of thumb is Medium.
- **Bots feel like people.** They have names and characters, and what they *do* matches what they *say*. They're fair:
  the same offer gets the same answer, and they value things the same way for themselves as for you.
- **Nothing is ever taken away.** Losing pays nothing but costs no XP or level. Costs stop at zero.
- **No dead ends and no tricks.** When a key can't do anything, say why in a line. When something costs, the first press
  shows the price and the second pays. When paid help turns out useless, refund it and say why.
- **Always resumable.** The whole match, dice included, is saved after every action. Killing the process changes nothing.
- **It respects your time.** The shared pomodoro ends sessions at a turn boundary, never mid-move.

## Motion and sound

- Every animation is a pure function of time since it started (`arcade::anim`). Rendering never sleeps.
- Animate what the player needs to follow: something moves, flips, counts up, appears or leaves. Then stop. Typical
  lengths are 120 ms per step, 250 ms for UI, 0.6 to 1.4 s for an event. Bots get the same animations, with a speed
  setting and any key to fast-forward.
- **End exactly where the thing rests.** If the last frame isn't where the static drawing puts it, it jumps. Check every
  orientation and place it's drawn, and play it in reverse when the action is undone.
- A state change must look gradual: four houses squeezing into a hotel, not one frame swapping them.
- One sound per event that matters, none for moving a cursor. Repeated ticks are very short and soft. Reuse the shared
  sounds, and tell the user which new files you need: name, when it plays, suggested length. Missing ones are silent.
- Only use sounds you may redistribute: this repo is public.

## Drawing in a terminal

- Aim for **100 x 30**, which fits a default window, and ask for more only if the board needs it. Let a bigger window
  give more room. Keep panels on one screen the same width, and wrap text instead of clipping it.
- Where alignment matters (board, badges, dice) use glyphs from block elements, box drawing, arrows and simple shapes
  (`▪ ■ ● ◆ ▲ ═ ╬ » ↗`). Terminal fonts lack fancier ones such as `★ ♚ ◈`, borrow them from another font, and they sit
  off-centre. In running text and key hints, familiar symbols such as `⌫` are fine.
- For a real illustration use half blocks (`▀` with two colours), which gives square pixels: see `OFFICER` in Monopoly's
  `ui/board.rs`. Faces made of punctuation don't read as faces.
- Give each kind of thing its own colour and keep it everywhere. The human is always `theme::PLAYER` blue.
- Don't make keys depend on ones some keyboards lack (PgUp). Arrows, Tab, Enter, Space, Esc and letters are enough.

## Verify

```
cargo clippy --workspace --all-targets
cargo test -p <game>
SHOTS_OUT=shots cargo test -p <game> snapshots -- --ignored
```

Read the text dumps for layout, at the minimum size and a big one, and **look at the SVGs for colour**. Text can't show
that a highlight is invisible. The walkthrough must visit every screen, every ending and every dialog.

Then hand it over for a playtest: tell the user what to try, which choices you made for them, and what you haven't seen
running. Don't commit a feature they asked to try first. Treat "it feels off" as a bug report: measure it (a test that
prints what the bots accept, or how often they build) before changing numbers.
