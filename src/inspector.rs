//! The pane on the right, with three tabs: the record of the selected row, the
//! list of columns, and a search of every row.

use eframe::egui::{
    self, Align, Checkbox, CornerRadius, Frame, Label, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Stroke, Ui, vec2,
};
use rusticpie::Json;

use crate::data::{Dataset, Kind, State};
use crate::explain::{self, Detail, Focus};
use crate::highlight;
use crate::theme;
use crate::view::{Filter, View, contains_ignoring_case};
use crate::widgets;

/// What the inspector asks the app to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Show this row: select it, and bring it into view in the table.
    Select(usize),
    /// Label this row.
    Label(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Record,
    Columns,
    Find,
}

/// The parts of a record, in the order the inspector lists them: the model's
/// answers first, then the table's own columns, then the details.
#[derive(Clone, Copy)]
enum Group {
    Answers,
    Table,
    Details,
}

impl Group {
    const ALL: [Group; 3] = [Group::Answers, Group::Table, Group::Details];

    fn title(self) -> &'static str {
        match self {
            Group::Answers => "Answers",
            Group::Table => "Table",
            Group::Details => "Details",
        }
    }

    fn holds(self, kind: Kind) -> bool {
        match self {
            Group::Answers => matches!(kind, Kind::Answer { .. }),
            Group::Table => kind == Kind::Table,
            Group::Details => !matches!(kind, Kind::Answer { .. } | Kind::Table),
        }
    }
}

/// What the raw view of a record shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Raw {
    /// The value of the picked field.
    Value,
    /// The labeled text, with the evidence marked.
    Text,
    /// The saved line, as JSON.
    Json,
}

pub struct Inspector {
    pub open: bool,
    pub tab: Tab,
    /// The field picked in the record, as a column of the dataset.
    pub column: Option<usize>,
    pub raw: Raw,
    /// Whose evidence the marked text shows.
    focus: Focus,
    /// Bring the picked field into view in the field list on the next frame.
    scroll_to_field: bool,
    field_search: String,
    /// The height of the field list, which the divider under it changes.
    fields_height: f32,
    expanded_column: Option<usize>,
    find: String,
    /// The results of `find`, kept until the search changes.
    found: Option<(String, Vec<Hit>)>,
}

/// One match of a search in a cell.
struct Hit {
    row: usize,
    column: usize,
    range: std::ops::Range<usize>,
}

/// The most matches the Find tab lists.
const MAX_HITS: usize = 500;

impl Default for Inspector {
    fn default() -> Self {
        Inspector {
            open: false,
            tab: Tab::Record,
            column: None,
            raw: Raw::Text,
            focus: Focus::All,
            scroll_to_field: false,
            field_search: String::new(),
            fields_height: 230.0,
            expanded_column: None,
            find: String::new(),
            found: None,
        }
    }
}

impl Inspector {
    /// Picks `column` in the record, and shows what fits it best in the raw view.
    pub fn pick(&mut self, data: &Dataset, column: usize) {
        self.column = Some(column);
        self.tab = Tab::Record;
        self.focus = data.columns[column]
            .kind
            .field()
            .map_or(Focus::All, Focus::Field);
        self.raw = match data.columns[column].kind {
            Kind::Answer { .. } | Kind::Reason { .. } | Kind::Evidence { .. } => Raw::Text,
            Kind::Stat(_) => Raw::Json,
            Kind::Table | Kind::Reasoning => Raw::Value,
        };
    }

    /// Shows the evidence of `focus`. Picking one field also picks its answer in
    /// the field list, so the value the marks support is in view.
    fn choose(&mut self, data: &Dataset, focus: Focus) {
        match focus {
            Focus::Field(field) => {
                if let Some(column) = data.answer_column(field) {
                    self.pick(data, column);
                    self.scroll_to_field = true;
                }
            }
            Focus::All => self.focus = Focus::All,
        }
    }

    /// Forgets the search results, for when the dataset changes.
    pub fn forget_results(&mut self) {
        self.found = None;
    }

