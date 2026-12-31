/// Typography size ramp in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    pub caption: f32,
    pub body: f32,
    pub subtitle: f32,
    pub title: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Typography {
    pub const STANDARD: Self = Self {
        caption: 11.0,
        body: 13.0,
        subtitle: 14.0,
        title: 16.0,
    };
}
