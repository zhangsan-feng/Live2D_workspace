//! Core desktop pet calculations: placement, aspect-locked wheel resize,
//! and global cursor-to-gaze mapping.

use nsh_core::{
    desktop::Display,
    geometry::{Bounds, Point, Points, Size, point, px, size},
};

/// Default pet window dimensions in logical points (3:4 portrait framing).
pub(crate) const DEFAULT_PET_WIDTH: f32 = 340.0;
pub(crate) const DEFAULT_PET_HEIGHT: f32 = 460.0;
pub(crate) const PET_WINDOW_TITLE: &str = "Live2D 桌宠";
const MIN_PET_HEIGHT: f32 = 220.0;
const MAX_PET_HEIGHT: f32 = 820.0;
const SCREEN_MARGIN: f32 = 24.0;

/// Character eye-level anchor inside the pet window (`x = 50%`, `y = 30%` from top).
const EYE_ANCHOR_X: f32 = 0.5;
const EYE_ANCHOR_Y: f32 = 0.30;

/// Interactive character body hit-zone fractions inside the transparent pet window.
/// Transparent margins outside this box stay click-through to desktop/apps underneath.
pub(crate) const HIT_LEFT_FRAC: f32 = 0.24;
pub(crate) const HIT_RIGHT_FRAC: f32 = 0.24;
pub(crate) const HIT_TOP_FRAC: f32 = 0.12;
pub(crate) const HIT_BOTTOM_FRAC: f32 = 0.06;

/// Top-right control strip reservation (logical points) so hovering the pill keeps it visible.
const CONTROLS_ZONE_W: f32 = 136.0;
const CONTROLS_ZONE_H: f32 = 40.0;

/// Snapshot captured when the user starts dragging the desktop pet window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DragAnchor {
    pub(crate) cursor_px: [f32; 2],
    pub(crate) origin_pt: [f32; 2],
    pub(crate) scale_factor: f32,
}

/// Computes the target top-left window origin (in logical points) during a direct drag.
pub(crate) fn drag_window_origin(anchor: DragAnchor, cursor_px: [f32; 2]) -> Option<[f32; 2]> {
    if !cursor_px.iter().all(|v| v.is_finite())
        || !anchor.cursor_px.iter().all(|v| v.is_finite())
        || !anchor.origin_pt.iter().all(|v| v.is_finite())
    {
        return None;
    }
    let scale = valid_scale(anchor.scale_factor);
    let dx = (cursor_px[0] - anchor.cursor_px[0]) / scale;
    let dy = (cursor_px[1] - anchor.cursor_px[1]) / scale;
    Some([
        (anchor.origin_pt[0] + dx).round(),
        (anchor.origin_pt[1] + dy).round(),
    ])
}

pub(crate) fn default_pet_size() -> Size<Points> {
    size(px(DEFAULT_PET_WIDTH), px(DEFAULT_PET_HEIGHT))
}

/// Places the desktop pet near the bottom-right corner of the primary display's usable area.
pub(crate) fn default_pet_origin(displays: &[Display], pet_size: Size<Points>) -> Point<Points> {
    let Some(display) = displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first())
    else {
        return point(px(120.0), px(120.0));
    };
    let area = display.visible_bounds;
    let x = (area.origin.x.0 + area.size.width.0 - pet_size.width.0 - SCREEN_MARGIN)
        .max(area.origin.x.0 + SCREEN_MARGIN);
    let y = (area.origin.y.0 + area.size.height.0 - pet_size.height.0 - SCREEN_MARGIN)
        .max(area.origin.y.0 + SCREEN_MARGIN);
    point(px(x), px(y))
}

/// Converts global physical cursor coordinates into normalized `[-1, 1]` Live2D gaze
/// coordinates relative to the pet's eye anchor on screen.
pub(crate) fn compute_pet_gaze(
    cursor_px: [f32; 2],
    bounds_pt: Bounds<Points>,
    scale_factor: f32,
) -> Option<[f32; 2]> {
    let scale = valid_scale(scale_factor);
    let w = bounds_pt.size.width.0;
    let h = bounds_pt.size.height.0;
    let ox = bounds_pt.origin.x.0;
    let oy = bounds_pt.origin.y.0;
    if !cursor_px.iter().all(|v| v.is_finite())
        || !ox.is_finite()
        || !oy.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || w <= 1.0
        || h <= 1.0
    {
        return None;
    }

    let cursor_pt = [cursor_px[0] / scale, cursor_px[1] / scale];
    let anchor = [ox + w * EYE_ANCHOR_X, oy + h * EYE_ANCHOR_Y];
    let radius_x = (w * 1.4).max(320.0);
    let radius_y = (h * 1.2).max(300.0);
    let nx = ((cursor_pt[0] - anchor[0]) / radius_x).clamp(-1.0, 1.0);
    let ny = ((cursor_pt[1] - anchor[1]) / radius_y).clamp(-1.0, 1.0);
    Some([nx, ny])
}

