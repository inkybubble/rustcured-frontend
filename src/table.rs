//! The table of rows: a header that sorts and filters each column, and cells
//! that explain themselves on hover.

use std::collections::{BTreeSet, HashSet};

use eframe::egui::{
    self, Align, Checkbox, CornerRadius, Label, Layout, Popup, PopupCloseBehavior, Rect, RichText,
    Sense, Stroke, Ui, UiBuilder, Vec2, vec2,
};
use egui_extras::{Column as Width, TableBuilder};

use crate::data::{Dataset, Kind};
use crate::explain;
use crate::theme;
use crate::view::{Filter, Order, Query, View};
use crate::widgets;

/// The height of a row's contents, without the line under it.
const ROW_HEIGHT: f32 = 28.0;
/// The space on each side of a cell's contents.
const CELL_MARGIN: f32 = 8.0;
/// The height of the header's contents, without the line under it.
const HEADER_HEIGHT: f32 = 32.0;
/// How thick the line under the header and under each row is.
const LINE_WIDTH: f32 = 1.0;
/// The width of the gutter's contents: the column at the start of each row
/// with the read marker and the row number.
const GUTTER_WIDTH: f32 = 52.0;

/// How the two parts of the table scroll together: the frozen columns on the
/// left, which never scroll sideways, and the other columns on the right.
#[derive(Default)]
pub struct Scroll {
    /// How far down both parts are scrolled.
    offset: f32,
    /// The row under the pointer in either part, so both parts highlight it.
    hovered: Option<usize>,
}

/// What one part of the table reports back after it is drawn.
struct Drawn {
    /// The cell clicked, as (row, column).
    clicked: Option<(usize, usize)>,
    /// How far down the part is scrolled now.
    offset: f32,
    hovered: Option<usize>,
}

/// Shows the table. Returns the cell clicked, as (row, column), if any.
///
/// The `chosen` rows are highlighted. `scroll_to` is a row of the dataset to
/// bring into view. A spinner marks the rows whose text is in `asking`: the
/// texts a labeling run is asking the model about.
pub fn show(
    ui: &mut Ui,
    data: &Dataset,
    view: &mut View,
    chosen: &BTreeSet<usize>,
    scroll_to: Option<usize>,
    scroll: &mut Scroll,
    asking: &HashSet<String>,
) -> Option<(usize, usize)> {
    let (frozen_columns, moving_columns): (Vec<usize>, Vec<usize>) = view
        .columns(data)
        .into_iter()
        .partition(|column| view.frozen.contains(column));
    let View {
        query,
        rows,
        frozen,
        ..
    } = view;
    let rows = rows.get(data, query);
    let frozen_width = with_margins(GUTTER_WIDTH)
        + frozen_columns
            .iter()
            .map(|&column| with_margins(starting_width(data, column)))
            .sum::<f32>();

    let parts = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let height = ui.available_height();
        let left = ui
            .allocate_ui_with_layout(
                vec2(frozen_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    let part = Part {
                        salt: "frozen-columns",
                        columns: &frozen_columns,
                        frozen_part: true,
                        data,
                        rows,
                        chosen,
                        asking,
                        scroll_to,
                        scroll,
                    };
                    part.draw(ui, query, frozen)
                },
            )
            .inner;

        // A line between the frozen columns and the ones that scroll.
        let (line, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
        ui.painter()
            .rect_filled(line, CornerRadius::ZERO, theme::BORDER_STRONG);

        let right = (!moving_columns.is_empty()).then(|| {
            egui::ScrollArea::horizontal()
                .id_salt("table-horizontal")
                .show(ui, |ui| {
                    let part = Part {
                        salt: "moving-columns",
                        columns: &moving_columns,
                        frozen_part: false,
                        data,
                        rows,
                        chosen,
                        asking,
                        scroll_to,
                        scroll,
                    };
                    // The table puts its body after its header in the direction
                    // of the layout around it, which must run top to bottom.
                    ui.vertical(|ui| part.draw(ui, query, frozen)).inner
                })
                .inner
        });
        (left, right)
    });
    let (left, right) = parts.inner;

    // Whichever part was scrolled this frame leads; the other follows next frame.
    let previous = scroll.offset;
    scroll.offset = if (left.offset - previous).abs() > 0.5 {
        left.offset
    } else {
        right.as_ref().map_or(previous, |right| right.offset)
    };
    if (scroll.offset - previous).abs() > 0.5 {
        ui.ctx().request_repaint();
    }
    let right_hovered = right.as_ref().and_then(|right| right.hovered);
    scroll.hovered = left.hovered.or(right_hovered);
    left.clicked.or(right.and_then(|right| right.clicked))
}

