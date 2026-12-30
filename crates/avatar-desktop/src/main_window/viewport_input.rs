//! Native viewport input translation. Wheel motion is normalized to zoom increments.

use nsh_core::prelude::*;

/// Map screen drag to the renderer's normalized coordinates, with positive Y upwards.
pub fn normalized_pan(delta: [f32; 2], size: [f32; 2]) -> Option<[f32; 2]> {
    if !delta.iter().all(|v| v.is_finite()) || !size.iter().all(|v| v.is_finite() && *v > 0.0) {
        return None;
    }
    Some([2.0 * delta[0] / size[0], -2.0 * delta[1] / size[1]])
}

/// NSH 0.10 scales raw Windows wheel notches by the system's configured
/// scroll-lines value and 16 logical points per line. Invert the same
/// conversion for 3D navigation instead of inheriting document-scroll speed.
pub fn wheel_zoom_steps(delta: WheelDelta) -> f32 {
    wheel_zoom_steps_for_lines(delta, platform_lines_per_notch())
}

/// Keep previous 2D navigation sensitivity independent of the 3D change.
pub fn wheel_zoom_steps_2d(delta: WheelDelta) -> f32 {
    wheel_zoom_steps_for_lines(delta, 3.0)
}

fn wheel_zoom_steps_for_lines(delta: WheelDelta, lines: f32) -> f32 {
    let y = delta.points(px(16.0)).y.0;
    if !y.is_finite() {
        return 0.0;
    }
    (-y / (16.0 * lines)).clamp(-3.0, 3.0)
}

#[cfg(windows)]
fn platform_lines_per_notch() -> f32 {
    use std::cell::Cell;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
    };

    // The NSH Windows backend caches this preference per UI thread.
    // Match that lifetime, including its documented 1..20 bounds.
    thread_local! {
        static LINES: Cell<Option<f32>> = const { Cell::new(None) };
    }
    LINES.with(|cached| {
        if let Some(value) = cached.get() {
            return value;
        }
        let mut lines = 3u32;
        // SAFETY: SPI_GETWHEELSCROLLLINES writes one u32 to the supplied pointer.
        // This is a read-only query and does not change Windows settings.
        unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                (&mut lines as *mut u32).cast(),
                0,
            );
        }
        let value = lines.clamp(1, 20) as f32;
        cached.set(Some(value));
        value
    })
}

#[cfg(not(windows))]
fn platform_lines_per_notch() -> f32 {
    3.0
}
