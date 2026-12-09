//! Grid model: a screen of `rows` lines plus a capped scrollback ring.
//!
//! Lines are addressed by an *absolute* index that only ever grows:
//! `abs(i) = first_abs + i`. When the screen scrolls, the top line moves into
//! `scrollback` (dropping the oldest line when over the cap) and `first_abs`
//! advances. Blocks reference absolute ranges, so they stay stable while the
//! buffer scrolls; once a line leaves the ring, only block text snapshots
//! survive (see `blocks.rs`).

use std::collections::VecDeque;

use crate::style::{Cell, CellContent, GitInfo, Style};

/// Alternate-screen buffer (DECSET 1049/47/1047). Holds its own screen and
/// cursor; scrollback does not grow while it is active.
#[derive(Debug)]
struct AltBuf {
    screen: Vec<Line>,
}

/// Mouse tracking mode requested by the running application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseMode {
    #[default]
    Off,
    /// 1000: report button presses and releases.
    Button,
    /// 1002: like Button plus motion while a button is held.
    Drag,
    /// 1003: report all motion.
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub col: usize,
    pub row: usize,
}

#[derive(Debug)]
pub struct Line {
    cells: Vec<Cell>,
    /// Git metadata attached to this line by the shell integration, if any.
    pub git: Option<GitInfo>,
}

impl Line {
    pub fn blank(cols: usize) -> Self {
        Self {
            cells: vec![Cell::default(); cols],
            git: None,
        }
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn clear(&mut self) {
        for c in &mut self.cells {
            *c = Cell::default();
        }
    }

    pub(crate) fn clear_with(&mut self, cell: Cell) {
        for c in &mut self.cells {
            *c = cell;
        }
    }

    /// Plain text, trailing blanks trimmed. Wide continuations render as
    /// nothing (their glyph lives in the preceding cell).
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut last_nonblank = None;
        for cell in self.cells.iter() {
            match cell.content {
                CellContent::Char(c) => {
                    out.push(c);
                    last_nonblank = Some(out.len());
                }
                CellContent::WideContinuation | CellContent::Empty => {
                    out.push(' ');
                }
            }
        }
        out.truncate(last_nonblank.unwrap_or(0));
        out
    }

    /// Plain text with trailing blank cells kept as spaces. Used to stitch
    /// wrapped typed commands back together across lines.
    pub fn text_raw(&self) -> String {
        let mut out = String::new();
        for cell in self.cells.iter() {
            match cell.content {
                CellContent::Char(c) => out.push(c),
                CellContent::WideContinuation | CellContent::Empty => out.push(' '),
            }
        }
        out
    }
}

pub struct Grid {
    cols: usize,
    rows: usize,
    scrollback_limit: usize,
    scrollback: VecDeque<Line>,
    screen: Vec<Line>,
    cursor: Cursor,
    saved_cursor: Option<Cursor>,
    first_abs: u64,
    /// Top/bottom margins (screen rows) for scroll regions, inclusive.
    scroll_top: usize,
    scroll_bottom: usize,
    cursor_visible: bool,
    origin_mode: bool,
    /// Autowrap deferred: cursor landed on the last column and the next
    /// printable char must wrap first.
    pending_wrap: bool,
    /// Alternate screen (vim, htop, less...) while `Some`.
    alt: Option<AltBuf>,
    /// Primary-buffer cursor parked here while the alt screen is active.
    alt_saved_cursor: Option<Cursor>,
    mouse_mode: MouseMode,
    sgr_mouse: bool,
    bracketed_paste: bool,
}

