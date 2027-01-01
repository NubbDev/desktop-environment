use iced_core::{Border, Color, border};

use crate::style::{InteractionState, SurfaceStyle};

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

/// Semantic color palette for dark-glass Wayland shell surfaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub surface_base: Color,
    pub surface_elevated: Color,
    pub surface_overlay: Color,
    pub surface_interactive: Color,
    pub border_subtle: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl Default for Palette {
    fn default() -> Self {
        Self::dark()
    }
}

impl Palette {
    /// Default neutral dark-glass palette.
    pub const fn dark() -> Self {
        Self {
            surface_base: Color::from_rgba(0.10, 0.11, 0.16, 0.92),
            surface_elevated: Color::from_rgba(0.14, 0.16, 0.22, 0.94),
            surface_overlay: Color::from_rgba(0.12, 0.13, 0.19, 0.96),
            surface_interactive: Color::from_rgba(0.18, 0.20, 0.27, 0.90),
            border_subtle: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            border_strong: Color::from_rgba(1.0, 1.0, 1.0, 0.26),
            text_primary: Color::from_rgb(0.93, 0.94, 0.98),
            text_secondary: Color::from_rgb(0.72, 0.75, 0.84),
            text_muted: Color::from_rgb(0.52, 0.56, 0.66),
            accent: Color::from_rgb(0.42, 0.72, 1.0),
            success: Color::from_rgb(0.45, 0.88, 0.66),
            warning: Color::from_rgb(0.96, 0.65, 0.42),
            danger: Color::from_rgb(0.95, 0.42, 0.48),
        }
    }

    /// One Dark Pro (`#282c34` base, `#393e48` elevated, `#abb2bf`/`#979eab` text, `#61afef` accent).
    pub const fn one_dark_pro() -> Self {
        Self {
            surface_base: Color::from_rgba(0.157, 0.173, 0.204, 0.94),
            surface_elevated: Color::from_rgba(0.224, 0.243, 0.282, 0.95),
            surface_overlay: Color::from_rgba(0.129, 0.145, 0.169, 0.97),
            surface_interactive: Color::from_rgba(0.196, 0.216, 0.255, 0.92),
            border_subtle: Color::from_rgba(0.592, 0.620, 0.671, 0.18),
            border_strong: Color::from_rgba(0.671, 0.698, 0.749, 0.34),
            text_primary: Color::from_rgba(0.671, 0.698, 0.749, 1.0),
            text_secondary: Color::from_rgba(0.592, 0.620, 0.671, 1.0),
            text_muted: Color::from_rgba(0.361, 0.388, 0.439, 1.0),
            accent: Color::from_rgba(0.380, 0.686, 0.937, 1.0),
            success: Color::from_rgba(0.596, 0.765, 0.475, 1.0),
            warning: Color::from_rgba(0.898, 0.753, 0.482, 1.0),
            danger: Color::from_rgba(0.878, 0.424, 0.459, 1.0),
        }
    }

    /// Catppuccin Mocha (`#1e1e2e` base, `#313244` surface0, `#cdd6f4` text, `#89b4fa` blue).
    pub const fn catppuccin_mocha() -> Self {
        Self {
            surface_base: rgba(0x1e, 0x1e, 0x2e, 0.94),
            surface_elevated: rgba(0x31, 0x32, 0x44, 0.95),
            surface_overlay: rgba(0x18, 0x18, 0x25, 0.97),
            surface_interactive: rgba(0x45, 0x47, 0x5a, 0.88),
            border_subtle: rgba(0xcd, 0xd6, 0xf4, 0.14),
            border_strong: rgba(0xcd, 0xd6, 0xf4, 0.28),
            text_primary: rgb(0xcd, 0xd6, 0xf4),
            text_secondary: rgb(0xba, 0xc2, 0xde),
            text_muted: rgb(0x6c, 0x70, 0x86),
            accent: rgb(0x89, 0xb4, 0xfa),
            success: rgb(0xa6, 0xe3, 0xa1),
            warning: rgb(0xf9, 0xe2, 0xaf),
            danger: rgb(0xf3, 0x8b, 0xa8),
        }
    }