/// One of the two parts of the table: a set of columns in its own table, with
/// what it needs to read while it is drawn.
struct Part<'a> {
    salt: &'static str,
    columns: &'a [usize],
    /// The frozen part starts with the gutter, keeps its columns at a fixed
    /// width, and leaves the scroll bar to the other part.
    frozen_part: bool,
    data: &'a Dataset,
    /// The rows to show, in order.
    rows: &'a [usize],
    chosen: &'a BTreeSet<usize>,
    /// The texts a labeling run is asking the model about right now.
    asking: &'a HashSet<String>,
    scroll_to: Option<usize>,
    scroll: &'a Scroll,
}

impl Part<'_> {
    /// Draws the part. The header's filters and the cells' menus change `query`
    /// and `frozen`.
    fn draw(&self, ui: &mut Ui, query: &mut Query, frozen: &mut BTreeSet<usize>) -> Drawn {
        let Part {
            data,
            rows,
            chosen,
            asking,
            scroll,
            ..
        } = *self;
        let scroll_bar = if self.frozen_part {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        } else {
            egui::scroll_area::ScrollBarVisibility::default()
        };
        // egui's table puts the item spacing between its cells and rows, and
        // paints chosen and hovered rows in the colors of selected text and
        // hovered buttons. The cells draw their own margins and lines (see
        // `in_cell`), so the table gets no spacing, and the rows get the
        // table's own colors. The cells' contents get the spacing back.
        let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing, Vec2::ZERO);
        let visuals = ui.visuals_mut();
        visuals.selection.bg_fill = theme::ACCENT_DIM_SUBTLE;
        visuals.widgets.hovered.bg_fill = theme::HOVER;
        let mut table = TableBuilder::new(ui)
            .id_salt(self.salt)
            .striped(false)
            .resizable(!self.frozen_part)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .vertical_scroll_offset(scroll.offset)
            .scroll_bar_visibility(scroll_bar);
        if self.frozen_part {
            table = table.column(Width::exact(with_margins(GUTTER_WIDTH)));
        }
        for &column in self.columns {
            table = table.column(if self.frozen_part {
                Width::exact(with_margins(starting_width(data, column))).clip(true)
            } else {
                width(data, column)
            });
        }
        let scroll_to_position = self
            .scroll_to
            .and_then(|row| rows.iter().position(|&r| r == row));
        if let Some(position) = scroll_to_position {
            table = table.scroll_to_row(position, Some(Align::Center));
        }

        let mut clicked = None;
        let mut hovered = None;
        let output = table
            .header(HEADER_HEIGHT + LINE_WIDTH, |mut header| {
                if self.frozen_part {
                    header.col(|ui| in_cell(ui, RowKind::Header, spacing, |_| {}));
                }
                for &column in self.columns {
                    header.col(|ui| {
                        in_cell(ui, RowKind::Header, spacing, |ui| {
                            header_cell(ui, data, column, query, frozen);
                        });
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT + LINE_WIDTH, rows.len(), |mut row| {
                    let index = rows[row.index()];
                    row.set_selected(chosen.contains(&index));
                    row.set_hovered(scroll.hovered == Some(index));

                    if self.frozen_part {
                        let asked = data.text(index).is_some_and(|text| asking.contains(text));
                        let (_, response) = row.col(|ui| {
                            in_cell(ui, RowKind::Body, spacing, |ui| {
                                gutter(ui, data, index, asked);
                            });
                        });
                        if response.hovered() {
                            hovered = Some(index);
                        }
                        if response.clicked() {
                            clicked = Some((index, data.text_column.unwrap_or(0)));
                        }
                    }
                    for &column in self.columns {
                        let (_, mut response) = row.col(|ui| {
                            in_cell(ui, RowKind::Body, spacing, |ui| {
                                cell(ui, data, index, column);
                            });
                        });
                        if response.hovered() {
                            hovered = Some(index);
                        }
                        if explain::has_tooltip(data, index, column) {
                            response = response
                                .on_hover_ui(|ui| explain::cell_tooltip(ui, data, index, column));
                        }
                        if response.clicked() {
                            clicked = Some((index, column));
                        }
                        response
                            .context_menu(|ui| cell_menu(ui, data, index, column, query, frozen));
                    }
                });
            });
        Drawn {
            clicked,
            offset: output.state.offset.y,
            hovered,
        }
    }
}

