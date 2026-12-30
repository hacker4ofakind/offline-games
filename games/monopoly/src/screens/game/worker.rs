//! Bots think on their own thread, so a Hard bot running hundreds of
//! rollouts never freezes the animation.

use crate::bot::{self, Brain};
use crate::game::{Action, Game};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

struct Job {
    id: u64,
    game: Game,
    me: u8,
}

pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<(u64, Action)>,
    next_id: u64,
    pending: Option<u64>,
}

impl Worker {
    pub fn new(game: &Game) -> Worker {
        let (tx, job_rx) = channel::<Job>();
        let (res_tx, rx) = channel();
        let kinds: Vec<_> = game.players.iter().map(|p| p.bot).collect();
        let seed = rand::random::<u64>();
        std::thread::Builder::new()
            .name("bots".into())
            .spawn(move || {
                let mut brains: Vec<Option<Brain>> = kinds
                    .iter()
                    .enumerate()
                    .map(|(i, k)| k.map(|k| Brain::new(k, seed.wrapping_add(i as u64))))
                    .collect();
                while let Ok(job) = job_rx.recv() {
                    let action = match brains.get_mut(job.me as usize).and_then(Option::as_mut) {
                        Some(brain) => bot::decide(brain, &job.game, job.me),
                        None => bot::fallback(&job.game, job.me),
                    };
                    if res_tx.send((job.id, action)).is_err() {
                        break;
                    }
                }
            })
            .expect("bot thread");
        Worker {
            tx,
            rx,
            next_id: 1,
            pending: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn ask(&mut self, game: &Game, me: u8) {
        let id = self.next_id;
        self.next_id += 1;
        let mut game = game.clone();
        game.record = false;
        game.events.clear();
        if self.tx.send(Job { id, game, me }).is_ok() {
            self.pending = Some(id);
        }
    }

    /// The answer to the last question, once it's ready.
    pub fn poll(&mut self) -> Option<Action> {
        let want = self.pending?;
        loop {
            match self.rx.try_recv() {
                Ok((id, action)) if id == want => {
                    self.pending = None;
                    return Some(action);
                }
                Ok(_) => continue,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    return None;
                }
            }
        }
    }

    /// Forget a question whose answer no longer matters.
    pub fn cancel(&mut self) {
        self.pending = None;
    }
}
