use iced_anim::Animated;

pub struct State {
    pub is_hovered: bool,
    pub is_pressed: bool,
    pub hover: Animated<f32>,
    pub press: Animated<f32>,
}
