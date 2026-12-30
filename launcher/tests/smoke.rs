//! The real exe in a real (pseudo) terminal: open every game from its card,
//! come back, quit. Saves go to a temporary folder, never the player's.

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ROWS: u16 = 46;
const COLS: u16 = 162;

struct Terminal {
    screen: Arc<Mutex<vt100::Parser>>,
    input: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Terminal {
    fn text(&self) -> String {
        self.screen.lock().unwrap().screen().contents()
    }

    #[track_caller]
    fn wait_for(&self, what: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !self.text().contains(what) {
            assert!(Instant::now() < end, "never saw {what:?}:\n{}", self.text());
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn send(&self, keys: &str) {
        let mut input = self.input.lock().unwrap();
        input.write_all(keys.as_bytes()).unwrap();
        input.flush().unwrap();
    }
}

#[test]
fn every_game_opens_from_its_card_and_comes_back() {
    let data = std::env::temp_dir().join(format!("offline-games-smoke-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let size = PtySize { rows: ROWS, cols: COLS, pixel_width: 0, pixel_height: 0 };
    let pty = native_pty_system().openpty(size).unwrap();
    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_offline-games"));
    cmd.env("OFFLINE_GAMES_DATA_DIR", &data);
    cmd.env("TERM", "xterm-256color");
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);

    let term = Terminal {
        screen: Arc::new(Mutex::new(vt100::Parser::new(ROWS, COLS, 0))),
        input: Arc::new(Mutex::new(pty.master.take_writer().unwrap())),
    };
    let mut output = pty.master.try_clone_reader().unwrap();
    let (screen, input) = (term.screen.clone(), term.input.clone());
    std::thread::spawn(move || {
        let mut bytes = [0; 8192];
        while let Ok(n @ 1..) = output.read(&mut bytes) {
            // Windows' pseudo-terminal waits to be told where the cursor is.
            if bytes[..n].windows(4).any(|w| w == b"\x1b[6n") {
                let _ = input.lock().unwrap().write_all(b"\x1b[1;1R");
            }
            screen.lock().unwrap().process(&bytes[..n]);
        }
    });

    term.wait_for("ENTER to play");
    for (menu_entry, folder) in [("New match", "TerminalMonopoly"), ("New game", "TerminalYahtzee")] {
        term.send("\r");
        term.wait_for(menu_entry);
        term.wait_for("Back to all games");
        // Ctrl+C must do nothing; the last entry is the way out.
        term.send("\x03");
        std::thread::sleep(Duration::from_millis(300));
        term.send("k");
        std::thread::sleep(Duration::from_millis(100));
        term.send("\r");
        term.wait_for("ENTER to play");
        assert!(data.join(folder).join("save.json").exists(), "{folder} saved");
        term.send("l");
        std::thread::sleep(Duration::from_millis(400));
    }
    assert!(data.join("OfflineGames/pomodoro.json").exists(), "the shared timer");
    assert!(data.join("OfflineGames/launcher.json").exists());

    term.send("q");
    let end = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > end {
            child.kill().unwrap();
            panic!("q didn't quit:\n{}", term.text());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success());
    let _ = std::fs::remove_dir_all(data);
}