impl Grid {
    pub fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        assert!(rows >= 2 && cols >= 2);
        let screen = (0..rows).map(|_| Line::blank(cols)).collect();
        Self {
            cols,
            rows,
            scrollback_limit,
            scrollback: VecDeque::new(),
            screen,
            cursor: Cursor::default(),
            saved_cursor: None,
            first_abs: 0,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            cursor_visible: true,
            origin_mode: false,
            pending_wrap: false,
            alt: None,
            alt_saved_cursor: None,
            mouse_mode: MouseMode::Off,
            sgr_mouse: false,
            bracketed_paste: false,
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    /// Lines of the active screen (alt screen when running, else primary).
    pub fn screen_lines(&self) -> &[Line] {
        match &self.alt {
            Some(a) => &a.screen,
            None => &self.screen,
        }
    }

    pub fn in_alt_screen(&self) -> bool {
        self.alt.is_some()
    }

    pub fn mouse_mode(&self) -> MouseMode {
        self.mouse_mode
    }

    pub fn sgr_mouse(&self) -> bool {
        self.sgr_mouse
    }

    pub fn bracketed_paste(&self) -> bool {
        self.bracketed_paste
    }

    pub(crate) fn set_mouse_mode(&mut self, mode: MouseMode) {
        self.mouse_mode = mode;
    }

    pub(crate) fn set_sgr_mouse(&mut self, on: bool) {
        self.sgr_mouse = on;
    }

    pub(crate) fn set_bracketed_paste(&mut self, on: bool) {
        self.bracketed_paste = on;
    }

    fn active_screen_mut(&mut self) -> &mut Vec<Line> {
        match &mut self.alt {
            Some(a) => &mut a.screen,
            None => &mut self.screen,
        }
    }

    /// Switch to/from the alternate screen. `save_cursor` mirrors DECSET
    /// 1049 semantics (cursor saved on entry, restored on exit); 47 and
    /// 1047 switch buffers without touching the cursor. Returns whether the
    /// state changed, so the terminal can emit an event.
    pub(crate) fn set_alt_screen(&mut self, on: bool, save_cursor: bool) -> bool {
        if on {
            if self.alt.is_some() {
                return false;
            }
            if save_cursor {
                self.alt_saved_cursor = Some(self.cursor);
            }
            self.alt = Some(AltBuf {
                screen: (0..self.rows).map(|_| Line::blank(self.cols)).collect(),
            });
        } else {
            if self.alt.take().is_none() {
                return false;
            }
            if save_cursor {
                if let Some(c) = self.alt_saved_cursor.take() {
                    self.cursor = c;
                }
            }
        }
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.origin_mode = false;
        self.pending_wrap = false;
        true
    }

    pub fn total_lines(&self) -> u64 {
        self.first_abs + (self.scrollback.len() + self.screen.len()) as u64
    }

    /// Line by absolute index, if it still exists in the ring.
    pub fn line(&self, abs: u64) -> Option<&Line> {
        let idx = abs.checked_sub(self.first_abs)?;
        let len = self.scrollback.len() + self.screen.len();
        if idx >= len as u64 {
            return None;
        }
        let idx = idx as usize;
        Some(self.scrollback.get(idx).unwrap_or_else(|| {
            &self.screen[idx - self.scrollback.len()]
        }))
    }

    /// Inclusive absolute range to text, one `Line::text` per row. Rows that
    /// scrolled out are skipped; the range is considered fully lost when the
    /// start row is gone.
    pub fn text_range(&self, start_abs: u64, end_abs: u64) -> Option<String> {
        let mut out = Vec::new();
        let mut lost_start = false;
        let mut abs = start_abs;
        while abs <= end_abs {
            match self.line(abs) {
                Some(l) => out.push(l.text()),
                None => lost_start = true,
            }
            abs += 1;
        }
        if out.is_empty() {
            return None;
        }
        if lost_start {
            return None;
        }
        Some(out.join("\n"))
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        for line in self.scrollback.iter_mut() {
            Self::refit(line, cols);
        }
        match rows.cmp(&self.screen.len()) {
            std::cmp::Ordering::Greater => {
                // Keep the cursor glued to its content: if the cursor lives
                // in the bottom half, insert blanks on top and shift the
                // cursor down; otherwise append blanks at the bottom.
                let k = rows - self.screen.len();
                if self.cursor.row >= self.screen.len() / 2 {
                    while self.screen.len() < rows {
                        self.screen.insert(0, Line::blank(cols));
                    }
                    self.cursor.row += k;
                } else {
                    while self.screen.len() < rows {
                        self.screen.push(Line::blank(cols));
                    }
                }
            }
            std::cmp::Ordering::Less => {
                let k = self.screen.len() - rows;
                // Lines strictly below the cursor are dropped; the rest come
                // off the top into scrollback, cursor moving up with its
                // content.
                let below = self.screen.len() - 1 - self.cursor.row;
                let from_below = k.min(below);
                for _ in 0..from_below {
                    self.screen.pop();
                }
                let from_top = k - from_below;
                for _ in 0..from_top {
                    let l = self.screen.remove(0);
                    self.push_scrollback(l);
                }
                self.cursor.row = self.cursor.row.saturating_sub(from_top);
            }
            std::cmp::Ordering::Equal => {}
        }
        if let Some(alt) = &mut self.alt {
            // Alt screens have no history: blank lines are appended at the
            // bottom when growing, overflow is dropped when shrinking.
            for line in alt.screen.iter_mut() {
                Self::refit(line, cols);
            }
            if rows > alt.screen.len() {
                alt.screen.resize_with(rows, || Line::blank(cols));
            } else {
                alt.screen.truncate(rows);
            }
        }
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.origin_mode = false;
    }

    fn refit(line: &mut Line, cols: usize) {
        line.cells.resize(cols, Cell::default());
    }

    fn push_scrollback(&mut self, line: Line) {
        self.first_abs += 1;
        self.scrollback.push_back(line);
        while self.scrollback.len() > self.scrollback_limit {
            self.scrollback.pop_front();
            self.first_abs += 1;
        }
    }

    pub(crate) fn set_origin_mode(&mut self, on: bool) {
        self.origin_mode = on;
        if on {
            self.cursor.row = self.scroll_top;
            self.cursor.col = 0;
        }
    }

    /// Absolute index of the oldest line still in the ring.
    pub fn first_abs(&self) -> u64 {
        self.first_abs
    }

    /// Absolute index of the line the cursor is on.
    pub fn cursor_abs(&self) -> u64 {
        self.first_abs + (self.scrollback.len() + self.cursor.row) as u64
    }

    /// Newest absolute line index.
    pub fn last_abs(&self) -> u64 {
        self.total_lines().saturating_sub(1)
    }

    pub(crate) fn set_row(&mut self, row: usize) {
        self.move_cursor(self.cursor.col + 1, row);
        self.pending_wrap = false;
    }

    pub(crate) fn erase_chars(&mut self, n: usize, style: Style) {
        let (row_idx, col, cols) = (self.cursor.row, self.cursor.col, self.cols);
        let blank = Cell {
            content: CellContent::Empty,
            style,
        };
        let row = &mut self.active_screen_mut()[row_idx];
        let end = (col + n).min(cols);
        for c in row.cells.iter_mut().take(end).skip(col) {
            *c = blank;
        }
    }

    pub(crate) fn delete_chars(&mut self, n: usize) {
        let (row_idx, col, cols) = (self.cursor.row, self.cursor.col, self.cols);
        let row = &mut self.active_screen_mut()[row_idx];
        let end = (col + n).min(cols);
        row.cells.drain(col..end);
        row.cells.resize(cols, Cell::default());
    }

    pub(crate) fn insert_chars(&mut self, n: usize, style: Style) {
        let (row_idx, col, cols) = (self.cursor.row, self.cursor.col, self.cols);
        let blank = Cell {
            content: CellContent::Empty,
            style,
        };
        let row = &mut self.active_screen_mut()[row_idx];
        let n = n.min(cols - col);
        for _ in 0..n {
            row.cells.insert(col, blank);
        }
        row.cells.truncate(cols);
    }

    // ---- primitive operations used by the VTE performer ----

    pub(crate) fn put_char(&mut self, c: char, style: Style, width: usize) {
        // Deferred autowrap: the cursor parked on the last column, so this
        // glyph starts the next line.
        if self.pending_wrap {
            self.cursor.col = 0;
            self.linefeed();
            self.pending_wrap = false;
        }
        let (col, row_idx, cols) = (self.cursor.col, self.cursor.row, self.cols);
        if col >= cols {
            return;
        }
        {
            let row = &mut self.active_screen_mut()[row_idx];
            row.cells[col] = Cell {
                content: CellContent::Char(c),
                style,
            };
            if width == 2 && col + 1 < cols {
                row.cells[col + 1] = Cell {
                    content: CellContent::WideContinuation,
                    style,
                };
            }
        }
        self.cursor.col = (col + width).min(cols.saturating_sub(1) + 1);
        // Landing exactly on the last column leaves a "pending wrap" state:
        // the cursor stays, and the next printable char triggers the wrap.
        if self.cursor.col >= cols {
            self.cursor.col = cols - 1;
            self.pending_wrap = true;
        } else {
            self.pending_wrap = false;
        }
    }

    pub(crate) fn linefeed(&mut self) {
        if self.cursor.row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor.row < self.rows - 1 {
            self.cursor.row += 1;
        }
        self.pending_wrap = false;
    }

    pub(crate) fn reverse_linefeed(&mut self) {
        if self.cursor.row == self.scroll_top {
            self.scroll_down(1);
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
        }
        self.pending_wrap = false;
    }

    pub(crate) fn carriage_return(&mut self) {
        self.cursor.col = 0;
        self.pending_wrap = false;
    }

    pub(crate) fn backspace(&mut self) {
        self.cursor.col = self.cursor.col.saturating_sub(1);
        self.pending_wrap = false;
    }

    pub(crate) fn horizontal_tab(&mut self) {
        let next = ((self.cursor.col / 8) + 1) * 8;
        self.cursor.col = next.min(self.cols - 1);
        self.pending_wrap = false;
    }

    /// Insert `n` blank lines inside the scroll region (IL).
    pub(crate) fn insert_lines(&mut self, n: usize) {
        if self.in_scroll_region() {
            self.scroll_down(n);
        }
    }

    /// Delete `n` lines inside the scroll region (DL).
    pub(crate) fn delete_lines(&mut self, n: usize) {
        if self.in_scroll_region() {
            self.scroll_up(n);
        }
    }

    fn in_scroll_region(&self) -> bool {
        self.cursor.row >= self.scroll_top && self.cursor.row <= self.scroll_bottom
    }

    /// Scroll region up by `n`: drop top lines (into scrollback when the
    /// region touches the real top and the primary screen is active), blank
    /// the bottom.
    pub(crate) fn scroll_up(&mut self, n: usize) {
        let n = n.min(self.scroll_bottom - self.scroll_top + 1);
        if n == 0 {
            return;
        }
        if self.alt.is_some() {
            let (top, bottom, cols) = (self.scroll_top, self.scroll_bottom, self.cols);
            let screen = self.active_screen_mut();
            for _ in 0..n {
                screen.remove(top);
                screen.insert(bottom, Line::blank(cols));
            }
        } else {
            for _ in 0..n {
                let removed = self.screen.remove(self.scroll_top);
                if self.scroll_top == 0 {
                    self.push_scrollback(removed);
                }
                self.screen
                    .insert(self.scroll_bottom, Line::blank(self.cols));
            }
        }
        self.pending_wrap = false;
    }

    pub(crate) fn scroll_down(&mut self, n: usize) {
        let n = n.min(self.scroll_bottom - self.scroll_top + 1);
        if n == 0 {
            return;
        }
        let (top, bottom, cols) = (self.scroll_top, self.scroll_bottom, self.cols);
        let screen = self.active_screen_mut();
        for _ in 0..n {
            screen.remove(bottom);
            screen.insert(top, Line::blank(cols));
        }
        self.pending_wrap = false;
    }

    pub(crate) fn erase_line(&mut self, mode: u8, style: Style) {
        let (row_idx, col) = (self.cursor.row, self.cursor.col);
        let blank = Cell {
            content: CellContent::Empty,
            style,
        };
        let row = &mut self.active_screen_mut()[row_idx];
        match mode {
            0 => {
                for c in row.cells.iter_mut().skip(col) {
                    *c = blank;
                }
            }
            1 => {
                for c in row.cells.iter_mut().take(col + 1) {
                    *c = blank;
                }
            }
            _ => row.clear_with(blank),
        }
        self.pending_wrap = false;
    }

    pub(crate) fn erase_display(&mut self, mode: u8, style: Style) {
        let blank = Cell {
            content: CellContent::Empty,
            style,
        };
        let (col, row_idx) = (self.cursor.col, self.cursor.row);
        let cols = self.cols;
        let screen = self.active_screen_mut();
        match mode {
            0 => {
                let row = &mut screen[row_idx];
                for c in row.cells.iter_mut().take(cols).skip(col) {
                    *c = blank;
                }
                for row in screen.iter_mut().skip(row_idx + 1) {
                    row.clear_with(blank);
                }
            }
            1 => {
                let row = &mut screen[row_idx];
                for c in row.cells.iter_mut().take(col + 1) {
                    *c = blank;
                }
                for row in screen.iter_mut().take(row_idx) {
                    row.clear_with(blank);
                }
            }
            _ => {
                for row in screen.iter_mut() {
                    row.clear_with(blank);
                }
            }
        }
        self.pending_wrap = false;
    }

    pub(crate) fn move_cursor(&mut self, col: usize, row: usize) {
        let top = if self.origin_mode { self.scroll_top } else { 0 };
        let bottom = if self.origin_mode {
            self.scroll_bottom
        } else {
            self.rows - 1
        };
        self.cursor.row = (row.saturating_sub(1)).clamp(top, bottom);
        self.cursor.col = col.saturating_sub(1).min(self.cols - 1);
        self.pending_wrap = false;
    }

    pub(crate) fn move_col(&mut self, col: usize) {
        self.cursor.col = col.saturating_sub(1).min(self.cols - 1);
        self.pending_wrap = false;
    }

    pub(crate) fn move_row_relative(&mut self, dy: i64) {
        // Respect scroll margins when the cursor starts inside the region.
        let top = if self.in_scroll_region() { self.scroll_top } else { 0 };
        let bottom = if self.in_scroll_region() { self.scroll_bottom } else { self.rows - 1 };
        let target = (self.cursor.row as i64 + dy).clamp(top as i64, bottom as i64);
        self.cursor.row = target as usize;
        self.pending_wrap = false;
    }

    pub(crate) fn save_cursor(&mut self) {
        self.saved_cursor = Some(self.cursor);
    }

    pub(crate) fn restore_cursor(&mut self) {
        if let Some(c) = self.saved_cursor {
            self.cursor = c;
        } else {
            self.cursor = Cursor::default();
        }
        self.pending_wrap = false;
    }

    pub(crate) fn set_cursor_visible(&mut self, visible: bool) {
        self.cursor_visible = visible;
    }

    pub(crate) fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let top = top.saturating_sub(1).min(self.rows - 1);
        let bottom = bottom.saturating_sub(1).min(self.rows - 1);
        if top < bottom {
            self.scroll_top = top;
            self.scroll_bottom = bottom;
            self.move_cursor(1, 1);
        }
    }

    pub(crate) fn reset(&mut self) {
        self.alt = None;
        self.alt_saved_cursor = None;
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
        self.origin_mode = false;
        self.cursor = Cursor::default();
        self.saved_cursor = None;
        self.cursor_visible = true;
        self.pending_wrap = false;
    }

    pub fn pending_wrap(&self) -> bool {
        self.pending_wrap
    }
}