    /// Shows the pane. Returns what the user asked for, if anything: a row to
    /// select, or a row to label. Rows can be labeled only when `can_label`.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        data: &Dataset,
        view: &mut View,
        selected: Option<usize>,
        can_label: bool,
    ) -> Option<Action> {
        let tabs = [
            (Tab::Record, "Record".to_string()),
            (Tab::Columns, "Columns".to_string()),
            (Tab::Find, "Find".to_string()),
        ];
        widgets::segmented(ui, &mut self.tab, &tabs);
        ui.add_space(8.0);
        match self.tab {
            Tab::Record => self.record(ui, data, view, selected, can_label),
            Tab::Columns => {
                self.columns(ui, data, view);
                None
            }
            Tab::Find => self.find(ui, data).map(Action::Select),
        }
    }

    /// The Record tab: the selected row's fields, why each has its value, and the raw data.
    fn record(
        &mut self,
        ui: &mut Ui,
        data: &Dataset,
        view: &mut View,
        selected: Option<usize>,
        can_label: bool,
    ) -> Option<Action> {
        let Some(row) = selected else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(widgets::weak("Click a cell to see its record."));
            });
            return None;
        };
        let mut action = None;

        // The row, whether it is read, and its neighbors in the table.
        let rows = view.rows.get(data, &view.query);
        let position = rows.iter().position(|&r| r == row);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Row {}", row + 1))
                    .size(15.0)
                    .strong()
                    .color(theme::TEXT),
            );
            widgets::read_marker(ui, data.state(row));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let next = position.and_then(|p| rows.get(p + 1)).copied();
                let previous = position.and_then(|p| p.checked_sub(1)).map(|p| rows[p]);
                if ui
                    .add_enabled(next.is_some(), egui::Button::new("Next"))
                    .on_hover_text("Next row (↓)")
                    .clicked()
                {
                    action = next.map(Action::Select);
                }
                if ui
                    .add_enabled(previous.is_some(), egui::Button::new("Previous"))
                    .on_hover_text("Previous row (↑)")
                    .clicked()
                {
                    action = previous.map(Action::Select);
                }
                if let Some(position) = position {
                    ui.label(
                        widgets::weak(format!("{} of {} shown", position + 1, rows.len()))
                            .size(11.5),
                    );
                }
            });
        });
        // A row without an answer can be labeled from here, while no run is going.
        let can_label_row = can_label && data.state(row) != State::Read && data.text(row).is_some();
        if can_label_row
            && ui
                .button("Label this row")
                .on_hover_text("Ask the model about this row's text")
                .clicked()
        {
            action = Some(Action::Label(row));
        }
        if let Some(error) = data.line(row).and_then(|line| line.error.as_deref()) {
            ui.label(
                RichText::new(format!("The model couldn't answer: {error}.")).color(theme::DANGER),
            );
        }
        let others = data.same_text(row);
        if !others.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(widgets::weak("Same text as row").size(11.5));
                for other in others {
                    if ui
                        .link(RichText::new((other + 1).to_string()).size(11.5))
                        .clicked()
                    {
                        action = Some(Action::Select(other));
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.add(
            widgets::text_field(&mut self.field_search)
                .hint_text("Find a field")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);

        // The fields, above a divider that can be dragged.
        ScrollArea::vertical()
            .id_salt("record-fields")
            .max_height(self.fields_height)
            .auto_shrink([false, true])
            .show(ui, |ui| self.fields(ui, data, row));
        divider(ui, &mut self.fields_height);

        // Why the picked field has its value, then the raw data.
        ScrollArea::vertical()
            .id_salt("record-details")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(8.0);
                let field = self.column.and_then(|column| data.columns[column].kind.field());
                match field {
                    Some(field) => {
                        card(ui, |ui| explain::field_card(ui, data, row, field, Detail::Full));
                        if let Some(reasoning) = data.line(row).and_then(|line| line.reasoning.as_deref()) {
                            ui.add_space(4.0);
                            egui::CollapsingHeader::new(widgets::weak("Model reasoning, before all the answers"))
                                .id_salt("reasoning")
                                .show(ui, |ui| {
                                    ui.label(widgets::weak(reasoning));
                                });
                        }
                    }
                    None if self.column.is_some() => {
                        ui.label(widgets::weak("This column comes from the table. Pick an answer field to see why it was given."));
                    }
                    None => {
                        ui.label(widgets::weak("Pick a field above to see why it has its value."));
                    }
                }
                ui.add_space(10.0);
                self.raw(ui, data, view, row);
            });
        action
    }

    /// The fields of `row` as rows: the name, then the value.
    fn fields(&mut self, ui: &mut Ui, data: &Dataset, row: usize) {
        let search = self.field_search.trim().to_string();
        ui.spacing_mut().item_spacing.y = 1.0;
        for group in Group::ALL {
            let columns: Vec<usize> = (0..data.columns.len())
                .filter(|&column| group.holds(data.columns[column].kind))
                .filter(|&column| {
                    search.is_empty()
                        || contains_ignoring_case(&data.columns[column].name, &search)
                        || contains_ignoring_case(&data.rows[row].cells[column], &search)
                })
                .collect();
            if columns.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            widgets::heading(ui, group.title());
            ui.add_space(2.0);
            for column in columns {
                self.field_row(ui, data, row, column);
            }
        }
    }

    /// One field of the record: its name, then its value. Click it to see why it has its value.
    fn field_row(&mut self, ui: &mut Ui, data: &Dataset, row: usize, column: usize) {
        let info = &data.columns[column];
        let value = &data.rows[row].cells[column];
        let response = widgets::list_row(
            ui,
            self.column == Some(column),
            ("record-field", column),
            |ui| {
                ui.allocate_ui_with_layout(
                    vec2(150.0, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(150.0);
                        if let Some(field) = info.kind.field() {
                            widgets::swatch(ui, theme::field_color(field));
                        }
                        ui.add(Label::new(widgets::weak(&info.name).size(12.0)).truncate());
                    },
                );
                if value.trim().is_empty() {
                    ui.label(RichText::new("·").color(theme::TEXT_TERTIARY));
                } else if matches!(info.kind, Kind::Answer { .. }) {
                    widgets::chip(ui, value);
                } else {
                    ui.add(Label::new(RichText::new(value).color(theme::TEXT)).truncate());
                }
            },
        );
        if self.column == Some(column) && self.scroll_to_field {
            response.scroll_to_me(Some(Align::Center));
            self.scroll_to_field = false;
        }
        let response = if explain::has_tooltip(data, row, column) {
            response.on_hover_ui(|ui| explain::cell_tooltip(ui, data, row, column))
        } else {
            response
        };
        if response.clicked() {
            self.pick(data, column);
        }
    }

    /// The raw data of the record: the picked value, the text, or the saved line.
    fn raw(&mut self, ui: &mut Ui, data: &Dataset, view: &View, row: usize) {
        ui.horizontal(|ui| {
            widgets::heading(ui, "Raw");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let options = [
                    (Raw::Json, "JSON".to_string()),
                    (Raw::Text, "Text".to_string()),
                    (Raw::Value, "Value".to_string()),
                ];
                widgets::segmented(ui, &mut self.raw, &options);
            });
        });
        let search = view.query.search.as_str();
        let focus = self.focus;
        let mut asked = None;
        card(ui, |ui| match self.raw {
            Raw::Value => match self.column {
                Some(column) if Some(column) == data.text_column => {
                    // The value as the table has it, before `label` cleaned it.
                    let text = data
                        .original_text(row)
                        .unwrap_or(&data.rows[row].cells[column]);
                    asked = explain::marked_text(ui, data, row, text, focus, search, true);
                }
                Some(column) => plain_text(ui, &data.rows[row].cells[column], search),
                None => {
                    ui.label(widgets::weak("Pick a field to see its value."));
                }
            },
            Raw::Text => match data.text(row) {
                Some(text) => {
                    asked = explain::marked_text(ui, data, row, text, focus, search, true);
                }
                None => {
                    ui.label(widgets::weak("This table has no labeled text."));
                }
            },
            Raw::Json => match data.line(row) {
                Some(line) => {
                    ui.add(
                        Label::new(
                            RichText::new(pretty_json(&line.to_json()))
                                .monospace()
                                .color(theme::TEXT_SECONDARY),
                        )
                        .selectable(true),
                    );
                }
                None => {
                    ui.label(widgets::weak(
                        "Not read yet: label has saved nothing for this text.",
                    ));
                }
            },
        });
        if let Some(focus) = asked {
            self.choose(data, focus);
        }
    }

    fn columns(&mut self, ui: &mut Ui, data: &Dataset, view: &mut View) {
        ui.add(
            widgets::text_field(&mut view.column_search)
                .hint_text("Find columns by name")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            if ui.small_button("Show all").clicked() {
                view.shown.fill(true);
            }
            if ui.small_button("Answers only").clicked() {
                for (index, (shown, column)) in view.shown.iter_mut().zip(&data.columns).enumerate()
                {
                    *shown = matches!(column.kind, Kind::Answer { .. })
                        || Some(index) == data.text_column;
                }
            }
            if ui.small_button("Reset").clicked() {
                for (shown, column) in view.shown.iter_mut().zip(&data.columns) {
                    *shown = column.shown_at_start;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let total = data.columns.len();
                let visible = view.columns(data).len();
                ui.label(widgets::weak(format!("{visible} of {total} in the table")).size(11.5));
            });
        });
        ui.add_space(4.0);

        let search = view.column_search.trim().to_string();
        ScrollArea::vertical()
            .id_salt("columns")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (column, info) in data.columns.iter().enumerate() {
                    if !search.is_empty() && !contains_ignoring_case(&info.name, &search) {
                        continue;
                    }
                    let expanded = self.expanded_column == Some(column);
                    let response = widgets::list_row(ui, expanded, ("column", column), |ui| {
                        ui.add(Checkbox::without_text(&mut view.shown[column]));
                        if let Some(field) = info.kind.field() {
                            widgets::swatch(ui, theme::field_color(field));
                        }
                        ui.add(Label::new(RichText::new(&info.name).color(theme::TEXT)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(widgets::weak(format!("{} values", info.distinct)).size(11.0));
                            ui.label(
                                RichText::new(info.kind.describe())
                                    .size(11.0)
                                    .color(theme::TEXT_TERTIARY),
                            );
                        });
                    });
                    if response.clicked() {
                        self.expanded_column = if expanded { None } else { Some(column) };
                    }
                    if expanded {
                        column_details(ui, data, view, column);
                    }
                }
            });
    }

    fn find(&mut self, ui: &mut Ui, data: &Dataset) -> Option<usize> {
        let response = ui.add(
            widgets::text_field(&mut self.find)
                .hint_text("Find text in any row")
                .desired_width(f32::INFINITY),
        );
        if response.changed()
            || self
                .found
                .as_ref()
                .is_none_or(|(query, _)| *query != self.find)
        {
            self.found = Some((self.find.clone(), search_rows(data, &self.find)));
        }
        let Some((query, hits)) = &self.found else {
            return None;
        };
        if query.trim().is_empty() {
            ui.add_space(8.0);
            ui.label(widgets::weak("Searches every column of every row, shown or not. Click a result to go to its row."));
            return None;
        }
        let rows = {
            let mut rows: Vec<usize> = hits.iter().map(|hit| hit.row).collect();
            rows.dedup();
            rows.len()
        };
        let more = if hits.len() == MAX_HITS {
            " (the first ones)"
        } else {
            ""
        };
        ui.label(widgets::weak(format!("{} matches in {rows} rows{more}", hits.len())).size(11.5));
        ui.add_space(4.0);

        let mut select = None;
        ScrollArea::vertical()
            .id_salt("find")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, hit) in hits.iter().enumerate() {
                    let value = &data.rows[hit.row].cells[hit.column];
                    let response = widgets::list_row(ui, false, ("hit", i), |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                widgets::read_marker(ui, data.state(hit.row));
                                ui.label(
                                    RichText::new(format!("Row {}", hit.row + 1))
                                        .size(11.5)
                                        .color(theme::TEXT),
                                );
                                ui.label(widgets::weak(&data.columns[hit.column].name).size(11.5));
                            });
                            let (snippet, range) = highlight::snippet(value, hit.range.clone(), 60);
                            let job = highlight::layout(
                                &snippet,
                                &[],
                                &[range],
                                egui::FontId::proportional(12.5),
                                ui.available_width(),
                            );
                            ui.add(Label::new(job).wrap());
                        });
                    });
                    if response.clicked() {
                        select = Some(hit.row);
                    }
                }
            });
        select
    }
}

