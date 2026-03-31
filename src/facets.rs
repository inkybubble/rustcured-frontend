//! The sidebar on the left: every column with few values, each value with how
//! many rows have it. Click a value to show only its rows.

use eframe::egui::{Align, CornerRadius, Layout, Rect, RichText, ScrollArea, Sense, Ui, vec2};

use crate::data::{Dataset, Kind};
use crate::theme;
use crate::view::{Filter, View};
use crate::widgets;

/// How wide the value and its bar are, so the counts line up.
const VALUE_WIDTH: f32 = 118.0;
const BAR_WIDTH: f32 = 64.0;

pub fn show(ui: &mut Ui, data: &Dataset, view: &mut View) {
    ui.label(
        RichText::new("Values")
            .size(13.0)
            .strong()
            .color(theme::TEXT),
    );
    ui.label(
        widgets::weak("Click a value to show only its rows. ⌘-click to add or remove one.")
            .size(11.0),
    );
    ui.add_space(4.0);

    let with_few_values = |column: &usize| data.columns[*column].has_categories();
    let answers: Vec<usize> = (0..data.columns.len())
        .filter(|&column| matches!(data.columns[column].kind, Kind::Answer { .. }))
        .filter(with_few_values)
        .collect();
    let table: Vec<usize> = (0..data.columns.len())
        .filter(|&column| data.columns[column].kind == Kind::Table)
        .filter(|&column| Some(column) != data.text_column)
        .filter(with_few_values)
        .collect();

    ScrollArea::vertical()
        .id_salt("facets")
        .auto_shrink(false)
        .show(ui, |ui| {
            for (title, columns) in [("From the model", answers), ("From the table", table)] {
                if columns.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                widgets::heading(ui, title);
                for column in columns {
                    facet(ui, data, view, column);
                }
            }
        });
}

/// One column: its name, then a row per value with a bar for how many rows have it.
fn facet(ui: &mut Ui, data: &Dataset, view: &mut View, column: usize) {
    let info = &data.columns[column];
    let filter = &mut view.query.filters[column];
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(field) = info.kind.field() {
            widgets::swatch(ui, theme::field_color(field));
        }
        ui.label(RichText::new(&info.name).size(12.5).color(theme::TEXT));
        if filter.is_active() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Show all").clicked() {
                    *filter = Filter::default();
                }
            });
        }
    });

    let largest = info.top.first().map_or(1, |(_, count)| *count).max(1);
    let color = info
        .kind
        .field()
        .map_or(theme::BORDER_STRONG, theme::field_color);
    for (value, count) in &info.top {
        let shown = !filter.excluded.contains(value);
        let response = widgets::list_row(ui, false, ("facet", column, value.as_str()), |ui| {
            if !shown {
                ui.multiply_opacity(0.35);
            }
            ui.allocate_ui_with_layout(
                vec2(VALUE_WIDTH, 18.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(VALUE_WIDTH);
                    if value.is_empty() {
                        ui.label(
                            RichText::new("empty")
                                .italics()
                                .size(12.0)
                                .color(theme::TEXT_TERTIARY),
                        );
                    } else if matches!(info.kind, Kind::Answer { .. }) {
                        widgets::chip(ui, value);
                    } else {
                        ui.label(RichText::new(value).size(12.0).color(theme::TEXT_SECONDARY));
                    }
                },
            );
            let (rect, _) = ui.allocate_exact_size(vec2(BAR_WIDTH, 6.0), Sense::hover());
            let length = BAR_WIDTH * *count as f32 / largest as f32;
            let bar = Rect::from_min_size(rect.min, vec2(length.max(2.0), rect.height()));
            ui.painter().rect_filled(bar, CornerRadius::same(2), color);
            ui.label(widgets::weak(count.to_string()).size(11.0));
        });
        if response.clicked() {
            if ui.input(|input| input.modifiers.command) {
                filter.toggle(value);
            } else {
                filter.show_only(value, &info.top);
            }
        }
    }
}
