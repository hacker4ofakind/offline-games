//! Sound effects. Audio runs on its own thread that owns the output device;
//! the game just sends it "play this" messages. If a sound file wasn't
//! provided at build time, or there's no audio device, it stays silent.

use rodio::{Decoder, DeviceSinkBuilder, Source};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::sync::mpsc::{Sender, channel};

include!(concat!(env!("OUT_DIR"), "/embedded_sounds.rs"));

/// Embedded sound files by name, as `embed_sounds.rs` generates them.
pub type Bank = &'static [(&'static str, &'static [u8])];

/// A sound, by the name of its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sfx(pub &'static str);

/// The sounds every game has. A game adds its own next to these, and can
/// replace one by putting a file of the same name in its own sounds folder.
pub mod sfx {
    use super::Sfx;
    /// Menu confirm.
    pub const CLICK: Sfx = Sfx("click");
    pub const ROLL: Sfx = Sfx("roll");
    /// Buying something, spending a token.
    pub const COINS: Sfx = Sfx("coins");
    pub const LEVEL_UP: Sfx = Sfx("level_up");
    pub const WIN: Sfx = Sfx("win");
    pub const LOSE: Sfx = Sfx("lose");
    /// Play session over, break over, token wait over.
    pub const ALARM: Sfx = Sfx("alarm");
    pub const SHARED: &[Sfx] = &[CLICK, ROLL, COINS, LEVEL_UP, WIN, LOSE, ALARM];
}

/// The sound settings, saved flat in each game's own settings.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    pub muted: bool,
    pub volume: f32,
}

impl Default for Audio {
    fn default() -> Self {
        Audio { muted: false, volume: 0.8 }
    }
}

pub struct Sound {
    bank: Bank,
    tx: Option<Sender<(&'static [u8], f32)>>,
    pub audio: Audio,
}

impl Sound {
    /// Plays from the game's own `bank` first, then the shared sounds.
    pub fn new(bank: Bank, audio: Audio) -> Self {
        let (tx, rx) = channel::<(&'static [u8], f32)>();
        let spawned = std::thread::Builder::new().name("audio".into()).spawn(move || {
            let Ok(mut sink) = DeviceSinkBuilder::open_default_sink() else {
                // No audio device: swallow requests so senders never fail.
                while rx.recv().is_ok() {}
                return;
            };
            sink.log_on_drop(false);
            while let Ok((bytes, volume)) = rx.recv() {
                if let Ok(source) = Decoder::try_from(Cursor::new(bytes)) {
                    sink.mixer().add(source.amplify(volume));
                }
            }
        });
        Sound { bank, tx: spawned.ok().map(|_| tx), audio }
    }

    pub fn play(&self, sfx: Sfx) {
        if self.audio.muted {
            return;
        }
        let data = self.bank.iter().chain(EMBEDDED_SOUNDS).find(|(name, _)| *name == sfx.0);
        if let (Some(tx), Some((_, bytes))) = (&self.tx, data) {
            let _ = tx.send((bytes, self.audio.volume));
        }
    }
}

/// For tests: every file in `bank` decodes and is one of `known`, so a typo in
/// a file name doesn't go unnoticed as silence.
pub fn check_bank(bank: Bank, known: &[Sfx]) {
    for (name, bytes) in bank {
        assert!(known.contains(&Sfx(name)), "no sound is called {name}");
        assert!(Decoder::try_from(Cursor::new(*bytes)).is_ok(), "{name} can't be decoded");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shared_sounds_are_known_and_decode() {
        super::check_bank(super::EMBEDDED_SOUNDS, super::sfx::SHARED);
    }
}
