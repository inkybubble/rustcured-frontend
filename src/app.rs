//! The explorer window: the toolbar, the sidebar with labeling and the values,
//! the table, the inspector and the status bar.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, CentralPanel, CornerRadius, Frame, Key, KeyboardShortcut, Layout, Margin,
    Modifiers, Panel, RichText, Stroke, Ui, ViewportCommand, vec2,
};

use crate::data::{self, Dataset, State};
use crate::facets;
use crate::inspector::{Action, Inspector};
use crate::labeling::{self, Labeling, Request};
use crate::table;
use crate::theme;
use crate::view::{Order, ReadFilter, View};
use crate::widgets::{self, Arrow};

/// How often to look for changes to the labels file.
const WATCH_EVERY: Duration = Duration::from_secs(1);

/// The explorer window, and everything it shows.
pub struct Explorer {
    table_path: Option<PathBuf>,
    labels_path: Option<PathBuf>,
    loaded: Option<Loaded>,
    error: Option<String>,
    /// The row shown in the inspector: the last one clicked.
    selected: Option<usize>,
    /// The rows chosen in the table, for working on several at once.
    /// ⌘-click adds or removes one, Shift-click adds a range.
    chosen: BTreeSet<usize>,
    /// A row to bring into view in the table on the next frame.
    scroll_to: Option<usize>,
    inspector: Inspector,
    /// When the labels file last changed, to load it again while `label` writes to it.
    labels_changed: Option<SystemTime>,
    last_watch: Instant,
    last_reload: Option<Instant>,
    focus_search: bool,
    /// Whether the Values sidebar on the left is open.
    values_open: bool,
    /// How the frozen and the scrolling columns of the table scroll together.
    table_scroll: table::Scroll,
    /// The labeling panel, and the run it started, if one is going.
    labeling: Labeling,
}

/// The files open: their rows, and how the table shows them.
struct Loaded {
    data: Dataset,
    view: View,
}

