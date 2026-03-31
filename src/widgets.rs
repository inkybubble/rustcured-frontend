//! Small pieces of the interface used in more than one place.
//!
//! The icons are drawn as shapes rather than taken from an icon font, so they
//! stay crisp and match the text color.

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, Rect, Response, RichText, Sense, Shape, Stroke,
    TextEdit, Ui, pos2, vec2,
};

use crate::data::State;
use crate::theme::{self, Tone};
use crate::view::Order;

/// A value in a small rounded box, colored by what it means.
pub fn chip(ui: &mut Ui, value: &str) -> Response {
    let (text, fill) = Tone::of(value).colors();
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(value).color(text).size(12.0))
        })
        .response
}

/// A one-line text field, padded like a button so it lines up with the buttons
/// next to it. egui 0.34 gives text fields less room around the text than buttons.
pub fn text_field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text)
        .margin(Margin::symmetric(8, 3))
        .min_size(vec2(0.0, 24.0))
}

/// A small square in a field's color. It ties a column to the marks on its evidence.
pub fn swatch(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(2), color);
}

/// The mark at the start of a row: a blue dot once the model has read it, a red
/// ring if it couldn't answer, and a gray ring before it gets there.
pub fn read_marker(ui: &mut Ui, state: State) {
    let (rect, response) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    let painter = ui.painter();
    let hint = match state {
        State::Read => {
            painter.circle_filled(rect.center(), 3.0, theme::ACCENT);
            "Read: the model has labeled this row"
        }
        State::Failed => {
            painter.circle_stroke(rect.center(), 3.0, Stroke::new(1.6, theme::DANGER));
            "Failed: the model couldn't answer for this row"
        }
        State::NotRead => {
            painter.circle_stroke(rect.center(), 3.0, Stroke::new(1.2, theme::TEXT_TERTIARY));
            "Not read yet"
        }
    };
    response.on_hover_text(hint);
}

/// A small heading over part of a pane.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .strong()
            .color(theme::TEXT_TERTIARY),
    );
}

/// Text in the secondary color.
pub fn weak(text: impl Into<String>) -> RichText {
    RichText::new(text).color(theme::TEXT_SECONDARY)
}

/// A row of buttons of which one is on, such as All, Read and Not read.
/// Returns whether the choice changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: &mut T,
    options: &[(T, String)],
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(theme::CONTROL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (value, label) in options {
                    let on = current == value;
                    let text = RichText::new(label).color(if on {
                        theme::TEXT
                    } else {
                        theme::TEXT_SECONDARY
                    });
                    let button = egui::Button::new(text)
                        .fill(if on {
                            theme::RAISED
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if on {
                            Stroke::new(1.0, theme::BORDER_STRONG)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(4));
                    if ui.add(button).clicked() && !on {
                        *current = *value;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// A funnel button that opens a column's filter. It turns blue while the filter is on.
pub fn filter_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let color = if active {
        theme::ACCENT
    } else if response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_TERTIARY
    };
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), theme::HOVER);
    }
    // A funnel: a wide top that narrows into a short stem.
    let c = rect.center();
    let top = vec![
        c + vec2(-4.5, -3.5),
        c + vec2(4.5, -3.5),
        c + vec2(0.0, 1.0),
    ];
    painter.add(Shape::convex_polygon(top, color, Stroke::NONE));
    let stem = egui::Rect::from_min_max(c + vec2(-1.0, 0.0), c + vec2(1.0, 4.0));
    painter.rect_filled(stem, CornerRadius::ZERO, color);
    response.on_hover_text("Filter and sort")
}

/// A small triangle that shows a column's sort order.
pub fn sort_arrow(ui: &mut Ui, order: Order) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 14.0), Sense::hover());
    let c = rect.center();
    let points = match order {
        Order::Ascending => vec![
            pos2(c.x - 3.5, c.y + 2.0),
            pos2(c.x + 3.5, c.y + 2.0),
            pos2(c.x, c.y - 2.5),
        ],
        Order::Descending => vec![
            pos2(c.x - 3.5, c.y - 2.0),
            pos2(c.x + 3.5, c.y - 2.0),
            pos2(c.x, c.y + 2.5),
        ],
    };
    ui.painter()
        .add(Shape::convex_polygon(points, theme::TEXT, Stroke::NONE));
}

/// A flat bar of `total` parts: the `read` ones in blue, then the `failed` ones
/// in red, then the rest in gray.
pub fn progress_bar(ui: &mut Ui, read: usize, failed: usize, total: usize, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), theme::RAISED);
    if total == 0 {
        return;
    }
    let share = |count: usize| rect.width() * count as f32 / total as f32;
    let read_part = egui::Rect::from_min_size(rect.min, vec2(share(read), rect.height()));
    let failed_part =
        egui::Rect::from_min_size(read_part.right_top(), vec2(share(failed), rect.height()));
    painter.rect_filled(read_part, CornerRadius::same(2), theme::ACCENT);
    painter.rect_filled(failed_part, CornerRadius::ZERO, theme::DANGER);
}

/// A row of a list that can be clicked, with a background while hovered or picked.
pub fn list_row(
    ui: &mut Ui,
    picked: bool,
    salt: impl std::hash::Hash,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    // Paint the background first, behind the contents, once their size is known.
    let background = ui.painter().add(Shape::Noop);
    let inner = Frame::new()
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(add_contents);
        });
    let rect = inner.response.rect;
    let response = ui.interact(rect, ui.id().with(salt), Sense::click());
    let fill = if picked {
        theme::ACCENT_DIM_SUBTLE
    } else if response.hovered() {
        theme::HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().set(
        background,
        Shape::rect_filled(rect, CornerRadius::same(5), fill),
    );
    if picked {
        let edge = Rect::from_min_max(rect.min, pos2(rect.min.x + 2.0, rect.max.y));
        ui.painter()
            .rect_filled(edge, CornerRadius::same(1), theme::ACCENT);
    }
    response
}

/// Which way an arrow points.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
}

/// A button with an arrow, for opening and closing a sidebar.
pub fn arrow_button(ui: &mut Ui, arrow: Arrow) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(18.0, 26.0), Sense::click());
    let painter = ui.painter();
    let color = if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), theme::HOVER);
        theme::TEXT
    } else {
        theme::TEXT_SECONDARY
    };
    // A chevron: two strokes meeting at the point.
    let c = rect.center();
    let (x, y) = match arrow {
        Arrow::Left => (2.5, 5.0),
        Arrow::Right => (-2.5, 5.0),
    };
    let points = vec![c + vec2(x, -y), c + vec2(-x, 0.0), c + vec2(x, y)];
    painter.line(points, Stroke::new(1.6, color));
    response
}