/// Which row of the table a cell is in.
#[derive(Clone, Copy)]
enum RowKind {
    Header,
    Body,
}

/// Lays out one cell: the header's background, the line along the bottom of
/// the cell, and the contents inside the cell margin, with `spacing` between
/// their widgets.
///
/// egui's table gives the contents the whole cell and draws no lines between
/// rows, so each cell draws them here. A chosen or hovered row's color is
/// painted by the table before this, across the whole cell.
fn in_cell(ui: &mut Ui, kind: RowKind, spacing: Vec2, add_contents: impl FnOnce(&mut Ui)) {
    let (fill, line) = match kind {
        RowKind::Header => (Some(theme::SIDEBAR), theme::BORDER),
        RowKind::Body => (None, theme::ROW_LINE),
    };
    let cell = ui.max_rect();
    let above_line = cell.with_max_y(cell.bottom() - LINE_WIDTH);
    if let Some(fill) = fill {
        ui.painter()
            .rect_filled(above_line, CornerRadius::ZERO, fill);
    }
    ui.painter().hline(
        cell.x_range(),
        cell.bottom() - 0.5 * LINE_WIDTH,
        Stroke::new(LINE_WIDTH, line),
    );
    let inside = above_line.shrink2(vec2(CELL_MARGIN, 0.0));
    let layout = *ui.layout();
    ui.scope_builder(UiBuilder::new().max_rect(inside).layout(layout), |ui| {
        ui.spacing_mut().item_spacing = spacing;
        // Text that can be selected would take the pointer from the cell, so
        // hovering or clicking it wouldn't show the cell's tooltip or record.
        ui.style_mut().interaction.selectable_labels = false;
        add_contents(ui);
    });
}

/// The width of a column of the table, from the width of its contents: egui's
/// columns are as wide as their cells, margins included.
fn with_margins(width: f32) -> f32 {
    width + 2.0 * CELL_MARGIN
}

/// The start of a row: its read marker and its number. While the model is
/// being `asked` about the row's text, a spinner takes the marker's place.
fn gutter(ui: &mut Ui, data: &Dataset, row: usize, asked: bool) {
    ui.add_space(6.0);
    if asked {
        ui.add(egui::Spinner::new().size(10.0).color(theme::ACCENT))
            .on_hover_text("The model is reading this row now");
    } else {
        widgets::read_marker(ui, data.state(row));
    }
    ui.label(
        RichText::new((row + 1).to_string())
            .size(11.0)
            .color(theme::TEXT_TERTIARY),
    );
}

/// The starting width of a column: wide for long texts, and room for the
/// longest value or the header for the others, up to a limit.
fn width(data: &Dataset, column: usize) -> Width {
    Width::initial(with_margins(starting_width(data, column)))
        .at_least(with_margins(48.0))
        .clip(true)
        .resizable(true)
}

/// How wide a column's contents start, in points.
fn starting_width(data: &Dataset, column: usize) -> f32 {
    // About how wide a character of the table's text is, in points.
    const CHARACTER: f32 = 5.8;
    let info = &data.columns[column];
    let long_text = Some(column) == data.text_column
        || matches!(
            info.kind,
            Kind::Reason { .. } | Kind::Evidence { .. } | Kind::Reasoning
        );
    if long_text {
        340.0
    } else {
        // The header holds the name, a swatch for a field, and the filter button.
        let swatch = if info.kind.field().is_some() {
            14.0
        } else {
            0.0
        };
        let header = info.name.chars().count() as f32 * CHARACTER + swatch + 46.0;
        let chip = if matches!(info.kind, Kind::Answer { .. }) {
            14.0
        } else {
            0.0
        };
        let value = info.longest as f32 * CHARACTER + chip + 24.0;
        header.max(value).clamp(64.0, 260.0)
    }
}

