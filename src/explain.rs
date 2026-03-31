//! Why a field has its value: the model's reason, and its evidence checked
//! against the text. Used by the table's tooltips and by the inspector.

use eframe::egui::text::CCursor;
use eframe::egui::{
    Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Label, Margin, Response, RichText,
    Sense, Stroke, Ui, Vec2, vec2,
};
use label::answer;

use crate::data::{Dataset, Kind};
use crate::highlight::{self, Found, Mark};
use crate::theme;
use crate::widgets;

/// How much a card shows: less in a tooltip, all of it in the inspector.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Brief,
    Full,
}

/// Explains the answer to `field` for `row`.
pub fn field_card(ui: &mut Ui, data: &Dataset, row: usize, field: usize, detail: Detail) {
    let name = &data.fields[field];
    let color = theme::field_color(field);
    let Some(line) = data.line(row) else {
        ui.horizontal(|ui| {
            widgets::swatch(ui, color);
            ui.label(RichText::new(name).strong().color(theme::TEXT));
        });
        ui.label(widgets::weak(
            "Not read yet: label has no answer for this text.",
        ));
        return;
    };
    if let Some(error) = &line.error {
        ui.horizontal(|ui| {
            widgets::swatch(ui, color);
            ui.label(RichText::new(name).strong().color(theme::TEXT));
        });
        ui.label(
            RichText::new(format!("The model couldn't answer: {error}.")).color(theme::DANGER),
        );
        return;
    }
    // The row's text as the table shows it: cleaned, even when the labels file
    // was saved before `label` cleaned its texts.
    let text = data.text(row).unwrap_or(&line.text);
    let quotes = answer::quotes(&line.answer, name);
    let found: Vec<Found> = quotes
        .iter()
        .map(|quote| highlight::find(text, quote))
        .collect();
    let exact = found
        .iter()
        .filter(|found| matches!(found, Found::Exact(_)))
        .count();

    ui.horizontal(|ui| {
        widgets::swatch(ui, color);
        ui.label(RichText::new(name).strong().color(theme::TEXT));
        widgets::chip(ui, answer::value(&line.answer, name).unwrap_or("?"));
        if !quotes.is_empty() {
            ui.label(
                widgets::weak(format!("{exact} of {} quotes word for word", quotes.len()))
                    .size(11.5),
            );
        }
    });

    if let Some(reason) =
        answer::reason(&line.answer, name).filter(|reason| !reason.trim().is_empty())
    {
        ui.add_space(4.0);
        widgets::heading(ui, "Reason");
        ui.label(RichText::new(reason).color(theme::TEXT));
    }

    ui.add_space(4.0);
    widgets::heading(ui, "Evidence");
    if quotes.is_empty() {
        ui.label(widgets::weak(
            "No quotes. The model found nothing in the text for this field.",
        ));
    }
    let context = match detail {
        Detail::Brief => 40,
        Detail::Full => 90,
    };
    for (quote, found) in quotes.iter().zip(&found) {
        evidence_item(ui, text, quote, found, field, context);
    }
}

/// One quote: whether it is in the text, and the text around it.
fn evidence_item(
    ui: &mut Ui,
    text: &str,
    quote: &str,
    found: &Found,
    field: usize,
    context: usize,
) {
    ui.horizontal_top(|ui| {
        let (tag, tag_color, hint) = match found {
            Found::Exact(_) => (
                "exact",
                theme::SUCCESS,
                "The quote is in the text word for word.",
            ),
            Found::Close(_) => (
                "close",
                theme::WARNING,
                "The quote is in the text once case, spacing, end punctuation, \"...\" \
                 and HTML entities are ignored. label counts it as not found.",
            ),
            Found::Missing => ("missing", theme::DANGER, "The quote isn't in the text."),
        };
        ui.add_sized(
            [52.0, 16.0],
            Label::new(RichText::new(tag).size(11.0).color(tag_color)),
        )
        .on_hover_text(hint);

        match found.range() {
            Some(range) => {
                let (snippet, range) = highlight::snippet(text, range, context);
                let mark = Mark {
                    range,
                    field,
                    color: theme::field_color(field),
                    exact: matches!(found, Found::Exact(_)),
                    strong: true,
                };
                let job =
                    highlight::layout(&snippet, &[mark], &[], body_font(), ui.available_width());
                // Text in a horizontal layout doesn't wrap unless told to.
                ui.add(Label::new(job).wrap());
            }
            None => {
                let quote = RichText::new(format!("“{quote}”"))
                    .italics()
                    .color(theme::TEXT_TERTIARY);
                ui.add(Label::new(quote).wrap());
            }
        }
    });
}

