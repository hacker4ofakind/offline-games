//! Title deed cards: rent table, building and mortgage costs, owner.

use super::board::{on_band, piece, seat_name};
use super::{bold, clip, fg, group_color, panel, put, put_right, set_bg, theme};
use crate::game::View;
use crate::game::board::{self, BoardKind, Group, Kind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub const DEED_W: u16 = 34;
pub const DEED_H: u16 = 16;

pub fn draw_deed(buf: &mut Buffer, x: i32, y: i32, pos: u8, b: BoardKind, view: &View, skin: Option<usize>) {
    let sp = board::space(pos);
    let r = Rect::new(x.max(0) as u16, y.max(0) as u16, DEED_W, DEED_H);
    let grp = sp.group.unwrap_or(Group::Railroad);
    let border = if grp.is_street() { group_color(grp) } else { theme::PANEL };
    panel(buf, r, border, None, Some(theme::MODAL_BG));
    let (x0, w) = (x + 2, DEED_W as i32 - 4);
    let right = x + DEED_W as i32 - 3;
    let money = |n: i64| b.money(n);
    let mut row = y + 1;
    // Header band.
    let band = if grp.is_street() { group_color(grp) } else { theme::TRACK };
    for k in 0..2 {
        set_bg(buf, x + 1, row + k, DEED_W as i32 - 2, band);
    }
    let ink = if grp.is_street() { on_band(grp) } else { theme::TEXT };
    let kind = match sp.kind {
        Kind::Railroad => b.railroad_word().to_uppercase(),
        Kind::Utility => "UTILITY".into(),
        _ => "TITLE DEED".into(),
    };
    let center = |s: &str| x + (DEED_W as i32 - s.chars().count() as i32) / 2;
    put(buf, center(&kind), row, &kind, fg(ink).bg(band));
    let name = clip(&b.name(pos).to_uppercase(), w as usize);
    put(buf, center(&name), row + 1, &name, bold(ink).bg(band));
    row += 3;
    let line = |buf: &mut Buffer, row: i32, l: &str, v: String, hi: bool| {
        let st = if hi { bold(theme::GOLD) } else { fg(theme::TEXT) };
        put(buf, x0, row, l, st);
        put_right(buf, right, row, &v, st);
    };
    let prop = view.props[pos as usize];
    match sp.kind {
        Kind::Street => {
            let owner_set =
                prop.owner.is_some_and(|o| grp.members().iter().all(|&m| view.props[m as usize].owner == Some(o)));
            let h = prop.houses;
            line(buf, row, "Rent", money(sp.rent[0] as i64), prop.owner.is_some() && h == 0 && !owner_set);
            line(buf, row + 1, "With the colour set", money(2 * sp.rent[0] as i64), h == 0 && owner_set);
            for k in 1..=4u8 {
                let label = if k == 1 { "With 1 house".to_string() } else { format!("With {k} houses") };
                line(buf, row + 1 + k as i32, &label, money(sp.rent[k as usize] as i64), h == k);
            }
            line(buf, row + 6, "With a HOTEL", money(sp.rent[5] as i64), h == 5);
            put(
                buf,
                x0,
                row + 8,
                &format!("Each house or hotel costs {}", money(sp.house_cost as i64)),
                fg(theme::DIM),
            );
        }
        Kind::Railroad => {
            let n = prop
                .owner
                .map(|o| board::RAILROADS.iter().filter(|&&r| view.props[r as usize].owner == Some(o)).count())
                .unwrap_or(0);
            for k in 1..=4usize {
                let label = if k == 1 { "Rent".to_string() } else { format!("If {k} are owned") };
                line(buf, row + k as i32 - 1, &label, money(25 << (k - 1)), n == k);
            }
        }
        Kind::Utility => {
            let n = prop
                .owner
                .map(|o| board::UTILITIES.iter().filter(|&&r| view.props[r as usize].owner == Some(o)).count())
                .unwrap_or(0);
            put(buf, x0, row, "One utility owned:", fg(theme::TEXT));
            put(buf, x0, row + 1, "  rent is 4x the dice", if n == 1 { bold(theme::GOLD) } else { fg(theme::TEXT) });
            put(buf, x0, row + 3, "Both utilities owned:", fg(theme::TEXT));
            put(buf, x0, row + 4, "  rent is 10x the dice", if n == 2 { bold(theme::GOLD) } else { fg(theme::TEXT) });
        }
        _ => {}
    }
    let foot = y + DEED_H as i32 - 3;
    put(buf, x0, foot, &format!("Price {}", money(sp.price as i64)), fg(theme::DIM));
    put_right(buf, right, foot, &format!("Mortgage {}", money(board::mortgage_value(pos))), fg(theme::DIM));
    let owner = match prop.owner {
        Some(o) => {
            let (glyph, color) = piece(o, skin);
            let extra = match (prop.mortgaged, prop.houses) {
                (true, _) => " · mortgaged".to_string(),
                (_, 5) => " · hotel".to_string(),
                (_, 0) => String::new(),
                (_, 1) => " · 1 house".to_string(),
                (_, n) => format!(" · {n} houses"),
            };
            (format!("{glyph} {}{extra}", seat_name(o)), bold(color))
        }
        None => ("For sale by the bank".to_string(), fg(theme::GREEN)),
    };
    put(buf, x0, foot + 1, &clip(&owner.0, w as usize), owner.1);
}
