//! Terminal Yahtzee: an offline dice game against three bots.

// Dice code reads best with plain index loops; screens are few and short-lived.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant)]

mod app;
mod bot;
mod config;
mod game;
mod profile;
mod save;
mod scoring;
mod screens;
mod sound;

pub use app::Yahtzee;
