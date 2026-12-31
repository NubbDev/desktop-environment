mod bar;
mod popup;
mod surface_a;
mod surface_b;
mod surface_c;

use de_core::wayland::{
    Anchor, KeyboardInteractivity, Layer, LayerSize, Margin, NewLayerShellSettings,
};
use de_core::{ShellRunner, SizingMode};
use de_ui::Tokens;
use iced::widget::container;
use iced::{Border, Color, Element, Size, Theme, border};

pub(crate) const MODES: &[&str] = &["Compact", "Detailed", "Verbose"];

#[derive(Debug)]
pub(crate) struct SharedState {
    pub(crate) shared_clicks: u32,
    pub(crate) mode: &'static str,
}

fn main() -> Result<(), de_core::wayland::Error> {
    let tokens = Tokens::one_dark_pro();

    ShellRunner::<Theme, iced::Renderer>::new("de-playground", |store, ctx| {
        store.insert(SharedState {
            shared_clicks: 0,
            mode: MODES[0],
        });

        ctx.open_on_all_monitors(|monitor, _store| {
            let label = format!("{} · {}x{}", monitor.name, monitor.width(), monitor.height());
            (
                NewLayerShellSettings {
                    size: LayerSize::fill_width(54),
                    layer: Layer::Top,
                    anchor: Anchor::Top | Anchor::Left | Anchor::Right,
                    exclusive_zone: Some(40),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    namespace: Some(format!("de-playground-bar-{}", monitor.name)),
                    ..Default::default()
                },
                SizingMode::Fixed,
                bar::build_bar(label),
            )
        });

        ctx.open_layer(
            NewLayerShellSettings {
                size: LayerSize::px(420, 280),
                layer: Layer::Top,
                anchor: Anchor::Top | Anchor::Right,
                margin: Some(Margin {
                    top: 16,
                    right: 16,
                    bottom: 0,
                    left: 0,
                }),
                keyboard_interactivity: KeyboardInteractivity::None,
                namespace: Some("de-playground-surface-a".into()),
                ..Default::default()
            },
            SizingMode::MaxBoundsInputRegion {
                max_size: Size::new(420.0, 280.0),
            },
            surface_a::build_surface_a(),
        );

        ctx.open_layer(
            NewLayerShellSettings {
                size: LayerSize::px(300, 220),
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

        ctx.open_layer(
            NewLayerShellSettings {
                size: LayerSize::px(360, 220),
                layer: Layer::Top,
                anchor: Anchor::Bottom | Anchor::Left,
                margin: Some(Margin {
                    top: 0,
                    right: 0,
                    bottom: 16,
                    left: 16,
                }),
                keyboard_interactivity: KeyboardInteractivity::None,
                namespace: Some("de-playground-surface-c".into()),
                ..Default::default()
            },
            SizingMode::MaxBoundsInputRegion {
                max_size: Size::new(360.0, 220.0),
            },
            surface_c::build_surface_c(),
        );
    })
    .theme(|_, _| Some(Theme::Dark))
    .style(move |_, _| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: tokens.palette.text_primary,
    })
    .antialiasing(true)
    .run()
}

pub(crate) fn card<'a, M: 'a>(
    content: impl Into<Element<'a, M, Theme, iced::Renderer>>,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = Tokens::one_dark_pro();
    container(content)
        .padding(t.spacing.md)
        .style(move |_theme| container::Style {
            background: Some(t.palette.surface_base.into()),
            border: Border {
                color: t.palette.border_subtle,
                width: 1.0,
                radius: border::Radius::from(t.radii.card),
            },
            ..Default::default()
        })
        .into()
}
