//! What the bots say in the log, in character. Purely flavour: nothing here
//! touches the game.

use crate::config;
use crate::game::grudge::Mood;
use crate::game::{Event, HUMAN, PayKind, Payee, Style};
use crate::match_state::{Match, Remark};

#[derive(Clone, Copy)]
enum Moment {
    PaysRent,
    GetsRent,
    Set,
    Hotel,
    TurnsYouDown,
    DealWithYou,
    WinsAuction,
    Jail,
    Debt,
    Bankrupt,
    Wins,
    /// Its mood towards you got worse.
    Wary,
    Hostile,
    Nemesis,
}

fn lines(style: Style, moment: Moment) -> &'static [&'static str] {
    use Moment::*;
    match (style, moment) {
        (Style::Balanced, _) => &[],

        (Style::Builder, PaysRent) => {
            &["Fine. I'll build it back twice over.", "That stings. Back to the drawing board."]
        }
        (Style::Builder, GetsRent) => &["The hotel fund thanks you.", "Every brick pays for itself."],
        (Style::Builder, Set) => &["A full set! Time to break ground.", "Cranes at the ready."],
        (Style::Builder, Hotel) => &["Ribbon-cutting at noon!", "Now that's a skyline."],
        (Style::Builder, TurnsYouDown) => &["I need that cash for bricks.", "No deal. I've got building to do."],
        (Style::Builder, DealWithYou) => &["Pleasure. Now I can build.", "Done. The foundations are poured."],
        (Style::Builder, WinsAuction) => &["Prime land. Mine.", "Another plot to build on."],
        (Style::Builder, Jail) => &["Construction pauses. Briefly.", "Fine, I'll sketch blueprints in here."],
        (Style::Builder, Debt) => &["Overbuilt. Again.", "Maybe one house fewer next time."],
        (Style::Builder, Bankrupt) => &["The scaffolding came down.", "Condemned. Well played."],
        (Style::Builder, Wins) => &["Every street a skyline. Good game!"],
        (Style::Builder, Wary) => &["Noted. I don't forget a slight.", "Careful. I build grudges as fast as hotels."],
        (Style::Builder, Hostile) => {
            &["That's it. Every auction, I'm coming for you.", "You want land? Over my scaffolding."]
        }
        (Style::Builder, Nemesis) => &["I'll put a hotel on every square you step on.", "No deals. Not now, not ever."],

        (Style::Trader, PaysRent) => &["Ouch. Want to make a deal about that?", "Put it on my tab."],
        (Style::Trader, GetsRent) => &["Business is business.", "A pleasure, as always."],
        (Style::Trader, Set) => &["See? Trading pays.", "The collection is complete."],
        (Style::Trader, Hotel) => &["Room rates are negotiable. Not really.", "Now open for business."],
        (Style::Trader, TurnsYouDown) => &["Come back with a better offer.", "Close, but not close enough."],
        (Style::Trader, DealWithYou) => &["Deal! Lovely doing business.", "Let's shake on it."],
        (Style::Trader, WinsAuction) => &["Sold, to the trader!", "A bargain, I'd say."],
        (Style::Trader, Jail) => &["Anyone want to trade places?", "I'll take calls from in here."],
        (Style::Trader, Debt) => &["Everything's for sale. Anyone?", "A liquidity problem. Offers welcome."],
        (Style::Trader, Bankrupt) => &["Out of things to trade.", "The market has spoken."],
        (Style::Trader, Wins) => &["Every deal paid off. Good game!"],
        (Style::Trader, Wary) => &["The others will love hearing about this.", "Your prices just went up, friend."],
        (Style::Trader, Hostile) => {
            &["I've found better partners. They're all at this table.", "Word gets around. Nobody's dealing with you."]
        }
        (Style::Trader, Nemesis) => {
            &["I'll sell the whole board to anyone but you.", "Every deal I make now is a deal against you."]
        }

        (Style::Hoarder, PaysRent) => &["Daylight robbery.", "Counting what's left. Twice."],
        (Style::Hoarder, GetsRent) => &["Into the vault it goes.", "Every coin counts."],
        (Style::Hoarder, Set) => &["Mine. All of it.", "A complete set. Not for sale."],
        (Style::Hoarder, Hotel) => &["Fine, I'll spend a little. Just this once.", "This had better pay for itself."],
        (Style::Hoarder, TurnsYouDown) => &["Not a chance.", "You'll have to do better than that."],
        (Style::Hoarder, DealWithYou) => &["I'll be counting that later.", "Agreed. Don't tell anyone what I paid."],
        (Style::Hoarder, WinsAuction) => &["Worth every coin. Probably.", "Got it cheap, I hope."],
        (Style::Hoarder, Jail) => &["Free room and board. Not bad.", "At least it's cheap in here."],
        (Style::Hoarder, Debt) => &["My savings! Gone!", "This is why I keep a cushion."],
        (Style::Hoarder, Bankrupt) => &["The vault is empty.", "Should have saved more."],
        (Style::Hoarder, Wins) => &["Patience and pocket money. Good game!"],
        (Style::Hoarder, Wary) => &["Hm. I'll remember that.", "Noted. In ink."],
        (Style::Hoarder, Hostile) => &["No. To whatever you're about to ask.", "We're done talking."],
        (Style::Hoarder, Nemesis) => {
            &["Whatever you want, I'll pay double to keep it from you.", "Not one coin, not one street. Ever."]
        }
    }
}

