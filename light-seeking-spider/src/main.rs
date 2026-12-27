//! Light Seeking Spider: drain the lamps, dodge the hunters, escape through the vent.

// No console window on Windows.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod autopilot;
mod bots;
mod camera;
mod combat;
mod game;
mod hud;
mod lamps;
mod legs;
mod nav;
mod prey;
mod render;
mod room;
mod spider;

fn main() -> std::process::ExitCode {
    engine::launch::<game::SpiderGame>()
}
