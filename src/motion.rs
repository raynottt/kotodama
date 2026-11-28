//! Shared motion primitives for KOTODAMA.
//!
//! All transitions are interruptible: a new target can be supplied every frame.
//! Repaints are requested only while an animated value is still travelling.
use std::time::Duration;

use eframe::egui::{self, Color32};

pub const BUTTON_PRESS: f32 = 0.095;
pub const HOVER: f32 = 0.145;
pub const NAV_INDICATOR: f32 = 0.180;
pub const CARD_HOVER: f32 = 0.185;
pub const PAGE_TRANSITION: f32 = 0.175;
pub const PAGE_FLIP: f32 = 0.245;
pub const COVER_FADE: f32 = 0.220;
pub const MODAL_OPEN: f32 = 0.190;
pub const MODAL_CLOSE: f32 = 0.130;
pub const THEME_TRANSITION: f32 = 0.260;
pub const FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Interpolate toward `target`. Calling this with a changed target interrupts
/// the previous transition from its current value instead of restarting a timer.
pub fn value(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    duration: f32,
    reduce_motion: bool,
) -> f32 {
    if reduce_motion || duration <= 0.0 {
        return target;
    }

    let current = ctx.animate_value_with_time(id, target, duration);
    if (current - target).abs() > 0.001 {
        ctx.request_repaint_after(FRAME_INTERVAL);
    }
    current
}

pub fn boolean(
    ctx: &egui::Context,
    id: egui::Id,
    target: bool,
    duration: f32,
    reduce_motion: bool,
) -> f32 {
    if reduce_motion || duration <= 0.0 {
        return if target { 1.0 } else { 0.0 };
    }

    // egui reverses the easing curve when the target becomes false, so hover
    // and press transitions remain smooth even when interrupted mid-flight.
    ctx.animate_bool_with_time_and_easing(id, target, duration, ease_out_cubic)
}

pub fn lerp_color(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> u8 {
        (a as f32 + (b as f32 - a as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[allow(dead_code)]
pub fn ease_out_expo(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * t)
    }
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_is_bounded_and_monotonic() {
        let samples: Vec<f32> = (0..=100)
            .map(|i| ease_out_cubic(i as f32 / 100.0))
            .collect();
        assert_eq!(samples.first().copied(), Some(0.0));
        assert_eq!(samples.last().copied(), Some(1.0));
        assert!(samples.windows(2).all(|w| w[0] <= w[1]));

        let expo: Vec<f32> = (0..=100).map(|i| ease_out_expo(i as f32 / 100.0)).collect();
        assert!(expo.first().copied().unwrap_or(1.0) <= 0.002);
        assert_eq!(expo.last().copied(), Some(1.0));
        assert!(expo.windows(2).all(|w| w[0] <= w[1]));

        let smooth: Vec<f32> = (0..=100)
            .map(|i| ease_in_out_cubic(i as f32 / 100.0))
            .collect();
        assert_eq!(smooth.first().copied(), Some(0.0));
        assert_eq!(smooth.last().copied(), Some(1.0));
        assert!(smooth.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn color_lerp_keeps_exact_endpoints() {
        let a = Color32::from_rgba_unmultiplied(10, 20, 30, 40);
        let b = Color32::from_rgba_unmultiplied(210, 220, 230, 240);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
    }
}
