// The whole build script of every crate with sounds:
//     include!("../../crates/arcade/embed_sounds.rs");
// Embeds each sound in the crate's `assets/sounds/`, so the finished exe is
// self-contained. A sound without a file is simply silent at runtime.

fn main() {
    use std::{env, fs, path::PathBuf};
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/sounds");
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let part = |p: Option<&std::ffi::OsStr>| p.and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        let (stem, ext) = (part(path.file_stem()), part(path.extension()));
        if ["wav", "mp3", "ogg", "flac"].contains(&ext.as_str()) {
            println!("cargo:rerun-if-changed={}", path.display());
            found.push((stem, path));
        }
    }
    found.sort();

    let mut out = String::from("pub static EMBEDDED_SOUNDS: &[(&str, &[u8])] = &[\n");
    for (name, path) in &found {
        out.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", path.display().to_string()));
    }
    out.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("embedded_sounds.rs"), out).unwrap();
}
