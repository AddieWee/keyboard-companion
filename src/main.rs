
#![windows_subsystem = "windows"]

mod hid;
mod weather;
mod config;
mod construct_screen;
mod tray;
mod worker;

fn main() {
    tray::run();
}
