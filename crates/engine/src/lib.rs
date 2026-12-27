//! A small OpenGL 3.3 engine shared by the demos in this repository.
//!
//! * [`app`]: window, main loop and command line options
//! * [`gfx`]: HDR renderer with soft shadows and volumetric light
//! * [`sdf`]: collision world built from signed distance functions
//! * [`level`]: helper that adds a prop to the collision world and the scene at once
//! * [`hud`], [`audio`], [`input`], [`particles`]: what the names say

pub mod app;
pub mod audio;
mod compositor;
pub mod gfx;
pub mod gpu_preference;
pub mod hud;
pub mod input;
pub mod level;
pub mod math;
pub mod particles;
mod report;
pub mod sdf;

pub use app::{launch, Context, Game, Options};
pub use egui;
pub use glam;
pub use winit::{event::MouseButton, keyboard::KeyCode};