/// Who might speak about an event, about what, and whether it's big enough to
/// ignore the gap between remarks.
fn moment(e: &Event) -> Option<(u8, Moment, bool)> {
    Some(match e {
        Event::Paid { from, kind: PayKind::Rent, amount, .. } if *from != HUMAN && *amount >= config::REMARK_RENT => {
            (*from, Moment::PaysRent, false)
        }
        Event::Paid { from: HUMAN, to: Payee::Player(o), kind: PayKind::Rent, amount, .. }
            if *amount >= config::REMARK_RENT =>
        {
            (*o, Moment::GetsRent, false)
        }
        Event::SetCompleted { player, .. } => (*player, Moment::Set, true),
        Event::Built { player, level: 5, .. } => (*player, Moment::Hotel, true),
        Event::TradeRejected { trade } if trade.from == HUMAN => (trade.to, Moment::TurnsYouDown, false),
        Event::TradeDone { trade, .. } if trade.from == HUMAN => (trade.to, Moment::DealWithYou, false),
        Event::TradeDone { trade, .. } if trade.to == HUMAN => (trade.from, Moment::DealWithYou, false),
        Event::AuctionEnd { winner: Some(w), .. } => (*w, Moment::WinsAuction, false),
        Event::GoToJail { player, .. } => (*player, Moment::Jail, false),
        Event::InDebt { player, .. } => (*player, Moment::Debt, false),
        Event::Bankrupt { player, .. } => (*player, Moment::Bankrupt, true),
        Event::GameOver { winner: Some(w) } => (*w, Moment::Wins, true),
        Event::Mood { player, mood } => {
            let moment = match mood {
                Mood::Friendly => return None,
                Mood::Wary => Moment::Wary,
                Mood::Hostile => Moment::Hostile,
                Mood::Nemesis => Moment::Nemesis,
            };
            (*player, moment, true)
        }
        _ => return None,
    })
}

/// Call before the event goes into the log. Small things only get a remark
/// when that bot has been quiet for a while, so the log stays readable.
pub fn remark(m: &Match, e: &Event) -> Option<Remark> {
    let (player, moment, big) = moment(e)?;
    let style = m.game.players.get(player as usize)?.style;
    let options = lines(style, moment);
    if options.is_empty() {
        return None;
    }
    if !big {
        let round = m.game.human_turns;
        let spoke = m
            .log
            .iter()
            .rev()
            .take_while(|l| l.round + config::REMARK_GAP_ROUNDS > round)
            .any(|l| l.remark.as_ref().is_some_and(|r| r.player == player));
        if spoke {
            return None;
        }
    }
    let pick = (m.game.turn_no as usize + m.log.len()) % options.len();
    Some(Remark { player, text: options[pick].to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Rules;
    use crate::match_state::Difficulty;

    fn rent(from: u8, to: u8, amount: i64) -> Event {
        Event::Paid { from, to: Payee::Player(to), amount, kind: PayKind::Rent, pos: 39 }
    }

    fn table() -> Match {
        Match::new(Difficulty::Hard, Rules::default(), false, 1)
    }

    #[test]
    fn every_personality_has_a_line_for_every_moment() {
        use Moment::*;
        for style in [Style::Builder, Style::Trader, Style::Hoarder] {
            for moment in [
                PaysRent,
                GetsRent,
                Set,
                Hotel,
                TurnsYouDown,
                DealWithYou,
                WinsAuction,
                Jail,
                Debt,
                Bankrupt,
                Wins,
                Wary,
                Hostile,
                Nemesis,
            ] {
                assert!(!lines(style, moment).is_empty());
            }
        }
    }

    #[test]
    fn big_rent_gets_a_remark_and_small_rent_does_not() {
        let m = table();
        assert_eq!(remark(&m, &rent(3, 1, 149)), None);
        let r = remark(&m, &rent(3, 1, 150)).unwrap();
        assert_eq!(r.player, 3);
        assert!(lines(Style::Hoarder, Moment::PaysRent).contains(&r.text.as_str()));
        // Your rent to a bot: the owner speaks, you don't.
        assert_eq!(remark(&m, &rent(HUMAN, 2, 200)).unwrap().player, 2);
    }

    #[test]
    fn small_moments_wait_their_turn_but_big_ones_do_not() {
        let mut m = table();
        let e = rent(3, 1, 500);
        let said = remark(&m, &e);
        m.push_log(e.clone());
        m.log.last_mut().unwrap().remark = said;
        assert_eq!(remark(&m, &e), None, "Rose just spoke");
        assert!(remark(&m, &rent(2, 1, 500)).is_some(), "Jade hasn't");
        assert!(remark(&m, &Event::Bankrupt { player: 3, creditor: Payee::Bank }).is_some());
        m.game.human_turns += config::REMARK_GAP_ROUNDS;
        assert!(remark(&m, &e).is_some(), "the gap has passed");
    }

    #[test]
    fn the_human_never_speaks() {
        let m = table();
        assert_eq!(remark(&m, &Event::GoToJail { player: HUMAN, from: 30, three_doubles: false }), None);
    }
}