/// The interactive regions are disjoint: clicking controls must not drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PetHitRegion {
    #[default]
    Outside,
    Body,
    Controls,
}

pub(crate) fn pet_hit_region(
    cursor_px: [f32; 2],
    bounds_pt: Bounds<Points>,
    scale_factor: f32,
) -> PetHitRegion {
    let scale = valid_scale(scale_factor);
    let cx = cursor_px[0] / scale;
    let cy = cursor_px[1] / scale;
    let ox = bounds_pt.origin.x.0;
    let oy = bounds_pt.origin.y.0;
    let w = bounds_pt.size.width.0;
    let h = bounds_pt.size.height.0;
    if ![cx, cy, ox, oy, w, h].iter().all(|v| v.is_finite()) || w <= 1.0 || h <= 1.0 {
        return PetHitRegion::Outside;
    }

    let in_body = cx >= ox + w * HIT_LEFT_FRAC
        && cx <= ox + w * (1.0 - HIT_RIGHT_FRAC)
        && cy >= oy + h * HIT_TOP_FRAC
        && cy <= oy + h * (1.0 - HIT_BOTTOM_FRAC);
    let in_controls = cx >= ox + (w - CONTROLS_ZONE_W).max(0.0)
        && cx <= ox + w
        && cy >= oy
        && cy <= oy + CONTROLS_ZONE_H;
    if in_controls {
        PetHitRegion::Controls
    } else if in_body {
        PetHitRegion::Body
    } else {
        PetHitRegion::Outside
    }
}

#[cfg(test)]
fn cursor_over_pet_interactive(cursor: [f32; 2], bounds: Bounds<Points>, scale: f32) -> bool {
    pet_hit_region(cursor, bounds, scale) != PetHitRegion::Outside
}

/// Computes new pet window bounds after a scroll-wheel zoom step while keeping the
/// bottom-center anchor stable so the character scales naturally in place.
pub(crate) fn resize_bounds_by_wheel(
    bounds_pt: Bounds<Points>,
    steps: f32,
) -> Option<Bounds<Points>> {
    if !steps.is_finite() || steps.abs() < 1e-4 {
        return None;
    }
    let old_w = bounds_pt.size.width.0;
    let old_h = bounds_pt.size.height.0;
    if !old_w.is_finite() || !old_h.is_finite() || old_w <= 1.0 || old_h <= 1.0 {
        return None;
    }
    let aspect = old_w / old_h;
    let factor = (1.0 + steps * 0.08).clamp(0.7, 1.35);
    let new_h = (old_h * factor).clamp(MIN_PET_HEIGHT, MAX_PET_HEIGHT);
    if (new_h - old_h).abs() < 1.0 {
        return None;
    }
    let new_w = (new_h * aspect).round();
    let new_h = new_h.round();
    let new_x = bounds_pt.origin.x.0 + (old_w - new_w) * 0.5;
    let new_y = bounds_pt.origin.y.0 + (old_h - new_h);
    Some(Bounds::new(
        point(px(new_x.round()), px(new_y.round())),
        size(px(new_w), px(new_h)),
    ))
}

fn valid_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

/// Latches the origin of a physical left-button press. Native press events
/// may confirm a body press before or after the polling tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PressOrigin {
    Outside,
    Body,
    Controls,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PointerInteraction {
    armed: PetHitRegion,
    press: Option<PressOrigin>,
}

impl PointerInteraction {
    pub(crate) fn needs_native_hit(&self, down: bool) -> bool {
        down && self.press.is_none() && self.armed != PetHitRegion::Outside
    }

