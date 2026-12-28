use avatar_core::input::SystemInput;

#[cfg(windows)]
pub fn sample() -> SystemInput {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::Input::KeyboardAndMouse::GetAsyncKeyState,
        UI::WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
            SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        },
    };
    // Poll current state only. No hooks, character decoding, logs, or key history.
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let pointer = if w > 1 && h > 1 && GetCursorPos(&mut p) != 0 {
            Some([
                2.0 * (p.x - GetSystemMetrics(SM_XVIRTUALSCREEN)) as f32 / (w - 1) as f32 - 1.0,
                2.0 * (p.y - GetSystemMetrics(SM_YVIRTUALSCREEN)) as f32 / (h - 1) as f32 - 1.0,
            ])
        } else {
            None
        };
        let down = |key| (GetAsyncKeyState(key) as u16 & 0x8000) != 0;
        SystemInput {
            pointer,
            keyboard_active: (0x08..=0xFE).any(down),
            mouse_pressed: down(1) || down(2) || down(4),
        }
    }
}

#[cfg(not(windows))]
pub fn sample() -> SystemInput {
    SystemInput::default()
}

/// Polls the current global cursor position in physical screen pixels (`[x, y]`).
/// Read-only instantaneous query with no hooks or input history.
#[cfg(windows)]
pub fn cursor_screen_position() -> Option<[f32; 2]> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};

    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        (GetCursorPos(&mut p) != 0).then_some([p.x as f32, p.y as f32])
    }
}

#[cfg(not(windows))]
pub fn cursor_screen_position() -> Option<[f32; 2]> {
    None
}

/// Returns whether the primary (left) mouse button is currently held down.
#[cfg(windows)]
pub fn is_left_mouse_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

    unsafe { (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
pub fn is_left_mouse_down() -> bool {
    false
}
