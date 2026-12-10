//! Dark popup menus (block actions, tools, avatar): rounded, shortcut
//! right-aligned in dim text, separators between groups.

use egui::{Align2, CornerRadius, FontId, Id, Order, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::theme::Theme;

/// Actions a menu can trigger; the app interprets them.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    CopyOutput,
    CopyCommand,
    CopyAll,
    CopyPrompt,
    CopyCwd,
    CopyBranch,
    Rerun,
    ShareBlock,
    ShareSession,
    SaveWorkflow,
    FindInBlock,
    ToggleFilter,
    ToggleBookmark,
    ScrollBlockTop,
    ScrollBlockBottom,
    NewTab,
    CloseTab,
    ConnectSsh,
    ToggleFileViewer,
    ToggleSidebar,
    About,
    Quit,
}

pub enum MenuItem {
    Entry {
        label: String,
        shortcut: Option<String>,
        action: MenuAction,
    },
    Separator,
}

pub struct MenuSpec {
    pub items: Vec<MenuItem>,
}

/// Draw the popup at `pos`; returns the clicked action, if any.
pub fn draw_menu(
    ctx: &egui::Context,
    pos: Pos2,
    spec: &MenuSpec,
    theme: &Theme,
    font_size: f32,
) -> Option<MenuAction> {
    let mut chosen = None;
    let width = 240.0f32;
    let row_h = 27.0f32;
    let pad = 6.0f32;
    let sep_h = 9.0f32;
    let mut total_h = pad * 2.0;
    for item in &spec.items {
        total_h += match item {
            MenuItem::Entry { .. } => row_h,
            MenuItem::Separator => sep_h,
        };
    }

    egui::Area::new(Id::unique("gterm-popup-menu"))
        .order(Order::Tooltip)
        .fixed_pos(pos)
        .constrain(false)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(theme.popup_bg)
                .corner_radius(CornerRadius::same(10))
                .stroke(Stroke::new(1.0, theme.border_strong))
                .shadow(theme.popup_shadow())
                .inner_margin(egui::Margin::same(0));
            frame.show(ui, |ui| {
                ui.set_min_size(Vec2::new(width, total_h));
                let rect = ui.max_rect();
                let painter = ui.painter();
                let label_font = FontId::proportional(font_size * 0.95);
                let shortcut_font = FontId::monospace(font_size * 0.82);
                let mut y = rect.top() + pad;
                for item in &spec.items {
                    match item {
                        MenuItem::Separator => {
                            painter.line_segment(
                                [
                                    Pos2::new(rect.left() + 8.0, y + sep_h * 0.5),
                                    Pos2::new(rect.right() - 8.0, y + sep_h * 0.5),
                                ],
                                Stroke::new(1.0, theme.divider),
                            );
                            y += sep_h;
                        }
                        MenuItem::Entry { label, shortcut, action } => {
                            let row = Rect::from_min_size(
                                Pos2::new(rect.left() + pad, y),
                                Vec2::new(width - pad * 2.0, row_h),
                            );
                            let resp = ui
                                .interact(row, Id::unique(("menu", y as u64, label.clone())), Sense::click());
                            if resp.hovered() {
                                painter.add(Shape::rect_filled(
                                    row,
                                    CornerRadius::same(6),
                                    theme.accent_soft,
                                ));
                            }
                            painter.text(
                                Pos2::new(row.left() + 12.0, row.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                label_font.clone(),
                                theme.fg,
                            );
                            if let Some(s) = shortcut {
                                painter.text(
                                    Pos2::new(row.right() - 12.0, row.center().y),
                                    Align2::RIGHT_CENTER,
                                    s,
                                    shortcut_font.clone(),
                                    theme.faint,
                                );
                            }
                            if resp.clicked() {
                                chosen = Some(action.clone());
                            }
                            y += row_h;
                        }
                    }
                }
            });
        });
    chosen
}

/// Block action menu per spec: grouped with separators.
pub fn block_menu_spec() -> MenuSpec {
    MenuSpec {
        items: vec![
            entry("Copy", Some("⌘C"), MenuAction::CopyAll),
            entry("Copy command", Some("⇧⌘C"), MenuAction::CopyCommand),
            entry("Copy output", Some("⌥⇧⌘C"), MenuAction::CopyOutput),
            entry("Copy prompt", None, MenuAction::CopyPrompt),
            entry("Copy working directory", None, MenuAction::CopyCwd),
            entry("Copy git branch", None, MenuAction::CopyBranch),
            MenuItem::Separator,
            entry("Share block", Some("⇧⌘S"), MenuAction::ShareBlock),
            entry("Share session", None, MenuAction::ShareSession),
            MenuItem::Separator,
            entry("Save as workflow", Some("⌘S"), MenuAction::SaveWorkflow),
            MenuItem::Separator,
            entry("Find within block", Some("⌘F"), MenuAction::FindInBlock),
            entry("Toggle block filter", Some("⌥⇧F"), MenuAction::ToggleFilter),
            entry("Toggle bookmark", Some("⌘B"), MenuAction::ToggleBookmark),
            MenuItem::Separator,
            entry("Scroll to top of block", Some("⇧⌘↑"), MenuAction::ScrollBlockTop),
            entry("Scroll to bottom of block", Some("⇧⌘↓"), MenuAction::ScrollBlockBottom),
            MenuItem::Separator,
            entry("Rerun", None, MenuAction::Rerun),
        ],
    }
}

pub fn tools_menu_spec() -> MenuSpec {
    MenuSpec {
        items: vec![
            entry("New tab", Some("⌘T"), MenuAction::NewTab),
            entry("Close tab", Some("⌘W"), MenuAction::CloseTab),
            MenuItem::Separator,
            entry("Connect SSH…", None, MenuAction::ConnectSsh),
            entry("Toggle file viewer", Some("⌘E"), MenuAction::ToggleFileViewer),
            entry("Toggle sidebar", Some("⌘\\"), MenuAction::ToggleSidebar),
            MenuItem::Separator,
            entry("Find", Some("⌘F"), MenuAction::FindInBlock),
            entry("Toggle block filter", Some("⌥⇧F"), MenuAction::ToggleFilter),
            MenuItem::Separator,
            entry("About gterm", None, MenuAction::About),
            entry("Quit", Some("⌘Q"), MenuAction::Quit),
        ],
    }
}

pub fn avatar_menu_spec() -> MenuSpec {
    MenuSpec {
        items: vec![
            entry("About gterm", None, MenuAction::About),
            entry("Quit", Some("⌘Q"), MenuAction::Quit),
        ],
    }
}

fn entry(label: &str, shortcut: Option<&str>, action: MenuAction) -> MenuItem {
    MenuItem::Entry {
        label: label.to_string(),
        shortcut: shortcut.map(|s| s.to_string()),
        action,
    }
}

/// The menu is on the Tooltip layer; clicks elsewhere should close it.
/// Two SEPARATE, non-nested lock acquisitions: reading the pointer inside
/// `ctx.input` and then calling `ctx.layer_id_at` in the same closure would
/// re-enter `RwLock<ContextImpl>` (write held by `input`, read requested by
/// `layer_id_at`) on this same thread — a self-deadlock that parked the main
/// thread in `__psynch_cvwait` the moment the pointer entered the window.
pub fn pointer_over_menu(ctx: &egui::Context) -> bool {
    let pos = ctx.input(|i| i.pointer.interact_pos());
    let Some(pos) = pos else { return false };
    ctx.layer_id_at(pos)
        .is_some_and(|l| l.order == Order::Tooltip)
}