    pub(crate) fn sample(
        &mut self,
        full_click_through: bool,
        down: bool,
        region: PetHitRegion,
        native_hit: bool,
    ) {
        if !down {
            self.press = None;
            self.armed = if full_click_through {
                PetHitRegion::Outside
            } else {
                region
            };
        } else if full_click_through {
            self.press = Some(PressOrigin::Outside);
        } else if self.press.is_none() {
            // Only a previously interactive window that really owns the OS hit
            // can capture a press from polling. Crossing into the pet mid-drag
            // must never grab a desktop/app drag.
            self.press = Some(if native_hit && self.armed != PetHitRegion::Outside {
                match region {
                    PetHitRegion::Body => PressOrigin::Body,
                    PetHitRegion::Controls => PressOrigin::Controls,
                    PetHitRegion::Outside => PressOrigin::Outside,
                }
            } else {
                PressOrigin::Outside
            });
        }
    }

    pub(crate) fn confirm_body_press(&mut self, full_click_through: bool, down: bool) {
        if down && !full_click_through {
            // The actual NSH press-down on the body is stronger evidence than
            // a poll and can arrive after it.
            self.press = Some(PressOrigin::Body);
        }
    }

    pub(crate) fn body_drag(&self) -> bool {
        self.press == Some(PressOrigin::Body)
    }

    pub(crate) fn captured(&self) -> bool {
        matches!(self.press, Some(PressOrigin::Body | PressOrigin::Controls))
    }

    pub(crate) fn pass_through(&self, full_click_through: bool, region: PetHitRegion) -> bool {
        if full_click_through {
            true
        } else if let Some(press) = self.press {
            press == PressOrigin::Outside
        } else {
            region == PetHitRegion::Outside
        }
    }
}

/// Resolve only our own native pet window, not another app using the same title.
#[cfg(windows)]
fn find_pet_window(title: &str) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::{
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId},
    };
    let wide_title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let current_pid = unsafe { GetCurrentProcessId() };
    let mut hwnd = std::ptr::null_mut();
    loop {
        hwnd = unsafe {
            FindWindowExW(
                std::ptr::null_mut(),
                hwnd,
                std::ptr::null(),
                wide_title.as_ptr(),
            )
        };
        if hwnd.is_null() {
            return hwnd;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == current_pid {
            return hwnd;
        }
    }
}

/// Read-only native hit check: never capture a press going to a different app.
#[cfg(windows)]
pub(crate) fn native_pet_hit(cursor: [f32; 2]) -> bool {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPhysicalPoint},
    };
    if !cursor.iter().all(|v| v.is_finite()) {
        return false;
    }
    let pet = find_pet_window(PET_WINDOW_TITLE);
    if pet.is_null() {
        return false;
    }
    let hit = unsafe {
        WindowFromPhysicalPoint(POINT {
            x: cursor[0].round() as i32,
            y: cursor[1].round() as i32,
        })
    };
    !hit.is_null() && (hit == pet || unsafe { GetAncestor(hit, GA_ROOT) } == pet)
}

#[cfg(not(windows))]
pub(crate) fn native_pet_hit(_cursor: [f32; 2]) -> bool {
    false
}

