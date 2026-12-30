mod surface_a;
mod surface_b;

use de_core::wayland::{
    Anchor, KeyboardInteractivity, Layer, LayerSize, Margin, NewLayerShellSettings,
};
use de_core::{ShellRunner, SizingMode};
use iced::widget::container;
use iced::{Border, Color, Element, Theme, border};

pub(crate) const MODES: &[&str] = &["Compact", "Detailed", "Verbose"];

#[derive(Debug)]
pub(crate) struct SharedState {
    pub(crate) shared_clicks: u32,
    pub(crate) mode: &'static str,
}

fn main() -> Result<(), de_core::wayland::Error> {
    ShellRunner::<Theme, iced::Renderer>::new("de-playground", |store, ctx| {
        store.insert(SharedState {
            shared_clicks: 0,
            mode: MODES[0],
        });

        ctx.open_layer(
            NewLayerShellSettings {
                size: LayerSize::px(1, 1),
                layer: Layer::Top,
                anchor: Anchor::Top | Anchor::Right,
                margin: Some(Margin {
                    top: 16,
                    right: 16,
                    bottom: 0,
                    left: 0,
                }),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                namespace: Some("de-playground-surface-a".into()),
                ..Default::default()
            },
            SizingMode::AutoResize { max_size: None },
            surface_a::build_surface_a(),
        );

        ctx.open_layer(
            NewLayerShellSettings {
                size: LayerSize::px(1, 1),
                layer: Layer::Top,
                anchor: Anchor::Top | Anchor::Left,
                margin: Some(Margin {
                    top: 16,
                    right: 0,
                    bottom: 0,
                    left: 16,
                }),
                keyboard_interactivity: KeyboardInteractivity::None,
                namespace: Some("de-playground-surface-b".into()),
                ..Default::default()
            },
            SizingMode::AutoResize { max_size: None },
            surface_b::build_surface_b(),
        );
    })
    .theme(|_, _| Some(Theme::Dark))
    .style(|_, _| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::from_rgb(0.93, 0.94, 0.98),
    })
    .antialiasing(true)
    .run()
}

pub(crate) fn card<'a, M: 'a>(
    content: impl Into<Element<'a, M, Theme, iced::Renderer>>,
) -> Element<'a, M, Theme, iced::Renderer> {
    container(content)
        .padding(14)
        .style(|_theme| container::Style {
            background: Some(Color::from_rgba(0.10, 0.11, 0.16, 0.92).into()),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: border::Radius::from(14.0),
            },
            ..Default::default()
        })
        .into()
}
