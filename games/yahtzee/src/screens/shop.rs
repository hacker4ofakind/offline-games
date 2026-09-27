use crate::anim::{self, ease_out_back, mix, progress, pulse};
use crate::app::{ModalKind, Nav, Services, render_status_strip};
use crate::profile::ShopItem;
use crate::sound::Sfx;
use crate::ui::{self, bigtext, bold, fg, hints, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

pub struct ShopScreen {
    selected: usize,
    moved_at: Instant,
    denied_at: Option<Instant>,
    shown_tokens: f32,
}

impl ShopScreen {
    pub fn new(s: &Services) -> Self {
        ShopScreen {
            selected: 0,
            moved_at: s.now,
            denied_at: None,
            shown_tokens: s.save.profile.tokens as f32,
        }
    }

    pub fn update(&mut self, s: &mut Services) -> crate::app::Nav {
        // The balance counts down smoothly after a purchase.
        let target = s.save.profile.tokens as f32;
        self.shown_tokens += (target - self.shown_tokens) * 0.12;
        if (target - self.shown_tokens).abs() < 0.5 {
            self.shown_tokens = target;
        }
        // Breaks lock the shop (the app moves to the menu when one starts).
        if s.on_break() {
            return Nav::menu(s);
        }
        Nav::Stay
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        match k.code {
            KeyCode::Up | KeyCode::Down | KeyCode::Char('j' | 'k') | KeyCode::Tab => {
                self.selected = 1 - self.selected;
                self.moved_at = s.now;
            }
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(Sfx::Click);
                return Nav::menu(s);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let item = ShopItem::ALL[self.selected];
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
        render_status_strip(buf, c, c.y as i32, s, " YAHTZEE  ·  Shop");

        // Big token balance.
        let bal = format!("{}", self.shown_tokens.round() as u64);
        let w = bigtext::width(&bal);
        let x = c.x as i32 + (c.width as i32 - w) / 2;
        bigtext::draw(buf, x, c.y as i32 + 2, &bal, |col, row| {
            mix(
                theme::GOLD,
                anim::hsv(0.12, 0.3, 1.0),
                0.5 + 0.5 * ((t * 2.5 - col as f32 * 0.3 + row as f32 * 0.2).sin()),
            )
        });
        put_centered(buf, c, c.y as i32 + 8, "tokens", bold(theme::GOLD));

        let card_w = 80u16;
        for (i, item) in ShopItem::ALL.into_iter().enumerate() {
            let sel = i == self.selected;
            let affordable = s.save.profile.tokens >= item.cost();
            let pop = if sel {
                ease_out_back(progress(self.moved_at, now, 240))
            } else {
                0.0
            };
            let mut shake = 0;
            if sel && let Some(at) = self.denied_at {
                let p = progress(at, now, 400);
                if p < 1.0 {
                    shake = ((p * 34.0).sin() * 3.0 * (1.0 - p)) as i32;
                }
            }
            let r = Rect::new(
                (c.x as i32 + (c.width - card_w) as i32 / 2 + shake + (pop * 2.0) as i32) as u16,
                c.y + 10 + i as u16 * 8,
                card_w,
                7,
            );
            let border = if sel {
                mix(theme::GOLD, theme::TEXT, 0.3 * pulse(t, 1.4))
            } else {
                theme::PANEL
            };
            ui::panel(
                buf,
                r,
                border,
                Some((item.name(), if sel { theme::GOLD } else { theme::DIM })),
                None,
            );
            let (x, y) = (r.x as i32 + 3, r.y as i32 + 1);
            let price = format!("{} tokens", item.cost());
            put(
                buf,
                r.right() as i32 - 3 - price.len() as i32,
                r.y as i32,
                &format!(" {price} "),
                bold(if affordable { theme::GOLD } else { theme::RED }),
            );
            let words: Vec<&str> = item.description().split(' ').collect();
            let mut line = String::new();
            let mut ly = y + 1;
            for word in words {
                if line.len() + word.len() + 1 > (card_w - 6) as usize {
                    put(buf, x, ly, &line, fg(theme::TEXT));
                    ly += 1;
                    line.clear();
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            put(buf, x, ly, &line, fg(theme::TEXT));
            let status = match item {
                ShopItem::DoubleXp => match s.save.profile.double_xp_progress(s.wall) {
                    Some((e, total)) => (
                        format!("Active: {} left", ui::fmt_mmss(total - e)),
                        theme::GREEN,
                    ),
                    None => ("Not active".into(), theme::DIM),
                },
                ShopItem::ExtraTime => {
                    let n = s.save.profile.extra_time_items;
                    (
                        format!("You own {n}"),
                        if n > 0 { theme::GREEN } else { theme::DIM },
                    )
                }
            };
            put(buf, x, r.bottom() as i32 - 2, &status.0, bold(status.1));
            if sel && !affordable {
                let need = format!("Need {} more", item.cost() - s.save.profile.tokens);
                put(
                    buf,
                    r.right() as i32 - 3 - need.len() as i32,
                    r.bottom() as i32 - 2,
                    &need,
                    fg(theme::RED),
                );
            } else if sel {
                put(
                    buf,
                    r.right() as i32 - 3 - 14,
                    r.bottom() as i32 - 2,
                    "ENTER to buy ▶",
                    bold(theme::GOLD),
                );
            }
        }
        put_centered(
            buf,
            c,
            c.y as i32 + 27,
            "Tokens also buy a 4th roll during a match (T). Level up to earn more.",
            fg(theme::DIM),
        );
        hints(
            buf,
            c,
            c.y as i32 + 29,
            &[("↑↓", "choose"), ("Enter", "buy"), ("Esc", "back")],
        );
    }
}
