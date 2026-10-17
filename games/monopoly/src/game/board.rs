//! The 40 spaces: prices and rents (US values on every board), and the names
//! and currency of the three boards.

use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Group {
    Brown,
    LightBlue,
    Pink,
    Orange,
    Red,
    Yellow,
    Green,
    DarkBlue,
    Railroad,
    Utility,
}

impl Group {
    pub const ALL: [Group; 10] = [
        Group::Brown,
        Group::LightBlue,
        Group::Pink,
        Group::Orange,
        Group::Red,
        Group::Yellow,
        Group::Green,
        Group::DarkBlue,
        Group::Railroad,
        Group::Utility,
    ];
    pub const STREETS: [Group; 8] = [
        Group::Brown,
        Group::LightBlue,
        Group::Pink,
        Group::Orange,
        Group::Red,
        Group::Yellow,
        Group::Green,
        Group::DarkBlue,
    ];

    pub fn members(self) -> &'static [u8] {
        match self {
            Group::Brown => &[1, 3],
            Group::LightBlue => &[6, 8, 9],
            Group::Pink => &[11, 13, 14],
            Group::Orange => &[16, 18, 19],
            Group::Red => &[21, 23, 24],
            Group::Yellow => &[26, 27, 29],
            Group::Green => &[31, 32, 34],
            Group::DarkBlue => &[37, 39],
            Group::Railroad => &[5, 15, 25, 35],
            Group::Utility => &[12, 28],
        }
    }

    pub fn is_street(self) -> bool {
        !matches!(self, Group::Railroad | Group::Utility)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Group::Brown => "Brown",
            Group::LightBlue => "Light blue",
            Group::Pink => "Pink",
            Group::Orange => "Orange",
            Group::Red => "Red",
            Group::Yellow => "Yellow",
            Group::Green => "Green",
            Group::DarkBlue => "Dark blue",
            Group::Railroad => "Transport",
            Group::Utility => "Utilities",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Go,
    Street,
    Railroad,
    Utility,
    Chance,
    Chest,
    Tax(u32),
    Jail,
    FreeParking,
    GoToJail,
}

#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub kind: Kind,
    pub group: Option<Group>,
    pub price: u32,
    /// Streets: rent with 0..=4 houses and with a hotel.
    pub rent: [u32; 6],
    pub house_cost: u32,
}

const fn street(group: Group, price: u32, rent: [u32; 6], house_cost: u32) -> Space {
    Space {
        kind: Kind::Street,
        group: Some(group),
        price,
        rent,
        house_cost,
    }
}

const fn plain(kind: Kind) -> Space {
    Space {
        kind,
        group: None,
        price: 0,
        rent: [0; 6],
        house_cost: 0,
    }
}

const RR: Space = Space {
    kind: Kind::Railroad,
    group: Some(Group::Railroad),
    price: 200,
    rent: [0; 6],
    house_cost: 0,
};
const UTIL: Space = Space {
    kind: Kind::Utility,
    group: Some(Group::Utility),
    price: 150,
    rent: [0; 6],
    house_cost: 0,
};

use Group::*;
pub static SPACES: [Space; 40] = [
    plain(Kind::Go),
    street(Brown, 60, [2, 10, 30, 90, 160, 250], 50),
    plain(Kind::Chest),
    street(Brown, 60, [4, 20, 60, 180, 320, 450], 50),
    plain(Kind::Tax(config::INCOME_TAX)),
    RR,
    street(LightBlue, 100, [6, 30, 90, 270, 400, 550], 50),
    plain(Kind::Chance),
    street(LightBlue, 100, [6, 30, 90, 270, 400, 550], 50),
    street(LightBlue, 120, [8, 40, 100, 300, 450, 600], 50),
    plain(Kind::Jail),
    street(Pink, 140, [10, 50, 150, 450, 625, 750], 100),
    UTIL,
    street(Pink, 140, [10, 50, 150, 450, 625, 750], 100),
    street(Pink, 160, [12, 60, 180, 500, 700, 900], 100),
    RR,
    street(Orange, 180, [14, 70, 200, 550, 750, 950], 100),
    plain(Kind::Chest),
    street(Orange, 180, [14, 70, 200, 550, 750, 950], 100),
    street(Orange, 200, [16, 80, 220, 600, 800, 1000], 100),
    plain(Kind::FreeParking),
    street(Red, 220, [18, 90, 250, 700, 875, 1050], 150),
    plain(Kind::Chance),
    street(Red, 220, [18, 90, 250, 700, 875, 1050], 150),
    street(Red, 240, [20, 100, 300, 750, 925, 1100], 150),
    RR,
    street(Yellow, 260, [22, 110, 330, 800, 975, 1150], 150),
    street(Yellow, 260, [22, 110, 330, 800, 975, 1150], 150),
    UTIL,
    street(Yellow, 280, [24, 120, 360, 850, 1025, 1200], 150),
    plain(Kind::GoToJail),
    street(Green, 300, [26, 130, 390, 900, 1100, 1275], 200),
    street(Green, 300, [26, 130, 390, 900, 1100, 1275], 200),
    plain(Kind::Chest),
    street(Green, 320, [28, 150, 450, 1000, 1200, 1400], 200),
    RR,
    plain(Kind::Chance),
    street(DarkBlue, 350, [35, 175, 500, 1100, 1300, 1500], 200),
    plain(Kind::Tax(config::LUXURY_TAX)),
    street(DarkBlue, 400, [50, 200, 600, 1400, 1700, 2000], 200),
];