fn header_cell(
    ui: &mut Ui,
    data: &Dataset,
    column: usize,
    query: &mut Query,
    frozen: &mut BTreeSet<usize>,
) {
    let info = &data.columns[column];
    if info.kind.is_from_model() {
        // A tint and a line along the top mark the columns the model filled in.
        let cell = whole_cell(ui);
        ui.painter()
            .rect_filled(cell, CornerRadius::ZERO, theme::MODEL_HEADER);
        let top = Rect::from_min_size(cell.min, vec2(cell.width(), 2.0));
        ui.painter()
            .rect_filled(top, CornerRadius::ZERO, theme::ACCENT);
    }
    let sorted = match query.sort {
        Some((sorted_column, order)) if sorted_column == column => Some(order),
        _ => None,
    };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let button = widgets::filter_button(ui, query.filters[column].is_active());
        Popup::from_toggle_button_response(&button)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(270.0)
            .show(|ui| filter_menu(ui, data, column, query, frozen));
        if let Some(order) = sorted {
            widgets::sort_arrow(ui, order);
        }

        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(field) = info.kind.field() {
                widgets::swatch(ui, theme::field_color(field));
            }
            let color = if sorted.is_some() {
                theme::TEXT
            } else {
                theme::TEXT_SECONDARY
            };
            let name = Label::new(RichText::new(&info.name).strong().color(color))
                .sense(Sense::click())
                .truncate();
            let hint = format!("{}, {}. Click to sort.", info.name, info.kind.describe());
            if ui.add(name).on_hover_text(hint).clicked() {
                query.sort = next_sort(column, sorted);
            }
        });
    });
}

/// Off, then ascending, then descending, then off again.
fn next_sort(column: usize, sorted: Option<Order>) -> Option<(usize, Order)> {
    match sorted {
        None => Some((column, Order::Ascending)),
        Some(Order::Ascending) => Some((column, Order::Descending)),
        Some(Order::Descending) => None,
    }
}

/// The popup of a column: its sort, and filters by text, range and value.
fn filter_menu(
    ui: &mut Ui,
    data: &Dataset,
    column: usize,
    query: &mut Query,
    frozen: &mut BTreeSet<usize>,
) {
    let info = &data.columns[column];
    ui.label(RichText::new(&info.name).strong().color(theme::TEXT));
    ui.label(
        widgets::weak(format!(
            "{} · {} values",
            info.kind.describe(),
            info.distinct
        ))
        .size(11.0),
    );
    ui.add_space(4.0);

    widgets::heading(ui, "Sort");
    let mut sort = match query.sort {
        Some((sorted_column, order)) if sorted_column == column => Some(order),
        _ => None,
    };
    let options = [
        (None, "Off".to_string()),
        (Some(Order::Ascending), "Ascending".to_string()),
        (Some(Order::Descending), "Descending".to_string()),
    ];
    if widgets::segmented(ui, &mut sort, &options) {
        query.sort = sort.map(|order| (column, order));
    }

    ui.add_space(6.0);
    let mut keep_left = frozen.contains(&column);
    if ui
        .checkbox(&mut keep_left, "Keep at the left when scrolling")
        .changed()
    {
        set_frozen(frozen, column, keep_left);
    }

    let filter = &mut query.filters[column];
    ui.add_space(6.0);
    widgets::heading(ui, "Contains");
    ui.add(
        widgets::text_field(&mut filter.contains)
            .hint_text("Text in the value")
            .desired_width(f32::INFINITY),
    );

    if info.numeric {
        ui.add_space(6.0);
        widgets::heading(ui, "Between");
        ui.horizontal(|ui| {
            ui.add(
                widgets::text_field(&mut filter.min)
                    .hint_text("min")
                    .desired_width(90.0),
            );
            ui.label(widgets::weak("and"));
            ui.add(
                widgets::text_field(&mut filter.max)
                    .hint_text("max")
                    .desired_width(90.0),
            );
        });
    }

    if info.has_categories() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Values");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("None").clicked() {
                    filter.excluded = info.top.iter().map(|(value, _)| value.clone()).collect();
                }
                if ui.small_button("All").clicked() {
                    filter.excluded.clear();
                }
            });
        });
        egui::ScrollArea::vertical()
            .id_salt("values")
            .max_height(240.0)
            .show(ui, |ui| {
                for (value, count) in &info.top {
                    value_checkbox(
                        ui,
                        filter,
                        value,
                        *count,
                        matches!(info.kind, Kind::Answer { .. }),
                    );
                }
            });
    }

    ui.add_space(6.0);
    ui.separator();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(filter.is_active(), egui::Button::new("Clear filter"))
            .clicked()
        {
            *filter = Filter::default();
        }
    });
}