    /// Tokyo Night (`#1a1b26` bg, `#24283b` storm, `#c0caf5` fg, `#7aa2f7` blue).
    pub const fn tokyo_night() -> Self {
        Self {
            surface_base: rgba(0x1a, 0x1b, 0x26, 0.94),
            surface_elevated: rgba(0x24, 0x28, 0x3b, 0.95),
            surface_overlay: rgba(0x16, 0x16, 0x1e, 0.97),
            surface_interactive: rgba(0x29, 0x2e, 0x42, 0.92),
            border_subtle: rgba(0xc0, 0xca, 0xf5, 0.14),
            border_strong: rgba(0xc0, 0xca, 0xf5, 0.28),
            text_primary: rgb(0xc0, 0xca, 0xf5),
            text_secondary: rgb(0xa9, 0xb1, 0xd6),
            text_muted: rgb(0x56, 0x5f, 0x89),
            accent: rgb(0x7a, 0xa2, 0xf7),
            success: rgb(0x9e, 0xce, 0x6a),
            warning: rgb(0xe0, 0xaf, 0x68),
            danger: rgb(0xf7, 0x76, 0x8e),
        }
    }

    /// Gruvbox Dark (`#282828` bg0, `#3c3836` bg1, `#ebdbb2` fg, `#83a598` aqua/blue).
    pub const fn gruvbox_dark() -> Self {
        Self {
            surface_base: rgba(0x28, 0x28, 0x28, 0.94),
            surface_elevated: rgba(0x3c, 0x38, 0x36, 0.95),
            surface_overlay: rgba(0x1d, 0x20, 0x21, 0.97),
            surface_interactive: rgba(0x50, 0x49, 0x45, 0.90),
            border_subtle: rgba(0xeb, 0xdb, 0xb2, 0.14),
            border_strong: rgba(0xeb, 0xdb, 0xb2, 0.28),
            text_primary: rgb(0xeb, 0xdb, 0xb2),
            text_secondary: rgb(0xd5, 0xc4, 0xa1),
            text_muted: rgb(0x92, 0x83, 0x74),
            accent: rgb(0x83, 0xa5, 0x98),
            success: rgb(0xb8, 0xbb, 0x26),
            warning: rgb(0xfa, 0xbd, 0x2f),
            danger: rgb(0xfb, 0x49, 0x34),
        }
    }

    /// Nord (`#2e3440` nord0, `#3b4252` nord1, `#eceff4` nord6, `#88c0d0` frost).
    pub const fn nord() -> Self {
        Self {
            surface_base: rgba(0x2e, 0x34, 0x40, 0.94),
            surface_elevated: rgba(0x3b, 0x42, 0x52, 0.95),
            surface_overlay: rgba(0x24, 0x29, 0x33, 0.97),
            surface_interactive: rgba(0x43, 0x4c, 0x5e, 0.92),
            border_subtle: rgba(0xec, 0xef, 0xf4, 0.14),
            border_strong: rgba(0xec, 0xef, 0xf4, 0.28),
            text_primary: rgb(0xec, 0xef, 0xf4),
            text_secondary: rgb(0xd8, 0xde, 0xe9),
            text_muted: rgb(0x7b, 0x88, 0xa1),
            accent: rgb(0x88, 0xc0, 0xd0),
            success: rgb(0xa3, 0xbe, 0x8c),
            warning: rgb(0xeb, 0xcb, 0x8b),
            danger: rgb(0xbf, 0x61, 0x6a),
        }
    }

    /// Dracula (`#282a36` bg, `#343746` elevated, `#f8f8f2` fg, `#bd93f9` purple).
    pub const fn dracula() -> Self {
        Self {
            surface_base: rgba(0x28, 0x2a, 0x36, 0.94),
            surface_elevated: rgba(0x34, 0x37, 0x46, 0.95),
            surface_overlay: rgba(0x21, 0x22, 0x2c, 0.97),
            surface_interactive: rgba(0x44, 0x47, 0x5a, 0.90),
            border_subtle: rgba(0xf8, 0xf8, 0xf2, 0.14),
            border_strong: rgba(0xf8, 0xf8, 0xf2, 0.28),
            text_primary: rgb(0xf8, 0xf8, 0xf2),
            text_secondary: rgb(0xc5, 0xc8, 0xd6),
            text_muted: rgb(0x62, 0x72, 0xa4),
            accent: rgb(0xbd, 0x93, 0xf9),
            success: rgb(0x50, 0xfa, 0x7b),
            warning: rgb(0xf1, 0xfa, 0x8c),
            danger: rgb(0xff, 0x55, 0x55),
        }
    }