/// A column's values and how often each comes, with its filter state.
fn column_details(ui: &mut Ui, data: &Dataset, view: &mut View, column: usize) {
    let info = &data.columns[column];
    Frame::new()
        .inner_margin(Margin {
            left: 28,
            right: 8,
            top: 2,
            bottom: 8,
        })
        .show(ui, |ui| {
            let empty = info
                .top
                .iter()
                .find(|(value, _)| value.is_empty())
                .map_or(0, |(_, count)| *count);
            let kind = if info.numeric { "numbers" } else { "text" };
            ui.label(
                widgets::weak(format!("{kind} · {} values · {empty} empty", info.distinct))
                    .size(11.5),
            );
            let largest = info.top.first().map_or(1, |(_, count)| *count).max(1);
            let color = info
                .kind
                .field()
                .map_or(theme::BORDER_STRONG, theme::field_color);
            for (value, count) in info.top.iter().take(10) {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(130.0, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let shown = if value.is_empty() {
                                "empty"
                            } else {
                                value.as_str()
                            };
                            ui.add(Label::new(widgets::weak(shown).size(11.5)).truncate());
                        },
                    );
                    let width = 120.0 * *count as f32 / largest as f32;
                    let (rect, _) = ui.allocate_exact_size(vec2(120.0, 6.0), Sense::hover());
                    let bar = Rect::from_min_size(rect.min, vec2(width.max(2.0), rect.height()));
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), color.gamma_multiply(0.8));
                    ui.label(widgets::weak(count.to_string()).size(11.0));
                });
            }
            if info.top.len() < info.distinct {
                ui.label(
                    widgets::weak(format!(
                        "and {} more",
                        info.distinct - info.top.len().min(10)
                    ))
                    .size(11.0),
                );
            }
            let filter = &mut view.query.filters[column];
            if filter.is_active() && ui.small_button("Clear this column's filter").clicked() {
                *filter = Filter::default();
            }
        });
}

