//! Desktop entry point. Android starts the library directly.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    syrnykcast_app_lib::run();
}
