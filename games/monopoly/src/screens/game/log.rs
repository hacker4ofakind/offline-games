//! Turning engine events into event-log lines (coloured segments). The log
//! keeps the events themselves, so the text follows the chosen board.

use crate::bot::hard::TradeSearch;
use crate::game::board::BoardKind;
use crate::game::cards::{self, DeckKind};
use crate::game::trade::Trade;
use crate::game::{Action, CollectWhy, DiceWhy, Event, HUMAN, LeaveHow, PayKind, Payee};
use crate::ui::board::{piece, seat_name};
use crate::ui::theme;
use ratatui::style::Color;

pub type Seg = (String, Color);

fn who(p: u8, skin: Option<usize>) -> Seg {
    let (glyph, color) = piece(p, skin);
    (format!("{glyph} {}", seat_name(p)), color)
}

fn t(s: impl Into<String>) -> Seg {
    (s.into(), theme::TEXT)
}

fn dim(s: impl Into<String>) -> Seg {
    (s.into(), theme::DIM)
}

fn gold(s: impl Into<String>) -> Seg {
    (s.into(), theme::GOLD)
}

fn place(b: BoardKind, pos: u8) -> Seg {
    (b.name(pos).to_string(), Color::Rgb(206, 214, 236))
}

/// "Vermont Avenue, $50" style list of what one side hands over.
pub fn side_list(b: BoardKind, props: &[u8], cash: i64, cards: u8) -> String {
    let mut parts: Vec<String> = props.iter().map(|&p| b.name(p).to_string()).collect();
    if cash > 0 {
        parts.push(b.money(cash));
    }
    if cards > 0 {
        parts.push(if cards == 1 { "a jail card".into() } else { format!("{cards} jail cards") });
    }
    if parts.is_empty() { "nothing".into() } else { parts.join(", ") }
}

/// "pays" becomes "pay" when you're the one doing it.
fn second_person(phrase: &str) -> String {
    let lead = phrase.len() - phrase.trim_start().len();
    let (space, rest) = phrase.split_at(lead);
    let (word, tail) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
    let w = match word {
        "is" => "are".to_string(),
        "has" => "have".to_string(),
        _ if word.ends_with("ies") => format!("{}y", &word[..word.len() - 3]),
        _ if ["sses", "shes", "ches", "xes", "oes"].iter().any(|e| word.ends_with(e)) => {
            word[..word.len() - 2].to_string()
        }
        _ if word.ends_with('s') && !word.ends_with("ss") && word.len() > 2 => word[..word.len() - 1].to_string(),
        _ => word.to_string(),
    };
    format!("{space}{w}{}", tail.replace(" and walks ", " and walk "))
}

fn verb(p: u8, phrase: &str) -> String {
    if p == HUMAN { second_person(phrase) } else { phrase.to_string() }
}

/// The advisor's answer, in words.
pub fn advice_text(a: &Action, limit: Option<i64>, b: BoardKind) -> String {
    let deal = |t: &Trade| {
        format!(
            "you give {}, you get {}",
            side_list(b, &t.give, t.give_cash, t.give_cards),
            side_list(b, &t.get, t.get_cash, t.get_cards)
        )
    };
    let said = match a {
        Action::Roll => "Roll.".to_string(),
        Action::PayJail => "Pay to leave jail.".to_string(),
        Action::UseJailCard => "Use your jail card.".to_string(),
        Action::Buy => "Buy it.".to_string(),
        Action::Decline => "Don't buy it.".to_string(),
        Action::Bid(_) => format!("Bid, up to {}.", b.money(limit.unwrap_or(0))),
        Action::Pass => "Drop out of the auction.".to_string(),
        Action::Pay => "Pay it.".to_string(),
        Action::EndTurn => "Nothing more to do: end your turn.".to_string(),
        Action::Build(p) => format!("Build on {}.", b.name(*p)),
        Action::Sell(p) => format!("Sell a building on {}.", b.name(*p)),
        Action::Mortgage(p) => format!("Mortgage {}.", b.name(*p)),
        Action::Unmortgage(p) => format!("Lift the mortgage on {}.", b.name(*p)),
        Action::Propose(t, _) => format!("Offer {}: {}.", seat_name(t.to), deal(t)),
        Action::Accept => "Accept.".to_string(),
        Action::Reject => "Reject.".to_string(),
        Action::Counter(t) => format!("Counter: {}.", deal(t)),
        Action::Bankrupt | Action::BankruptWatch => "There's no saving it: go bankrupt.".to_string(),
        Action::Reroll | Action::SkipPayment => "Spend a token.".to_string(),
    };
    format!("Hard would say: {said}")
}

/// Why the advisor gave your payment back.
pub fn no_trade_text(why: &TradeSearch) -> String {
    let reason = match why {
        TradeSearch::NotWorthIt(edge) if *edge > 0.0 => {
            format!("the best deal adds only {:.1}% to your chance of winning", edge * 100.0)
        }
        TradeSearch::NotWorthIt(_) => "every deal would lower your chance of winning".to_string(),
        TradeSearch::OutOfReach => {
            "the deals that would help cost more than you can safely spend, or were just turned down".to_string()
        }
        _ => "no deal would help a set of yours".to_string(),
    };
    format!("No good trade right now: {reason}. Refunded.")
}

