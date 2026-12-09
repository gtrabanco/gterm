//! File viewer panel: tree of the session cwd, click opens a read-only
//! preview with syntax highlighting (syntect, Sublime grammars).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Vec2};
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

use crate::session::{Session, SessionKind};

/// Read-only plain-data view of one session (no aliasing borrows).
#[derive(Clone)]
pub struct SessionView {
    pub kind: SessionKind,
    pub cwd: String,
}

impl SessionView {
    pub fn of(session: &Session) -> Self {
        Self {
            kind: session.kind,
            cwd: session.cwd.clone(),
        }
    }
}
use crate::theme::Theme;

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_PREVIEW_LINES: usize = 5000;
const DIR_ENTRY_CAP: usize = 400;

pub struct FileViewer {
    pub open: bool,
    pub root: PathBuf,
    root_key: String,
    pub nodes: Vec<TreeNode>,
    pub preview: Option<Preview>,
}

pub struct TreeNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub open: bool,
    pub children: Option<Vec<TreeNode>>,
}

pub struct Preview {
    pub path: PathBuf,
    pub title: String,
    /// One line = runs of (color, text).
    pub lines: Vec<Vec<(egui::Color32, String)>>,
    pub error: Option<String>,
    pub truncated: bool,
}

impl FileViewer {
    pub fn new() -> Self {
        Self {
            open: false,
            root: PathBuf::new(),
            root_key: String::new(),
            nodes: Vec::new(),
            preview: None,
        }
    }

    /// Rebuild the tree when the session cwd changed.
    pub fn sync_root(&mut self, session: &SessionView) {
        if session.kind != SessionKind::Local {
            return;
        }
        let root = PathBuf::from(&session.cwd);
        if root.is_dir() && self.root_key != session.cwd {
            self.root = root;
            self.root_key = session.cwd.clone();
            self.nodes = load_dir(&self.root);
            self.preview = None;
        }
    }
}

fn load_dir(dir: &Path) -> Vec<TreeNode> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten().take(DIR_ENTRY_CAP) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let node = TreeNode {
                name,
                path,
                is_dir,
                open: false,
                children: None,
            };
            if is_dir {
                dirs.push(node);
            } else {
                files.push(node);
            }
        }
    }
    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.extend(files);
    dirs
}

static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
static THEME_SET: OnceLock<ThemeSet> = OnceLock::new();

fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme() -> &'static syntect::highlighting::Theme {
    let ts = THEME_SET.get_or_init(ThemeSet::load_defaults);
    match ts.themes.get("base16-ocean.dark") {
        Some(t) => t,
        None => ts.themes.values().next().unwrap_or_else(|| unreachable!("no default themes")),
    }
}

/// Highlight a file into colored runs; falls back to plain text.
pub fn highlight(path: &Path, text: &str) -> Vec<Vec<(egui::Color32, String)>> {
    let ss = syntax_set();
    let syntax = ss
        .find_syntax_for_file(path)
        .ok()
        .flatten()
        .unwrap_or_else(|| ss.find_syntax_plain_text());
    let theme = theme();
    let mut hl = HighlightLines::new(syntax, theme);
    let mut out = Vec::new();
    for line in LinesWithEndings::from(text).take(MAX_PREVIEW_LINES) {
        let ranges = hl.highlight_line(line, ss).unwrap_or_default();
        let mut runs: Vec<(egui::Color32, String)> = Vec::new();
        for (style, chunk) in ranges {
            let color =
                egui::Color32::from_rgb(style.foreground.r, style.foreground.g, style.foreground.b);
            match runs.last_mut() {
                Some((c, s)) if *c == color => s.push_str(chunk),
                _ => runs.push((color, chunk.to_string())),
            }
        }
        // Strip the trailing newline from the last run.
        if let Some((_, s)) = runs.last_mut() {
            while s.ends_with('\n') || s.ends_with('\r') {
                s.pop();
            }
            if s.is_empty() {
                runs.pop();
            }
        }
        out.push(runs);
    }
    out
}

