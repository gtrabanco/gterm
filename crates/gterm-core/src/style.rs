//! Text style primitives shared by the grid and the renderer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            italic: false,
            underline: false,
            inverse: false,
        }
    }
}

impl Style {
    pub fn with(mut self, f: impl FnOnce(&mut Style)) -> Self {
        f(&mut self);
        self
    }
}

/// Mutable cell content. A wide (double-width) glyph occupies its cell plus
/// a `WideContinuation` cell to its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellContent {
    Char(char),
    /// Placeholder occupying the right half of a double-width glyph.
    WideContinuation,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub content: CellContent,
    pub style: Style,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            content: CellContent::Empty,
            style: Style::default(),
        }
    }
}

impl Cell {
    pub fn is_blank(&self) -> bool {
        matches!(self.content, CellContent::Empty)
    }
}

/// Line-level metadata emitted by the shell integration. Carried alongside
/// the rendered text so block headers can show git state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GitInfo {
    pub branch: String,
    pub dirty: bool,
}
