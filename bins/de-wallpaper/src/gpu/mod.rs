mod pipeline;

use std::sync::Arc;
use std::time::{Duration, Instant};

use de_ipc::{TransitionKind, TransitionSpec, WallpaperFilter};
use iced::wgpu;
use iced::widget::shader::{self, Action, Viewport};
use iced::{Event, Rectangle, mouse, window};

use crate::media::FrameData;
use pipeline::WallpaperPipeline;

/// `wgpu` shader primitive that uploads one monitor's frame in-place, applies real-time
/// color/dim filters, and blends OBS-style GPU transitions between `prev` and `frame`.
#[derive(Debug)]
pub(crate) struct WallpaperPrimitive {
    monitor_name: String,
    seq: u64,
    frame: Arc<FrameData>,
    prev: Option<(u64, Arc<FrameData>)>,
    filter: WallpaperFilter,
    transition_kind: TransitionKind,
    progress: f32,
}

impl shader::Primitive for WallpaperPrimitive {
    type Pipeline = WallpaperPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        let prev = self
            .prev
            .as_ref()
            .map(|(pseq, f)| (*pseq, f.width, f.height, f.pixels.as_slice()));

        pipeline.prepare_monitor(
            device,
            queue,
            &self.monitor_name,
            self.seq,
            self.frame.width,
            self.frame.height,
            &self.frame.pixels,
            prev,
            self.filter,
            self.transition_kind,
            self.progress,
        );
    }

    fn draw(
        &self,
        pipeline: &Self::Pipeline,
        render_pass: &mut wgpu::RenderPass<'_>,
    ) -> bool {
        let Some(tex) = pipeline.textures.get(&self.monitor_name) else {
            return true;
        };

        render_pass.set_pipeline(&pipeline.render_pipeline);
        render_pass.set_bind_group(0, &tex.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

/// `iced::widget::shader::Program` rendering a monitor's persistent wallpaper texture
/// with live filters and GPU-driven OBS-style transitions.
pub(crate) struct WallpaperShader {
    monitor_name: String,
    seq: u64,
    frame: Arc<FrameData>,
    prev: Option<(u64, Arc<FrameData>)>,
    filter: WallpaperFilter,
    transition: TransitionSpec,
    transition_started: Option<Instant>,
}

impl WallpaperShader {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        monitor_name: String,
        seq: u64,
        frame: Arc<FrameData>,
        prev: Option<(u64, Arc<FrameData>)>,
        filter: WallpaperFilter,
        transition: TransitionSpec,
        transition_started: Option<Instant>,
    ) -> Self {
        Self {
            monitor_name,
            seq,
            frame,
            prev,
            filter,
            transition,
            transition_started,
        }
    }

    fn progress_at(&self, now: Instant) -> f32 {
        if self.transition.kind == TransitionKind::None
            || self.transition.duration_ms == 0
            || self.prev.is_none()
        {
            return 1.0;
        }
        let Some(started) = self.transition_started else {
            return 1.0;
        };
        let duration = Duration::from_millis(u64::from(self.transition.duration_ms));
        (now.saturating_duration_since(started).as_secs_f32() / duration.as_secs_f32())
            .clamp(0.0, 1.0)
    }
}

impl<Message> shader::Program<Message> for WallpaperShader {
    type State = ();
    type Primitive = WallpaperPrimitive;

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && self.progress_at(*now) < 1.0
        {
            return Some(Action::request_redraw());
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        let progress = self.progress_at(Instant::now());
        let kind = if self.prev.is_some() && progress < 1.0 {
            self.transition.kind
        } else {
            TransitionKind::None
        };

        WallpaperPrimitive {
            monitor_name: self.monitor_name.clone(),
            seq: self.seq,
            frame: self.frame.clone(),
            prev: self.prev.clone(),
            filter: self.filter,
            transition_kind: kind,
            progress,
        }
    }
}
