//! Paper Plane: a race through a dark study, between folded sheets of paper.

// No console window on Windows.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod camera;
mod course;
mod flight;
mod game;
mod hud;
mod pilot;
mod race;
mod render;
mod room;

fn main() -> std::process::ExitCode {
    engine::launch::<game::PlaneGame>()
}
