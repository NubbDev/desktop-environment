use de_core::MonitorInfo;

/// Bounding box of a multi-monitor span group in logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SpanCanvas {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
}

/// Crop rectangle defining which slice of [`SpanCanvas`] a single monitor displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MonitorCrop {
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl SpanCanvas {
    /// Computes the combined bounding box across the specified `monitors`.
    pub(crate) fn from_monitors<'a>(monitors: impl IntoIterator<Item = &'a MonitorInfo>) -> Option<Self> {
        let mut iter = monitors.into_iter();
        let first = iter.next()?;

        let mut min_x = first.position.0;
        let mut min_y = first.position.1;
        let mut max_x = first.position.0 + first.width() as i32;
        let mut max_y = first.position.1 + first.height() as i32;

        for m in iter {
            min_x = min_x.min(m.position.0);
            min_y = min_y.min(m.position.1);
            max_x = max_x.max(m.position.0 + m.width() as i32);
            max_y = max_y.max(m.position.1 + m.height() as i32);
        }

        let width = (max_x - min_x).max(1) as u32;
        let height = (max_y - min_y).max(1) as u32;

        Some(Self {
            origin_x: min_x,
            origin_y: min_y,
            width,
            height,
        })
    }

    /// Returns the crop rectangle for a monitor located at `(pos_x, pos_y)` with `(width, height)`.
    pub(crate) fn crop_for(&self, pos_x: i32, pos_y: i32, width: u32, height: u32) -> MonitorCrop {
        let x = (pos_x - self.origin_x).max(0) as u32;
        let y = (pos_y - self.origin_y).max(0) as u32;
        MonitorCrop {
            canvas_w: self.width,
            canvas_h: self.height,
            x: x.min(self.width.saturating_sub(1)),
            y: y.min(self.height.saturating_sub(1)),
            width: width.max(1).min(self.width.saturating_sub(x).max(1)),
            height: height.max(1).min(self.height.saturating_sub(y).max(1)),
        }
    }
}
