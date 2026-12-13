//! Build script for `lemmigrate-gui`.
//!
//! Ensures `ui/dist` exists prior to invoking [`tauri_build::build`] so that
//! `cargo check` and `cargo test` succeed on fresh clones before the Vite
//! frontend bundle has been built.

fn main() {
    let dist = std::path::Path::new("ui/dist");
    if !dist.exists() {
        let _ = std::fs::create_dir_all(dist);
    }
    tauri_build::build();
}