/// Every match of `query` in the dataset, row by row, up to `MAX_HITS`.
fn search_rows(data: &Dataset, query: &str) -> Vec<Hit> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (row, cells) in data.rows.iter().enumerate() {
        for (column, value) in cells.cells.iter().enumerate() {
            if let Some(range) = highlight::search(value, query).into_iter().next() {
                hits.push(Hit { row, column, range });
                if hits.len() == MAX_HITS {
                    return hits;
                }
            }
        }
    }
    hits
}

/// A line under the field list, which can be dragged to make the list taller or shorter.
fn divider(ui: &mut Ui, height: &mut f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::drag());
    let response = response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
    let color = if response.hovered() || response.dragged() {
        theme::BORDER_STRONG
    } else {
        theme::BORDER
    };
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, color));
    if response.dragged() {
        *height = (*height + response.drag_delta().y).clamp(80.0, 800.0);
    }
}

/// A flat box around part of the record.
fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::CODE_BACKGROUND)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

/// A long value, which can be selected and copied, with the search marked.
fn plain_text(ui: &mut Ui, value: &str, search: &str) {
    let matches = highlight::search(value, search);
    let job = highlight::layout(
        value,
        &[],
        &matches,
        egui::FontId::proportional(13.0),
        ui.available_width(),
    );
    ui.add(Label::new(job).selectable(true));
}