    /// Rosé Pine (`#191724` base, `#1f1d2e` surface, `#e0def4` text, `#c4a7e7` iris).
    pub const fn rose_pine() -> Self {
        Self {
            surface_base: rgba(0x19, 0x17, 0x24, 0.94),
            surface_elevated: rgba(0x1f, 0x1d, 0x2e, 0.95),
            surface_overlay: rgba(0x26, 0x23, 0x3a, 0.97),
            surface_interactive: rgba(0x2a, 0x27, 0x3f, 0.92),
            border_subtle: rgba(0xe0, 0xde, 0xf4, 0.14),
            border_strong: rgba(0xe0, 0xde, 0xf4, 0.28),
            text_primary: rgb(0xe0, 0xde, 0xf4),
            text_secondary: rgb(0x90, 0x8c, 0xaa),
            text_muted: rgb(0x6e, 0x6a, 0x86),
            accent: rgb(0xc4, 0xa7, 0xe7),
            success: rgb(0x9c, 0xcf, 0xd8),
            warning: rgb(0xf6, 0xc1, 0x77),
            danger: rgb(0xeb, 0x6f, 0x92),
        }
    }

    /// Returns `color` with its alpha channel clamped to `0.0..=1.0`.
    pub fn with_alpha(color: Color, alpha: f32) -> Color {
        Color {
            a: alpha.clamp(0.0, 1.0),
            ..color
        }
    }

    /// Sets the alpha of all four surface roles (`base`, `elevated`, `overlay`, `interactive`)
    /// to `alpha` (clamped to `0.0..=1.0`).
    pub fn surface_alpha(mut self, alpha: f32) -> Self {
        let a = alpha.clamp(0.0, 1.0);
        self.surface_base.a = a;
        self.surface_elevated.a = a;
        self.surface_overlay.a = a;
        self.surface_interactive.a = a;
        self
    }

    /// Scales the alpha of all four surface roles proportionally by `factor`
    /// (preserving relative contrast between base, elevated, overlay, and interactive).
    pub fn scale_surface_alpha(mut self, factor: f32) -> Self {
        let f = factor.max(0.0);
        self.surface_base.a = (self.surface_base.a * f).clamp(0.0, 1.0);
        self.surface_elevated.a = (self.surface_elevated.a * f).clamp(0.0, 1.0);
        self.surface_overlay.a = (self.surface_overlay.a * f).clamp(0.0, 1.0);
        self.surface_interactive.a = (self.surface_interactive.a * f).clamp(0.0, 1.0);
        self
    }

    /// Builds a standard [`SurfaceStyle`] for [`crate::Interactive`] controls using an
    /// optional accent color (defaults to `self.accent`).
    pub fn interactive_surface(
        &self,
        state: InteractionState,
        accent: Option<Color>,
        radius: f32,
    ) -> SurfaceStyle {
        let tint = accent.unwrap_or(self.accent);
        let radius = border::Radius::from(radius);

        match state {
            InteractionState::Idle => SurfaceStyle {
                background: self.surface_interactive,
                border: Border {
                    color: self.border_subtle,
                    width: 1.0,
                    radius,
                },
            },
            InteractionState::Hovered => SurfaceStyle {
                background: Self::with_alpha(tint, 0.35),
                border: Border {
                    color: tint,
                    width: 1.5,
                    radius,
                },
            },
            InteractionState::Pressed => SurfaceStyle {
                background: Self::with_alpha(tint, 0.65),
                border: Border {
                    color: self.text_primary,
                    width: 1.5,
                    radius,
                },
            },
        }
    }

    /// Builds a ghost [`SurfaceStyle`] that is fully transparent at `Idle` and tints
    /// smoothly on `Hovered` and `Pressed` (useful for bar buttons and icon controls).
    pub fn ghost_surface(
        &self,
        state: InteractionState,
        accent: Option<Color>,
        radius: f32,
    ) -> SurfaceStyle {
        let tint = accent.unwrap_or(self.accent);
        let radius = border::Radius::from(radius);

        match state {
            InteractionState::Idle => SurfaceStyle {
                background: Color::TRANSPARENT,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius,
                },
            },
            InteractionState::Hovered => SurfaceStyle {
                background: Self::with_alpha(tint, 0.22),
                border: Border {
                    color: Self::with_alpha(tint, 0.6),
                    width: 1.0,
                    radius,
                },
            },
            InteractionState::Pressed => SurfaceStyle {
                background: Self::with_alpha(tint, 0.45),
                border: Border {
                    color: tint,
                    width: 1.0,
                    radius,
                },
            },
        }
    }
}