impl Explorer {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut explorer = Explorer {
            table_path: None,
            labels_path: None,
            loaded: None,
            error: None,
            selected: None,
            chosen: BTreeSet::new(),
            scroll_to: None,
            inspector: Inspector::default(),
            labels_changed: None,
            last_watch: Instant::now(),
            last_reload: None,
            focus_search: false,
            values_open: true,
            table_scroll: table::Scroll::default(),
            labeling: Labeling::default(),
        };
        explorer.open(&cc.egui_ctx, paths);
        explorer
    }

    /// Opens files: a `.jsonl` file as the labels, anything else as the table.
    fn open(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        for path in paths {
            if data::is_labels_file(&path) {
                self.labels_path = Some(path);
            } else {
                self.table_path = Some(path);
            }
        }
        self.selected = None;
        self.load(ctx);
    }

    /// Loads the files again. A view whose columns are unchanged keeps its filters and sort.
    fn load(&mut self, ctx: &egui::Context) {
        self.labels_changed = self.labels_path.as_ref().and_then(|path| modified(path));
        match Dataset::load(self.table_path.as_deref(), self.labels_path.as_deref()) {
            Ok(data) => {
                let view = match self.loaded.take() {
                    Some(Loaded {
                        data: old,
                        mut view,
                    }) if same_columns(&old, &data) => {
                        view.rows.clear();
                        view
                    }
                    _ => View::new(&data),
                };
                if self.selected.is_some_and(|row| row >= data.rows.len()) {
                    self.selected = None;
                }
                self.chosen.retain(|&row| row < data.rows.len());
                ctx.send_viewport_cmd(ViewportCommand::Title(format!(
                    "{} · Explorer",
                    data.title()
                )));
                self.inspector.forget_results();
                if let Some(table) = &self.table_path {
                    self.labeling.suggest_job(table);
                }
                self.loaded = Some(Loaded { data, view });
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Loads the labels again if the file changed, so the explorer follows a running `label`.
    fn watch_labels(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(WATCH_EVERY);
        if self.last_watch.elapsed() < WATCH_EVERY {
            return;
        }
        self.last_watch = Instant::now();
        let changed = self.labels_path.as_ref().and_then(|path| modified(path));
        if changed.is_some() && changed != self.labels_changed {
            self.load(ctx);
            self.last_reload = Some(Instant::now());
        }
    }

    fn open_dropped_files(&mut self, ctx: &egui::Context) {
        // A dropped file has a path on the desktop, and none on the web.
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        self.open(ctx, dropped);
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        let shortcut = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::F))) {
            self.focus_search = true;
        }
        if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::I))) {
            self.inspector.open = !self.inspector.open;
        }
        if ctx.input_mut(|input| input.consume_shortcut(&shortcut(Key::B))) {
            self.values_open = !self.values_open;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, escape) = ctx.input(|input| {
            (
                input.key_pressed(Key::ArrowDown),
                input.key_pressed(Key::ArrowUp),
                input.key_pressed(Key::Escape),
            )
        });
        if escape {
            self.selected = None;
            self.chosen.clear();
        }
        let step: isize = match (down, up) {
            (true, false) => 1,
            (false, true) => -1,
            _ => return,
        };
        let Some(Loaded { data, view }) = &mut self.loaded else {
            return;
        };
        let rows = view.rows.get(data, &view.query);
        let position = self
            .selected
            .and_then(|row| rows.iter().position(|&r| r == row));
        let next = match position {
            Some(position) => position
                .checked_add_signed(step)
                .filter(|&p| p < rows.len()),
            None => (!rows.is_empty()).then_some(0),
        };
        if let Some(next) = next {
            self.selected = Some(rows[next]);
            self.chosen = BTreeSet::from([rows[next]]);
            self.scroll_to = self.selected;
        }
    }

    /// Chooses `row` after a click in the table: alone, or added to the rows
    /// chosen with ⌘, or with all the rows between it and the last one clicked
    /// with Shift, in the order the table shows them.
    fn choose(&mut self, ctx: &egui::Context, row: usize) {
        let modifiers = ctx.input(|input| input.modifiers);
        let Some(Loaded { data, view }) = &mut self.loaded else {
            return;
        };
        if modifiers.shift
            && let Some(last) = self.selected
        {
            let rows = view.rows.get(data, &view.query);
            let position = |row| rows.iter().position(|&r| r == row);
            if let (Some(a), Some(b)) = (position(last), position(row)) {
                self.chosen.extend(&rows[a.min(b)..=a.max(b)]);
            }
        } else if modifiers.command {
            if !self.chosen.remove(&row) {
                self.chosen.insert(row);
            }
        } else {
            self.chosen = BTreeSet::from([row]);
        }
        self.selected = Some(row);
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Explorer")
                    .size(14.0)
                    .strong()
                    .color(theme::TEXT),
            );
            let Some(Loaded { data, view }) = &mut self.loaded else {
                return;
            };
            ui.label(widgets::weak(data.title()).size(12.0));
            ui.add_space(12.0);

            let search = ui.add(
                widgets::text_field(&mut view.query.search)
                    .hint_text("Filter rows   ⌘F")
                    .desired_width(220.0),
            );
            if std::mem::take(&mut self.focus_search) {
                search.request_focus();
            }
            ui.add(
                widgets::text_field(&mut view.column_search)
                    .hint_text("Columns by name")
                    .desired_width(150.0),
            );

            let read = data.count(State::Read);
            let failed = data.count(State::Failed);
            let total = data.rows.len();
            let mut options = vec![
                (ReadFilter::All, format!("All {total}")),
                (ReadFilter::Read, format!("Read {read}")),
            ];
            if failed > 0 || view.query.read == ReadFilter::Failed {
                options.push((ReadFilter::Failed, format!("Failed {failed}")));
            }
            options.push((
                ReadFilter::Unread,
                format!("Not read {}", total - read - failed),
            ));
            widgets::segmented(ui, &mut view.query.read, &options);

            let filters = view.active_filters()
                + usize::from(!view.query.search.trim().is_empty())
                + usize::from(view.query.read != ReadFilter::All);
            if filters > 0 && ui.button(format!("Clear filters ({filters})")).clicked() {
                view.clear_filters();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::progress_bar(ui, read, failed, total, 90.0);
                if failed > 0 {
                    ui.label(
                        RichText::new(format!("{failed} failed"))
                            .size(12.0)
                            .color(theme::DANGER),
                    );
                }
                ui.label(widgets::weak(format!("{read} of {total} read")).size(12.0));
            });
        });
    }

    fn status_bar(&self, ui: &mut Ui) {
        let Some(Loaded { data, view }) = &self.loaded else {
            return;
        };
        ui.horizontal(|ui| {
            let shown = view.rows.shown();
            let mut parts = vec![format!("Showing {shown} of {} rows", data.rows.len())];
            if self.chosen.len() > 1 {
                let not_read = self
                    .chosen
                    .iter()
                    .filter(|&&row| data.state(row) != State::Read)
                    .count();
                parts.push(format!("{} chosen, {not_read} not read", self.chosen.len()));
            }
            if let Some((column, order)) = view.query.sort {
                let order = match order {
                    Order::Ascending => "ascending",
                    Order::Descending => "descending",
                };
                parts.push(format!("sorted by {}, {order}", data.columns[column].name));
            }
            parts.push(format!(
                "{} of {} columns",
                view.columns(data).len(),
                data.columns.len()
            ));
            ui.label(widgets::weak(parts.join("  ·  ")).size(11.5));
            ui.add_space(16.0);
            column_key(ui);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(name) = data.labels_path.as_ref().and_then(|path| path.file_name()) {
                    let when = self.last_reload.map_or_else(String::new, |at| {
                        format!(", reloaded {} ago", ago(at.elapsed()))
                    });
                    ui.label(
                        RichText::new(format!("Following {}{when}", name.to_string_lossy()))
                            .size(11.0)
                            .color(theme::TEXT_TERTIARY),
                    );
                }
                ui.label(
                    RichText::new(format!(
                        "{} answers · {} fields",
                        data.lines.len(),
                        data.fields.len()
                    ))
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
                );
            });
        });
    }

    fn empty_state(&self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.28);
            Frame::new()
                .fill(theme::PANE)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.set_width(520.0);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(RichText::new("Open a table and its labels").size(16.0).strong().color(theme::TEXT));
                        ui.add_space(6.0);
                        ui.label(widgets::weak(
                            "Drop a .csv table and the .jsonl file that label saved for it on this window, \
                             or name them when you start the explorer:",
                        ));
                        ui.add_space(8.0);
                        ui.label(RichText::new("cargo run --release -- table.csv labels.jsonl").monospace().color(theme::TEXT));
                        if let Some(error) = &self.error {
                            ui.add_space(10.0);
                            ui.label(RichText::new(error).color(theme::DANGER));
                        }
                    });
                });
        });
    }

    /// Does what the labeling panel or the inspector asked for.
    fn carry_out(&mut self, ctx: &egui::Context, request: Request) {
        match request {
            Request::Label(rows) => self.label(ctx, rows),
            Request::StartOver => {
                if self.delete_labels(ctx) {
                    self.label(ctx, Vec::new());
                }
            }
            Request::Delete => {
                self.delete_labels(ctx);
            }
        }
    }

    /// Labels the texts of `rows`, or of every row when `rows` is empty, that
    /// aren't read yet, and follows the labels file the answers go to.
    fn label(&mut self, ctx: &egui::Context, rows: Vec<usize>) {
        let Some(Loaded { data, .. }) = &self.loaded else {
            return;
        };
        let rows = if rows.is_empty() {
            (0..data.rows.len()).collect()
        } else {
            rows
        };
        let texts: Vec<String> = rows
            .into_iter()
            .filter(|&row| data.state(row) != State::Read)
            .filter_map(|row| data.text(row))
            .map(String::from)
            .collect();
        if texts.is_empty() {
            return;
        }
        let Some(output) = self.labels_output() else {
            return;
        };
        self.labeling.start(ctx, texts, output.clone());
        // Open the file the answers go to, if it isn't open yet, so the
        // explorer follows it as it grows.
        if self.labels_path.as_ref() != Some(&output) {
            self.labels_path = Some(output);
            self.load(ctx);
        }
    }

    /// Where labeling saves its answers: the labels file that is open, or else
    /// a file next to the table named after it, such as `reviews.labels.jsonl`.
    fn labels_output(&self) -> Option<PathBuf> {
        if let Some(path) = &self.labels_path {
            return Some(path.clone());
        }
        let table = self.table_path.as_ref()?;
        let name = table.file_stem()?.to_string_lossy();
        Some(table.with_file_name(format!("{name}.labels.jsonl")))
    }

    /// Deletes the labels file, if there is one, and loads the table again
    /// without its answers. Returns whether the answers are gone.
    fn delete_labels(&mut self, ctx: &egui::Context) -> bool {
        let Some(path) = self.labels_output() else {
            return false;
        };
        if let Err(error) = std::fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            let problem = format!("Couldn't delete {}: {error}", path.display());
            self.labeling.show_problem(problem);
            return false;
        }
        self.load(ctx);
        true
    }

    /// A note over the window while files are dragged onto it.
    fn drop_hint(&self, ctx: &egui::Context) {
        if ctx.input(|input| input.raw.hovered_files.is_empty()) {
            return;
        }
        let screen = ctx.content_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop-hint"));
        let painter = ctx.layer_painter(layer);
        painter.rect_filled(
            screen,
            CornerRadius::ZERO,
            theme::BACKGROUND.gamma_multiply(0.85),
        );
        painter.text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            "Drop a table or labels file to open it",
            egui::FontId::proportional(16.0),
            theme::TEXT,
        );
    }
}

