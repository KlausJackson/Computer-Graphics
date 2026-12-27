//! Keeps in step with the desktop compositor.
//!
//! On laptops where one graphics chip renders and another drives the screen, frames of a
//! fullscreen OpenGL window otherwise stop reaching the screen: the game runs on, but the
//! picture freezes.

/// Waits until the compositor has picked up the frame that was just presented.
#[cfg(windows)]
pub(crate) fn wait_for_frame() {
    // SAFETY: no preconditions. Failure only means there is nothing to wait for.
    unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
}

#[cfg(not(windows))]
pub(crate) fn wait_for_frame() {}