fn trade_summary(tr: &Trade, b: BoardKind, skin: Option<usize>) -> Vec<Seg> {
    vec![
        who(tr.from, skin),
        t(verb(tr.from, " gets ")),
        t(side_list(b, &tr.get, tr.get_cash, tr.get_cards)),
        dim("; "),
        who(tr.to, skin),
        t(verb(tr.to, " gets ")),
        t(side_list(b, &tr.give, tr.give_cash, tr.give_cards)),
    ]
}

pub fn describe(e: &Event, b: BoardKind, skin: Option<usize>) -> Vec<Seg> {
    let mut v = describe_raw(e, b, skin);
    if v.len() >= 2 && v[0].0 == who(HUMAN, skin).0 {
        v[1].0 = second_person(&v[1].0);
    }
    v
}

fn describe_raw(e: &Event, b: BoardKind, skin: Option<usize>) -> Vec<Seg> {
    let m = |n: i64| b.money(n);
    match e {
        Event::TurnStart { player } => {
            let (_, color) = piece(*player, skin);
            let name =
                if *player == HUMAN { "Your turn".to_string() } else { format!("{}'s turn", seat_name(*player)) };
            vec![(format!("── {name} ──"), arcade::anim::mix(color, theme::FAINT, 0.35))]
        }
        Event::Dice { player, a, b: d2, why } => {
            let doubles = if a == d2 && *why != DiceWhy::Utility { "  doubles!" } else { "" };
            let verb = match why {
                DiceWhy::Move => " rolled ",
                DiceWhy::Jail => " tries for doubles: ",
                DiceWhy::Utility => " throws for the utility: ",
            };
            vec![who(*player, skin), dim(verb), t(format!("{a} + {d2}")), gold(doubles)]
        }
        Event::Rerolled { player } => vec![who(*player, skin), gold(" spends a token to roll again")],
        Event::Move { player, to, steps, .. } => {
            if *steps < 0 {
                vec![who(*player, skin), dim(" goes back to "), place(b, *to)]
            } else {
                vec![who(*player, skin), dim(" → "), place(b, *to)]
            }
        }
        Event::Salary { player, amount } => {
            vec![who(*player, skin), dim(" passes GO: "), (format!("+{}", m(*amount)), theme::GREEN)]
        }
        Event::GoToJail { player, three_doubles, .. } => {
            let why = if *three_doubles { " rolled three doubles: off to jail!" } else { " goes to jail!" };
            vec![who(*player, skin), (why.into(), theme::RED)]
        }
        Event::FreeLanding { player, pos, unowned } => {
            let what = if *unowned { ": doubles, so no buying it" } else { ": doubles, so no rent" };
            vec![who(*player, skin), dim(" lands on "), place(b, *pos), gold(what)]
        }
        Event::LeftJail { player, how } => {
            let how = match how {
                LeaveHow::Paid => format!(" pays {} and leaves jail", m(crate::config::JAIL_FINE)),
                LeaveHow::Card => " uses a Get Out of Jail Free card".into(),
                LeaveHow::Doubles => " rolls doubles and walks out of jail".into(),
                LeaveHow::Forced => format!(" pays {} after three tries", m(crate::config::JAIL_FINE)),
            };
            vec![who(*player, skin), t(how)]
        }
        Event::LockedOut { player, pos, waiting } => vec![
            who(*player, skin),
            dim(" can't buy "),
            place(b, *pos),
            dim(format!(" until {} passes GO", seat_name(*waiting))),
        ],
        Event::JailFail { player, attempt } => {
            vec![who(*player, skin), dim(format!(" stays in jail ({attempt}/3)"))]
        }
        Event::Card { player, deck, card } => {
            let color = if *deck == DeckKind::Chance { Color::Rgb(244, 172, 44) } else { theme::CALM };
            let title = if *deck == DeckKind::Chance { "Chance" } else { "Community Chest" };
            vec![who(*player, skin), dim(" draws "), (format!("{title}: "), color), t(cards::text(*deck, *card, b))]
        }
        Event::Bought { player, pos, price } => {
            vec![who(*player, skin), t(" buys "), place(b, *pos), dim(format!(" for {}", m(*price)))]
        }
        Event::Declined { player, pos } => vec![who(*player, skin), dim(" passes on "), place(b, *pos)],
        Event::Paid { from, to, amount, kind, pos } => match (kind, to) {
            (PayKind::Rent, Payee::Player(o)) => vec![
                who(*from, skin),
                t(" pays "),
                (m(*amount), theme::RED),
                t(" rent to "),
                who(*o, skin),
                dim(format!(" ({})", b.name(*pos))),
            ],
            (PayKind::Tax, _) => {
                vec![who(*from, skin), t(" pays "), (m(*amount), theme::RED), dim(format!(" {}", b.name(*pos)))]
            }
            (PayKind::Card, Payee::Player(o)) => {
                vec![who(*from, skin), t(" pays "), (m(*amount), theme::RED), t(" to "), who(*o, skin)]
            }
            (PayKind::Card, _) => vec![who(*from, skin), t(" pays "), (m(*amount), theme::RED)],
            (PayKind::Interest, _) => {
                vec![who(*from, skin), dim(" pays "), (m(*amount), theme::RED), dim(" mortgage interest")]
            }
            (PayKind::JailFine, _) | (PayKind::Rent, Payee::Bank) => Vec::new(),
        },
        Event::Collected { player, amount, why } => match why {
            CollectWhy::Card => vec![who(*player, skin), t(" collects "), (m(*amount), theme::GREEN)],
            CollectWhy::Pot => {
                vec![who(*player, skin), gold(" wins the Free Parking jackpot: "), (m(*amount), theme::GREEN)]
            }
            CollectWhy::Auction => {
                vec![who(*player, skin), t(" collects "), (m(*amount), theme::GREEN), dim(" from the auction")]
            }
        },
        Event::Skipped { player, amount, .. } => {
            vec![who(*player, skin), gold(format!(" skips paying {} with a token", m(*amount)))]
        }
        Event::Built { player, pos, level } => {
            let what = if *level == 5 { "a hotel".to_string() } else { format!("house {level}") };
            vec![who(*player, skin), t(format!(" builds {what} on ")), place(b, *pos)]
        }
        Event::Sold { player, pos, refund, .. } => {
            vec![who(*player, skin), dim(" sells a building on "), place(b, *pos), dim(format!(" (+{})", m(*refund)))]
        }
        Event::Mortgaged { player, pos, amount } => {
            vec![who(*player, skin), dim(" mortgages "), place(b, *pos), dim(format!(" (+{})", m(*amount)))]
        }
        Event::Unmortgaged { player, pos, cost } => {
            vec![who(*player, skin), dim(" lifts the mortgage on "), place(b, *pos), dim(format!(" ({})", m(*cost)))]
        }
        Event::AuctionStart { pos } => vec![gold("Auction: "), place(b, *pos)],
        Event::Bid { player, amount } => vec![who(*player, skin), dim(" bids "), t(m(*amount))],
        Event::AuctionPass { player } => vec![who(*player, skin), dim(" drops out")],
        Event::AuctionEnd { pos, winner, amount } => match winner {
            Some(w) => vec![who(*w, skin), t(" wins "), place(b, *pos), t(format!(" for {}", m(*amount)))],
            None => vec![dim("No bids: "), place(b, *pos), dim(" stays with the bank")],
        },
        Event::TradeProposed { trade, depth } => {
            let what = if *depth == 0 { " offers a trade to " } else { " counters to " };
            vec![who(trade.from, skin), dim(what), who(trade.to, skin)]
        }
        Event::TradeDone { trade, forced } => {
            let mut v = vec![(if *forced { "Forced trade: " } else { "Trade: " }.to_string(), theme::GOLD)];
            v.extend(trade_summary(trade, b, skin));
            v
        }
        Event::TradeRejected { trade } => {
            vec![who(trade.to, skin), dim(" turns down "), who(trade.from, skin), dim("'s offer")]
        }
        Event::SetCompleted { player, group } => {
            vec![who(*player, skin), gold(format!(" completes the {} set!", group.name().to_lowercase()))]
        }
        Event::InDebt { player, amount } => {
            vec![who(*player, skin), (format!(" owes {} and must raise cash", m(*amount)), theme::RED)]
        }
        Event::Bankrupt { player, creditor } => {
            let to = match creditor {
                Payee::Player(c) => {
                    let mut v = vec![dim(" Everything goes to "), who(*c, skin)];
                    v.insert(0, (" is bankrupt!".into(), theme::RED));
                    v
                }
                Payee::Bank => vec![(" is bankrupt!".into(), theme::RED), dim(" Everything goes back to the bank.")],
            };
            let mut v = vec![who(*player, skin)];
            v.extend(to);
            v
        }
        Event::GameOver { winner } => match winner {
            Some(w) => vec![who(*w, skin), gold(" wins the match!")],
            None => vec![(String::from("Game over"), theme::RED)],
        }, // Only the bot's remark shows.
        Event::Mood { .. } => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn you_get_second_person_verbs() {
        assert_eq!(second_person(" pays "), " pay ");
        assert_eq!(second_person(" passes GO: "), " pass GO: ");
        assert_eq!(second_person(" goes to jail!"), " go to jail!");
        assert_eq!(second_person(" tries for doubles: "), " try for doubles: ");
        assert_eq!(second_person(" is bankrupt!"), " are bankrupt!");
        assert_eq!(second_person(" mortgages "), " mortgage ");
        assert_eq!(second_person(" rolled "), " rolled ");
        assert_eq!(second_person(" rolls doubles and walks out of jail"), " roll doubles and walk out of jail");
        let line = describe(
            &Event::Paid { from: HUMAN, to: Payee::Bank, amount: 200, kind: PayKind::Tax, pos: 4 },
            BoardKind::Us,
            None,
        );
        let text: String = line.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(text, "● You pay $200 Income Tax");
    }
}
