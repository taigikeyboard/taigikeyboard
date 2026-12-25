//! The key sink's `WM_KEYDOWN` / `WM_KEYUP` message, unpacked for the shared
//! translation. The rules themselves live in
//! `taigi_windows_platform::key_translation` (roadmap W5) so the settings
//! window's shortcut recorder reads a key exactly as this classifier does.

use taigi_desktop_core::keys::KeyEventSnapshot;
use taigi_desktop_core::settings::KeyboardLayout;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo;

pub use taigi_windows_platform::key_translation::{
    builds_snapshot, is_other_modifier_held_at_shift_press,
};

/// The virtual-key code a key message is about.
pub fn virtual_key(wparam: WPARAM) -> u16 {
    (wparam.0 & 0xFFFF) as u16
}

/// `lParam` bits 16–23. The extended-key flag (bit 24) is deliberately left
/// out, as it always has been — the two Shift keys already differ in these
/// eight bits (left `0x2A`, right `0x36`), which is what tells them apart.
pub fn scan_code(lparam: LPARAM) -> u32 {
    ((lparam.0 as u32) >> 16) & 0xFF
}

/// What the sender of the key being delivered attached to it
/// (`KEYBDINPUT::dwExtraInfo`); 0 for a key pressed on a keyboard.
pub fn extra_information() -> usize {
    // SAFETY: a plain query of this thread's last message, which inside the
    // key sink is the key's.
    unsafe { GetMessageExtraInfo() }.0 as usize
}

/// `lParam` bit 30, the previous key state: set means the key was already
/// down, so the message is auto-repeat rather than a fresh press.
pub fn is_repeat(lparam: LPARAM) -> bool {
    const PREVIOUS_KEY_STATE: isize = 1 << 30;
    lparam.0 & PREVIOUS_KEY_STATE != 0
}

/// The snapshot for a key-down read in `layout`, or `None` for a modifier
/// or synthetic key.
pub fn snapshot(
    wparam: WPARAM,
    lparam: LPARAM,
    layout: KeyboardLayout,
) -> Option<KeyEventSnapshot> {
    taigi_windows_platform::key_translation::snapshot(
        virtual_key(wparam),
        scan_code(lparam),
        layout,
    )
}
