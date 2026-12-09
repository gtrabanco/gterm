//! The block view: every command execution is one card in a vertical
//! scroll, Warp-style. Rendering and hit rects come from the same pure
//! layout (`gterm_core::Layout`), so clicks always land where things look.

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Shape, Stroke, Vec2};

use gterm_core::{BlockState, Layout, Segment};

use crate::session::Session;
use crate::theme::{GlyphMetrics, Theme};

/// Cards are inset this far from the viewport edges.
pub const CARD_MARGIN_X: f32 = 12.0;
/// Corner radius of block cards.
pub const CARD_RADIUS: f32 = 8.0;

/// Hit rects produced by one render pass, consumed by the app for clicks.
#[derive(Default)]
pub struct BlockHits {
    pub cards: Vec<(u64, Rect)>,
    pub menu_buttons: Vec<(u64, Rect)>,
    pub star_buttons: Vec<(u64, Rect)>,
    pub jump_buttons: Vec<(u64, Rect)>,
    pub hover_id: Option<u64>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_blocks(
    painter: &egui::Painter,
    area: Rect,
    session: &Session,
    layout: &Layout,
    scroll: f32,
    m: &GlyphMetrics,
    theme: &Theme,
    font_size: f32,
    selected: Option<u64>,
    find_query: Option<&str>,
    text_selection: Option<(u64, u64)>,
    hover_pos: Option<Pos2>,
    anim_time: f64,
) -> BlockHits {
    let mut hits = BlockHits::default();
    let clipped = painter.with_clip_rect(area);
    let metrics = *layout.metrics();
    let segments = layout.segments();
    let grid = session.term.grid();
    // id -> block map: header drawing must not scan all blocks per card.
    let blocks_by_id: std::collections::HashMap<u64, &gterm_core::Block> = session
        .tracker
        .blocks()
        .iter()
        .map(|b| (b.id, b))
        .collect();

    for (i, seg) in segments.iter().enumerate() {
        let top = area.top() + (seg.top - scroll);
        let bottom = area.top() + (seg.bottom - scroll);
        if bottom < area.top() || top > area.bottom() {
            continue;
        }
        let block = blocks_by_id.get(&seg.id).copied();
        let card = Rect::from_min_max(
            Pos2::new(area.left() + CARD_MARGIN_X, top.max(area.top() - 1.0)),
            Pos2::new(area.right() - CARD_MARGIN_X, bottom.min(area.bottom() + 1.0)),
        );
        let hovered = hover_pos.is_some_and(|p| card.contains(p));
        if hovered {
            hits.hover_id = Some(seg.id);
        }

        // Divider between this card and the previous one.
        if i > 0 {
            let dy = top - metrics.card_gap * 0.5;
            if dy > area.top() && dy < area.bottom() {
                clipped.line_segment(
                    [
                        Pos2::new(area.left() + CARD_MARGIN_X, dy),
                        Pos2::new(area.right() - CARD_MARGIN_X, dy),
                    ],
                    Stroke::new(1.0, theme.divider),
                );
            }
        }

        // Card background.
        let is_sel = selected == Some(seg.id);
        let fill = if is_sel {
            theme.card_selected
        } else if hovered {
            theme.card_hover
        } else {
            theme.card
        };
        clipped.add(Shape::rect_filled(
            card,
            CornerRadius::same(CARD_RADIUS as u8),
            fill,
        ));
        let stroke = if is_sel {
            Stroke::new(1.0, theme.accent)
        } else {
            Stroke::new(1.0, theme.border)
        };
        clipped.add(Shape::rect_stroke(
            card,
            CornerRadius::same(CARD_RADIUS as u8),
            stroke,
            egui::StrokeKind::Middle,
        ));
        hits.cards.push((seg.id, card));

        // Failure indicator: red bar on the card's left edge.
        let failed = block.is_some_and(|b| matches!(b.state, BlockState::Failed));
        if failed {
            clipped.add(Shape::rect_filled(
                Rect::from_min_max(
                    Pos2::new(card.left() + 2.0, card.top() + 4.0),
                    Pos2::new(card.left() + 5.0, card.bottom() - 4.0),
                ),
                CornerRadius::same(2),
                theme.err,
            ));
        }

        // Header strip: status dot + meta line + right-side actions.
        if seg.has_header {
            let head = Rect::from_min_max(
                Pos2::new(card.left(), card.top()),
                Pos2::new(card.right(), card.top() + metrics.card_head),
            );
            draw_header(
                &clipped,
                head,
                seg,
                block,
                session,
                theme,
                font_size,
                selected,
                hover_pos,
                anim_time,
                &mut hits,
            );
        }

        // Text rows: only the lines intersecting the viewport. A huge
        // block must never cost O(all its lines) per frame.
        let cmd_lines = block.map(|b| b.cmd_lines.max(1) as u64).unwrap_or(1);
        let content_x = card.left() + metrics.card_pad_h;
        let (vis_start, vis_end) =
            seg.visible_range(scroll, scroll + area.height(), metrics.line_h);
        let mut abs = vis_start;
        while abs < vis_end {
            let y = area.top()
                + (seg.content_top + (abs - seg.start_abs) as f32 * metrics.line_h - scroll);
            // Text lives inside the card's horizontal padding, which is
            // also what the grid column width was sized against.
            let row_rect = Rect::from_min_max(
                Pos2::new(content_x, y),
                Pos2::new(card.right() - metrics.card_pad_h, y + metrics.line_h),
            );
            // Text selection wash.
            if let Some((a, b)) = text_selection {
                if abs >= a.min(b) && abs <= a.max(b) {
                    clipped.add(Shape::rect_filled(
                        row_rect,
                        CornerRadius::ZERO,
                        theme.selection,
                    ));
                }
            }
            draw_row(
                &clipped,
                row_rect,
                grid.line(abs),
                m,
                theme,
                font_size,
                abs - seg.start_abs < cmd_lines,
                find_query,
            );
            abs += 1;
        }
    }

    hits
}

#[allow(clippy::too_many_arguments)]
fn draw_header(
    painter: &egui::Painter,
    head: Rect,
    seg: &Segment,
    block: Option<&gterm_core::Block>,
    session: &Session,
    theme: &Theme,
    font_size: f32,
    selected: Option<u64>,
    hover_pos: Option<Pos2>,
    anim_time: f64,
    hits: &mut BlockHits,
) {
    let is_sel = selected == Some(seg.id);
    let hovered = hover_pos.is_some_and(|p| head.contains(p));

    // Status dot.
    let dot = match block.map(|b| b.state) {
        Some(BlockState::Finished) => theme.ok,
        Some(BlockState::Failed) => theme.err,
        Some(BlockState::Running) => theme.accent,
        _ => theme.faint,
    };
    let dot_pos = Pos2::new(head.left() + 14.0, head.center().y);
    painter.add(Shape::circle_filled(dot_pos, 3.0, dot));

    // Meta text: user@host · shell · cwd · git:(branch) · (duration)
    let mut meta = session.user_at_host.clone();
    if let Some(shell) = &session.shell_info {
        meta.push_str(&format!("   {shell}"));
    }
    if let Some(cwd) = block.and_then(|b| b.cwd.as_deref()) {
        meta.push_str(&format!("   {}", shorten_home(cwd)));
    }
    if let Some(git) = block.and_then(|b| b.git.as_ref()) {
        meta.push_str(&format!("   git:({}{})", git.branch, if git.dirty { "*" } else { "" }));
    }
    let dur = duration_label(session, seg.id, anim_time);
    meta.push_str(&format!("   ({dur})"));
    painter.text(
        Pos2::new(head.left() + 24.0, head.center().y),
        Align2::LEFT_CENTER,
        &meta,
        FontId::monospace(font_size * 0.78),
        theme.dim,
    );

    // Right-side actions: bookmark star, scroll-to-bottom (selected), menu.
    let mut x = head.right() - 8.0;
    if is_sel || hovered {
        let btn = Rect::from_center_size(
            Pos2::new(x - 7.0, head.center().y),
            Vec2::splat(15.0),
        );
        painter.add(Shape::rect_filled(btn, CornerRadius::same(4), Color32::TRANSPARENT));
        super::icons::dots(painter, btn, if hovered || is_sel { theme.dim } else { theme.faint });
        hits.menu_buttons.push((seg.id, btn));
        x = btn.left() - 2.0;
    }
    if is_sel {
        let btn = Rect::from_center_size(
            Pos2::new(x - 7.0, head.center().y),
            Vec2::splat(15.0),
        );
        super::icons::arrow_down_bar(painter, btn, theme.dim);
        hits.jump_buttons.push((seg.id, btn));
        x = btn.left() - 2.0;
    }
    if is_sel || hovered {
        let marked = session.bookmarks.contains(&seg.id);
        let btn = Rect::from_center_size(
            Pos2::new(x - 7.0, head.center().y),
            Vec2::splat(15.0),
        );
        super::icons::star(
            painter,
            btn,
            if marked { theme.warn } else { theme.dim },
            marked,
        );
        hits.star_buttons.push((seg.id, btn));
    }
}

/// One grid line inside a card: optional find highlights, styled runs
/// (command lines forced bold).
#[allow(clippy::too_many_arguments)]
fn draw_row(
    painter: &egui::Painter,
    row: Rect,
    line: Option<&gterm_core::grid::Line>,
    m: &GlyphMetrics,
    theme: &Theme,
    font_size: f32,
    force_bold: bool,
    find_query: Option<&str>,
) {
    let Some(line) = line else { return };

    // Find highlights behind the text. Byte offsets from String::find are
    // mapped through char indices so multi-byte queries (accents, emoji)
    // can neither panic on non-boundary slicing nor misplace the wash.
    if let Some(q) = find_query {
        if !q.is_empty() {
            let (text, cols) = text_with_cols(line);
            let lower = text.to_lowercase();
            let ql = q.to_lowercase();
            let mut byte2char = vec![0usize; lower.len() + 1];
            for (ci, (bi, _)) in lower.char_indices().enumerate() {
                byte2char[bi] = ci;
            }
            byte2char[lower.len()] = lower.chars().count();
            let mut from = 0usize;
            while let Some(pos) = lower[from..].find(&ql) {
                let start_b = from + pos;
                let end_b = start_b + ql.len();
                let (start_c, end_c) = (byte2char[start_b], byte2char[end_b]);
                let x0 = row.left() + char_col(&cols, start_c) as f32 * m.width;
                let w = (end_c - start_c) as f32 * m.width;
                painter.add(Shape::rect_filled(
                    Rect::from_min_size(
                        Pos2::new(x0, row.top() + 1.0),
                        Vec2::new(w.max(m.width), row.height() - 2.0),
                    ),
                    CornerRadius::same(2),
                    theme.accent_soft,
                ));
                from = end_b;
            }
        }
    }

    for (start_col, end_col, text, style) in styled_runs(line, line.cells().len()) {
        if text.is_empty() {
            continue;
        }
        let x = row.left() + start_col as f32 * m.width;
        let width = (end_col - start_col) as f32 * m.width;
        let fg = theme.resolve(style.fg);
        if style.bg != gterm_core::Color::Default {
            painter.add(Shape::rect_filled(
                Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(width, row.height())),
                CornerRadius::ZERO,
                theme.resolve(style.bg),
            ));
        }
        let mut style = style;
        if force_bold {
            style.bold = true;
        }
        let final_fg = if style.inverse { invert(fg) } else { fg };
        let font = FontId::monospace(font_size);
        let mut pos = Pos2::new(x, row.top());
        if style.bold {
            // No bold font file is loaded: fake it with a double draw.
            painter.text(Pos2::new(pos.x + 0.35, pos.y), Align2::LEFT_TOP, &text, font.clone(), final_fg);
        }
        if style.italic {
            pos = Pos2::new(pos.x + 0.4, pos.y);
        }
        painter.text(pos, Align2::LEFT_TOP, &text, font, final_fg);
        if style.underline {
            painter.line_segment(
                [
                    Pos2::new(x, row.bottom() - 1.5),
                    Pos2::new(x + width, row.bottom() - 1.5),
                ],
                Stroke::new(1.0, final_fg),
            );
        }
    }
}