pub const JAIL: u8 = 10;
pub const RAILROADS: [u8; 4] = [5, 15, 25, 35];
pub const UTILITIES: [u8; 2] = [12, 28];

pub fn space(pos: u8) -> &'static Space {
    &SPACES[pos as usize % 40]
}

pub fn is_ownable(pos: u8) -> bool {
    space(pos).group.is_some()
}

/// All 28 ownable positions in board order.
pub fn ownables() -> impl Iterator<Item = u8> {
    (0..40u8).filter(|&p| is_ownable(p))
}

pub fn price(pos: u8) -> i64 {
    space(pos).price as i64
}

pub fn mortgage_value(pos: u8) -> i64 {
    price(pos) / 2
}

/// 10% interest on the mortgage value, rounded up.
pub fn mortgage_interest(pos: u8) -> i64 {
    (mortgage_value(pos) * config::MORTGAGE_INTEREST_PCT + 99) / 100
}

pub fn unmortgage_cost(pos: u8) -> i64 {
    mortgage_value(pos) + mortgage_interest(pos)
}

pub fn house_cost(pos: u8) -> i64 {
    space(pos).house_cost as i64
}

/// The next railroad / utility forward from `pos`.
pub fn nearest(pos: u8, options: &[u8]) -> u8 {
    for step in 1..=40u8 {
        let p = (pos + step) % 40;
        if options.contains(&p) {
            return p;
        }
    }
    options[0]
}

// ---- The three boards ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BoardKind {
    #[default]
    Us,
    Uk,
    Mzansi,
}

const US_NAMES: [&str; 40] = [
    "GO",
    "Mediterranean Avenue",
    "Community Chest",
    "Baltic Avenue",
    "Income Tax",
    "Reading Railroad",
    "Oriental Avenue",
    "Chance",
    "Vermont Avenue",
    "Connecticut Avenue",
    "Jail",
    "St. Charles Place",
    "Electric Company",
    "States Avenue",
    "Virginia Avenue",
    "Pennsylvania Railroad",
    "St. James Place",
    "Community Chest",
    "Tennessee Avenue",
    "New York Avenue",
    "Free Parking",
    "Kentucky Avenue",
    "Chance",
    "Indiana Avenue",
    "Illinois Avenue",
    "B. & O. Railroad",
    "Atlantic Avenue",
    "Ventnor Avenue",
    "Water Works",
    "Marvin Gardens",
    "Go To Jail",
    "Pacific Avenue",
    "North Carolina Avenue",
    "Community Chest",
    "Pennsylvania Avenue",
    "Short Line",
    "Chance",
    "Park Place",
    "Luxury Tax",
    "Boardwalk",
];

const UK_NAMES: [&str; 40] = [
    "GO",
    "Old Kent Road",
    "Community Chest",
    "Whitechapel Road",
    "Income Tax",
    "King's Cross Station",
    "The Angel Islington",
    "Chance",
    "Euston Road",
    "Pentonville Road",
    "Jail",
    "Pall Mall",
    "Electric Company",
    "Whitehall",
    "Northumberland Avenue",
    "Marylebone Station",
    "Bow Street",
    "Community Chest",
    "Marlborough Street",
    "Vine Street",
    "Free Parking",
    "Strand",
    "Chance",
    "Fleet Street",
    "Trafalgar Square",
    "Fenchurch St. Station",
    "Leicester Square",
    "Coventry Street",
    "Water Works",
    "Piccadilly",
    "Go To Jail",
    "Regent Street",
    "Oxford Street",
    "Community Chest",
    "Bond Street",
    "Liverpool Street Station",
    "Chance",
    "Park Lane",
    "Super Tax",
    "Mayfair",
];

