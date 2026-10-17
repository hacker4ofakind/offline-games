//! Sound effects. Audio runs on its own thread that owns the output device;
//! the game just sends it "play this" messages. If a sound file wasn't
//! provided at build time, or there's no audio device, it stays silent.

use rodio::{Decoder, DeviceSinkBuilder, Source};
use std::io::Cursor;
use std::sync::mpsc::{Sender, channel};

include!(concat!(env!("OUT_DIR"), "/embedded_sounds.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    /// Menu confirm.
    Click,
    Roll,
    /// Buying in the shop, buying a property, spending a token.
    Coins,
    LevelUp,
    Win,
    Lose,
    /// Play session over, break over, token wait over.
    Alarm,
    /// A short tick for each space a piece hops.
    Move,
    /// A Chance / Community Chest card flipping over.
    Card,
    /// A house or hotel going up.
    Build,
    /// Receiving money or passing GO.
    CashIn,
    Jail,
    Bankrupt,
    /// A trade accepted or an auction won.
    Deal,
}

impl Sfx {
    fn file_stem(self) -> &'static str {
        match self {
            Sfx::Click => "click",
            Sfx::Roll => "roll",
            Sfx::Coins => "coins",
            Sfx::LevelUp => "level_up",
            Sfx::Win => "win",
            Sfx::Lose => "lose",
            Sfx::Alarm => "alarm",
            Sfx::Move => "move",
            Sfx::Card => "card",
            Sfx::Build => "build",
            Sfx::CashIn => "cash_in",
            Sfx::Jail => "jail",
            Sfx::Bankrupt => "bankrupt",
            Sfx::Deal => "deal",
        }
    }

    fn data(self) -> Option<&'static [u8]> {
        EMBEDDED_SOUNDS
            .iter()
            .find(|(name, _)| *name == self.file_stem())
            .map(|(_, bytes)| *bytes)
    }
}

pub struct Sound {
    tx: Option<Sender<(&'static [u8], f32)>>,
    pub muted: bool,
    pub volume: f32,
}

impl Sound {
    pub fn new(muted: bool, volume: f32) -> Self {
        let (tx, rx) = channel::<(&'static [u8], f32)>();
        let spawned = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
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
        Sound {
            tx: spawned.ok().map(|_| tx),
            muted,
            volume,
        }
    }

    pub fn play(&self, sfx: Sfx) {
        if self.muted {
            return;
        }
        if let (Some(tx), Some(data)) = (&self.tx, sfx.data()) {
            let _ = tx.send((data, self.volume));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound file that was embedded must be decodable.
    #[test]
    fn embedded_sounds_decode() {
        for (name, bytes) in EMBEDDED_SOUNDS {
            assert!(
                Decoder::try_from(Cursor::new(*bytes)).is_ok(),
                "{name} can't be decoded"
            );
        }
    }
}
