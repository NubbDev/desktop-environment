use std::ops::{Add, Mul, Sub};

use iced_anim::Animate;
use iced_core::Color;
use iced_core::border::{self, Border};

/// Visual state passed into [`crate::Interactive`] style closures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionState {
    Idle,
    Hovered,
    Pressed,
}

/// Background and border styling for an animated surface (such as [`crate::Interactive`]).
///
/// All interpolation helpers ([`lerp_color`], [`lerp_border`], [`lerp_surface_style`])
/// clamp `t` to `0.0..=1.0` so spring overshoot never produces invalid RGBA channels or
/// negative border widths/radii.
///
/// # Example
/// ```rust
/// use de_ui::{InteractionState, Palette};
///
/// let palette = Palette::one_dark_pro();
/// let subtle = palette
///     .interactive_surface(InteractionState::Hovered, None, 10.0)
///     .background_alpha(0.25);
/// assert_eq!(subtle.background.a, 0.25);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceStyle {
    pub background: Color,
    pub border: Border,
}

impl Default for SurfaceStyle {
    fn default() -> Self {
        Self {
            background: Color::TRANSPARENT,
            border: Border::default(),
        }
    }
}

impl SurfaceStyle {
    /// Returns a copy with `background.a` clamped to `0.0..=1.0`.
    pub fn background_alpha(mut self, alpha: f32) -> Self {
        self.background.a = alpha.clamp(0.0, 1.0);
        self
    }

    /// Returns a copy with `border.color.a` clamped to `0.0..=1.0`.
    pub fn border_alpha(mut self, alpha: f32) -> Self {
        self.border.color.a = alpha.clamp(0.0, 1.0);
        self
    }
}

pub fn lerp<T>(start: T, end: T, t: f32) -> T
where
    T: Add<Output = T> + Sub<Output = T> + Mul<f32, Output = T> + Copy,
{
    start + (end - start) * t
}

/// Clamps `t` to `0.0..=1.0` so spring overshoot never produces out-of-range RGBA channels.
pub fn lerp_color(start: Color, end: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: lerp(start.r, end.r, t),
        g: lerp(start.g, end.g, t),
        b: lerp(start.b, end.b, t),
        a: lerp(start.a, end.a, t),
    }
}

pub fn lerp_radius(start: border::Radius, end: border::Radius, t: f32) -> border::Radius {
    let mut out = start;
    out.lerp(&start, &end, t.clamp(0.0, 1.0));
    out
}

pub fn lerp_border(start: Border, end: Border, t: f32) -> Border {
    let t = t.clamp(0.0, 1.0);
    Border {
        color: lerp_color(start.color, end.color, t),
        width: lerp(start.width, end.width, t).max(0.0),
        radius: lerp_radius(start.radius, end.radius, t),
    }
}

pub fn lerp_surface_style(start: SurfaceStyle, end: SurfaceStyle, t: f32) -> SurfaceStyle {
    SurfaceStyle {
        background: lerp_color(start.background, end.background, t),
        border: lerp_border(start.border, end.border, t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    fn assert_color_eq(actual: Color, expected: Color) {
        assert!(
            approx_eq(actual.r, expected.r)
                && approx_eq(actual.g, expected.g)
                && approx_eq(actual.b, expected.b)
                && approx_eq(actual.a, expected.a),
            "expected {expected:?}, got {actual:?}"
        );
    }

    fn assert_radius_eq(actual: border::Radius, expected: border::Radius) {
        assert!(
            approx_eq(actual.top_left, expected.top_left)
                && approx_eq(actual.top_right, expected.top_right)
                && approx_eq(actual.bottom_right, expected.bottom_right)
                && approx_eq(actual.bottom_left, expected.bottom_left),
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn lerp_color_endpoints_and_midpoint() {
        let start = Color::from_rgba(0.0, 0.2, 0.4, 0.6);
        let end = Color::from_rgba(1.0, 0.8, 0.6, 1.0);

        assert_color_eq(lerp_color(start, end, 0.0), start);
        assert_color_eq(
            lerp_color(start, end, 0.5),
            Color::from_rgba(0.5, 0.5, 0.5, 0.8),
        );
        assert_color_eq(lerp_color(start, end, 1.0), end);
    }

    #[test]
    fn lerp_color_clamps_overshoot() {
        let start = Color::from_rgba(0.0, 0.2, 0.4, 0.0);
        let end = Color::from_rgba(1.0, 0.8, 0.6, 1.0);

        for t in [-0.5, 1.5] {
            let color = lerp_color(start, end, t);
            assert!((0.0..=1.0).contains(&color.r));
            assert!((0.0..=1.0).contains(&color.g));
            assert!((0.0..=1.0).contains(&color.b));
            assert!((0.0..=1.0).contains(&color.a));
        }
        assert_color_eq(lerp_color(start, end, -0.5), start);
        assert_color_eq(lerp_color(start, end, 1.5), end);
    }

    #[test]
    fn lerp_radius_interpolates_and_clamps_both_directions() {
        let start = border::Radius {
            top_left: 2.0,
            top_right: 4.0,
            bottom_right: 6.0,
            bottom_left: 8.0,
        };
        let end = border::Radius {
            top_left: 10.0,
            top_right: 12.0,
            bottom_right: 14.0,
            bottom_left: 16.0,
        };

        assert_radius_eq(lerp_radius(start, end, 0.0), start);
        assert_radius_eq(
            lerp_radius(start, end, 0.5),
            border::Radius {
                top_left: 6.0,
                top_right: 8.0,
                bottom_right: 10.0,
                bottom_left: 12.0,
            },
        );
        assert_radius_eq(lerp_radius(start, end, 1.0), end);

        assert_radius_eq(lerp_radius(start, end, -0.5), start);
        assert_radius_eq(lerp_radius(start, end, 1.5), end);

        // Decreasing radius must not dip below 0.0 on positive overshoot.
        let zero = border::Radius::from(0.0);
        let twelve = border::Radius::from(12.0);
        assert_radius_eq(lerp_radius(twelve, zero, 1.5), zero);
        assert_radius_eq(lerp_radius(twelve, zero, -0.5), twelve);
    }

    #[test]
    fn lerp_border_and_surface_style_clamp_width_and_channels() {
        let start = SurfaceStyle {
            background: Color::from_rgba(0.1, 0.2, 0.3, 0.4),
            border: Border {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.0),
                width: 4.0,
                radius: border::Radius::from(4.0),
            },
        };
        let end = SurfaceStyle {
            background: Color::from_rgba(0.9, 0.8, 0.7, 1.0),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 1.0),
                width: 0.0,
                radius: border::Radius::from(12.0),
            },
        };

        let mid = lerp_surface_style(start, end, 0.5);
        assert_color_eq(mid.background, Color::from_rgba(0.5, 0.5, 0.5, 0.7));
        assert!(approx_eq(mid.border.width, 2.0));
        assert_radius_eq(mid.border.radius, border::Radius::from(8.0));

        let under = lerp_surface_style(start, end, -0.5);
        assert_color_eq(under.background, start.background);
        assert!(approx_eq(under.border.width, 4.0));

        let over = lerp_surface_style(start, end, 1.5);
        assert_color_eq(over.background, end.background);
        assert!(over.border.width >= 0.0);
        assert!(approx_eq(over.border.width, 0.0));

        // Guard against negative widths even if passed directly as inputs.
        let neg = Border {
            width: -2.0,
            ..Border::default()
        };
        assert_eq!(lerp_border(neg, neg, 0.5).width, 0.0);
    }
}
