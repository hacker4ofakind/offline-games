//! Terminal Monopoly: an offline board game against three bots.

// Board code reads best with plain index loops; screens are few and long-lived.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant, clippy::too_many_arguments)]

mod app;
mod badges;
mod bot;
mod config;
mod daily;
mod game;
mod match_state;
mod profile;
mod recap;
mod save;
mod screens;
mod sound;
mod ui;

pub use app::Monopoly;
