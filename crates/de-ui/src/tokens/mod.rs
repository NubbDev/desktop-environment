mod palette;
mod spacing;
mod typography;

pub use palette::Palette;
pub use spacing::{Radii, Spacing};
pub use typography::Typography;

/// Unified design token bundle for desktop shell surfaces.
///
/// Combines a semantic [`Palette`], a 4 px [`Spacing`] grid, [`Radii`] corner presets,
/// and a [`Typography`] size ramp.
///
/// # Example
/// ```rust
/// use de_ui::{Palette, Tokens};
///
/// // Use your One Dark Pro palette with 65% glassy surface opacity:
/// let tokens = Tokens::one_dark_pro().surface_alpha(0.65);
/// assert_eq!(tokens.palette.surface_base.a, 0.65);
///
/// // Or pick any other built-in coding palette:
/// let mocha = Tokens::with_palette(Palette::catppuccin_mocha());
/// assert_eq!(mocha.palette, Palette::catppuccin_mocha());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tokens {
    pub palette: Palette,
    pub spacing: Spacing,
    pub radii: Radii,
    pub typography: Typography,
}

impl Tokens {
    pub const fn with_palette(palette: Palette) -> Self {
        Self {
            palette,
            spacing: Spacing::STANDARD,
            radii: Radii::STANDARD,
            typography: Typography::STANDARD,
        }
    }

    pub const fn dark() -> Self {
        Self::with_palette(Palette::dark())
    }

    pub const fn one_dark_pro() -> Self {
        Self::with_palette(Palette::one_dark_pro())
    }

    /// Sets the alpha of all four palette surface roles in one call.
    pub fn surface_alpha(mut self, alpha: f32) -> Self {
        self.palette = self.palette.surface_alpha(alpha);
        self
    }

    /// Scales all four palette surface alphas proportionally by `factor`.
    pub fn scale_surface_alpha(mut self, factor: f32) -> Self {
        self.palette = self.palette.scale_surface_alpha(factor);
        self
    }
}

#[cfg(test)]
mod tests {
    use iced_core::Color;

    use super::*;
    use crate::style::InteractionState;

    fn assert_valid_color(c: Color) {
        assert!((0.0..=1.0).contains(&c.r));
        assert!((0.0..=1.0).contains(&c.g));
        assert!((0.0..=1.0).contains(&c.b));
        assert!((0.0..=1.0).contains(&c.a));
    }

    fn assert_valid_palette(p: Palette) {
        for c in [
            p.surface_base,
            p.surface_elevated,
            p.surface_overlay,
            p.surface_interactive,
            p.border_subtle,
            p.border_strong,
            p.text_primary,
            p.text_secondary,
            p.text_muted,
            p.accent,
            p.success,
            p.warning,
            p.danger,
        ] {
            assert_valid_color(c);
        }
    }

    #[test]
    fn all_builtin_palettes_have_valid_colors_and_monotonic_scales() {
        let t = Tokens::dark();
        assert_eq!(t, Tokens::default());
        assert_eq!(Tokens::one_dark_pro().palette, Palette::one_dark_pro());

        for palette in [
            Palette::dark(),
            Palette::one_dark_pro(),
            Palette::catppuccin_mocha(),
            Palette::tokyo_night(),
            Palette::gruvbox_dark(),
            Palette::nord(),
            Palette::dracula(),
            Palette::rose_pine(),
        ] {
            assert_valid_palette(palette);
        }

        assert!(t.spacing.xs < t.spacing.sm);
        assert!(t.spacing.sm < t.spacing.md);
        assert!(t.spacing.md < t.spacing.lg);
        assert!(t.spacing.lg < t.spacing.xl);

        assert!(t.radii.sm < t.radii.control);
        assert!(t.radii.control < t.radii.card);
        assert!(t.radii.card < t.radii.pill);

        assert!(t.typography.caption < t.typography.body);
        assert!(t.typography.body < t.typography.subtitle);
        assert!(t.typography.subtitle < t.typography.title);
    }

    #[test]
    fn interactive_surface_clamps_alpha_and_distinguishes_states() {
        let p = Palette::one_dark_pro();
        assert_eq!(Palette::with_alpha(p.accent, 2.0).a, 1.0);
        assert_eq!(Palette::with_alpha(p.accent, -1.0).a, 0.0);

        let idle = p.interactive_surface(InteractionState::Idle, None, 10.0);
        let hovered = p.interactive_surface(InteractionState::Hovered, None, 10.0);
        let pressed = p.interactive_surface(InteractionState::Pressed, None, 10.0);

        assert_ne!(idle, hovered);
        assert_ne!(hovered, pressed);
        assert_eq!(hovered.border.color, p.accent);
        assert_eq!(pressed.border.color, p.text_primary);

        let ghost_idle = p.ghost_surface(InteractionState::Idle, None, 10.0);
        assert_eq!(ghost_idle.background.a, 0.0);
        assert_eq!(ghost_idle.border.width, 0.0);

        let glass = Tokens::one_dark_pro().surface_alpha(0.5);
        assert_eq!(glass.palette.surface_base.a, 0.5);
        assert_eq!(glass.palette.surface_interactive.a, 0.5);

        let scaled = Tokens::one_dark_pro().scale_surface_alpha(0.5);
        assert!(scaled.palette.surface_base.a < Tokens::one_dark_pro().palette.surface_base.a);
    }
}
