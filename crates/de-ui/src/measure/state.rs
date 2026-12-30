use iced_core::Size;

#[derive(Debug, Default)]
pub struct State {
    pub measured: Size,
    pub last_reported: Option<Size<u32>>,
}