/// A value of a column with a box to keep or leave out its rows, and how many rows have it.
fn value_checkbox(ui: &mut Ui, filter: &mut Filter, value: &str, count: usize, as_chip: bool) {
    ui.horizontal(|ui| {
        let mut kept = !filter.excluded.contains(value);
        if ui.add(Checkbox::without_text(&mut kept)).changed() {
            if kept {
                filter.excluded.remove(value);
            } else {
                filter.excluded.insert(value.to_string());
            }
        }
        if value.is_empty() {
            ui.label(RichText::new("empty").italics().color(theme::TEXT_TERTIARY));
        } else if as_chip {
            widgets::chip(ui, value);
        } else {
            ui.add(Label::new(value).truncate());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(widgets::weak(count.to_string()).size(11.0));
        });
    });
}

fn cell(ui: &mut Ui, data: &Dataset, row: usize, column: usize) {
    let value = &data.rows[row].cells[column];
    let info = &data.columns[column];
    if info.kind.is_from_model() {
        ui.painter()
            .rect_filled(whole_cell(ui), CornerRadius::ZERO, theme::MODEL_COLUMN);
    }
    if value.trim().is_empty() {
        ui.label(RichText::new("·").color(theme::TEXT_TERTIARY));
        return;
    }
    match info.kind {
        Kind::Answer { .. } => {
            widgets::chip(ui, value);
        }
        _ if info.numeric => {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value).monospace().color(theme::TEXT));
            });
        }
        Kind::Table => {
            // The cell's own tooltip shows the whole value, so the label doesn't add a second one.
            ui.add(
                Label::new(RichText::new(value).color(theme::TEXT))
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
        }
        Kind::Reason { .. } | Kind::Evidence { .. } | Kind::Reasoning | Kind::Stat(_) => {
            ui.add(
                Label::new(widgets::weak(value))
                    .truncate()
                    .show_tooltip_when_elided(false),
            );
        }
    }
}

/// The right-click menu of a cell.
fn cell_menu(
    ui: &mut Ui,
    data: &Dataset,
    row: usize,
    column: usize,
    query: &mut Query,
    frozen: &mut BTreeSet<usize>,
) {
    let value = &data.rows[row].cells[column];
    let info = &data.columns[column];
    if ui.button("Copy value").clicked() {
        ui.ctx().copy_text(value.clone());
        ui.close();
    }
    let keep_left = frozen.contains(&column);
    let freeze = if keep_left {
        "Let this column scroll"
    } else {
        "Keep this column at the left"
    };
    if ui.button(freeze).clicked() {
        set_frozen(frozen, column, !keep_left);
        ui.close();
    }
    if info.has_categories() {
        ui.separator();
        if ui
            .button(format!("Only rows with “{}”", short(value)))
            .clicked()
        {
            query.filters[column].excluded = info
                .top
                .iter()
                .map(|(other, _)| other.clone())
                .filter(|other| other != value)
                .collect();
            ui.close();
        }
        if ui
            .button(format!("Hide rows with “{}”", short(value)))
            .clicked()
        {
            query.filters[column].excluded.insert(value.clone());
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Sort ascending").clicked() {
        query.sort = Some((column, Order::Ascending));
        ui.close();
    }
    if ui.button("Sort descending").clicked() {
        query.sort = Some((column, Order::Descending));
        ui.close();
    }
}

/// The whole area of a table cell, margins included, above the line along its
/// bottom. The cell's contents get the area inside the margins (see `in_cell`),
/// and the table clips drawing to the cell.
fn whole_cell(ui: &Ui) -> Rect {
    ui.max_rect().expand2(vec2(CELL_MARGIN, 0.0))
}

/// Keeps `column` at the left of the table when scrolling sideways, or lets it scroll.
fn set_frozen(frozen: &mut BTreeSet<usize>, column: usize, keep_left: bool) {
    if keep_left {
        frozen.insert(column);
    } else {
        frozen.remove(&column);
    }
}

/// A value cut to fit in a menu item.
fn short(value: &str) -> String {
    const MAX: usize = 28;
    if value.chars().count() <= MAX {
        return if value.is_empty() {
            "empty".to_string()
        } else {
            value.to_string()
        };
    }
    let cut: String = value.chars().take(MAX).collect();
    format!("{cut}…")
}