/// Which evidence a marked text shows: every field's, or one field's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    All,
    Field(usize),
}

/// The marks for the quotes of the fields in `focus` that can be found in `text`.
/// One field gets strong marks. All fields at once get underlines only, so their
/// colors don't run together.
pub fn evidence_marks(data: &Dataset, row: usize, text: &str, focus: Focus) -> Vec<Mark> {
    let Some(line) = data.line(row) else {
        return Vec::new();
    };
    let fields: Vec<usize> = match focus {
        Focus::All => (0..data.fields.len()).collect(),
        Focus::Field(field) => vec![field],
    };
    let mut marks = Vec::new();
    for field in fields {
        for quote in answer::quotes(&line.answer, &data.fields[field]) {
            let found = highlight::find(text, quote);
            if let Some(range) = found.range() {
                marks.push(Mark {
                    range,
                    field,
                    color: theme::field_color(field),
                    exact: matches!(found, Found::Exact(_)),
                    strong: focus != Focus::All,
                });
            }
        }
    }
    marks
}

/// Shows `text` with the evidence of `focus` marked, under a key of the fields
/// that have evidence in it. When `clickable`, a chip of the key or a mark can be
/// clicked to change the focus, and the focus asked for is returned.
pub fn marked_text(
    ui: &mut Ui,
    data: &Dataset,
    row: usize,
    text: &str,
    focus: Focus,
    search: &str,
    clickable: bool,
) -> Option<Focus> {
    let mut asked = None;
    let all_marks = evidence_marks(data, row, text, Focus::All);
    if !all_marks.is_empty() {
        asked = field_key(ui, data, &all_marks, focus, clickable);
        ui.add_space(6.0);
    }
    let marks = match focus {
        Focus::All => all_marks,
        Focus::Field(_) => evidence_marks(data, row, text, focus),
    };

    let matches = highlight::search(text, search);
    let job = highlight::layout(text, &marks, &matches, body_font(), ui.available_width());
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.add(Label::new(galley.clone()).sense(sense).selectable(false));
    if !clickable {
        return asked;
    }

    // The mark under the pointer, if any: name its field, and pick it on a click.
    let under_pointer = response
        .hover_pos()
        .and_then(|pos| char_at(&galley, pos - response.rect.min))
        .and_then(|index| text.char_indices().nth(index))
        .and_then(|(byte, _)| marks.iter().find(|mark| mark.range.contains(&byte)))
        .map(|mark| (mark.field, mark.exact));
    if let Some((field, exact)) = under_pointer {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        let response = response.on_hover_ui_at_pointer(|ui| {
            ui.horizontal(|ui| {
                widgets::swatch(ui, theme::field_color(field));
                ui.label(
                    RichText::new(&data.fields[field])
                        .strong()
                        .color(theme::TEXT),
                );
                let kind = if exact { "exact quote" } else { "close quote" };
                ui.label(widgets::weak(kind));
            });
            ui.label(
                RichText::new("Click to see why")
                    .size(11.0)
                    .color(theme::TEXT_TERTIARY),
            );
        });
        if response.clicked() {
            asked = Some(Focus::Field(field));
        }
    }
    asked
}

