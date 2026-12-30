use crate::app::{ModalKind, Nav, Services, render_status_strip, to_menu};
use crate::config::SKINS;
use crate::profile::ShopItem;
use crate::sound::sfx;
use crate::ui::board::piece;
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, put_right, theme};
use arcade::anim::{self, ease_out_back, mix, progress, pulse};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

pub struct ShopScreen {
    /// 0 = items, 1 = skins.
    col: usize,
    row: [usize; 2],
    moved_at: Instant,
    denied_at: Option<Instant>,
    shown_tokens: f32,
}

impl ShopScreen {
    pub fn new(s: &Services) -> Self {
        ShopScreen { col: 0, row: [0, 0], moved_at: s.now, denied_at: None, shown_tokens: s.save.profile.tokens as f32 }
    }

    pub fn update(&mut self, s: &mut Services) -> Nav {
        // The balance counts down smoothly after a purchase.
        let target = s.save.profile.tokens as f32;
        self.shown_tokens += (target - self.shown_tokens) * 0.12;
        if (target - self.shown_tokens).abs() < 0.5 {
            self.shown_tokens = target;
        }
        // Breaks lock the shop (the app moves to the menu when one starts).
        if s.on_break() {
            return to_menu(s);
        }
        Nav::Stay
    }

    fn rows(&self, col: usize) -> usize {
        if col == 0 { ShopItem::ITEMS.len() } else { SKINS.len() + 1 }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let n = self.rows(self.col);
        let r = &mut self.row[self.col];
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => {
                *r = (*r + n - 1) % n;
                self.moved_at = s.now;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                *r = (*r + 1) % n;
                self.moved_at = s.now;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::Char('h' | 'l') => {
                self.col = 1 - self.col;
                self.moved_at = s.now;
            }
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let p = &mut s.save.profile;
                let item = if self.col == 0 {
                    ShopItem::ITEMS[*r]
                } else if *r == 0 {
                    p.skin = None;
                    s.play(sfx::CLICK);
                    s.toast("Equipped the classic piece.", theme::PLAYER);
                    s.dirty = true;
                    return Nav::Stay;
                } else {
                    let i = *r - 1;
                    if p.owns_skin(i) {
                        p.skin = Some(i);
                        s.play(sfx::CLICK);
                        s.toast(format!("Equipped {} {}.", SKINS[i].0, SKINS[i].1), theme::PLAYER);
                        s.dirty = true;
                        return Nav::Stay;
                    }
                    ShopItem::Skin(i)
                };
                if s.save.profile.tokens >= item.cost() {
                    s.open_modal(ModalKind::Buy(item));
                } else {
                    self.denied_at = Some(s.now);
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let now = s.now;
        let p = &s.save.profile;
        render_status_strip(buf, c, c.y as i32, s, "Shop");
        let top = c.y as i32 + 2 + ((c.height as i32 - 44) / 2).max(0);

        // Big token balance.
        let bal = format!("{}", self.shown_tokens.round() as u64);
        let w = bigtext::width(&bal);
        let x = c.x as i32 + (c.width as i32 - w) / 2;
        bigtext::draw(buf, x, top, &bal, |col, row| {
            mix(
                theme::GOLD,
                anim::hsv(0.12, 0.3, 1.0),
                0.5 + 0.5 * ((t * 2.5 - col as f32 * 0.3 + row as f32 * 0.2).sin()),
            )
        });
        put_centered(buf, c, top + 6, "tokens  ·  earned by levelling up  ·  each game has its own", fg(theme::GOLD));

        let total_w = 150i32.min(c.width as i32 - 4);
        let left_w = total_w * 58 / 100;
        let right_w = total_w - left_w - 3;
        let lx = c.x as i32 + (c.width as i32 - total_w) / 2;
        let rx = lx + left_w + 3;
        let y0 = top + 8;

        let shake = |sel: bool| -> i32 {
            if !sel {
                return 0;
            }
            self.denied_at.map_or(0, |at| {
                let p = progress(at, now, 400);
                if p < 1.0 { ((p * 34.0).sin() * 3.0 * (1.0 - p)) as i32 } else { 0 }
            })
        };

        // Items.
        put(buf, lx, y0, "ITEMS", bold(theme::TEXT));
        for (i, item) in ShopItem::ITEMS.into_iter().enumerate() {
            let sel = self.col == 0 && self.row[0] == i;
            let affordable = p.tokens >= item.cost();
            let pop = if sel { ease_out_back(progress(self.moved_at, now, 240)) } else { 0.0 };
            let r = Rect::new(
                (lx + shake(sel) + (pop * 2.0) as i32) as u16,
                (y0 + 1 + i as i32 * 7) as u16,
                left_w as u16,
                7,
            );
            let border = if sel { mix(theme::GOLD, theme::TEXT, 0.3 * pulse(t, 1.4)) } else { theme::PANEL };
            ui::panel(buf, r, border, Some((&item.name(), if sel { theme::GOLD } else { theme::DIM })), None);
            let price = format!(" {} tokens ", item.cost());
            put(
                buf,
                r.right() as i32 - 2 - price.len() as i32,
                r.y as i32,
                &price,
                bold(if affordable { theme::GOLD } else { theme::RED }),
            );
            for (j, line) in ui::wrap(&item.description(), left_w as usize - 6).iter().enumerate().take(3) {
                put(buf, r.x as i32 + 3, r.y as i32 + 1 + j as i32, line, fg(theme::TEXT));
            }
            let status = match item {
                ShopItem::DoubleXp => match p.double_xp_progress(s.wall) {
                    Some((e, total)) => (format!("Active: {} left", ui::fmt_mmss(total - e)), theme::GREEN),
                    None => ("Not active".into(), theme::DIM),
                },
                ShopItem::ExtraTime => owned(p.extra_time_items),
                ShopItem::HeadStart => owned(p.head_start_items),
                ShopItem::ForcedTrade => owned(p.forced_trade_items),
                ShopItem::Skin(_) => (String::new(), theme::DIM),
            };
            put(buf, r.x as i32 + 3, r.bottom() as i32 - 2, &status.0, bold(status.1));
            if sel {
                let (txt, col) = if affordable {
                    ("ENTER to buy ▶".to_string(), theme::GOLD)
                } else {
                    (format!("Need {} more", item.cost() - p.tokens), theme::RED)
                };
                put_right(buf, r.right() as i32 - 3, r.bottom() as i32 - 2, &txt, bold(col));
            }
        }

        // Skins.
        put(buf, rx, y0, "PIECE SKINS", bold(theme::TEXT));
        let r = Rect::new(rx as u16, (y0 + 1) as u16, right_w as u16, (SKINS.len() as u16 + 1) * 3 + 2);
        ui::panel(buf, r, if self.col == 1 { theme::GOLD } else { theme::PANEL }, None, None);
        for i in 0..=SKINS.len() {
            let y = r.y as i32 + 1 + i as i32 * 3;
            let sel = self.col == 1 && self.row[1] == i;
            let x = r.x as i32 + 2 + shake(sel);
            let skin = if i == 0 { None } else { Some(i - 1) };
            let (glyph, color) = piece(0, skin);
            let equipped = p.skin == skin;
            let have = i == 0 || p.owns_skin(i - 1);
            if sel {
                for k in 0..2 {
                    ui::set_bg(buf, r.x as i32 + 1, y + k, right_w - 2, theme::HILITE_BG);
                }
            }
            let bob = if sel { (pulse(t, 0.8) * 1.2) as i32 } else { 0 };
            put(buf, x + 1, y - bob.min(1) + 1, glyph, bold(color));
            let name = if i == 0 { "Classic".to_string() } else { SKINS[i - 1].1.to_string() };
            put(buf, x + 5, y, &name, if sel { bold(theme::TEXT) } else { fg(theme::TEXT) });
            let (tag, tag_color) = if equipped {
                ("equipped".to_string(), theme::GREEN)
            } else if have {
                ("owned · Enter to equip".to_string(), theme::DIM)
            } else {
                (
                    format!("{} tokens", SKINS[i - 1].3),
                    if p.tokens >= SKINS[i - 1].3 { theme::GOLD } else { theme::RED },
                )
            };
            put(buf, x + 5, y + 1, &tag, fg(tag_color));
        }
        put(buf, rx, r.bottom() as i32 + 1, "Bots keep their own pieces: ▲ Amber, ◆ Jade, ♥ Rose.", fg(theme::DIM));

        hints(
            buf,
            c,
            c.bottom() as i32 - 2,
            &[("↑↓", "choose"), ("←→", "items / skins"), ("Enter", "buy / equip"), ("Esc", "back")],
        );
    }
}

fn owned(n: u32) -> (String, ratatui::style::Color) {
    (format!("You own {n}"), if n > 0 { theme::GREEN } else { theme::DIM })
}
