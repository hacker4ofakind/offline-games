# Terminal Monopoly

A fully offline Monopoly for the terminal, written in Rust with ratatui and
crossterm. You play against three bots (Easy, Medium and Hard types), earn XP
and tokens, and a pomodoro timer shared with Terminal Yahtzee keeps sessions
short.

## Build & run

```
cargo build --release
target\release\monopoly.exe
```

The exe is self-contained (sounds are embedded at build time), so you can copy
it anywhere. It needs a terminal window of at least **160 x 45** characters;
smaller windows get an "enlarge the window" screen, and bigger ones give the
board more room.

## The match

You against three bots; an animated dice roll-off decides the turn order and
everyone starts with 1,500. Official modern rules: Income Tax 200, Luxury Tax
100, doubles roll again, three doubles send you to jail. In jail you pay 50,
use a Get Out of Jail Free card, or roll for doubles for up to three turns
(paying on the third miss). Houses go up and come down evenly within a set,
the bank has only 32 houses and 12 hotels, buildings sell back at half price,
mortgages pay half the price and cost 10% more to lift. Going bankrupt to a
player hands them everything (they pay the 10% on mortgaged property they
receive); going bankrupt to the bank returns everything to the bank.

A match only ends when you're the last one standing (a win) or you go bankrupt
(a loss, straight away). There's no round limit: the match is saved and
resumed across as many sessions as it takes. One match can be saved at a time;
starting a new one asks first, and the abandoned match counts as a loss.

| Difficulty | Your opponents         | Win XP | Margin XP per 100 | Speed XP per round under 100 |
|------------|------------------------|--------|-------------------|------------------------------|
| Easy       | Easy, Easy, Medium     | 150    | 5                 | 1                            |
| Medium     | Easy, Medium, Hard     | 300    | 10                | 2                            |
| Hard       | Medium, Medium, Hard   | 600    | 20                | 3                            |
| Extra Hard | Hard, Hard, Hard       | 1000   | 35                | 4                            |

Margin = your final net worth minus the average of the bots' highest net worth
during the match (never below 0). Net worth = cash + printed price of your
property (mortgaged at half) + what you paid for buildings. Bankrupting a bot
(it goes bankrupt owing you) pays 40 / 80 / 160 XP for an Easy / Medium / Hard
bot right away. Losing gives no win XP but never takes anything away. Level
L -> L+1 needs `round(100 x L^1.4)` XP, and reaching level L gives `5 + 2L`
tokens. Double XP doubles all of it.