/// The character under `pos` in `galley`, as a character index, if `pos` is on one.
fn char_at(galley: &Galley, pos: Vec2) -> Option<usize> {
    let nearest = galley.cursor_from_pos(pos).index;
    // The nearest cursor is on one side or the other of the character under the pointer.
    [nearest.checked_sub(1), Some(nearest)]
        .into_iter()
        .flatten()
        .find(|&index| {
            let start = galley.pos_from_cursor(CCursor::new(index));
            let end = galley.pos_from_cursor(CCursor::new(index + 1));
            let same_row = (end.min.y - start.min.y).abs() < 1.0;
            same_row
                && (start.min.x..=end.min.x).contains(&pos.x)
                && (start.min.y..=start.max.y).contains(&pos.y)
        })
}

/// The fields that have evidence in the text, as chips: "All fields", then each
/// field with how many of its quotes are marked. Returns the chip clicked, if any.
fn field_key(
    ui: &mut Ui,
    data: &Dataset,
    marks: &[Mark],
    focus: Focus,
    clickable: bool,
) -> Option<Focus> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        if key_chip(ui, None, "All fields", focus == Focus::All, clickable).clicked() {
            asked = Some(Focus::All);
        }
        for (field, name) in data.fields.iter().enumerate() {
            let count = marks.iter().filter(|mark| mark.field == field).count();
            if count == 0 {
                continue;
            }
            let color = Some(theme::field_color(field));
            let on = focus == Focus::Field(field);
            if key_chip(ui, color, &format!("{name} {count}"), on, clickable).clicked() {
                asked = Some(Focus::Field(field));
            }
        }
    });
    asked
}

/// One chip of the key: a swatch and a name, outlined when it's the one shown.
fn key_chip(
    ui: &mut Ui,
    color: Option<Color32>,
    label: &str,
    on: bool,
    clickable: bool,
) -> Response {
    let (fill, border, text) = if on {
        (theme::RAISED, theme::BORDER_STRONG, theme::TEXT)
    } else {
        (Color32::TRANSPARENT, theme::BORDER, theme::TEXT_SECONDARY)
    };
    let chip = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(color) = color {
                    widgets::swatch(ui, color);
                }
                ui.label(RichText::new(label).size(11.5).color(text));
            });
        });
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(chip.response.rect, ui.id().with(label), sense);
    if clickable && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Whether hovering a cell of `column` should show a tooltip.
pub fn has_tooltip(data: &Dataset, row: usize, column: usize) -> bool {
    let value = &data.rows[row].cells[column];
    match data.columns[column].kind {
        Kind::Answer { .. } | Kind::Reason { .. } | Kind::Evidence { .. } => true,
        Kind::Reasoning => !value.is_empty(),
        Kind::Table if Some(column) == data.text_column => !value.is_empty(),
        Kind::Table => value.chars().count() > 28,
        Kind::Stat(_) => false,
    }
}

/// The tooltip of a cell: why for a model column, the marked text for the text
/// column, and the whole value for other long values.
pub fn cell_tooltip(ui: &mut Ui, data: &Dataset, row: usize, column: usize) {
    let value = &data.rows[row].cells[column];
    match data.columns[column].kind {
        Kind::Answer { field } | Kind::Reason { field } | Kind::Evidence { field } => {
            field_card(ui, data, row, field, Detail::Brief);
            ui.add_space(6.0);
            ui.label(
                RichText::new("Click to open the record")
                    .size(11.0)
                    .color(theme::TEXT_TERTIARY),
            );
        }
        Kind::Reasoning => {
            widgets::heading(ui, "Model reasoning");
            ui.label(widgets::weak(value));
        }
        Kind::Table if Some(column) == data.text_column => {
            marked_text(ui, data, row, value, Focus::All, "", false);
        }
        Kind::Table | Kind::Stat(_) => {
            ui.label(value);
        }
    }
}

fn body_font() -> FontId {
    FontId::proportional(13.0)
}
