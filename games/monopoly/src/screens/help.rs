use crate::app::{Nav, Services, render_status_strip, to_menu};
use crate::sound::sfx;
use crate::ui::{self, bold, fg, hints, put, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub struct HelpScreen {
    scroll: usize,
}

/// Lines starting with '#' are headings.
const TEXT: &[&str] = &[
    "# The match",
    "You play against three bots; a dice roll-off decides the turn order and everyone starts",
    "with 1,500. On your turn roll (SPACE), move, and deal with where you land: buy it, pay",
    "rent, pay tax, or draw a card. Doubles roll again; three doubles in a row send you to jail.",
    "The match ends only when you're the last one standing (you win) or you go bankrupt (you",
    "lose). There's no round limit: the match is saved and you carry on in your next session.",
    "",
    "# Property",
    "Owning a whole colour set doubles its bare rent and lets you build. Houses go up evenly",
    "within a set (and come down evenly); a hotel needs four houses on every street of the set.",
    "The bank has only 32 houses and 12 hotels, so a housing shortage is possible. Buildings sell",
    "back for half price. Mortgaging gives half the price; lifting a mortgage costs 10% more.",
    "Stations charge 25 / 50 / 100 / 200 for 1-4 owned; utilities 4x the dice (10x with both).",
    "",
    "# Jail",
    "Pay 50 before rolling, use a Get Out of Jail Free card, or roll for doubles for up to three",
    "turns. Doubles get you out (no extra roll); on the third miss you pay 50 and move anyway.",
    "",
    "# Money trouble",
    "If you owe more cash than you have, sell buildings and mortgage property (P, or A for",
    "auto-raise) and then pay. If even that can't cover it you're bankrupt: owing a player hands",
    "them everything (they pay the 10% interest on mortgaged property), owing the bank returns",
    "everything to the bank. Press B and choose: end the match now, or (S) watch the bots play",
    "it out (E ends that any time). Either way it counts as a loss.",
    "",
    "# Trading",
    "On your turn press T to offer any bot any mix of properties, cash and jail cards (Tab picks",
    "the bot). You can also trade on your bid in an auction, and while you owe money. Bots",
    "accept, reject or make a counter-offer. They also propose trades to you and to each other.",
    "Medium and Hard bots know when you're in debt and squeeze you for a discount; a bot in",
    "debt gives way a little and may offer you its property cheap to raise cash.",
    "Each bot has a personality: Amber the builder pours her money into houses, Jade the trader",
    "deals often and takes fair offers at once, Rose the hoarder keeps a big cushion and",
    "charges extra, with no last-minute discount. You'll see it in how they play, and they say",
    "what they think in the log.",
    "Bots value a set the same way whoever completes it: they charge a premium for the piece",
    "that completes your set, and pay one for the piece that completes theirs. They take any",
    "deal that leaves them no worse off, and haggle: a counter asks a little more than they",
    "need, so meeting them partway works. Up to 8 offers go back and forth.",
    "",
    "# House rules (chosen for each match)",
    "Free Parking jackpot: taxes and card fines go into a pot for whoever lands on Free Parking.",
    "No auctions (off by default): a property nobody buys stays with the bank instead of",
    "being auctioned to everyone. On your bid you may mortgage (P) or trade (T) to raise cash.",
    "Auction money to the lander (off by default, only with auctions): the top bid goes to the",
    "player who landed there and declined it instead of the bank (unless they win it).",
    "400 on GO: landing exactly on GO pays 400 instead of 200.",
    "No rent on doubles (on by default): where a doubles throw lands you, you pay no rent, but",
    "you can't buy there either. The throw after it counts as normal (unless it's doubles too).",
    "Taxes and cards still apply, and leaving jail on doubles pays as usual.",
    "",
    "# Tokens (at most one per turn)",
    "Roll again: when your turn would be over (your move and any rent or tax settled), press E",
    "to throw once more and move on from where you are. It's a normal throw: doubles roll again",
    "for free (and can't buy under No rent on doubles), and it counts towards the three",
    "doubles that send you to jail, even if a plain throw came in between.",
    "Skip a payment: press S to cancel one rent, tax or card payment. A skipped tax never",
    "reaches the Free Parking pot.",
    "Spend your last token, and on your next turn you may wait 5 minutes (W) for one, once per",
    "match. The wait blocks everything, and closing the game doesn't skip it.",
    "",
    "# Grudges (Settings: on by default)",
    "The bots remember foul play for the rest of the match. With the bot it hurt: skipping rent",
    "of 500 or more, skipping a card payment owed to it, turning down an offer that was good for",
    "you, turning down three of its offers in a row, a Forced Trade. With all three: a re-roll",
    "that lands you on an unowned dark blue or on the last piece of a bot's set, paid advice, and",
    "a Head Start. Each bot turns on you in its own way. Amber stops selling you streets and",
    "bids up auctions to keep land from you. Jade charges you more, tells the others, and then",
    "deals with them against you. Rose stops haggling, then stops dealing with you at all. Push",
    "your luck with everyone and all three turn on you. Watch what they say in the log.",
    "",
    "# XP and levels",
    "Bankrupting a bot (it goes bankrupt owing you) pays 40 / 80 / 160 XP right away for an Easy /",
    "Medium / Hard bot. Winning pays 150 / 300 / 600 / 1000 XP by difficulty, plus margin XP",
    "(your net worth minus the average of the bots' best net worths: 5 / 10 / 20 / 35 XP per 100)",
    "and a speed bonus (1 / 2 / 3 / 4 XP for each round under 100). Losing never takes anything",
    "away. Level L to L+1 needs round(100 x L^1.4) XP; reaching level L gives 5 + 2L tokens.",
    "",
    "# Shop",
    "Double XP for 20 real minutes (30) · +10 minutes of play, offered when a session ends (100)",
    "Head Start: +300 cash in your next match (25) · Forced Trade: once per match a bot must take",
    "your offer if you get at most 1.5x the face value you give (150) · Piece skins.",
    "",
    "# Play sessions (shared by every game)",
    "40 minutes of play, then a 20-minute break in every game, where you can only leave. When time",
    "runs out mid-match you finish your turn (or the bots play on until your next one starts),",
    "then the match is saved. Away 15 minutes or more and a fresh session starts.",
    "",
    "# Daily challenge",
    "One short match a day (main menu), 20 rounds against the Hard lineup with a twist for each",
    "weekday, in its own save slot. No advice, tokens, Head Start, Forced Trade, XP or badges",
    "inside it. Up to three attempts; a new one cancels the last one's reward. Complete pays 2",
    "tokens, +-1 per 500 your peak beats or trails the bots' average peak (0 to 10), plus +1 per",
    "day in a row (up to +7). An unclaimed attempt pays by itself when the day ends.",
    "",
    "# Badges",
    "One-off token rewards: wins on each difficulty, feats in a win on Hard or Extra Hard (fast,",
    "big margin, leading throughout, a comeback, no trades, no advice, bankrupting every bot),",
    "moments in any match (four sets, two hotel sets, all railroads, a 750 jackpot, five offers",
    "turned down) and career totals. Head Start or Forced Trade rules out the win badges. See",
    "them all on the Badges screen in the main menu.",
    "",
    "# Paid advice",
    "Hard's tools, for tokens now and XP if you win (Easy / Medium / Hard / Extra Hard). Press twice",
    "to pay. These tokens don't count as your token for the turn.",
    "O landing odds for this turn: 2 tokens, 3 / 6 / 12 / 20 XP.",
    "H advisor, what Hard would do on this decision: 3 tokens, 10 / 20 / 35 / 60 XP. With only a",
    "roll or end of turn left it looks for a good trade, and refunds you if there isn't one.",
    "It's off for rent you can pay: there's nothing to decide until you can't.",
    "H in the trade editor, how close an offer is: 2 tokens, 5 / 9 / 18 / 30 XP.",
    "XP never goes below what you had. If you lose (or abandon), each piece of advice costs one",
    "more token instead, stopping at 0.",
    "",
    "# Keys in a match",
    "SPACE roll / move / end turn · P properties · T trade · E roll again · S skip a payment",
    "H advisor · O landing odds · Y / N buy or answer offers · B build · M mortgage · A auto-raise · PgUp/PgDn scroll the log",
    "Any key fast-forwards a bot's turn · Esc pause (Save & exit, bot speed, sound)",
    "Ctrl+C does nothing. To quit: Esc > Save & exit, then the last entry of the main menu.",
];

impl HelpScreen {
    pub fn new(_s: &Services) -> Self {
        HelpScreen { scroll: 0 }
    }

    fn visible(c: Rect) -> usize {
        c.height as usize - 7
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let max = TEXT.len().saturating_sub(38);
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll = (self.scroll + 1).min(max),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(20),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll = (self.scroll + 20).min(max),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, "How to play");
        let w = 100u16.min(c.width - 4);
        let vis = Self::visible(c);
        let scroll = self.scroll.min(TEXT.len().saturating_sub(vis));
        let r = Rect::new(c.x + (c.width - w) / 2, c.y + 2, w, vis as u16 + 2);
        ui::panel(buf, r, theme::PANEL, Some(("HOW TO PLAY", theme::TEXT)), None);
        for (i, line) in TEXT.iter().skip(scroll).take(vis).enumerate() {
            let y = r.y as i32 + 1 + i as i32;
            if let Some(h) = line.strip_prefix("# ") {
                put(buf, r.x as i32 + 3, y, h, bold(theme::GOLD));
            } else {
                put(buf, r.x as i32 + 3, y, line, fg(theme::TEXT));
            }
        }
        if TEXT.len() > vis {
            let frac = scroll as f32 / (TEXT.len() - vis) as f32;
            let knob = r.y as i32 + 1 + (frac * (vis - 1) as f32) as i32;
            put(buf, r.right() as i32 - 2, knob, "█", fg(theme::DIM));
        }
        hints(buf, c, c.bottom() as i32 - 2, &[("↑↓", "scroll"), ("PgUp/PgDn", "page"), ("Esc", "back")]);
    }
}