const ZA_NAMES: [&str; 40] = [
    "GO",
    "The Big Hole (Kimberley)",
    "Community Chest",
    "Addo Elephant Park",
    "Income Tax",
    "King Shaka International Airport",
    "Durban Beachfront",
    "Chance",
    "Florida Road (Morningside)",
    "uShaka Marine World",
    "Jail",
    "Drakensberg",
    "Electric Company",
    "The Oyster Box Hotel",
    "Kruger National Park",
    "Sandton Gautrain Station",
    "Cradle of Humankind",
    "Community Chest",
    "Gold Reef City",
    "Union Buildings",
    "Free Parking",
    "Nelson Mandela Square",
    "Chance",
    "4th Avenue (Parkhurst)",
    "Vilakazi Street",
    "O.R. Tambo International Airport",
    "Maboneng Precinct",
    "St. Francis Bay",
    "Water Works",
    "Robben Island",
    "Go To Jail",
    "Kirstenbosch Botanical Garden",
    "Chapman's Peak Drive",
    "Community Chest",
    "Boulders Beach",
    "Cape Town International Airport",
    "Chance",
    "V&A Waterfront",
    "Luxury Tax",
    "Table Mountain",
];

/// Labels drawn inside the board cells. Bottom and top rows: up to three
/// lines of 8; the side columns: one line of up to 12.
const US_CELLS: [&str; 40] = [
    "GO",
    "Mediter-\nranean\nAvenue",
    "",
    "Baltic\nAvenue",
    "",
    "Reading\nRailroad",
    "Oriental\nAvenue",
    "",
    "Vermont\nAvenue",
    "Connect-\nicut\nAvenue",
    "",
    "St. Charles",
    "Electric Co.",
    "States Ave.",
    "Virginia",
    "Penn. RR",
    "St. James",
    "Comm. Chest",
    "Tennessee",
    "New York",
    "",
    "Kentucky\nAvenue",
    "",
    "Indiana\nAvenue",
    "Illinois\nAvenue",
    "B. & O.\nRailroad",
    "Atlantic\nAvenue",
    "Ventnor\nAvenue",
    "Water\nWorks",
    "Marvin\nGardens",
    "",
    "Pacific",
    "N. Carolina",
    "Comm. Chest",
    "Penn. Ave.",
    "Short Line",
    "Chance",
    "Park Place",
    "Luxury Tax",
    "Boardwalk",
];

const UK_CELLS: [&str; 40] = [
    "GO",
    "Old Kent\nRoad",
    "",
    "White-\nchapel\nRoad",
    "",
    "King's\nCross\nStation",
    "The\nAngel\nIslingtn",
    "",
    "Euston\nRoad",
    "Penton-\nville\nRoad",
    "",
    "Pall Mall",
    "Electric Co.",
    "Whitehall",
    "Northumb'd",
    "Marylebone",
    "Bow Street",
    "Comm. Chest",
    "Marlborough",
    "Vine Street",
    "",
    "Strand",
    "",
    "Fleet\nStreet",
    "Trafal-\ngar\nSquare",
    "Fen-\nchurch\nSt. Stn",
    "Leices-\nter\nSquare",
    "Coventry\nStreet",
    "Water\nWorks",
    "Picca-\ndilly",
    "",
    "Regent St.",
    "Oxford St.",
    "Comm. Chest",
    "Bond Street",
    "Liverpool St",
    "Chance",
    "Park Lane",
    "Super Tax",
    "Mayfair",
];

const ZA_CELLS: [&str; 40] = [
    "GO",
    "The Big\nHole",
    "",
    "Addo\nElephant\nPark",
    "",
    "King\nShaka\nAirport",
    "Durban\nBeach-\nfront",
    "",
    "Florida\nRoad",
    "uShaka\nMarine\nWorld",
    "",
    "Drakensberg",
    "Electric Co.",
    "Oyster Box",
    "Kruger Park",
    "Gautrain",
    "Cradle",
    "Comm. Chest",
    "Gold Reef",
    "Union Bldgs",
    "",
    "Nelson\nMandela\nSquare",
    "",
    "4th\nAvenue",
    "Vilakazi\nStreet",
    "O.R.\nTambo\nAirport",
    "Maboneng\nPrecinct",
    "St.\nFrancis\nBay",
    "Water\nWorks",
    "Robben\nIsland",
    "",
    "Kirstenbsch",
    "Chapman's Pk",
    "Comm. Chest",
    "Boulders",
    "Cape Town",
    "Chance",
    "V&A Wharf",
    "Luxury Tax",
    "Table Mtn",
];

