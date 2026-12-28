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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_uses_actual_viewport_dimensions() {
        for size in [[800.0, 600.0], [1200.0, 400.0]] {
            assert_eq!(
                normalized_pan([size[0] / 2.0, size[1] / 2.0], size),
                Some([1.0, -1.0])
            );
        }
        assert_eq!(normalized_pan([1.0, 1.0], [0.0, 0.0]), None);
    }

    #[test]
    fn wheel_up_zooms_in_and_wheel_down_zooms_out() {
        let up = wheel_zoom_steps_2d(WheelDelta::Lines(point(0.0, -3.0)));
        let down = wheel_zoom_steps_2d(WheelDelta::Lines(point(0.0, 3.0)));
        assert!((up - 1.0).abs() < 1e-6);
        assert!((down + 1.0).abs() < 1e-6);
    }

    #[test]
    fn precise_wheels_are_smooth_and_invalid_motion_is_safe() {
        let precise = wheel_zoom_steps_2d(WheelDelta::Points(point(px(0.0), px(-24.0))));
        assert!((precise - 0.5).abs() < 1e-6);
        assert_eq!(wheel_zoom_steps_2d(WheelDelta::Lines(point(5.0, 0.0))), 0.0);
        assert_eq!(
            wheel_zoom_steps_2d(WheelDelta::Lines(point(0.0, f32::NAN))),
            0.0
        );
        assert_eq!(
            wheel_zoom_steps_2d(WheelDelta::Lines(point(0.0, -100.0))),
            3.0
        );
    }
    #[test]
    fn system_scroll_speed_does_not_change_3d_notch_count() {
        // The same physical notch is represented by a different number of
        // logical lines depending on Windows' settings.
        for lines in [1.0, 3.0, 10.0, 20.0] {
            let up = WheelDelta::Lines(point(0.0, -lines));
            let down = WheelDelta::Lines(point(0.0, lines));
            let half = WheelDelta::Points(point(px(0.0), px(-lines * 8.0)));
            assert_eq!(wheel_zoom_steps_for_lines(up, lines), 1.0);
            assert_eq!(wheel_zoom_steps_for_lines(down, lines), -1.0);
            assert_eq!(wheel_zoom_steps_for_lines(half, lines), 0.5);
        }
    }
    #[test]
    fn live_platform_setting_drives_wheel_conversion() {
        let lines = platform_lines_per_notch();
        log::debug!("Platform wheel scroll lines per notch: {lines}");
        let steps = wheel_zoom_steps(WheelDelta::Lines(point(0., -lines)));
        let mut camera = avatar_core::scene3d::OrbitCamera::default();
        let distance = camera.distance;
        camera.zoom_steps(steps);
        assert_eq!(steps, 1.0);
        assert!((camera.distance - distance / 1.2).abs() < 1e-5);
    }
}
