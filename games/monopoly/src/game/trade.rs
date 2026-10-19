//! Trades: any mix of properties, cash and Get Out of Jail Free cards.

use super::board;
use super::{Game, Payee, PayKind, Phase};
use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Trade {
    pub from: u8,
    pub to: u8,
    /// Properties `from` hands over.
    pub give: Vec<u8>,
    /// Properties `to` hands over.
    pub get: Vec<u8>,
    pub give_cash: i64,
    pub get_cash: i64,
    pub give_cards: u8,
    pub get_cards: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeOffer {
    pub trade: Trade,
    /// 0 = fresh proposal, 1 = counter-offer, 2 = counter to a counter.
    pub depth: u8,
}

impl Trade {
    pub fn new(from: u8, to: u8) -> Trade {
        Trade {
            from,
            to,
            ..Default::default()
        }
    }

    /// The same deal seen from the other side.
    pub fn reversed(&self) -> Trade {
        Trade {
            from: self.to,
            to: self.from,
            give: self.get.clone(),
            get: self.give.clone(),
            give_cash: self.get_cash,
            get_cash: self.give_cash,
            give_cards: self.get_cards,
            get_cards: self.give_cards,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.give.is_empty()
            && self.get.is_empty()
            && self.give_cash == 0
            && self.get_cash == 0
            && self.give_cards == 0
            && self.get_cards == 0
    }

    /// Face value `from` gives: cash + printed prices + jail cards.
    pub fn face_given(&self) -> i64 {
        self.give_cash
            + self.give.iter().map(|&p| board::price(p)).sum::<i64>()
            + self.give_cards as i64 * config::JAIL_CARD_FACE_VALUE
    }

    pub fn face_received(&self) -> i64 {
        self.get_cash
            + self.get.iter().map(|&p| board::price(p)).sum::<i64>()
            + self.get_cards as i64 * config::JAIL_CARD_FACE_VALUE
    }

    /// Whether a Forced Trade may push this through.
    pub fn forced_allowed(&self) -> bool {
        self.face_received() as f64 <= self.face_given() as f64 * config::FORCED_TRADE_MAX_RATIO
            && !self.is_empty()
    }

    /// Mortgage interest each side pays on mortgaged properties it receives.
    pub fn fees(&self, g: &Game) -> (i64, i64) {
        let fee = |props: &[u8]| -> i64 {
            props
                .iter()
                .filter(|&&p| g.props[p as usize].mortgaged)
                .map(|&p| board::mortgage_interest(p))
                .sum()
        };
        (fee(&self.get), fee(&self.give))
    }

    pub fn validate(&self, g: &Game) -> Result<(), &'static str> {
        let n = g.players.len() as u8;
        if self.from == self.to || self.from >= n || self.to >= n {
            return Err("pick someone to trade with");
        }
        let (a, b) = (&g.players[self.from as usize], &g.players[self.to as usize]);
        if a.bankrupt || b.bankrupt {
            return Err("that player is out of the game");
        }
        if self.is_empty() {
            return Err("the trade is empty");
        }
        if self.give_cash < 0 || self.get_cash < 0 {
            return Err("cash can't be negative");
        }
        let mut seen = Vec::new();
        for (props, owner) in [(&self.give, self.from), (&self.get, self.to)] {
            for &p in props.iter() {
                if !board::is_ownable(p) || seen.contains(&p) {
                    return Err("invalid property");
                }
                seen.push(p);
                if g.props[p as usize].owner != Some(owner) {
                    return Err("a property isn't theirs to trade");
                }
                if let Some(grp) = board::space(p).group
                    && grp.is_street()
                    && g.group_has_buildings(grp)
                {
                    return Err("sell the buildings in a set before trading it");
                }
            }
        }
        if a.cash < self.give_cash || b.cash < self.get_cash {
            return Err("not enough cash for that");
        }
        if (a.cards.len() as u8) < self.give_cards || (b.cards.len() as u8) < self.get_cards {
            return Err("not enough jail cards");
        }
        let (fee_a, fee_b) = self.fees(g);
        let after_a = a.cash - self.give_cash + self.get_cash - fee_a;
        let after_b = b.cash - self.get_cash + self.give_cash - fee_b;
        if after_a < 0 || after_b < 0 {
            return Err("can't afford the mortgage interest");
        }
        // Mid-auction the top bidder must still be able to pay their bid.
        if let Phase::Auction(au) = &g.phase
            && let Some(l) = au.leader
            && ((l == self.from && after_a < au.high) || (l == self.to && after_b < au.high))
        {
            return Err("the top bidder must keep enough cash for their bid");
        }
        Ok(())
    }
}

impl Game {
    /// Executes a validated trade, including the 10% interest on mortgaged
    /// properties changing hands.
    pub(super) fn execute_trade(&mut self, t: &Trade) {
        let before = self.monopolies();
        let (fa, fb) = t.fees(self);
        let (from, to) = (t.from as usize, t.to as usize);
        self.players[from].cash += t.get_cash - t.give_cash;
        self.players[to].cash += t.give_cash - t.get_cash;
        for &p in &t.give {
            self.props[p as usize].owner = Some(t.to);
        }
        for &p in &t.get {
            self.props[p as usize].owner = Some(t.from);
        }
        for _ in 0..t.give_cards {
            if let Some(c) = self.players[from].cards.pop() {
                self.players[to].cards.push(c);
            }
        }
        for _ in 0..t.get_cards {
            if let Some(c) = self.players[to].cards.pop() {
                self.players[from].cards.push(c);
            }
        }
        for (who, fee) in [(t.from, fa), (t.to, fb)] {
            if fee > 0 {
                self.players[who as usize].cash -= fee;
                self.emit(super::Event::Paid {
                    from: who,
                    to: Payee::Bank,
                    amount: fee,
                    kind: PayKind::Interest,
                    pos: 0,
                });
            }
        }
        self.announce_new_sets(&before);
    }
}
