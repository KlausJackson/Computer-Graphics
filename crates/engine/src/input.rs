//! Keyboard and mouse state, polled by the games once per update.

use std::{collections::HashSet, hash::Hash};

use glam::Vec2;
use winit::{event::MouseButton, keyboard::KeyCode};

#[derive(Default)]
pub struct Input {
    keys: Buttons<KeyCode>,
    mouse: Buttons<MouseButton>,
    mouse_delta: Vec2,
    focus_lost: bool,
}

impl Input {
    pub fn held(&self, key: KeyCode) -> bool {
        self.keys.held.contains(&key)
    }

    /// True only on the update after the key went down.
    pub fn pressed(&self, key: KeyCode) -> bool {
        self.keys.pressed.contains(&key)
    }

    pub fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse.pressed.contains(&button)
    }

    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }

    pub fn focus_lost(&self) -> bool {
        self.focus_lost
    }

    /// -1, 0 or 1 depending on which of the two groups of keys is held.
    pub fn axis(&self, negative: &[KeyCode], positive: &[KeyCode]) -> f32 {
        let any = |keys: &[KeyCode]| keys.iter().any(|&k| self.held(k)) as i32 as f32;
        any(positive) - any(negative)
    }

    pub(crate) fn set_key(&mut self, key: KeyCode, down: bool) {
        self.keys.set(key, down);
    }

    pub(crate) fn set_mouse_button(&mut self, button: MouseButton, down: bool) {
        self.mouse.set(button, down);
    }

    pub(crate) fn add_mouse_motion(&mut self, delta: Vec2) {
        self.mouse_delta += delta;
    }

    pub(crate) fn lose_focus(&mut self) {
        self.keys.held.clear();
        self.mouse.held.clear();
        self.focus_lost = true;
    }

    /// Forgets one-shot events once an update has seen them.
    pub(crate) fn end_update(&mut self) {
        self.keys.pressed.clear();
        self.mouse.pressed.clear();
        self.mouse_delta = Vec2::ZERO;
        self.focus_lost = false;
    }
}

struct Buttons<T> {
    held: HashSet<T>,
    pressed: HashSet<T>,
}

impl<T> Default for Buttons<T> {
    fn default() -> Self {
        Self { held: HashSet::new(), pressed: HashSet::new() }
    }
}

impl<T: Copy + Eq + Hash> Buttons<T> {
    fn set(&mut self, button: T, down: bool) {
        if !down {
            self.held.remove(&button);
        } else if self.held.insert(button) {
            self.pressed.insert(button);
        }
    }
}