impl eframe::App for Explorer {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.labeling.update();
        self.watch_labels(&ctx);
        self.open_dropped_files(&ctx);
        self.keyboard(&ctx);

        let bar = |fill| {
            Frame::new()
                .fill(fill)
                .inner_margin(Margin::symmetric(12, 8))
        };
        Panel::top("toolbar")
            .frame(bar(theme::SIDEBAR))
            .show_inside(ui, |ui| self.toolbar(ui));
        Panel::bottom("status")
            .frame(bar(theme::SIDEBAR).inner_margin(Margin::symmetric(12, 5)))
            .show_inside(ui, |ui| self.status_bar(ui));

        // What the labeling panel or the inspector asked to label, carried out
        // once the window is drawn.
        let mut request = None;
        if let Some(Loaded { data, view }) = &mut self.loaded {
            let sidebar = Frame::new()
                .fill(theme::SIDEBAR)
                .inner_margin(Margin::same(12));
            let chosen: Vec<usize> = self.chosen.iter().copied().collect();
            let chosen_to_do = chosen
                .iter()
                .filter(|&&row| data.state(row) != State::Read)
                .count();
            let to_do = data.rows.len() - data.count(State::Read);
            let labeling = &mut self.labeling;
            Panel::left("values")
                .resizable(true)
                .default_size(300.0)
                .size_range(220.0..=520.0)
                .frame(sidebar)
                .show_animated_inside(ui, self.values_open, |ui| {
                    labeling::card(ui, |ui| {
                        request = labeling.show(ui, &chosen, chosen_to_do, to_do);
                    });
                    ui.add_space(12.0);
                    facets::show(ui, data, view);
                });
            rail(ui, Side::Left, &mut self.values_open);

            let mut action = None;
            let can_label = !self.labeling.is_running();
            Panel::right("inspector")
                .resizable(true)
                .default_size(470.0)
                .size_range(340.0..=900.0)
                .frame(
                    Frame::new()
                        .fill(theme::SIDEBAR)
                        .inner_margin(Margin::same(12)),
                )
                .show_animated_inside(ui, self.inspector.open, |ui| {
                    action = self
                        .inspector
                        .show(ui, data, view, self.selected, can_label);
                });
            rail(ui, Side::Right, &mut self.inspector.open);
            match action {
                Some(Action::Select(row)) => {
                    self.selected = Some(row);
                    self.chosen = BTreeSet::from([row]);
                    self.scroll_to = Some(row);
                }
                Some(Action::Label(row)) => request = Some(Request::Label(vec![row])),
                None => {}
            }
        }

        let mut clicked = None;
        CentralPanel::no_frame()
            .frame(Frame::new().fill(theme::BACKGROUND))
            .show_inside(ui, |ui| match &mut self.loaded {
                Some(Loaded { data, view }) => {
                    let scroll_to = self.scroll_to.take();
                    if let Some((row, column)) = table::show(
                        ui,
                        data,
                        view,
                        &self.chosen,
                        scroll_to,
                        &mut self.table_scroll,
                        self.labeling.asking(),
                    ) {
                        self.inspector.pick(data, column);
                        self.inspector.open = true;
                        clicked = Some(row);
                    }
                }
                None => self.empty_state(ui),
            });
        if let Some(row) = clicked {
            self.choose(&ctx, row);
        }
        if let Some(request) = request {
            self.carry_out(&ctx, request);
        }
        self.drop_hint(&ctx);
    }
}

/// A key to the table's shading: plain columns come from the table, tinted
/// ones from the model.
fn column_key(ui: &mut Ui) {
    let square = |ui: &mut Ui, fill, edge| {
        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 10.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(2), fill);
        let top = egui::Rect::from_min_size(rect.min, vec2(rect.width(), 2.0));
        ui.painter().rect_filled(top, CornerRadius::ZERO, edge);
    };
    square(ui, theme::RAISED, theme::BORDER_STRONG);
    ui.label(widgets::weak("from the table").size(11.5));
    ui.add_space(6.0);
    square(ui, theme::MODEL_HEADER, theme::ACCENT);
    ui.label(widgets::weak("from the model").size(11.5));
}

