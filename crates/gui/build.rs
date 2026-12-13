//! Build script for `lemmigrate-gui`.
//!
//! Ensures `ui/dist` exists prior to invoking [`tauri_build::build`] so that
//! `cargo check` and `cargo test` succeed on fresh clones before the Vite
//! frontend bundle has been built.

fn main() {
    let dist = std::path::Path::new("ui/dist");
    let index = dist.join("index.html");
    if !index.exists() {
        let _ = std::fs::create_dir_all(dist);
        let _ = std::fs::write(
            &index,
            "<!doctype html><html><head><meta charset=\"UTF-8\"><title>Lemmigrate</title></head><body></body></html>\n",
        );
    }
    tauri_build::build();
}
