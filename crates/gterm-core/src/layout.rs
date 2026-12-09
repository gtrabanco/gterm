//! Block layout: pure geometry for the Warp-style block view.
//!
//! Scrollable content is a vertical stack of block cards over the grid's
//! absolute line range. The live prompt zone is not part of the scrollable
//! content: the app pins it to the bottom of the viewport as the input box.
//! Both the renderer and hit-testing derive their geometry from here, so a
//! line always sits at the same y for text, chrome and clicks.

/// Chrome sizes for block cards, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutMetrics {
    /// Height of one grid line.
    pub line_h: f32,
    /// Vertical space between two cards (the 1px divider lives here).
    pub card_gap: f32,
    /// Header strip height inside a card (0 disables headers).
    pub card_head: f32,
    /// Card padding above and below the text content.
    pub card_pad_v: f32,
    /// Card padding to the left and right of the text content.
    pub card_pad_h: f32,
}

impl LayoutMetrics {
    /// Extra vertical chrome a fully visible card adds around its text.
    pub fn card_chrome(&self) -> f32 {
        self.card_head + 2.0 * self.card_pad_v
    }
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        Self {
            line_h: 18.0,
            card_gap: 10.0,
            card_head: 20.0,
            card_pad_v: 6.0,
            card_pad_h: 12.0,
        }
    }
}

/// One renderable card: a block (or the tail of one) over the ring buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub id: u64,
    /// First line still present in the ring (evicted head lines excluded).
    pub start_abs: u64,
    /// Last line of the block.
    pub end_abs: u64,
    /// Content-space y of the card's top edge.
    pub top: f32,
    /// Content-space y where the first line's text starts.
    pub content_top: f32,
    /// Content-space y of the card's bottom edge.
    pub bottom: f32,
    /// False when the block's head (and header strip) scrolled out of the
    /// ring; the card is clipped at the top of the content.
    pub has_header: bool,
    /// Padding above the text (0 when the card top is clipped).
    pub pad_top: f32,
}

impl Segment {
    pub fn content_bottom(&self) -> f32 {
        self.bottom
    }

    pub fn line_count(&self) -> u64 {
        self.end_abs - self.start_abs + 1
    }

    /// Inclusive start / exclusive end of the absolute line range whose
    /// rows intersect the content-space viewport `[view_top, view_bottom)`.
    /// Lets renderers cost O(visible lines) instead of O(all block lines)
    /// when a block is huge.
    pub fn visible_range(&self, view_top: f32, view_bottom: f32, line_h: f32) -> (u64, u64) {
        let line_h = line_h.max(0.001);
        let count = self.line_count();
        let content_bottom = self.content_top + count as f32 * line_h;
        if view_bottom <= self.content_top || view_top >= content_bottom {
            return (self.start_abs, self.start_abs); // no intersection
        }
        let rel_top = (view_top - self.content_top).max(0.0);
        let rel_bottom = (view_bottom - self.content_top).min(count as f32 * line_h);
        let i_min = (rel_top / line_h).floor() as u64;
        let i_max = ((rel_bottom / line_h).ceil() as u64).clamp(i_min + 1, count);
        (self.start_abs + i_min, self.start_abs + i_max)
    }
}

/// Stack of segments in content space (y grows downward, y=0 is the oldest
/// visible line). The app subtracts the scroll offset to get screen space.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    metrics: LayoutMetrics,
    segments: Vec<Segment>,
    total_h: f32,
    first_abs: u64,
}

/// Block descriptor for [`Layout::build`]: (id, start_abs, end_abs),
/// ascending and non-overlapping, as produced by `BlockTracker`.
pub type BlockSpan = (u64, u64, u64);

impl Layout {
    /// Build the segment stack. Blocks whose lines fully left the ring are
    /// skipped; blocks partially evicted keep their tail without a header.
    pub fn build(blocks: &[BlockSpan], first_abs: u64, m: LayoutMetrics) -> Self {
        let mut segments = Vec::with_capacity(blocks.len());
        let mut y = 0.0f32;
        for &(id, start, end) in blocks {
            if end < first_abs {
                continue; // fully evicted
            }
            let intact = start >= first_abs;
            let has_header = intact && m.card_head > 0.0;
            let vis_start = start.max(first_abs);
            let top = if intact { y } else { 0.0 };
            let pad_top = if intact { m.card_pad_v } else { 0.0 };
            let head_h = if has_header { m.card_head } else { 0.0 };
            let content_top = top + head_h + pad_top;
            let content_h = (end - vis_start + 1) as f32 * m.line_h;
            let bottom = content_top + content_h + m.card_pad_v;
            segments.push(Segment {
                id,
                start_abs: vis_start,
                end_abs: end,
                top,
                content_top,
                bottom,
                has_header,
                pad_top,
            });
            y = bottom + m.card_gap;
        }
        let total_h = segments.last().map(|s| s.bottom).unwrap_or_default();
        Self {
            metrics: m,
            segments,
            total_h,
            first_abs,
        }
    }