pub fn open_preview(path: PathBuf) -> Preview {
    let too_big = std::fs::metadata(&path)
        .map(|m| m.len() > MAX_FILE_BYTES)
        .unwrap_or(false);
    let mut preview = Preview {
        path: path.clone(),
        title: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string()),
        lines: Vec::new(),
        error: None,
        truncated: false,
    };
    if too_big {
        preview.error = Some("file too large to preview (> 512 KB)".to_string());
        return preview;
    }
    match std::fs::read(&path) {
        Ok(bytes) => {
            if bytes.is_empty() {
                preview.error = Some("(empty file)".to_string());
                return preview;
            }
            if bytes[..bytes.len().min(8192)].contains(&0) {
                preview.error = Some("binary file".to_string());
                return preview;
            }
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if text.lines().count() > MAX_PREVIEW_LINES {
                text = text
                    .lines()
                    .take(MAX_PREVIEW_LINES)
                    .collect::<Vec<_>>()
                    .join("\n");
                preview.truncated = true;
            }
            preview.lines = highlight(&path, &text);
        }
        Err(e) => preview.error = Some(format!("cannot read: {e}")),
    }
    preview
}

/// Draw the right-side panel: header, tree (top), preview (bottom).
/// Returns a file path the user just opened (for actions like find).
#[allow(clippy::too_many_arguments)]
pub fn draw_panel(
    ui: &mut egui::Ui,
    viewer: &mut FileViewer,
    session: &SessionView,
    theme: &Theme,
    font_size: f32,
) {
    let rect = ui.max_rect();
    let painter = ui.painter();

    // Header.
    let head_h = 38.0;
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + head_h * 0.5),
        Align2::LEFT_CENTER,
        "Files",
        FontId::proportional(font_size),
        theme.fg,
    );
    let root_label = super::blocks::shorten_home(&viewer.root.display().to_string());
    painter.text(
        Pos2::new(rect.left() + 58.0, rect.top() + head_h * 0.5),
        Align2::LEFT_CENTER,
        &root_label,
        FontId::monospace(font_size * 0.74),
        theme.faint,
    );
    ui.add_space(head_h);
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top() + head_h),
            Pos2::new(rect.right(), rect.top() + head_h),
        ],
        egui::Stroke::new(1.0, theme.border),
    );

    if session.kind != SessionKind::Local {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("File viewer is available on local tabs only")
                    .color(theme.faint),
            );
        });
        return;
    }

    let tree_h = (rect.height() - head_h) * 0.45;

    // Tree (top 45%).
    egui::ScrollArea::vertical()
        .id_salt("gterm-file-tree")
        .min_scrolled_height(tree_h)
        .max_height(tree_h)
        .show(ui, |ui| {
            let row_h = 22.0;
            let row_w = ui.available_width();
            let mut to_toggle: Vec<PathBuf> = Vec::new();
            draw_tree_rows(
                ui,
                &viewer.nodes,
                0,
                row_w,
                row_h,
                theme,
                font_size,
                &mut viewer.preview,
                &mut to_toggle,
            );
            for path in to_toggle {
                toggle_node(&mut viewer.nodes, &path);
            }
        });

    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), ui.cursor().top()),
            Pos2::new(rect.right(), ui.cursor().top()),
        ],
        egui::Stroke::new(1.0, theme.border),
    );
    ui.add_space(1.0);

    // Preview (bottom).
    let Some(p) = &viewer.preview else {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("Select a file to preview").color(theme.faint),
            );
        });
        return;
    };
    let head = ui.cursor();
    ui.painter().text(
        Pos2::new(head.left() + 10.0, head.top() + 12.0),
        Align2::LEFT_CENTER,
        &p.title,
        FontId::monospace(font_size * 0.82),
        theme.dim,
    );
    ui.add_space(24.0);

    if let Some(err) = &p.error {
        ui.centered_and_justified(|ui| {
            ui.label(egui::RichText::new(err).color(theme.faint));
        });
        return;
    }

    let font = FontId::monospace(font_size * 0.85);
    let line_h = font.size * 1.35;
    let m_width = measure_char_width(ui.painter(), &font);
    let num_w = m_width * 5.0;
    let max_run = p
        .lines
        .iter()
        .map(|runs| {
            runs.iter().map(|(_, s)| s.chars().count()).sum::<usize>()
        })
        .max()
        .unwrap_or(0);
    let content_w = num_w + max_run as f32 * m_width + 16.0;

    egui::ScrollArea::both()
        .id_salt(Id::unique(("gterm-preview", p.path.display().to_string())))
        .show(ui, |ui| {
            let width = content_w.max(ui.available_width());
            for (i, runs) in p.lines.iter().enumerate() {
                let (r, _resp) =
                    ui.allocate_exact_size(Vec2::new(width, line_h), Sense::hover());
                ui.painter().text(
                    Pos2::new(r.left() + 4.0, r.top()),
                    Align2::LEFT_TOP,
                    &format!("{:>4}", i + 1),
                    font.clone(),
                    theme.faint,
                );
                let mut x = r.left() + 4.0 + num_w;
                for (color, chunk) in runs {
                    ui.painter().text(
                        Pos2::new(x, r.top()),
                        Align2::LEFT_TOP,
                        chunk,
                        font.clone(),
                        *color,
                    );
                    x += chunk.chars().count() as f32 * m_width;
                }
            }
            if p.truncated {
                ui.label(
                    egui::RichText::new(format!("(truncated at {MAX_PREVIEW_LINES} lines)"))
                        .color(theme.faint),
                );
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_tree_rows(
    ui: &mut egui::Ui,
    nodes: &[TreeNode],
    depth: usize,
    row_w: f32,
    row_h: f32,
    theme: &Theme,
    font_size: f32,
    preview: &mut Option<Preview>,
    to_toggle: &mut Vec<PathBuf>,
) {
    for node in nodes {
        let (r, resp) = ui
            .allocate_exact_size(Vec2::new(row_w, row_h), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        if resp.hovered() {
            painter.add(Shape::rect_filled(
                r,
                CornerRadius::same(4),
                theme.card_hover,
            ));
        }
        let x = r.left() + 6.0 + depth as f32 * 14.0;
        if node.is_dir {
            super::icons::chevron(
                painter,
                Rect::from_center_size(Pos2::new(x + 5.0, r.center().y), Vec2::splat(10.0)),
                theme.dim,
                node.open,
            );
        }
        let icon_r = Rect::from_center_size(Pos2::new(x + 18.0, r.center().y), Vec2::splat(12.0));
        if node.is_dir {
            super::icons::folder(&painter, icon_r, theme.accent);
        } else {
            super::icons::file(&painter, icon_r, theme.dim);
        }
        let is_open_preview = preview
            .as_ref()
            .map(|p| p.path == node.path)
            .unwrap_or(false);
        painter.text(
            Pos2::new(x + 28.0, r.center().y),
            Align2::LEFT_CENTER,
            &node.name,
            FontId::monospace(font_size * 0.8),
            if is_open_preview { theme.accent } else { theme.fg },
        );
        if resp.clicked() {
            if node.is_dir {
                to_toggle.push(node.path.clone());
            } else {
                *preview = Some(open_preview(node.path.clone()));
            }
        }
        if node.is_dir && node.open {
            if let Some(children) = &node.children {
                draw_tree_rows(
                    ui, children, depth + 1, row_w, row_h, theme, font_size, preview, to_toggle,
                );
            }
        }
    }
}

fn toggle_node(nodes: &mut [TreeNode], path: &Path) {
    for node in nodes.iter_mut() {
        if node.path == path {
            node.open = !node.open;
            if node.open && node.children.is_none() {
                node.children = Some(load_dir(&node.path));
            }
            return;
        }
        if let Some(children) = &mut node.children {
            toggle_node(children, path);
        }
    }
}

fn measure_char_width(painter: &egui::Painter, font: &FontId) -> f32 {
    let galley = painter.layout_no_wrap("M".to_string(), font.clone(), egui::Color32::WHITE);
    galley.rect.width().max(1.0)
}
