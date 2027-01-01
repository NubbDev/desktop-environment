use std::time::{Duration, Instant};

use de_core::{ErasedWindow, ImageCache, build_window};
use de_services::{SpotifyCommand, SpotifyState};
use de_ui::{marquee, split_text};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Alignment, Wrapping};
use iced::widget::{Column, Image, Row, container, progress_bar, stack};
use iced::{Border, Color, Element, Length, Padding, Task, Theme};

use crate::ui::bar::spotify::media_controls;
use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

pub(super) const PANEL_WIDTH: u32 = 330;
pub(super) const PANEL_HEIGHT: u32 = 152;

const COVER_SIZE: u32 = 72;
const PROGRESS_HEIGHT: f32 = 20.0;

struct SpotifyPanelState;

#[derive(Debug, Clone)]
enum SpotifyPanelMsg {
    Command { command: SpotifyCommand },
    Done,
}

/// Builds the anchored `xdg_popup` showing full Spotify track info, live `SplitText`
/// progress bar, and playback controls.
pub(super) fn build_spotify_panel() -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(SpotifyPanelState)
        .view(|_state, store| {
            let t = tokens();
            let Some(song) = store.get::<Option<SpotifyState>>().and_then(|s| s.as_ref()) else {
                return panel_box(
                    t.palette.success,
                    text::Text::new("Spotify is not running")
                        .size(13)
                        .style(move |_: &Theme| text::Style {
                            color: Some(t.palette.text_secondary),
                        }),
                );
            };

            let mut top = Row::new().spacing(12).align_y(Vertical::Center);
            if let Some(url) = song.art_url.as_deref()
                && let Some(cache) = store.get::<ImageCache>()
            {
                let cover = Image::new(cache.get_sized_or_placeholder(url, COVER_SIZE * 2))
                    .width(COVER_SIZE)
                    .height(COVER_SIZE);
                top = top.push(cover);
            }

            let title = marquee(
                text::Text::new(song.title.as_str())
                    .font(font_with_weight(Weight::Bold))
                    .size(15)
                    .wrapping(Wrapping::None)
                    .style(move |_: &Theme| text::Style {
                        color: Some(t.palette.success),
                    }),
            )
            .max_width(215.0);

            let artists = song.artists.join(", ");
            let artist_el = marquee(
                text::Text::new(artists)
                    .size(13)
                    .wrapping(Wrapping::None)
                    .style(move |_: &Theme| text::Style {
                        color: Some(t.palette.text_primary),
                    }),
            )
            .max_width(215.0);

            let mut meta = Column::new().spacing(3).push(title).push(artist_el);
            if let Some(album) = song.album.as_deref() {
                meta = meta.push(
                    marquee(
                        text::Text::new(album)
                            .size(11)
                            .wrapping(Wrapping::None)
                            .style(move |_: &Theme| text::Style {
                                color: Some(t.palette.text_muted),
                            }),
                    )
                    .max_width(215.0),
                );
            }

            meta = meta.push(
                container(media_controls(song.is_playing, |command| {
                    SpotifyPanelMsg::Command { command }
                }))
                .padding(Padding {
                    top: 4.0,
                    ..Padding::ZERO
                }),
            );

            top = top.push(meta);

            let body = Column::new()
                .spacing(10)
                .push(top)
                .push(progress_widget(song));

            panel_box(t.palette.success, body)
        })
        .on_update(|_state, msg, _store, _ctx| match msg {
            SpotifyPanelMsg::Command { command } => Task::perform(
                async move {
                    if let Err(err) = de_services::spotify::send_command(command).await {
                        tracing::debug!(error = %err, "failed to send Spotify command");
                    }
                },
                |()| SpotifyPanelMsg::Done,
            ),
            SpotifyPanelMsg::Done => Task::none(),
        })
        .build()
}

fn progress_widget<'a>(
    song: &SpotifyState,
) -> Element<'a, SpotifyPanelMsg, Theme, iced::Renderer> {
    let t = tokens();
    let position = song.estimated_position(Instant::now());
    let duration = song.duration;

    let ratio = if !duration.is_zero() {
        (position.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let label = format!(
        "{} / {}",
        format_duration(position),
        format_duration(duration)
    );

    let bar = progress_bar(0.0..=1.0, ratio)
        .length(Length::Fill)
        .girth(PROGRESS_HEIGHT)
        .style(move |_: &Theme| progress_bar::Style {
            background: Color::TRANSPARENT.into(),
            bar: t.palette.success.into(),
            border: Border {
                color: t.palette.success,
                width: 1.0,
                radius: PILL_RADIUS.into(),
            },
        });

    let overlay_text = split_text(label, ratio)
        .width(Length::Fill)
        .height(Length::Fixed(PROGRESS_HEIGHT))
        .size(13)
        .font(font_with_weight(Weight::Bold))
        .align_x(Alignment::Center)
        .align_y(Vertical::Center)
        .color_before(t.palette.surface_overlay)
        .color_after(t.palette.success);

    stack![bar, overlay_text].into()
}

fn format_duration(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    let minutes = total_secs / 60;
    let seconds = total_secs % 60;
    format!("{minutes:02}:{seconds:02}")
}
