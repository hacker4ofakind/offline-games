//! Terminal Yahtzee: an offline dice game against three bots.

// Dice code reads best with plain index loops; screens are few and short-lived.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant)]

mod app;
mod badges;
mod bot;
mod config;
mod daily;
mod game;
mod profile;
mod recap;
mod save;
mod scoring;
mod screens;
mod sound;

pub use app::Yahtzee;
