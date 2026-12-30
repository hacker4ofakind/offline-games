//! Badges: one-off token rewards. A game lists its own by implementing
//! [`Badge`]; keeping, awarding and announcing them happens here, drawing
//! them in [`crate::ui::badges`].

use crate::app::{Game, Services};
use crate::progress::Progression;
use crate::sound::sfx;
use crate::ui::theme;
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

const BRONZE: Color = Color::Rgb(205, 133, 72);
const SILVER: Color = Color::Rgb(196, 202, 214);
const GOLD: Color = Color::Rgb(255, 198, 66);
const VIOLET: Color = Color::Rgb(214, 190, 255);

/// More new badges than this at once share one toast.
const TOASTS_AT_ONCE: usize = 3;

pub trait Badge: Copy + Eq + std::fmt::Debug + 'static {
    /// The lifetime statistics career badges read.
    type Stats;
    const ALL: &'static [Self];
    /// Titles of the rows on the Badges screen.
    const SECTIONS: &'static [&'static str];
    /// The most tokens a bronze, silver and gold badge pays; above that the
    /// frame is the rarest's pale violet.
    const GRADES: [u64; 3];

    /// Index into `SECTIONS`.
    fn section(self) -> usize;
    fn name(self) -> &'static str;
    fn about(self) -> String;
    /// Single-width, and only from blocks, box drawing, arrows and simple
    /// shapes: symbols a terminal font lacks get borrowed from another font
    /// and sit off-centre in the emblem.
    fn icon(self) -> &'static str;
    fn tokens(self) -> u64;
    /// For a career badge: its tiers, lowest first, and which one it is.
    fn tiers(self) -> Option<([Self; 3], usize)>;
    /// For a career badge: the total so far, and what this tier needs.
    fn target(self, st: &Self::Stats) -> Option<(i64, i64)>;

    /// Whether the statistics alone have earned it.
    fn reached(self, st: &Self::Stats) -> bool {
        self.target(st).is_some_and(|(now, need)| now >= need)
    }

    /// Bronze, silver, gold or violet: by tier for career badges, by reward
    /// for the others.
    fn frame(self) -> Color {
        if let Some((_, tier)) = self.tiers() {
            return [BRONZE, SILVER, GOLD][tier];
        }
        let grade = Self::GRADES.iter().position(|&most| self.tokens() <= most);
        [BRONZE, SILVER, GOLD, VIOLET][grade.unwrap_or(3)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarnedBadge<B> {
    pub badge: B,
    /// Wall-clock ms.
    pub at: u64,
    /// Shown on the Badges screen since it was earned.
    pub seen: bool,
}

/// A profile that keeps badges: it only says where they and the statistics are.
pub trait Collector: Progression {
    type Badge: Badge;
    fn earned(&self) -> &Vec<EarnedBadge<Self::Badge>>;
    fn earned_mut(&mut self) -> &mut Vec<EarnedBadge<Self::Badge>>;
    fn career_stats(&self) -> &<Self::Badge as Badge>::Stats;

    fn has(&self, b: Self::Badge) -> bool {
        self.earned().iter().any(|e| e.badge == b)
    }

    /// Gives a badge and its tokens, once. Whether it was new.
    fn award(&mut self, b: Self::Badge, now: u64) -> bool {
        if self.has(b) {
            return false;
        }
        self.earned_mut().push(EarnedBadge { badge: b, at: now, seen: false });
        self.earn_tokens(b.tokens());
        true
    }

    /// Badges the statistics have reached and that are new.
    fn award_career(&mut self, now: u64) -> Vec<Self::Badge> {
        let all = Self::Badge::ALL.iter().copied();
        let reached: Vec<_> = all.filter(|b| b.reached(self.career_stats())).collect();
        reached.into_iter().filter(|&b| self.award(b, now)).collect()
    }

    /// The next tier of each career badge with its total and what it needs,
    /// the closest first.
    fn next_tiers(&self) -> Vec<(Self::Badge, i64, i64)> {
        let mut next: Vec<_> = Self::Badge::ALL
            .iter()
            .filter(|b| {
                b.tiers().is_some_and(|(family, tier)| !self.has(**b) && family[..tier].iter().all(|&t| self.has(t)))
            })
            .filter_map(|&b| b.target(self.career_stats()).map(|(now, need)| (b, now.min(need), need)))
            .collect();
        next.sort_by(|a, b| (b.1 as f64 / b.2 as f64).total_cmp(&(a.1 as f64 / a.2 as f64)));
        next
    }

    /// The main menu's entry.
    fn badges_label(&self) -> String {
        let new = self.earned().iter().filter(|e| !e.seen).count();
        let mut label = format!("Badges  ({} of {})", self.earned().len(), Self::Badge::ALL.len());
        if new > 0 {
            label.push_str(&format!("  ·  {new} new"));
        }
        label
    }
}

/// Toasts for badges just earned, with a sound.
pub fn announce<G: Game, B: Badge>(s: &mut Services<G>, new: &[B]) {
    if new.is_empty() {
        return;
    }
    s.play(sfx::LEVEL_UP);
    if new.len() > TOASTS_AT_ONCE {
        let tokens: u64 = new.iter().map(|b| b.tokens()).sum();
        s.toast(format!("{} badges earned  ·  +{tokens} tokens", new.len()), theme::GOLD);
        return;
    }
    for b in new {
        s.toast(format!("Badge earned: {} {}  ·  +{} tokens", b.icon(), b.name(), b.tokens()), theme::GOLD);
    }
}
