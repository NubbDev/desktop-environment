use de_core::{ImageCache, SharedStore};
use de_services::{SpotifyCommand, SpotifyState};
use de_ui::icons::media::{BackwardIcon, ForwardIcon, PauseIcon, PlayIcon};
use de_ui::{Icon, interactive, marquee, measure, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Alignment, Shaping, Wrapping};
use iced::widget::{self, Image, Row};
use iced::{Element, Padding, Theme};

use crate::ui::style::{PILL_RADIUS, font_with_weight, pill_box, tokens};

const COVER_SIZE: u32 = 20;
const MAX_TEXT_WIDTH: f32 = 160.0;

/// Renders the dedicated Spotify pill when Spotify is running, or `None` when closed.
///
/// Clicking the album cover / track label toggles the anchored `SpotifyPanel` popup,
/// while the playback buttons control Spotify directly.
pub(crate) fn spotify_pill<'a, M: Clone + 'a>(
    store: &'a SharedStore,
    pill_id: widget::Id,
    on_toggle_panel: M,
    on_command: impl Fn(SpotifyCommand) -> M + Copy,
) -> Option<Element<'a, M, Theme, iced::Renderer>> {
    let song = store.get::<Option<SpotifyState>>()?.as_ref()?;
    if song.title.is_empty() {
        return None;
    }

    let t = tokens();
    let mut info_row = Row::new().spacing(6).align_y(Vertical::Center);

    if let Some(url) = song.art_url.as_deref()
        && let Some(cache) = store.get::<ImageCache>()
    {
        let cover = Image::new(cache.get_sized_or_placeholder(url, COVER_SIZE * 2))
            .width(COVER_SIZE)
            .height(COVER_SIZE);
        info_row = info_row.push(cover);
    }

    info_row = info_row.push(track_label(song));

    let clickable_info = interactive(info_row)
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(on_toggle_panel)
        .style(move |_theme, interaction| {
            t.palette
                .ghost_surface(interaction, Some(t.palette.success), PILL_RADIUS)
        });

    let content = Row::new()
        .spacing(6)
        .align_y(Vertical::Center)
        .push(clickable_info)
        .push(media_controls(song.is_playing, on_command));

    Some(measure(pill_box(t.palette.success, content)).id(pill_id).into())
}

fn track_label<'a, M: 'a>(song: &'a SpotifyState) -> Element<'a, M, Theme, iced::Renderer> {
    let mut label = Row::new()
        .spacing(4)
        .align_y(Vertical::Center)
        .push(styled_text(&song.title, Weight::Bold));

    if let Some(artist) = song.artists.first() {
        label = label
            .push(styled_text("|", Weight::Bold))
            .push(styled_text(artist, Weight::Normal));
    }

    marquee(label).max_width(MAX_TEXT_WIDTH).into()
}

fn styled_text<'a, M: 'a>(value: &'a str, weight: Weight) -> Element<'a, M, Theme, iced::Renderer> {
    let color = tokens().palette.success;
    text::Text::new(value)
        .font(font_with_weight(weight))
        .size(14)
        .wrapping(Wrapping::None)
        .style(move |_theme: &Theme| text::Style { color: Some(color) })
        .into()
}

pub(super) fn media_controls<'a, M: Clone + 'a>(
    is_playing: bool,
    on_command: impl Fn(SpotifyCommand) -> M + Copy,
) -> Element<'a, M, Theme, iced::Renderer> {
    let play_button = if is_playing {
        control_button(PauseIcon, on_command(SpotifyCommand::PlayPause))
    } else {
        control_button(PlayIcon, on_command(SpotifyCommand::PlayPause))
    };

    Row::new()
        .spacing(4)
        .align_y(Vertical::Center)
        .push(control_button(
            BackwardIcon,
            on_command(SpotifyCommand::Previous),
        ))
        .push(play_button)
        .push(control_button(
            ForwardIcon,
            on_command(SpotifyCommand::Next),
        ))
        .into()
}

fn control_button<'a, M: Clone + 'a>(
    icon: impl Icon,
    msg: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let (dx, dy) = icon.optical_offset();
    let glyph = text::Text::new(icon.to_char())
        .font(font_with_weight(Weight::Bold))
        .size(15)
        .line_height(1.0)
        .align_x(Alignment::Center)
        .align_y(Vertical::Center)
        .wrapping(Wrapping::None)
        .shaping(Shaping::Advanced)
        .style(move |_theme: &Theme| text::Style {
            color: Some(t.palette.success),
        });

    interactive(glyph)
        .padding(Padding {
            top: 2.0 + dy.max(0.0),
            bottom: 2.0 + (-dy).max(0.0),
            left: 4.0 + dx.max(0.0),
            right: 4.0 + (-dx).max(0.0),
        })
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(msg)
        .style(move |_theme, interaction| {
            t.palette
                .ghost_surface(interaction, Some(t.palette.success), PILL_RADIUS)
        })
        .into()
}
