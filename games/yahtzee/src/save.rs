//! Everything persistent, stored as one JSON file in the local app-data folder.

use crate::game::Match;
use crate::pomodoro::Pomodoro;
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub muted: bool,
    pub volume: f32,
    pub fast_bot: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            muted: false,
            volume: 0.8,
            fast_bot: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    pub profile: Profile,
    /// This game's copy of the timer shared by all the offline games (see
    /// `pomodoro::SharedPomodoro`). Read from old saves only to seed the
    /// shared file the first time; never written here any more.
    #[serde(skip_serializing)]
    pub pomodoro: Pomodoro,
    pub current_match: Option<Match>,
    pub settings: Settings,
}

pub fn data_dir() -> PathBuf {
    let base = dirs::data_local_dir()
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("TerminalYahtzee")
}

fn save_path() -> PathBuf {
    data_dir().join("save.json")
}

pub fn strategy_path() -> PathBuf {
    data_dir().join("hard_bot_strategy.bin")
}

pub fn load() -> SaveData {
    let path = save_path();
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(data) => data,
            Err(_) => {
                // Keep the broken file around rather than silently losing it.
                let _ = fs::rename(&path, path.with_extension("corrupt.json"));
                SaveData::default()
            }
        },
        Err(_) => SaveData::default(),
    }
}

/// Atomic write: a crash mid-save can never leave a half-written file.
pub fn store(data: &SaveData) -> io::Result<()> {
    fs::create_dir_all(data_dir())?;
    let path = save_path();
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(data)?)?;
    fs::rename(tmp, path)
}