/// Styled runs of a line: (start_col, end_col, text, style). Empty cells
/// break runs (they keep the card background); wide continuations join the
/// previous run's column span.
pub fn styled_runs(
    line: &gterm_core::grid::Line,
    cols: usize,
) -> Vec<(usize, usize, String, gterm_core::Style)> {
    let cells = line.cells();
    let mut out = Vec::new();
    let mut run = String::new();
    let mut run_style: Option<gterm_core::Style> = None;
    let mut run_start = 0usize;
    let mut run_end = 0usize;
    for col in 0..cols.min(cells.len()) {
        let cell = &cells[col];
        match cell.content {
            gterm_core::CellContent::Empty => {
                flush_run(&mut out, &mut run, &mut run_style, run_start, run_end);
                run_start = col + 1;
                run_end = col + 1;
            }
            gterm_core::CellContent::WideContinuation => {
                run_end = col + 1;
            }
            gterm_core::CellContent::Char(c) => {
                if run_style.map_or(true, |s| s != cell.style) {
                    flush_run(&mut out, &mut run, &mut run_style, run_start, run_end);
                    run_start = col;
                    run_style = Some(cell.style);
                }
                run.push(c);
                run_end = col + 1;
            }
        }
    }
    flush_run(&mut out, &mut run, &mut run_style, run_start, run_end);
    out
}