/// Which side of the table a sidebar is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// A thin strip between the table and a sidebar, with an arrow that opens or
/// closes the sidebar. The arrow points the way the sidebar will move.
fn rail(ui: &mut Ui, side: Side, open: &mut bool) {
    let panel = match side {
        Side::Left => Panel::left("values-rail"),
        Side::Right => Panel::right("inspector-rail"),
    };
    let arrow = match (side, *open) {
        (Side::Left, true) | (Side::Right, false) => Arrow::Left,
        (Side::Left, false) | (Side::Right, true) => Arrow::Right,
    };
    let hint = match (side, *open) {
        (Side::Left, true) => "Hide the sidebar   ⌘B",
        (Side::Left, false) => "Show the sidebar   ⌘B",
        (Side::Right, true) => "Hide the inspector   ⌘I",
        (Side::Right, false) => "Show the inspector   ⌘I",
    };
    panel
        .exact_size(22.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(theme::BACKGROUND))
        .show_inside(ui, |ui| {
            ui.add_space(4.0);
            ui.vertical_centered(|ui| {
                if widgets::arrow_button(ui, arrow)
                    .on_hover_text(hint)
                    .clicked()
                {
                    *open = !*open;
                }
            });
        });
}

/// Whether two loads of the files have the same columns, so a view of one fits the other.
fn same_columns(a: &Dataset, b: &Dataset) -> bool {
    a.columns.len() == b.columns.len()
        && a.columns
            .iter()
            .zip(&b.columns)
            .all(|(a, b)| a.name == b.name)
}

fn modified(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// A short duration, such as "4s" or "3m".
fn ago(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m", seconds / 60)
    }
}

#[cfg(test)]
mod screenshots {
    //! Pictures of every feature of the explorer, for the README. They show the
    //! job-postings example, and only run when asked:
    //!
    //!     EXPLORER_TABLE=job-postings.csv EXPLORER_LABELS=job-postings.labels.jsonl \
    //!         EXPLORER_SHOTS=docs/screenshots cargo test screenshots -- --ignored
    //!
    //! The explorer opens copies of the labels, written to a temporary folder,
    //! so nothing here can change the real ones. Nothing clicks a button that
    //! labels or deletes answers, and the labeling panel gets a made-up list of
    //! models and a made-up run, so nothing asks LM Studio anything.

    use std::fs::File;
    use std::io::BufWriter;
    use std::path::Path;