/// Updates our pet window's click-through flag without altering styles of other windows.
#[cfg(windows)]
pub(crate) fn set_pet_window_click_through(title: &str, pass_through: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };
    let hwnd = find_pet_window(title);
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let next = if pass_through {
            ex | WS_EX_LAYERED | WS_EX_TRANSPARENT
        } else {
            (ex | WS_EX_LAYERED) & !WS_EX_TRANSPARENT
        };
        if next != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn set_pet_window_click_through(_title: &str, _pass_through: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_bounds() -> Bounds<Points> {
        Bounds::new(point(px(1000.0), px(500.0)), size(px(300.0), px(400.0)))
    }

    #[test]
    fn pet_gaze_centers_on_eye_anchor_and_tracks_directions() {
        let bounds = test_bounds();
        let center = compute_pet_gaze([1150.0, 620.0], bounds, 1.0).unwrap();
        assert!(center[0].abs() < 1e-5);
        assert!(center[1].abs() < 1e-5);

        let left_up = compute_pet_gaze([850.0, 320.0], bounds, 1.0).unwrap();
        assert!(left_up[0] < -0.5);
        assert!(left_up[1] < -0.5);

        let right_down = compute_pet_gaze([1650.0, 1120.0], bounds, 1.0).unwrap();
        assert!(right_down[0] > 0.9);
        assert!(right_down[1] > 0.9);
    }

    #[test]
    fn pet_gaze_respects_display_dpi_scale() {
        let bounds = test_bounds();
        let center = compute_pet_gaze([1725.0, 930.0], bounds, 1.5).unwrap();
        assert!(center[0].abs() < 1e-5);
        assert!(center[1].abs() < 1e-5);
        assert!(cursor_over_pet_interactive([1725.0, 930.0], bounds, 1.5));
        // Transparent outer left margin passes through and does not count as hovered.
        assert!(!cursor_over_pet_interactive([1520.0, 930.0], bounds, 1.5));
        assert!(!cursor_over_pet_interactive([100.0, 100.0], bounds, 1.5));
    }

    #[test]
    fn default_origin_docks_bottom_right_on_primary_display() {
        let display = Display::new(
            Default::default(),
            Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0))),
            Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1040.0))),
            true,
        );
        let origin = default_pet_origin(&[display], default_pet_size());
        assert_eq!(origin.x.0, 1920.0 - DEFAULT_PET_WIDTH - SCREEN_MARGIN);
        assert_eq!(origin.y.0, 1040.0 - DEFAULT_PET_HEIGHT - SCREEN_MARGIN);
    }

    #[test]
    fn wheel_resize_preserves_bottom_center_and_clamps_limits() {
        let bounds = test_bounds();
        let bigger = resize_bounds_by_wheel(bounds, 2.0).unwrap();
        assert!(bigger.size.height.0 > bounds.size.height.0);
        let old_bottom = bounds.origin.y.0 + bounds.size.height.0;
        let new_bottom = bigger.origin.y.0 + bigger.size.height.0;
        assert!((old_bottom - new_bottom).abs() <= 1.0);

        let tiny = Bounds::new(point(px(0.0), px(0.0)), size(px(165.0), px(MIN_PET_HEIGHT)));
        assert!(resize_bounds_by_wheel(tiny, -2.0).is_none());
    }

    #[test]
    fn direct_drag_moves_window_by_dpi_scaled_cursor_delta() {
        let anchor = DragAnchor {
            cursor_px: [900.0, 600.0],
            origin_pt: [500.0, 300.0],
            scale_factor: 1.5,
        };
        let moved = drag_window_origin(anchor, [1050.0, 450.0]).unwrap();
        assert_eq!(moved, [600.0, 200.0]);
    }

    #[test]
    fn pointer_passthrough_policy_protects_desktop_drags_and_margins() {
        use PetHitRegion::*;
        let mut p = PointerInteraction::default();
        p.sample(false, false, Outside, false);
        assert!(p.pass_through(false, Outside));
        p.sample(false, true, Outside, false);
        p.sample(false, true, Body, true);
        assert!(p.pass_through(false, Body));
        assert!(!p.body_drag());
        p.sample(false, false, Body, false);
        assert!(!p.pass_through(false, Body));
        // Poll runs before the UI down event; it must not enable pass-through.
        p.sample(false, true, Body, true);
        assert!(p.body_drag());
        assert!(!p.pass_through(false, Outside));
        p.confirm_body_press(false, true);
        p.sample(false, true, Outside, false);
        assert!(p.body_drag());
        p.sample(false, false, Outside, false);
        assert!(!p.body_drag());
        assert!(p.pass_through(false, Outside));
    }

    #[test]
    fn native_press_can_confirm_after_poll_but_controls_do_not_drag() {
        use PetHitRegion::*;
        let mut p = PointerInteraction::default();
        p.sample(false, false, Body, false);
        p.sample(false, true, Body, false);
        assert!(!p.body_drag());
        p.confirm_body_press(false, true);
        assert!(p.body_drag());
        p.sample(false, false, Controls, false);
        p.sample(false, true, Controls, true);
        assert!(p.captured());
        assert!(!p.body_drag());
        assert!(!p.pass_through(false, Outside));
        p.sample(true, true, Controls, true);
        assert!(p.pass_through(true, Controls));
        p.confirm_body_press(true, true);
        assert!(!p.body_drag());
        p.sample(false, true, Body, true);
        assert!(p.pass_through(false, Body));
    }

    #[test]
    fn controls_and_body_hit_regions_are_distinct() {
        let bounds = test_bounds();
        assert_eq!(
            pet_hit_region([1270.0, 520.0], bounds, 1.0),
            PetHitRegion::Controls
        );
        assert_eq!(
            pet_hit_region([1150.0, 650.0], bounds, 1.0),
            PetHitRegion::Body
        );
        assert_eq!(
            pet_hit_region([1001.0, 700.0], bounds, 1.0),
            PetHitRegion::Outside
        );
    }
}