fn flush_run(
    out: &mut Vec<(usize, usize, String, gterm_core::Style)>,
    run: &mut String,
    style: &mut Option<gterm_core::Style>,
    start: usize,
    end: usize,
) {
    if !run.is_empty() {
        if let Some(s) = style.take() {
            out.push((start, end, std::mem::take(run), s));
        } else {
            run.clear();
        }
    }
}

/// Line text plus, per char index, the grid column the char starts at.
fn text_with_cols(line: &gterm_core::grid::Line) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut cols = Vec::new();
    for (col, cell) in line.cells().iter().enumerate() {
        match cell.content {
            gterm_core::CellContent::Char(c) => {
                cols.push(col);
                text.push(c);
            }
            gterm_core::CellContent::WideContinuation => {}
            gterm_core::CellContent::Empty => {
                cols.push(col);
                text.push(' ');
            }
        }
    }
    // Trailing blanks are decoration for find ranges only.
    let trimmed = text.trim_end().len();
    text.truncate(trimmed);
    cols.truncate(trimmed);
    (text, cols)
}

fn char_col(cols: &[usize], char_idx: usize) -> usize {
    cols.get(char_idx).copied().unwrap_or(cols.len())
}

fn invert(c: Color32) -> Color32 {
    Color32::from_rgb(255 - c.r(), 255 - c.g(), 255 - c.b())
}

pub fn shorten_home(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() {
        if let Some(rest) = path.strip_prefix(&home) {
            return format!("~{rest}");
        }
    }
    path.to_string()
}

/// Header duration label: measured for closed blocks, live for running.
fn duration_label(session: &Session, id: u64, anim_time: f64) -> String {
    if let Some(d) = session.duration_of(id) {
        return format_duration(d);
    }
    if session.tracker.open_block_id() == Some(id) {
        let dots = (anim_time * 2.0) as usize % 3 + 1;
        return format!("running {}", "·".repeat(dots));
    }
    "0ms".to_string()
}

pub fn format_duration(d: std::time::Duration) -> String {
    let ms = d.as_millis() as u64;
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 10_000 {
        // Warp-style precision: (3.277s)
        format!("{}.{:03}s", ms / 1000, ms % 1000)
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{}:{:02}", ms / 60_000, (ms % 60_000) / 1000)
    }
}
