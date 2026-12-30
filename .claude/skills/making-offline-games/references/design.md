# Designing a game

Settle these before writing code. Each has a default that worked; ask only where the game makes the choice real.

## Match

- **Opponents.** How many, and what types make up each difficulty. Mixing types (two Medium and a Hard) gives more
  difficulties than there are bots. Default: three bot types, three or four difficulties.
- **Length.** Either it fits in one 40-minute session, or it's built to be resumed over many. Say which on the setup screen.
- **How it ends**, for every case: win, loss, tie, abandoned, out early. Offer to watch the rest if you're out early. An
  abandoned match counts as a loss, or restarting becomes free.
- **House rules**, with defaults people actually play with. A rule that only makes sense with another one is hidden without it.
- **Saved matches.** One at a time; starting another asks first.

## Bots

- **Easy** plays like a beginner: legal, plausible, a deliberate mistake now and then. Never spiteful or irrational, and
  it accepts a gift. An opponent that refuses good deals is frustrating, not easy.
- **Medium** uses sound rules of thumb.
- **Hard** uses the strongest method the game allows: an exact solution if the state space is small enough, otherwise
  search or Monte Carlo playouts with a fast policy. Play every option on the same random seeds, so differences come from
  the decision. For hidden information (cards), deal the unseen cards at random in ways that fit what's been shown.
- **Fairness.** Bots see only what a player in their seat would. They don't gang up on you by default.
- **Personality** sits on top of difficulty: builder, trader, hoarder. It must change *decisions*, by amounts you can
  measure, or players notice the remarks don't match the play. The first version only changed counter-offers, and a test
  showed every style accepted the same prices.
- **Remarks** are short, in character and rare. Big moments always get one; small ones only after a quiet spell.
- **Negotiation** needs four things: deterministic answers, the same valuation in both directions, counters that ask for a
  little more than the bot needs so meeting halfway works, and some give once haggling has started.
- **A safety net.** Every decision has an always-legal fallback, and limits on repeated actions must never block one that
  is required. A cap on sales per turn once stopped a bot from paying a debt, and the match hung.

## XP, levels and tokens

Levels, the curve and Double XP come from `arcade`. Per game, decide:

- **XP for a win** = a base by difficulty, plus something for the margin, plus perhaps speed. Losing gives nothing.
  Known values: Yahtzee 25 / 50 / 100 base, Monopoly 150 / 300 / 600 / 1000, because its matches take hours.
- **What a token buys in a match**: one small, exciting advantage, at most once a turn (a fourth roll, another throw).
- **The wait**: after spending your last token, once per match, you may wait 5 real minutes for one. It blocks everything
  and survives a restart.

Work out how many tokens a typical win is worth before pricing anything; in Monopoly it's about 5 to 7. First proposals
for rewards tend to be a third too generous.

**Look for compounding.** Tokens win matches, wins give tokens, and soon the player can't lose. Give the advantage a
counterweight inside the game: in Monopoly, dodging big payments makes the bots hold grudges, each in its own way, with a
switch in Settings.

## Shop

Shared by every game: Double XP for 20 minutes (30 tokens) and +10 minutes of play (100). Add one or two boosts for the
next match, one powerful item with a limit, and cosmetics priced from cheap to fancy. Boosts rule out the win badges.
Player colours stay distinct from the bots'.

## Paid advice

If Hard's brain can answer "what would you do?", sell it. Charge tokens now and XP off the win. Charge more for an answer
than for information. Hide it when there's only one legal move, and refund it with a reason when there's nothing useful to
say. If it could be asked again and again to find a bot's exact limit, charge per question.

## Badges

- Four kinds: **a ladder** (a win at each difficulty), **feats** (how you won, on the hard difficulties only, so Easy can't
  be farmed), **moments** (something rare in any match, win or lose) and **career** (totals, in three tiers).
- A moment must be rare. Simulate a few thousand matches and count: aim for between 1 in 100 and 1 in 10. One badge that
  sounded fair turned up once in 1,000 matches.
- Names have character: *Lone Wolf*, *Wire to Wire*, *Solo Wipe*, not "Hard Win". Cut any badge you have to explain twice.
- Each pays its tokens once. Career tiers are **one emblem** that takes the name and colour (bronze, silver, gold) of the
  highest tier, and existing stats count.
- Show a toast when it's earned, a panel of its own on the results screen, and a Badges screen with locked ones and progress.

## Daily challenge

- Short (about 20 minutes), in its own save slot, so the regular match is untouched.
- A **twist per weekday** that changes how you'd play. At least one is a real handicap, one a wild gift. Don't pick a
  twist that is just someone's usual house rules.
- Dice fixed by date and attempt number. Up to three attempts; a new one cancels the last result, and Complete closes the day.
- Pays a few tokens for how you compared with the bots, never below zero, plus a small bonus per day in a row. No advice,
  boosts, XP or normal badges inside it.
- An unclaimed result pays by itself when the day ends.

## Results

Verdict, scores counting up, the XP sum line by line, the level bar filling, badges, then a recap: three to five short
lines, each starting with a coloured label (best move, worst move, turning point). No charts. Any key skips to the end.