/// JSON with one key or item per line, indented by two spaces.
fn pretty_json(value: &Json) -> String {
    let mut out = String::new();
    write_pretty(value, 0, &mut out);
    out
}

fn write_pretty(value: &Json, depth: usize, out: &mut String) {
    let indent = |depth: usize| "  ".repeat(depth);
    match value {
        Json::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&indent(depth + 1));
                write_pretty(item, depth + 1, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            out.push_str(&indent(depth));
            out.push(']');
        }
        Json::Object(fields) if !fields.is_empty() => {
            out.push_str("{\n");
            for (i, (key, item)) in fields.iter().enumerate() {
                out.push_str(&indent(depth + 1));
                out.push_str(&Json::from(key.as_str()).to_string());
                out.push_str(": ");
                write_pretty(item, depth + 1, out);
                out.push_str(if i + 1 < fields.len() { ",\n" } else { "\n" });
            }
            out.push_str(&indent(depth));
            out.push('}');
        }
        // Numbers, strings, true, false, null, and empty lists and objects print as they are.
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusticpie::json::parse;

    #[test]
    fn prints_json_one_item_per_line() {
        let value = parse(r#"{"a":[1,"x"],"b":{},"c":null}"#).unwrap();
        assert_eq!(
            pretty_json(&value),
            "{\n  \"a\": [\n    1,\n    \"x\"\n  ],\n  \"b\": {},\n  \"c\": null\n}"
        );
    }
}
