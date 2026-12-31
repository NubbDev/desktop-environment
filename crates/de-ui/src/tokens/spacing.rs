/// Spacing scale on a 4 px base grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
}

impl Default for Spacing {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Spacing {
    pub const STANDARD: Self = Self {
        xs: 4.0,
        sm: 8.0,
        md: 12.0,
        lg: 16.0,
        xl: 24.0,
    };
}

/// Corner radii scale for controls, cards, and pills.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radii {
    pub sm: f32,
    pub control: f32,
    pub card: f32,
    pub pill: f32,
}

impl Default for Radii {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Radii {
    pub const STANDARD: Self = Self {
        sm: 6.0,
        control: 10.0,
        card: 14.0,
        pill: 999.0,
    };
}
