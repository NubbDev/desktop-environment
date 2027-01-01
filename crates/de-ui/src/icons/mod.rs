pub mod media;
pub mod system;

use std::fmt::{Debug, Display};

pub use nf_icons;

/// Typed Nerd Font icon resolved at compile time via `nf_icons::nf!`, with optional
/// `(dx, dy)` optical centering offset.
pub trait Icon: Display + Debug + Copy {
    fn to_char(&self) -> String;

    fn optical_offset(&self) -> (f32, f32) {
        (0.0, 0.0)
    }
}

/// Defines a zero-sized typed Nerd Font icon implementing [`Icon`], [`Display`], and `From<T> for String`.
#[macro_export]
macro_rules! impl_icon {
    ($name:ident, $path:expr, $offset:expr) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name;

        impl $crate::icons::Icon for $name {
            fn to_char(&self) -> String {
                $crate::icons::nf_icons::nf!($path).to_string()
            }

            fn optical_offset(&self) -> (f32, f32) {
                $offset
            }
        }

        impl From<$name> for String {
            fn from(icon: $name) -> Self {
                use $crate::icons::Icon;
                icon.to_char()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                use $crate::icons::Icon;
                write!(f, "{}", self.to_char())
            }
        }
    };
    ($name:ident, $path:expr) => {
        $crate::impl_icon!($name, $path, (0.0, 0.0));
    };
}