    use super::*;
    use egui::containers::panel::PanelState;
    use egui::{Id, PointerButton, Pos2, Rect, Vec2, pos2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use label::output::Line;
    use label::progress::Progress;

    use crate::explain::{self, Focus};
    use crate::inspector::{Raw, Tab};

    /// The size of the window in points: the size the explorer opens at.
    const WINDOW: Vec2 = egui::vec2(1480.0, 920.0);

    /// How many pixels the pictures have per point: one, as on a screen that
    /// isn't Retina, which keeps the files small.
    const PIXELS_PER_POINT: f32 = 1.0;

    /// The width of the strips beside the sidebars, as `rail` draws them.
    const RAIL: f32 = 22.0;

    /// The width of the table's gutter, the column with the row numbers, as
    /// table.rs draws it.
    const GUTTER: f32 = 68.0;

    /// The height of a row of the table, its line included, as table.rs draws it.
    const ROW_HEIGHT: f32 = 29.0;

    /// The columns of the job-postings table that only number or tag its rows.
    /// The pictures hide them, as the Columns tab can, to leave room for the others.
    const BOOKKEEPING: [&str; 3] = ["id", "__index_level_0__", "Long Description_lang"];

    // The rows the pictures look at, by their index in the table: postings
    // whose answers the model backs with quotes from their text.

    /// A QA engineer's posting, whose role the model backs with two quotes.
    const QA_ENGINEER: usize = 3;
    /// A retention manager's posting, with evidence for five fields.
    const RETENTION_MANAGER: usize = 10;
    /// A Java and Python consultant's posting, with exact and close quotes.
    const SOLUTIONS_CONSULTANT: usize = 14;

    // The made-up run of the labeling pictures. The job-postings labels have a
    // line per row, in the table's order, so the run can keep some of them.

    /// The run labels the rows from this one to the end.
    const RUN_STARTS_AT: usize = 60;
    /// How many of its rows the run has saved a line for, failed ones included.
    const RUN_SAVED: usize = 12;
    /// The rows the model couldn't answer, among the ones the run saved.
    const RUN_FAILED: [usize; 2] = [62, 69];
    /// How many rows, after the ones saved, the model is asked about now.
    const RUN_ASKING: usize = 4;

    /// The table: its columns from the table and from the model, the tooltips
    /// of an answer and of a text, a cell's menu, a column's filter, a filter
    /// from the Values sidebar, and columns kept at the left.
    #[test]
    #[ignore = "needs EXPLORER_TABLE, EXPLORER_LABELS and EXPLORER_SHOTS"]
    fn pictures_of_the_table() {
        let mut harness = window_with("table", &real_lines());
        // The table's last columns, then the model's first ones.
        scroll_column_to(&mut harness, "seniority", 800.0);
        rest(&mut harness);
        save(&mut harness, "table");

        // Hide the sidebar, for room, and hover the role the model gave a QA job.
        harness.state_mut().values_open = false;
        harness.run_steps(2);
        scroll_to_the_end(&mut harness);
        let role = cell(&harness, QA_ENGINEER, "role");
        hover(&mut harness, role);
        save(&mut harness, "why-tooltip");

        // The text, with every field's evidence underlined. Hover the cell's
        // margin, left of the text: the text, cut short, has a tooltip of its own.
        scroll_column_to(&mut harness, "Position", f32::INFINITY);
        let text = cell(&harness, RETENTION_MANAGER, "Long Description");
        hover(&mut harness, text - egui::vec2(14.0, 0.0));
        save(&mut harness, "text-tooltip");

        // The menu of a cell, on a click with the right button.
        scroll_to_the_end(&mut harness);
        let work_mode = cell(&harness, QA_ENGINEER + 2, "work_mode");
        click_with(
            &mut harness,
            work_mode,
            PointerButton::Secondary,
            Modifiers::NONE,
        );
        save(&mut harness, "cell-menu");
        harness.key_press(Key::Escape);
        rest(&mut harness);

        // The filter of a column, sorting it and leaving out one of its values.
        let funnel = filter_button(&harness, "english_level");
        click_at(&mut harness, funnel);
        click(&mut harness, "Descending");
        let Loaded { data, view } = loaded(&mut harness);
        view.query.filters[column(data, "english_level")]
            .excluded
            .insert("not stated".to_string());
        rest(&mut harness);
        save(&mut harness, "filter-menu");
        harness.key_press(Key::Escape);

        // The Values sidebar: only the postings that are remote, then also the
        // hybrid ones, as a click and a ⌘-click on those values do.
        let Loaded { data, view } = loaded(&mut harness);
        view.clear_filters();
        view.query.sort = None;
        let work_mode = column(data, "work_mode");
        let filter = &mut view.query.filters[work_mode];
        filter.show_only("remote", &data.columns[work_mode].top);
        filter.toggle("hybrid");
        harness.state_mut().values_open = true;
        harness.run_steps(2);
        scroll_column_to(&mut harness, "seniority", 800.0);
        let values = pos2(150.0, WINDOW.y - 200.0);
        scroll_until(&mut harness, values, egui::vec2(0.0, -40.0), |harness| {
            in_sidebar(harness, "work_mode").min.y <= 520.0
        });
        rest(&mut harness);
        save(&mut harness, "values-sidebar");

        // Keep the position and the text at the left, and scroll the answers by.
        let Loaded { data, view } = loaded(&mut harness);
        view.clear_filters();
        view.frozen.insert(column(data, "Position"));
        view.frozen.insert(column(data, "Long Description"));
        harness.state_mut().values_open = false;
        harness.run_steps(2);
        scroll_column_to(&mut harness, "seniority", 760.0);
        rest(&mut harness);
        save(&mut harness, "frozen-columns");
    }

    /// The inspector: a record and why one of its fields has its value, the
    /// line saved for it, one field's evidence in its text, the list of
    /// columns, a search of every row, and the rows the toolbar's filter keeps.
    #[test]
    #[ignore = "needs EXPLORER_TABLE, EXPLORER_LABELS and EXPLORER_SHOTS"]
    fn pictures_of_the_inspector() {
        let mut harness = window_with("inspector", &real_lines());
        harness.state_mut().values_open = false;
        select(&mut harness, SOLUTIONS_CONSULTANT, "years_required");
        rest(&mut harness);
        save(&mut harness, "record");

        // The saved line, scrolled past most of its text to the answers.
        harness.state_mut().inspector.raw = Raw::Json;
        harness.run_steps(2);
        scroll_raw_to(&mut harness, 80.0);
        rest(&mut harness);
        save(&mut harness, "record-json");

        // Pick the role in the key over the text, then hover one of its quotes.
        harness.state_mut().inspector.raw = Raw::Text;
        harness.run_steps(2);
        scroll_raw_to(&mut harness, 470.0);
        let role = key_chip(&harness, SOLUTIONS_CONSULTANT, "role");
        click(&mut harness, &role);
        scroll_raw_to(&mut harness, 470.0);
        let marked = raw_text(&harness, SOLUTIONS_CONSULTANT);
        hover_a_mark(&mut harness, marked);
        save(&mut harness, "evidence-focus");

        // The list of columns, with one opened to its values.
        harness.state_mut().inspector.tab = Tab::Columns;
        harness.run_steps(2);
        let english_level = in_inspector(&harness, "english_level");
        click_at(&mut harness, english_level.center());
        rest(&mut harness);
        save(&mut harness, "columns");

        // A search of every column of every row.
        harness.state_mut().inspector.tab = Tab::Find;
        harness.run_steps(2);
        let search = text_field(&harness, "Find text in any row");
        click_at(&mut harness, search.center());
        harness.event(egui::Event::Text("remote".to_string()));
        harness.run_steps(4);
        rest(&mut harness);
        save(&mut harness, "find");

        // The rows with “Python” anywhere, and its matches in a record's text.
        loaded(&mut harness).view.query.search = "Python".to_string();
        select(&mut harness, SOLUTIONS_CONSULTANT, "Long Description");
        scroll_raw_to(&mut harness, 470.0);
        rest(&mut harness);
        save(&mut harness, "filter-rows");
    }

    /// The window before a file is open: how to open one.
    #[test]
    #[ignore = "needs EXPLORER_SHOTS"]
    fn picture_of_an_empty_window() {
        let mut harness = window(Vec::new());
        rest(&mut harness);
        save(&mut harness, "open-files");
    }

    /// Labeling, partway through the made-up run: rows the model hasn't read
    /// or couldn't answer, rows chosen to label, the panel at rest, and the
    /// question before starting over.
    #[test]
    #[ignore = "needs EXPLORER_TABLE, EXPLORER_LABELS and EXPLORER_SHOTS"]
    fn pictures_of_labeling() {
        let mut harness = window_with("labeling", &lines_of_the_run());
        // A row the model couldn't answer, among the rows around the run's.
        harness.state_mut().values_open = false;
        select(&mut harness, RUN_FAILED[0], "Long Description");
        scroll_down_to(&mut harness, RUN_STARTS_AT - 10);
        scroll_column_to(&mut harness, "seniority", 460.0);
        rest(&mut harness);
        save(&mut harness, "failed-and-unread");

        // A click, a Shift-click and a ⌘-click on row numbers choose rows.
        harness.state_mut().values_open = true;
        harness.run_steps(2);
        let first = row_number(&harness, RUN_FAILED[1] + 1).center();
        click_at(&mut harness, first);
        let last = row_number(&harness, RUN_STARTS_AT + RUN_SAVED + 2).center();
        click_with(&mut harness, last, PointerButton::Primary, Modifiers::SHIFT);
        let failed = row_number(&harness, RUN_FAILED[1]).center();
        click_with(
            &mut harness,
            failed,
            PointerButton::Primary,
            Modifiers::COMMAND,
        );
        harness.state_mut().inspector.open = false;
        harness.run_steps(2);
        scroll_column_to(&mut harness, "seniority", 800.0);
        rest(&mut harness);
        save(&mut harness, "multi-select");

        let explorer = harness.state_mut();
        explorer.chosen.clear();
        explorer.selected = None;
        rest(&mut harness);
        save(&mut harness, "labeling-idle");

        // Ask to start over, and leave the question open: never confirm it.
        click(&mut harness, "More");
        click(&mut harness, "Start over…");
        rest(&mut harness);
        save(&mut harness, "start-over-confirm");
    }

    /// The made-up run going: its progress in the panel, and a spinner on each
    /// row the model reads now.
    #[test]
    #[ignore = "needs EXPLORER_TABLE, EXPLORER_LABELS and EXPLORER_SHOTS"]
    fn picture_of_a_run() {
        let lines = lines_of_the_run();
        let mut harness = window_with("run", &lines);
        let explorer = harness.state_mut();
        let data = &explorer.loaded.as_ref().expect("the files load").data;
        let next = RUN_STARTS_AT + RUN_SAVED;
        let asking = (next..next + RUN_ASKING)
            .filter_map(|row| data.text(row))
            .map(String::from)
            .collect();
        let mut progress =
            Progress::new(data.rows.len() - RUN_STARTS_AT, 0, &lines[..RUN_STARTS_AT]);
        for line in &lines[RUN_STARTS_AT..] {
            progress.add(line);
        }
        explorer.labeling.make_up_run(progress, asking);
        scroll_down_to(&mut harness, RUN_STARTS_AT - 10);
        scroll_column_to(&mut harness, "seniority", 800.0);
        rest(&mut harness);
        save(&mut harness, "labeling-running");
    }

    /// The value of the environment variable `name`, which the pictures need.
    fn var(name: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
    }

    /// Every line of the labels file.
    fn real_lines() -> Vec<Line> {
        label::output::read(Path::new(&var("EXPLORER_LABELS"))).expect("the labels load")
    }

    /// The labels as the made-up run leaves them: the real lines of the rows
    /// before the run and of the ones it saved, except that the rows in
    /// `RUN_FAILED` failed, as when the answer runs past the token limit.
    fn lines_of_the_run() -> Vec<Line> {
        let error = rusticpie::Error::CutOff {
            max_tokens: label::job::MAX_TOKENS,
        }
        .to_string();
        let mut lines = real_lines();
        lines.truncate(RUN_STARTS_AT + RUN_SAVED);
        for row in RUN_FAILED {
            let line = &lines[row];
            lines[row] = Line::failed(&line.text, &error, line.spent_seconds);
        }
        lines
    }

    /// A window of the explorer, sized like the one it opens, with `paths`
    /// open. Its labeling panel lists a made-up model, so it never asks LM
    /// Studio for its models.
    fn window(paths: Vec<PathBuf>) -> Harness<'static, Explorer> {
        let mut harness = Harness::builder()
            .with_size(WINDOW)
            .with_pixels_per_point(PIXELS_PER_POINT)
            .build_eframe(|cc| {
                let mut explorer = Explorer::new(cc, paths);
                explorer.labeling.make_up_models();
                explorer
            });
        harness.run_steps(4);
        harness
    }

