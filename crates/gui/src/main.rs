//! Binary entry point for the `lemmigrate-gui` Windows desktop wizard.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lemmigrate_gui_lib::run();
}