impl BoardKind {
    pub const ALL: [BoardKind; 3] = [BoardKind::Us, BoardKind::Uk, BoardKind::Mzansi];

    pub fn title(self) -> &'static str {
        match self {
            BoardKind::Us => "US (Atlantic City)",
            BoardKind::Uk => "UK (London)",
            BoardKind::Mzansi => "Mzansi (South Africa)",
        }
    }

    pub fn currency(self) -> &'static str {
        match self {
            BoardKind::Us => "$",
            BoardKind::Uk => "£",
            BoardKind::Mzansi => "M",
        }
    }

    pub fn name(self, pos: u8) -> &'static str {
        let names = match self {
            BoardKind::Us => &US_NAMES,
            BoardKind::Uk => &UK_NAMES,
            BoardKind::Mzansi => &ZA_NAMES,
        };
        names[pos as usize % 40]
    }

    pub fn cell_label(self, pos: u8) -> &'static str {
        let cells = match self {
            BoardKind::Us => &US_CELLS,
            BoardKind::Uk => &UK_CELLS,
            BoardKind::Mzansi => &ZA_CELLS,
        };
        cells[pos as usize % 40]
    }

    /// What a "railroad" is called on this board.
    pub fn railroad_word(self) -> &'static str {
        match self {
            BoardKind::Us => "Railroad",
            BoardKind::Uk => "Station",
            BoardKind::Mzansi => "transport hub",
        }
    }

    /// Whole amounts with thousands separators: `$1,500`, `-£20`.
    pub fn money(self, amount: i64) -> String {
        let digits = amount.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        let sign = if amount < 0 { "-" } else { "" };
        format!("{sign}{}{out}", self.currency())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_shape() {
        assert_eq!(ownables().count(), 28);
        let total: usize = Group::ALL.iter().map(|g| g.members().len()).sum();
        assert_eq!(total, 28);
        for g in Group::ALL {
            for &p in g.members() {
                assert_eq!(space(p).group, Some(g), "{p}");
            }
        }
        assert_eq!(price(39), 400);
        assert_eq!(space(4).kind, Kind::Tax(200));
        assert_eq!(space(38).kind, Kind::Tax(100));
        assert_eq!(nearest(7, &RAILROADS), 15);
        assert_eq!(nearest(36, &RAILROADS), 5);
        assert_eq!(nearest(22, &UTILITIES), 28);
        assert_eq!(unmortgage_cost(1), 33);
        assert_eq!(unmortgage_cost(39), 220);
    }

    #[test]
    fn mzansi_names_follow_the_brief() {
        let b = BoardKind::Mzansi;
        assert_eq!(b.name(1), "The Big Hole (Kimberley)");
        assert_eq!(b.name(9), "uShaka Marine World");
        assert_eq!(b.name(24), "Vilakazi Street");
        assert_eq!(b.name(31), "Kirstenbosch Botanical Garden");
        assert_eq!(b.name(39), "Table Mountain");
        assert_eq!(b.name(15), "Sandton Gautrain Station");
        assert_eq!(b.name(35), "Cape Town International Airport");
        assert_eq!(b.money(1500), "M1,500");
        assert_eq!(BoardKind::Uk.money(-20), "-£20");
        assert_eq!(BoardKind::Us.money(1_234_567), "$1,234,567");
    }

    #[test]
    fn cell_labels_fit() {
        for b in BoardKind::ALL {
            for pos in 0..40u8 {
                let label = b.cell_label(pos);
                let side = (11..20).contains(&pos) || (31..40).contains(&pos);
                for line in label.lines() {
                    let max = if side { 12 } else { 8 };
                    assert!(line.chars().count() <= max, "{b:?} {pos} {line:?}");
                }
                assert!(label.lines().count() <= 3);
                if side {
                    assert!(label.lines().count() <= 1, "{b:?} {pos}");
                }
            }
        }
    }
}