    /// A window with the table and `lines` as its labels, written to a
    /// temporary folder named `folder`, and the table's bookkeeping columns hidden.
    fn window_with(folder: &str, lines: &[Line]) -> Harness<'static, Explorer> {
        let table = PathBuf::from(var("EXPLORER_TABLE"));
        let mut harness = window(vec![table, write_labels(folder, lines)]);
        let Loaded { data, view } = loaded(&mut harness);
        for name in BOOKKEEPING {
            view.shown[column(data, name)] = false;
        }
        harness.run_steps(4);
        harness
    }

    /// Writes `lines` to a labels file named like the real one, in a
    /// temporary folder named `folder`, and returns its path.
    fn write_labels(folder: &str, lines: &[Line]) -> PathBuf {
        let real = PathBuf::from(var("EXPLORER_LABELS"));
        let folder = std::env::temp_dir()
            .join("explorer-screenshots")
            .join(folder);
        std::fs::create_dir_all(&folder).expect("the temporary folder is made");
        let path = folder.join(real.file_name().expect("the labels file has a name"));
        let mut file = File::create(&path).expect("the labels can be written");
        for line in lines {
            line.append_to(&mut file).expect("the labels are written");
        }
        path
    }

    /// The files open in the window, and how the table shows them.
    fn loaded<'a>(harness: &'a mut Harness<'_, Explorer>) -> &'a mut Loaded {
        harness.state_mut().loaded.as_mut().expect("the files load")
    }

    /// The rows of the files open in the window.
    fn data<'a>(harness: &'a Harness<'_, Explorer>) -> &'a Dataset {
        &harness
            .state()
            .loaded
            .as_ref()
            .expect("the files load")
            .data
    }

    /// The index of the column named `name`.
    fn column(data: &Dataset, name: &str) -> usize {
        data.columns
            .iter()
            .position(|column| column.name == name)
            .unwrap_or_else(|| panic!("a column named {name}"))
    }

    /// Shows `row` in the inspector with the field `column` picked, as a click
    /// on that cell does.
    fn select(harness: &mut Harness<'_, Explorer>, row: usize, column_name: &str) {
        let explorer = harness.state_mut();
        let data = &explorer.loaded.as_ref().expect("the files load").data;
        explorer.inspector.pick(data, column(data, column_name));
        explorer.inspector.open = true;
        explorer.selected = Some(row);
        explorer.chosen = BTreeSet::from([row]);
        harness.run_steps(4);
    }

    /// The label of the chip for `field` in the key over `row`'s text: its
    /// name and how many of its quotes are marked.
    fn key_chip(harness: &Harness<'_, Explorer>, row: usize, field: &str) -> String {
        let data = data(harness);
        let text = data.text(row).expect("the table has a text column");
        let index = data
            .fields
            .iter()
            .position(|name| name == field)
            .unwrap_or_else(|| panic!("a field named {field}"));
        let marks = explain::evidence_marks(data, row, text, Focus::Field(index));
        format!("{field} {}", marks.len())
    }

    /// Saves the window as it looks now as `name`.png in the pictures' folder:
    /// in RGB, as the window is opaque, and compressed as much as PNG can.
    fn save(harness: &mut Harness<'_, Explorer>, name: &str) {
        let image = harness.render().expect("the harness renders");
        let picture = image::DynamicImage::ImageRgba8(image).into_rgb8();
        let folder = PathBuf::from(var("EXPLORER_SHOTS"));
        std::fs::create_dir_all(&folder).expect("the pictures' folder is made");
        let path = folder.join(format!("{name}.png"));
        let file = BufWriter::new(File::create(&path).expect("the picture can be written"));
        let encoder =
            PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::Adaptive);
        picture
            .write_with_encoder(encoder)
            .expect("the picture is written");
    }

    /// Takes the pointer off the window, so nothing shows as hovered.
    fn rest(harness: &mut Harness<'_, Explorer>) {
        harness.remove_cursor();
        harness.run_steps(4);
    }

    /// Moves the pointer to `pos`, in points, and waits for the tooltip there.
    fn hover(harness: &mut Harness<'_, Explorer>, pos: Pos2) {
        harness.hover_at(pos);
        harness.run_steps(8);
    }

    /// Clicks at `pos`, in points.
    fn click_at(harness: &mut Harness<'_, Explorer>, pos: Pos2) {
        click_with(harness, pos, PointerButton::Primary, Modifiers::NONE);
    }

    /// Clicks at `pos`, in points, with `button`, holding `modifiers`.
    fn click_with(
        harness: &mut Harness<'_, Explorer>,
        pos: Pos2,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        harness.hover_at(pos);
        harness.input_mut().modifiers = modifiers;
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            });
        }
        harness.run_steps(4);
        harness.input_mut().modifiers = Modifiers::NONE;
        harness.run_steps(2);
    }

    /// Clicks the highest node labeled `label`.
    fn click(harness: &mut Harness<'_, Explorer>, label: &str) {
        let pos = topmost(harness, label).center();
        click_at(harness, pos);
    }

    /// Turns the mouse wheel by `delta` points with the pointer at `at`.
    fn scroll(harness: &mut Harness<'_, Explorer>, at: Pos2, delta: Vec2) {
        harness.hover_at(at);
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        harness.run_steps(2);
    }

    /// Turns the mouse wheel at `at`, `delta` at a time, until `done`.
    fn scroll_until(
        harness: &mut Harness<'_, Explorer>,
        at: Pos2,
        delta: Vec2,
        done: impl Fn(&Harness<'_, Explorer>) -> bool,
    ) {
        for _ in 0..100 {
            if done(harness) {
                return;
            }
            scroll(harness, at, delta);
        }
        panic!("the wheel turned {delta:?} 100 times at {at:?} without getting there");
    }

    /// A point over the table's columns that scroll, right of any kept at the left.
    fn over_the_table(harness: &Harness<'_, Explorer>) -> Pos2 {
        let right = if harness.state().inspector.open {
            inspector_left(harness) - RAIL
        } else {
            WINDOW.x - RAIL
        };
        pos2(right - 120.0, WINDOW.y / 2.0)
    }

    /// Scrolls the table down until `row` is the first one it shows whole.
    fn scroll_down_to(harness: &mut Harness<'_, Explorer>, row: usize) {
        let at = over_the_table(harness);
        scroll(harness, at, egui::vec2(0.0, -ROW_HEIGHT * row as f32));
    }

    /// Scrolls the table sideways, from its first column, until the name of
    /// the column `name` starts at `x` or left of it.
    fn scroll_column_to(harness: &mut Harness<'_, Explorer>, name: &str, x: f32) {
        let at = over_the_table(harness);
        scroll(harness, at, egui::vec2(10_000.0, 0.0));
        scroll_until(harness, at, egui::vec2(-40.0, 0.0), |harness| {
            topmost(harness, name).min.x <= x
        });
    }

    /// Scrolls the table sideways to its last column.
    fn scroll_to_the_end(harness: &mut Harness<'_, Explorer>) {
        let at = over_the_table(harness);
        scroll(harness, at, egui::vec2(-10_000.0, 0.0));
    }

    /// Scrolls the record in the inspector, from its top, until the heading
    /// of its raw data is at `y` or above, or as far as the record goes. At 470
    /// points, the raw data starts right under the list of fields.
    fn scroll_raw_to(harness: &mut Harness<'_, Explorer>, y: f32) {
        let at = pos2(WINDOW.x - 200.0, WINDOW.y - 120.0);
        scroll(harness, at, egui::vec2(0.0, 10_000.0));
        loop {
            let before = topmost(harness, "Raw").min.y;
            if before <= y {
                return;
            }
            scroll(harness, at, egui::vec2(0.0, -20.0));
            if topmost(harness, "Raw").min.y == before {
                return;
            }
        }
    }

    /// Moves the pointer along the lines of the text in `area`, from the last
    /// line in view up, until it is over a mark of evidence, where it turns
    /// into a pointing hand, and waits there for the mark's tooltip. The
    /// tooltip opens under the pointer, where no other mark is.
    fn hover_a_mark(harness: &mut Harness<'_, Explorer>, area: Rect) {
        let mut y = area.max.y.min(WINDOW.y - 40.0) - 6.0;
        while y > area.min.y {
            let mut x = area.min.x + 2.0;
            while x < area.max.x {
                harness.hover_at(pos2(x, y));
                harness.run_steps(1);
                if harness.output().platform_output.cursor_icon == egui::CursorIcon::PointingHand {
                    hover(harness, pos2(x + 8.0, y));
                    return;
                }
                x += 10.0;
            }
            y -= 9.0;
        }
        panic!("no mark of evidence in {area:?}");
    }

    /// Where the nodes labeled `label` are, in points, from top to bottom.
    fn rects_of(harness: &Harness<'_, Explorer>, label: &str) -> Vec<Rect> {
        let mut rects: Vec<Rect> = harness
            .query_all_by_label(label)
            // egui 0.34 gives the rects of the nodes in pixels, not points.
            .map(|node| node.rect() / PIXELS_PER_POINT)
            .collect();
        rects.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        rects
    }

    /// Where the highest node labeled `label` is. For the name of a column,
    /// that is the table's header.
    fn topmost(harness: &Harness<'_, Explorer>, label: &str) -> Rect {
        rects_of(harness, label)
            .first()
            .copied()
            .unwrap_or_else(|| panic!("“{label}” in the window"))
    }

    /// Where the highest node labeled `label` in the inspector is, under its
    /// tabs. The table's header can have a node with the same name, out of
    /// view behind the inspector.
    fn in_inspector(harness: &Harness<'_, Explorer>, label: &str) -> Rect {
        let left = inspector_left(harness);
        let tabs = topmost(harness, "Record").max.y;
        rects_of(harness, label)
            .into_iter()
            .find(|rect| rect.min.x >= left && rect.min.y > tabs)
            .unwrap_or_else(|| panic!("“{label}” in the inspector"))
    }

    /// Where the highest node labeled `label` in the Values sidebar is, under
    /// its heading. The table's header can have a node with the same name,
    /// out of view behind the sidebar.
    fn in_sidebar(harness: &Harness<'_, Explorer>, label: &str) -> Rect {
        let right = table_left(harness);
        let heading = topmost(harness, "Values").max.y;
        rects_of(harness, label)
            .into_iter()
            .find(|rect| rect.max.x <= right && rect.min.y > heading)
            .unwrap_or_else(|| panic!("“{label}” in the sidebar"))
    }

    /// Where the text of `row` is in the raw data of the record: the tallest
    /// node with that text, as the list of fields cuts it to one line.
    fn raw_text(harness: &Harness<'_, Explorer>, row: usize) -> Rect {
        let text = data(harness)
            .text(row)
            .expect("the table has a text column");
        let left = inspector_left(harness);
        rects_of(harness, text)
            .into_iter()
            .filter(|rect| rect.min.x >= left)
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .unwrap_or_else(|| panic!("the text of row {} in the inspector", row + 1))
    }

    /// Where the text field that shows `hint` while it is empty is.
    fn text_field(harness: &Harness<'_, Explorer>, hint: &str) -> Rect {
        harness
            .query_all_by(|node| node.placeholder() == Some(hint))
            .map(|node| node.rect() / PIXELS_PER_POINT)
            .next()
            .unwrap_or_else(|| panic!("a text field showing “{hint}”"))
    }

    /// The left edge of the inspector, in points.
    fn inspector_left(harness: &Harness<'_, Explorer>) -> f32 {
        PanelState::load(&harness.ctx, Id::new("inspector"))
            .expect("the inspector has been open")
            .rect
            .min
            .x
    }

    /// The left edge of the table, in points: right of the strip beside the
    /// Values sidebar, and of the sidebar when it is open.
    fn table_left(harness: &Harness<'_, Explorer>) -> f32 {
        if !harness.state().values_open {
            return RAIL;
        }
        let sidebar =
            PanelState::load(&harness.ctx, Id::new("values")).expect("the sidebar is open");
        sidebar.rect.max.x + RAIL
    }

    /// Where the number of `row` is, in the table's gutter.
    fn row_number(harness: &Harness<'_, Explorer>, row: usize) -> Rect {
        let left = table_left(harness);
        rects_of(harness, &(row + 1).to_string())
            .into_iter()
            .find(|rect| (left..left + GUTTER).contains(&rect.min.x))
            .unwrap_or_else(|| panic!("row {} in view", row + 1))
    }

    /// A point on the chip or the text of `row` in the column named `name`:
    /// under the column's name in the header, beside the row's number.
    fn cell(harness: &Harness<'_, Explorer>, row: usize, name: &str) -> Pos2 {
        let header = topmost(harness, name);
        pos2(header.min.x + 10.0, row_number(harness, row).center().y)
    }

    /// The middle of the funnel button that opens the filter of the column
    /// named `name`: the 18-point square right of the name in the header.
    fn filter_button(harness: &Harness<'_, Explorer>, name: &str) -> Pos2 {
        let header = topmost(harness, name);
        let side = 18.0 * PIXELS_PER_POINT;
        harness
            .query_all_by(|node| {
                node.bounding_box().is_some_and(|rect| {
                    (rect.width() - f64::from(side)).abs() < 0.5
                        && (rect.height() - f64::from(side)).abs() < 0.5
                })
            })
            .map(|node| node.rect() / PIXELS_PER_POINT)
            .filter(|rect| (rect.center().y - header.center().y).abs() < 4.0)
            .filter(|rect| rect.min.x > header.max.x)
            .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
            .unwrap_or_else(|| panic!("the filter button of {name}"))
            .center()
    }
}