**House rules**, chosen on the setup screen for each match: Free Parking
jackpot (on by default: taxes and card fines go into a pot for whoever lands
there), No auctions (off by default, so a declined property is auctioned to
everyone; on means it stays with the bank), Auction money to the lander (off
by default, offered only with auctions: the top bid goes to whoever landed
there and declined it instead of the bank, unless they win it themselves), 400
for landing exactly on GO (off by default), and No rent on doubles (on by
default: where a doubles throw
lands you, you pay no rent but can't buy either; the next throw counts as
normal unless it's doubles too; taxes and cards still apply).

**Bankruptcy**: when even selling everything can't cover a debt, `B` offers
three choices: declare bankruptcy and end the match, declare bankruptcy and
watch the bots play it out (`E` stops watching), or go back.

**Boards** (Settings): US (Atlantic City, $), UK (London, £) and Mzansi (South
Africa, M). Only the names and currency change; cards that name a space use
the chosen board's name for it.

**Trading**: on your turn press `T` to offer any bot any mix of properties,
cash and Get Out of Jail Free cards (`Tab` picks the bot). You can also trade
on your bid in an auction and while you owe money, and on your bid you can
mortgage (`P`) to raise cash for it. Bots accept, reject or counter-offer, and
they propose trades to you and to each other. Medium and Hard bots squeeze you
for a discount while you owe money; a bot in debt gives way a little and offers
its own property for cash. Bots also mortgage, and sell to players out of the
bidding, to bid on a property they want. Everything lands in the event log.
Bots value a set the same way whoever completes it, so they pay a premium for
the piece that completes theirs just as they charge one for yours. They take
any deal that leaves them no worse off, the same deal always gets the same
answer, and their counters ask a little more than they need, so meeting them
partway works (up to 8 offers back and forth, and once haggling has started
they let a small difference go).

After a match the results screen adds a short recap: the rent you earned (and
the square that earned most), the rent you paid (and to whom), your best and
worst trade (by face value;
one that completed a set counts as the best), and the round when the lead
changed hands for good.

## Daily challenge

A short match a day, from **Daily challenge** in the main menu, with its own
save slot (your regular match is left alone). It's 20 rounds against the Hard
lineup; it ends after your 20th turn (or if you go bankrupt), and the richest
player wins. There's no paid advice, no tokens to spend, no Head Start or
Forced Trade, no XP and no badges inside it.

Each weekday has its twist: Monday everyone starts with 3,000; Tuesday everyone
starts with three random properties; Wednesday the bank has only 12 houses and
4 hotels; Thursday you start with 800; Friday the Free Parking pot starts at
1,500; Saturday you can't buy (or bid) until the last player in the turn order
passes GO, and the bots charge extra for property meanwhile; Sunday you start
with a random complete set, a house on each, and only 500, while the bots get
one property each.

You get up to three attempts, each with its own dice. Starting another cancels
what the last one would have paid. **Complete** pays the latest finished
attempt and closes the day; if the day ends first, it pays by itself. It pays 2
tokens, one more or less for every 500 your peak net worth beats or trails the
bots' average peak (0 to 10), plus +1 per day in a row you've completed one (up
to +7). Two badges count them: Regular (5 / 25 / 100 completed) and Champion
(1 / 10 / 50 finished worth the most).

## Badges

Badges pay tokens once, and the **Badges** screen (main menu) shows every one,
earned or not, with progress towards the career tiers. You get a toast when
one is earned, and the results screen lists the match's badges. A match with a
Head Start or a Forced Trade can't earn the win badges (the first two groups).

| Badge         | How to earn it                                             | Tokens |
|---------------|------------------------------------------------------------|--------|
| Rookie / Contender / Elite / Unreal | Win on Easy / Medium / Hard / Extra Hard | 3 / 7 / 15 / 30 |
| Speedrun      | Win on Hard or Extra Hard in under 40 rounds               | 10     |
| Blitz         | ... in under 25 rounds                                     | 30     |
| Landslide     | ... by a margin of 3,000 or more                           | 10     |
| Wire to Wire  | ... worth the most at the start of every one of your turns | 10     |
| Comeback      | ... after trailing for 20 of your turns in a row           | 15     |
| Lone Wolf     | ... without making a trade                                 | 10     |
| Unassisted    | ... without paid advice                                    | 15     |
| Solo Wipe     | ... bankrupting all three bots yourself                    | 20     |
| Tycoon        | Own four complete colour sets at once (any difficulty)     | 15     |
| Hotelier      | Hotels on every property of two colour sets                | 10     |
| Logistician   | Own all four railroads                                     | 3      |
| Jackpot       | Win a Free Parking pot of 750 or more                      | 5      |
| Antisocial    | Turn down five trade offers in one match                   | 5      |
| Veteran I-III | 10 / 50 / 100 wins                                         | 5 / 15 / 35 |
| Landlord I-III | 10,000 / 50,000 / 200,000 rent collected                  | 3 / 10 / 20 |
| Developer I-III | 50 / 250 / 1,000 houses and hotels built                 | 3 / 10 / 20 |
| Regular I-III | 5 / 25 / 100 daily challenges completed                    | 3 / 10 / 20 |
| Champion I-III | 1 / 10 / 50 daily challenges finished worth the most      | 5 / 15 / 30 |

Each career badge is one emblem that takes the name and colour (bronze, silver,
gold) of the highest tier you've reached; every tier pays its tokens. Career
badges count your stats from before badges existed, so you may get some on the
first start.

## Tokens

At most one per turn, for one of two things:

* **Roll again** (`E`): when your turn would be over (your move and any rent,
  tax or card settled), throw once more and move on from where you are. It's a
  normal throw: doubles give the usual free throw (and no buying under No rent
  on doubles), and it counts towards the three doubles that send you to jail,
  even with a plain throw in between.
* **Skip a payment** (`S`): cancel one rent, tax or card payment. A skipped tax
  never reaches the Free Parking pot.

If you spend your last token, then during your next turn only you may wait 5
minutes (`W`) for one, once per match. The wait blocks everything, bots
included, and its start time is saved, so closing the game doesn't skip it.
Bots never use tokens. Monopoly's tokens are separate from Yahtzee's.

## Paid advice

Hard's tools can work for you, at a price. Press the key twice: the first press
shows the price, the second pays. XP is by Easy / Medium / Hard / Extra Hard.

| Key                  | What you get                                                     | Tokens | XP               |
|----------------------|------------------------------------------------------------------|--------|------------------|
| `O`                  | Landing odds for your next throw, on the board, for this turn    | 2      | 3 / 6 / 12 / 20  |
| `H` in the trade editor | Whether the bot would accept this offer, or is close or far   | 2      | 5 / 9 / 18 / 30  |
| `H`                  | What Hard would do on the decision in front of you               | 3      | 10 / 20 / 35 / 60 |

When all that's left is to roll or end your turn, the advisor looks for a trade
with every player. If none would clearly raise your chance of winning, it says
why and gives everything back. It's off for a payment you can afford, since the
only answer is to pay; it comes back once you're short and have to raise money.

Tokens go when you use it, and don't count as your one token for the turn or
towards the 5-minute wait. The XP comes off your win XP at the end (before Double
XP, and never below 0), so you can't go down in XP or levels. If you lose or
abandon the match instead, each piece of advice used costs one more token,
stopping at 0.

## Shop

| Item                     | Tokens | What it does                                                                 |
|--------------------------|--------|------------------------------------------------------------------------------|
| Double XP for 20 minutes | 30     | Real time, not game time; its bar shows on the main menu while it's active   |
| +10 minutes of play      | 100    | Kept until a play session ends; then you're asked whether to use it          |
| Head Start               | 25     | Your next match starts with +300                                             |
| Forced Trade             | 150    | Once per match a bot must accept your offer, if what you get is worth at most 1.5x what you give (face value) |
| Piece skins              | 20-160 | ♦ ☂ ♜ ♞ ★ ♛ for your piece; choose the equipped one in the shop              |

The shop is closed during any break. All the numbers live in `src/config.rs`.

## The bots

* **Easy** buys whatever it can afford, keeps almost no cash back, builds late
  and haphazardly, rarely starts a trade, and makes a random poor choice about
  a quarter of the time (but never in trades: it haggles harder than the
  others, yet takes any fair deal).
* **Medium** values property by rules of thumb (completing sets, colour tiers),
  keeps a sensible reserve, builds up to three houses, and makes fair
  one-for-one swaps that complete sets.
* **Hard** uses a precomputed Markov-chain table of long-run landing
  probabilities (cards, jail strategy and the three-doubles rule included) to
  value each property by expected rent. Its cash reserve comes from every way
  its next turn could go and what rent that could cost. It builds where the
  next house earns most per dollar, mortgages idle land to fund building,
  holds at four houses to cause a housing shortage, and leaves jail quickly
  early on but sits tight later. Trades, counter-offers and auction bids are
  judged by Monte Carlo: 256 parallel playouts (rayon) of the rest of the game
  with and without the deal, on the same dice, comparing its chance of
  winning. For an offer it measures that at several cash levels, fits a
  straight line to find its break-even, and remembers it, so it haggles
  consistently. It treats every opponent alike.

Each bot also has a **personality**, whatever its difficulty, and says what it
thinks in the event log now and then:

* **Amber, the builder**, puts money into houses. An Easy Amber spends every
  penny on them from the start of the match, whenever it's its turn. A Medium
  Amber keeps half the usual reserve, builds up to hotels and mortgages idle
  land to pay for them. A Hard Amber keeps half its usual reserve. All of them
  bid 10% higher.
* **Jade, the trader**, proposes deals far more often, including for pieces of
  sets it has only started, not just the last piece. It lets 10% of a deal's
  face value go on a first offer, so fair deals go through at once.
* **Rose, the hoarder**, keeps twice the cash (an Easy Rose keeps 200, and only
  builds with 500 to spare), bids 15% lower, charges 20% of face value extra for
  what it sells, and doesn't let any difference go when haggling.

The personalities and the numbers behind them live in `src/config.rs`.

In 240 three-bot test games, with the personalities rotated around the types,
Hard won 172, Medium 53 and Easy 15 (see Tests).

Bot speed (Settings, or the pause menu) is Normal, Fast or Instant; any key
fast-forwards the current bot's turn.

## Pomodoro (shared with Yahtzee)

40 minutes of play, then a 20-minute break during which only Quit works (no
shop, no stats, nothing). The timer lives in
`%LOCALAPPDATA%\OfflineGames\pomodoro.json`, shared with Terminal Yahtzee, and
every tick is a locked read-modify-write with an atomic rename, so a break in
one game blocks the other and two open games never count a minute twice. When
time runs out mid-match you finish your turn (or, on a bot's turn, the bots
play on until your next turn starts); then the "+10 minutes" offer appears if
you own one, otherwise the match is saved and the break begins. Reopening the
game mid-break still makes you wait. Quit early and come back 15 or more
minutes later, and a fresh session starts.

## Keys

`H` advisor · `O` landing odds · `Space` roll / move / end turn · `P` properties (build `B`, sell `S`, mortgage
`M`, auto-raise `A`) · `T` trade · `E` roll again · `S` skip a payment · `W` wait
for a token · `Y` / `N` buy or answer offers · `PgUp` / `PgDn` scroll the log ·
`Esc` pause (Save & exit, bot speed, sound) · `M` sound on/off in the menus.
Ctrl+C does nothing: to quit, Save & exit to the main menu, then Quit.

## Files

Everything is saved in `%LOCALAPPDATA%\TerminalMonopoly\save.json`: tokens,
level and XP, the unfinished match (board, cash, buildings, cards and deck
order, Free Parking pot, whose turn it is, bot peaks, the token wait), shop
items and skins, stats and settings. The match is saved after every one of your
moves and at every turn boundary, so reopening never starts from scratch.

## Sounds

See [`assets/sounds/README.md`](assets/sounds/README.md).

## Tests

```
cargo test                                         # rules, timers, profile/XP, saves
cargo test --release -- --ignored --nocapture --skip snapshots
                                                   # Markov table + Hard > Medium > Easy
SNAPSHOT_OUT=snap.txt cargo test snapshots -- --ignored
                                                   # headless walkthrough of every screen
```

Debug builds only: `MONOPOLY_FAST_TIMERS=1` makes every timer 60x faster.
