//! Error messages for programs without a console window.
//!
//! Started from a terminal, messages go there. Started by a double click there is no
//! terminal, so a message box appears instead.

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::{
        System::Console::{AttachConsole, ATTACH_PARENT_PROCESS},
        UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
    };

    /// Uses the terminal the program was started from; false if there is none.
    pub fn attach_console() -> bool {
        // SAFETY: no preconditions.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
    }

    pub fn message_box(title: &str, message: &str) {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (title, message) = (wide(title), wide(message));
        // SAFETY: both strings are zero-terminated and outlive the call.
        unsafe {
            MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn attach_console() -> bool {
        true
    }

    pub fn message_box(_: &str, _: &str) {}
}

use std::sync::OnceLock;

static HAS_CONSOLE: OnceLock<bool> = OnceLock::new();

/// Call once at start-up. Also makes panics visible.
pub(crate) fn install(title: &'static str) {
    HAS_CONSOLE.get_or_init(platform::attach_console);
    std::panic::set_hook(Box::new(move |panic| show(title, &panic.to_string())));
}

pub(crate) fn show(title: &str, message: &str) {
    if HAS_CONSOLE.get().copied().unwrap_or(true) {
        eprintln!("{title}: {message}");
    } else {
        platform::message_box(title, message);
    }
}