    pub fn metrics(&self) -> &LayoutMetrics {
        &self.metrics
    }

    pub fn first_abs(&self) -> u64 {
        self.first_abs
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Height of the whole stack; the viewport shows the last
    /// `total_height` pixels when not scrolled.
    pub fn total_height(&self) -> f32 {
        self.total_h
    }

    /// Content-space y of a grid line's top edge, if the line lies in a
    /// segment.
    pub fn y_of_line(&self, abs: u64) -> Option<f32> {
        let seg = self.segment_of(abs)?;
        Some(seg.content_top + (abs - seg.start_abs) as f32 * self.metrics.line_h)
    }

    /// Line under a content-space y, or the closest line at or above it
    /// (gaps between cards snap to the line above). Returns (abs, segment id).
    pub fn abs_at_y(&self, y: f32) -> Option<(u64, u64)> {
        let seg = self
            .segments
            .iter()
            .filter(|s| s.content_top <= y)
            .last()?;
        let idx = (((y - seg.content_top) / self.metrics.line_h).floor() as u64)
            .min(seg.line_count().saturating_sub(1));
        Some((seg.start_abs + idx, seg.id))
    }

    /// The segment whose card covers a content-space y, gaps included.
    pub fn segment_at_y(&self, y: f32) -> Option<&Segment> {
        self.segments.iter().find(|s| s.top <= y && y < s.bottom)
    }

    /// Segment containing a given absolute line.
    pub fn segment_of(&self, abs: u64) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|s| s.start_abs <= abs && abs <= s.end_abs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics() -> LayoutMetrics {
        LayoutMetrics {
            line_h: 10.0,
            card_gap: 4.0,
            card_head: 6.0,
            card_pad_v: 2.0,
            card_pad_h: 8.0,
        }
    }

    #[test]
    fn single_block_geometry() {
        // 5 lines: content 50, chrome head 6 + pad 2*2 = 10.
        let l = Layout::build(&[(1, 100, 104)], 100, metrics());
        let s = &l.segments()[0];
        assert_eq!(s.start_abs, 100);
        assert!(s.has_header);
        assert_eq!(s.top, 0.0);
        assert_eq!(s.content_top, 8.0);
        assert_eq!(s.bottom, 8.0 + 50.0 + 2.0);
        assert_eq!(l.total_height(), s.bottom);
        assert_eq!(l.y_of_line(100), Some(8.0));
        assert_eq!(l.y_of_line(104), Some(8.0 + 40.0));
        assert_eq!(l.y_of_line(99), None);
    }

    #[test]
    fn two_blocks_stack_with_gap() {
        let l = Layout::build(&[(1, 0, 4), (2, 6, 7)], 0, metrics());
        let [a, b] = l.segments() else { panic!() };
        assert_eq!(a.bottom, 8.0 + 50.0 + 2.0); // 60
        assert_eq!(b.top, 60.0 + 4.0); // gap
        assert_eq!(b.content_top, b.top + 6.0 + 2.0);
        assert_eq!(b.bottom, b.content_top + 20.0 + 2.0);
        assert_eq!(l.total_height(), b.bottom);
    }

    #[test]
    fn partially_evicted_block_clips_header() {
        // Block 1 spans 90..104 but the ring starts at 100: header gone,
        // card starts at content 0 with the surviving 5 lines.
        let l = Layout::build(&[(1, 90, 104)], 100, metrics());
        let s = &l.segments()[0];
        assert_eq!(s.start_abs, 100);
        assert!(!s.has_header);
        assert_eq!(s.top, 0.0);
        assert_eq!(s.content_top, 0.0);
        assert_eq!(s.bottom, 50.0 + 2.0);
        assert_eq!(l.y_of_line(90), None);
        assert_eq!(l.y_of_line(100), Some(0.0));
    }

    #[test]
    fn fully_evicted_block_is_skipped() {
        let l = Layout::build(&[(1, 0, 99), (2, 100, 104)], 100, metrics());
        assert_eq!(l.segments().len(), 1);
        assert_eq!(l.segments()[0].id, 2);
        assert_eq!(l.segments()[0].top, 0.0);
    }

    #[test]
    fn no_blocks_is_empty() {
        let l = Layout::build(&[], 0, metrics());
        assert!(l.segments().is_empty());
        assert_eq!(l.total_height(), 0.0);
        assert_eq!(l.abs_at_y(5.0), None);
    }

    #[test]
    fn headers_disabled_drops_chrome() {
        let m = LayoutMetrics {
            card_head: 0.0,
            ..metrics()
        };
        let l = Layout::build(&[(1, 0, 4)], 0, m);
        let s = &l.segments()[0];
        assert!(!s.has_header);
        assert_eq!(s.content_top, 2.0); // pad only
    }

    #[test]
    fn abs_at_y_roundtrips_inside_and_across_blocks() {
        let l = Layout::build(&[(1, 0, 4), (2, 6, 9)], 0, metrics());
        for abs in [0u64, 2, 4, 6, 9] {
            let y = l.y_of_line(abs).unwrap();
            assert_eq!(l.abs_at_y(y).unwrap().0, abs, "abs {abs}");
        }
        // Gap between the cards snaps to the line above (4).
        let gap_y = l.segments()[1].top + 1.0;
        assert_eq!(l.abs_at_y(gap_y).unwrap().0, 4);
        // Below the last line clamps to it.
        assert_eq!(l.abs_at_y(10_000.0).unwrap().0, 9);
    }

    #[test]
    fn segment_at_y_finds_gaps_as_cards() {
        let l = Layout::build(&[(1, 0, 4), (2, 6, 9)], 0, metrics());
        let a = l.segment_at_y(l.segments()[0].top + 1.0).unwrap();
        assert_eq!(a.id, 1);
        let b = l.segment_at_y(l.segments()[1].content_top + 1.0).unwrap();
        assert_eq!(b.id, 2);
        // In the gap: nearest card below wins.
        let g = l.segment_at_y(l.segments()[1].top + 0.5).unwrap();
        assert_eq!(g.id, 2);
    }

    #[test]
    fn y_offsets_stay_monotonic() {
        let blocks: Vec<BlockSpan> =
            (0..20).map(|i| (i, i * 10, i * 10 + 9)).collect();
        let l = Layout::build(&blocks, 0, metrics());
        let mut prev = -1.0;
        for s in l.segments() {
            assert!(s.top >= prev);
            prev = s.bottom;
        }
        assert_eq!(l.segments().len(), 20);
    }

    fn bare_metrics() -> LayoutMetrics {
        LayoutMetrics {
            line_h: 10.0,
            card_gap: 0.0,
            card_head: 0.0,
            card_pad_v: 0.0,
            card_pad_h: 0.0,
        }
    }

    #[test]
    fn visible_range_slices_viewport_only() {
        // 100-line block (100..199), content_top = 0, line_h = 10.
        let l = Layout::build(&[(1, 100, 199)], 100, bare_metrics());
        let s = &l.segments()[0];
        assert_eq!(s.content_top, 0.0);
        assert_eq!(s.visible_range(0.0, 30.0, 10.0), (100, 103));
        assert_eq!(s.visible_range(38.0, 58.0, 10.0), (103, 106));
        assert_eq!(s.visible_range(970.0, 2000.0, 10.0), (197, 200));
        // Fully above/below the card: empty range.
        assert_eq!(s.visible_range(-50.0, -20.0, 10.0), (100, 100));
        assert_eq!(s.visible_range(5000.0, 5100.0, 10.0), (100, 100));
    }

    #[test]
    fn visible_range_respects_content_top() {
        // With a header + pad, content starts at head 6 + pad 2 = 8.
        let l = Layout::build(&[(1, 0, 4)], 0, metrics());
        let s = &l.segments()[0];
        assert_eq!(s.content_top, 8.0);
        // Viewport [0, 20): line 0 (y 8..18) and line 1 (y 18..28).
        assert_eq!(s.visible_range(0.0, 20.0, 10.0), (0, 2));
        // Viewport [30, 40): line 2 y 28..38 intersects (38 > 30).
        assert_eq!(s.visible_range(30.0, 40.0, 10.0), (2, 4));
    }
}
