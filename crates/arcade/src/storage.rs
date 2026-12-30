//! JSON files in the local app-data folder (`%LOCALAPPDATA%` on Windows).

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The folder `name` inside the local app-data folder. Debug builds can move
/// everything elsewhere with `OFFLINE_GAMES_DATA_DIR`, to try the real exe
/// without touching real saves.
pub fn data_dir(name: &str) -> PathBuf {
    let moved = env::var_os("OFFLINE_GAMES_DATA_DIR").filter(|_| cfg!(debug_assertions));
    moved
        .map(PathBuf::from)
        .or_else(dirs::data_local_dir)
        .or_else(|| env::current_exe().ok()?.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(name)
}

/// Loads `path`, or the default if it doesn't exist. A file that can't be
/// parsed is kept as `*.corrupt.json` rather than silently lost.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = fs::rename(path, path.with_extension("corrupt.json"));
        T::default()
    })
}

/// Like [`load`], but never touches the file, for looking at another game's
/// save.
pub fn peek<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Atomic write: a crash mid-save can never leave a half-written file.
pub fn store<T: Serialize>(path: &Path, data: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_string(data)?)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_loads_and_keeps_broken_files() {
        let dir = env::temp_dir().join(format!("arcade-storage-{}", std::process::id()));
        let path = dir.join("save.json");
        assert_eq!(load::<Vec<u32>>(&path), Vec::<u32>::new());
        store(&path, &vec![1, 2, 3]).unwrap();
        assert_eq!(load::<Vec<u32>>(&path), vec![1, 2, 3]);

        fs::write(&path, "{ not json").unwrap();
        assert_eq!(peek::<Vec<u32>>(&path), None);
        assert!(path.exists(), "peeking leaves it alone");
        assert_eq!(load::<Vec<u32>>(&path), Vec::<u32>::new());
        assert!(!path.exists() && dir.join("save.corrupt.json").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
