//! Running `label` from the explorer: on every row, on the rows chosen, or on
//! one row. The run happens on its own thread, with the same code as the `label`
//! command, and reports back through a channel. The labels file is the only
//! result: the explorer reloads it as it grows.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, ComboBox, CornerRadius, DragValue, Frame, Id, Layout, Margin, Modal, Rect,
    RichText, Sense, Stroke, Ui, vec2,
};
use label::job::{self, Job};
use label::progress::{Progress, duration};
use label::run::{self, Event};
use rusticpie::Client;

use crate::theme;
use crate::widgets;

/// What the user asked the labeling panel to do, for the app to carry out.
pub enum Request {
    /// Label the texts of these rows that have no answer yet. No rows means every row.
    Label(Vec<usize>),
    /// Delete the labels file, then label every row.
    StartOver,
    /// Delete the labels file.
    Delete,
}

/// A run on its own thread.
struct Worker {
    /// What the run reports, in the order it happens.
    messages: mpsc::Receiver<Message>,
    /// Set to ask the run to stop before its next batch.
    stop: Arc<AtomicBool>,
}

/// What the run's thread sends back.
enum Message {
    /// Something happened during the run.
    Event(Event),
    /// The run ended, with its totals or why it stopped.
    Finished(Result<Progress, String>),
}

/// How the last run ended, or what went wrong around it.
enum Outcome {
    /// Every text was asked about.
    Done(Progress),
    /// The user stopped the run before the end.
    Stopped(Progress),
    /// The run stopped with an error, such as a server that went away.
    Failed(String),
    /// Something the explorer did for labeling went wrong, such as deleting the labels file.
    Problem(String),
}

/// A question waiting for the user to confirm it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    StartOver,
    Delete,
}

/// The labeling panel and the run it started, if one is going.
pub struct Labeling {
    /// The job to label with: the questions asked about each text. Set to the
    /// job named like the table's file, or picked by hand.
    job: Option<&'static Job>,
    /// The model to label with, by its name in LM Studio.
    pub model: String,
    /// The models LM Studio has, once asked.
    models: Option<Result<Vec<String>, String>>,
    /// How many texts to ask about at the same time.
    pub batch: usize,
    worker: Option<Worker>,
    /// What the run is doing now, such as loading the model.
    status: Option<String>,
    /// The totals of the run in progress, after its first saved line.
    progress: Option<Progress>,
    /// The texts being asked about right now.
    asking: HashSet<String>,
    outcome: Option<Outcome>,
    confirm: Option<Confirm>,
}

impl Default for Labeling {
    fn default() -> Self {
        Labeling {
            job: None,
            model: job::MODEL.to_string(),
            models: None,
            batch: job::BATCH,
            worker: None,
            status: None,
            progress: None,
            asking: HashSet::new(),
            outcome: None,
            confirm: None,
        }
    }
}

impl Labeling {
    /// Whether a run is going.
    pub fn is_running(&self) -> bool {
        self.worker.is_some()
    }

    /// The texts being asked about right now, cleaned the way `label` cleans them.
    pub fn asking(&self) -> &HashSet<String> {
        &self.asking
    }

    /// Shows a problem under the panel's buttons, such as a labels file that
    /// couldn't be deleted.
    pub fn show_problem(&mut self, problem: String) {
        self.outcome = Some(Outcome::Problem(problem));
    }

    /// Picks the job named like `table`'s file, such as "hotel-reviews" for
    /// hotel-reviews.csv. Without a match, the job picked before stays.
    pub fn suggest_job(&mut self, table: &Path) {
        let name = table.file_stem().and_then(|stem| stem.to_str());
        if let Some(found) = name.and_then(job::find) {
            self.job = Some(found);
        }
    }

    /// Starts labeling `texts` with the picked job, saving into `output`.
    pub fn start(&mut self, ctx: &egui::Context, texts: Vec<String>, output: PathBuf) {
        let Some(job) = self.job else {
            self.show_problem("Pick a job first.".to_string());
            return;
        };
        let (sender, messages) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let (model, batch, ctx) = (self.model.clone(), self.batch, ctx.clone());
        thread::spawn(move || {
            // A send fails only once the window has closed, and then nobody is
            // waiting for the message.
            let mut on_event = |event| {
                let _ = sender.send(Message::Event(event));
                ctx.request_repaint();
            };
            let result = match run::ready_client(job::HOST, &model, batch, &mut on_event) {
                Ok(client) => run::label(
                    &client,
                    job,
                    &texts,
                    &output,
                    batch,
                    &stop_flag,
                    &mut on_event,
                ),
                Err(error) => Err(error),
            };
            let _ = sender.send(Message::Finished(result.map_err(|error| error.to_string())));
            ctx.request_repaint();
        });
        self.worker = Some(Worker { messages, stop });
        self.status = None;
        self.progress = None;
        self.asking.clear();
        self.outcome = None;
    }

    /// Takes in what the run reported since the last frame.
    pub fn update(&mut self) {
        let Some(worker) = &self.worker else {
            return;
        };
        let mut finished = None;
        for message in worker.messages.try_iter() {
            match message {
                Message::Event(Event::Status(status)) => self.status = Some(status),
                Message::Event(Event::Asking(texts)) => self.asking = texts.into_iter().collect(),
                Message::Event(Event::Saved { line, progress }) => {
                    self.asking.remove(&line.text);
                    self.progress = Some(progress);
                }
                Message::Finished(result) => finished = Some(result),
            }
        }
        if let Some(result) = finished {
            let stopped = worker.stop.load(Ordering::Relaxed);
            self.outcome = Some(match result {
                Ok(progress) if stopped => Outcome::Stopped(progress),
                Ok(progress) => Outcome::Done(progress),
                Err(error) => Outcome::Failed(error),
            });
            self.worker = None;
            self.asking.clear();
            self.status = None;
        }
    }

    /// Asks the run to stop once the batch in progress is saved.
    fn stop(&self) {
        if let Some(worker) = &self.worker {
            worker.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the run was asked to stop and is finishing its batch.
    fn is_stopping(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| worker.stop.load(Ordering::Relaxed))
    }

    /// The labeling panel: the model, the batch size, the buttons and the progress.
    /// `chosen` are the rows chosen in the table, `chosen_to_do` how many of them
    /// have no answer yet, and `to_do` how many rows of the whole table have none.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        chosen: &[usize],
        chosen_to_do: usize,
        to_do: usize,
    ) -> Option<Request> {
        let mut request = None;
        ui.label(
            RichText::new("Labeling")
                .size(13.0)
                .strong()
                .color(theme::TEXT),
        );
        ui.add_space(4.0);

        ui.add_enabled_ui(!self.is_running(), |ui| {
            ui.horizontal(|ui| {
                ui.label(widgets::weak("Job").size(12.0));
                self.job_picker(ui);
            });
            ui.horizontal(|ui| {
                ui.label(widgets::weak("Model").size(12.0));
                self.model_picker(ui);
            });
            ui.horizontal(|ui| {
                ui.label(widgets::weak("At a time").size(12.0));
                ui.add(DragValue::new(&mut self.batch).range(1..=16));
            });
        });
        ui.add_space(6.0);

        if self.is_running() {
            self.running(ui);
        } else {
            ui.horizontal_wrapped(|ui| {
                let continue_button =
                    egui::Button::new(RichText::new("Continue").color(theme::BACKGROUND))
                        .fill(theme::ACCENT)
                        .corner_radius(CornerRadius::same(5));
                let has_job = self.job.is_some();
                if ui
                    .add_enabled(has_job && to_do > 0, continue_button)
                    .on_hover_text("Label every row that has no answer yet")
                    .clicked()
                {
                    request = Some(Request::Label(Vec::new()));
                }
                let chosen_label = format!("Label chosen ({chosen_to_do})");
                if ui
                    .add_enabled(has_job && chosen_to_do > 0, egui::Button::new(chosen_label))
                    .on_hover_text("Label the rows chosen in the table that have no answer yet")
                    .clicked()
                {
                    request = Some(Request::Label(chosen.to_vec()));
                }
                ui.menu_button("More", |ui| {
                    if ui.button("Start over…").clicked() {
                        self.confirm = Some(Confirm::StartOver);
                        ui.close();
                    }
                    if ui.button("Delete answers…").clicked() {
                        self.confirm = Some(Confirm::Delete);
                        ui.close();
                    }
                });
            });
            let left = match to_do {
                0 => "Every row has an answer.".to_string(),
                1 => "1 row has no answer yet.".to_string(),
                _ => format!("{to_do} rows have no answer yet."),
            };
            ui.label(widgets::weak(left).size(11.5));
            self.last_outcome(ui);
        }

        if let Some(confirmed) = self.confirm_dialog(ui.ctx()) {
            request = Some(confirmed);
        }
        request
    }

    /// A list of the jobs `label` knows, to pick the questions for this table.
    fn job_picker(&mut self, ui: &mut Ui) {
        let picked = self.job.map_or("none", |job| job.name);
        ComboBox::from_id_salt("job")
            .selected_text(picked)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for job in job::JOBS {
                    let on = self.job.is_some_and(|picked| picked.name == job.name);
                    if ui.selectable_label(on, job.name).clicked() {
                        self.job = Some(job);
                    }
                }
            });
    }

    /// A list of LM Studio's models to pick from, asked for the first time it shows.
    fn model_picker(&mut self, ui: &mut Ui) {
        if self.models.is_none() {
            self.models = Some(list_models());
            self.pick_a_listed_model();
        }
        let mut retry = false;
        match &self.models {
            Some(Ok(models)) => {
                ComboBox::from_id_salt("model")
                    .selected_text(self.model.as_str())
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        for model in models {
                            ui.selectable_value(&mut self.model, model.clone(), model);
                        }
                    });
            }
            Some(Err(error)) => {
                ui.label(RichText::new(&self.model).color(theme::TEXT))
                    .on_hover_text(format!("Couldn't list LM Studio's models: {error}"));
                retry = ui.small_button("Retry").clicked();
            }
            None => {}
        }
        if retry {
            self.models = None;
        }
    }

    /// Picks the first model LM Studio has when the model picked isn't one of them.
    fn pick_a_listed_model(&mut self) {
        if let Some(Ok(models)) = &self.models
            && !models.contains(&self.model)
            && let Some(first) = models.first()
        {
            self.model = first.clone();
        }
    }

    /// The run in progress: how far it is, or what it is doing before its first
    /// answer, and the button to stop it.
    fn running(&self, ui: &mut Ui) {
        match &self.progress {
            Some(progress) => progress_report(ui, progress),
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let status = self.status.as_deref().unwrap_or("Starting");
                    ui.label(RichText::new(status).size(12.5).color(theme::TEXT));
                });
            }
        }
        if !self.asking.is_empty() {
            ui.label(
                widgets::weak(format!("Asking about {} texts now", self.asking.len())).size(11.5),
            );
        }
        ui.add_space(6.0);
        if self.is_stopping() {
            ui.label(widgets::weak("Stopping once the answers in progress are saved").size(11.5));
        } else if ui
            .button("Stop")
            .on_hover_text("Stop after the answers in progress are saved")
            .clicked()
        {
            self.stop();
        }
    }

    /// How the last run ended, under the buttons.
    fn last_outcome(&self, ui: &mut Ui) {
        let Some(outcome) = &self.outcome else {
            return;
        };
        ui.add_space(4.0);
        let (text, color) = match outcome {
            Outcome::Done(progress) if progress.failed() > 0 => (
                format!(
                    "Done: {} answered, {} failed. Continue to ask about the failed ones again.",
                    progress.done(),
                    progress.failed()
                ),
                theme::TEXT_SECONDARY,
            ),
            Outcome::Done(progress) => (
                format!("Done: {} answered.", progress.done()),
                theme::TEXT_SECONDARY,
            ),
            Outcome::Stopped(progress) => (
                format!(
                    "Stopped after {} of {}.",
                    progress.done() + progress.failed(),
                    progress.total()
                ),
                theme::TEXT_SECONDARY,
            ),
            Outcome::Failed(error) => (format!("The run stopped: {error}"), theme::DANGER),
            Outcome::Problem(problem) => (problem.clone(), theme::DANGER),
        };
        ui.label(RichText::new(text).size(11.5).color(color));
    }

    /// Asks the user to confirm a step that deletes answers. Returns the request once confirmed.
    fn confirm_dialog(&mut self, ctx: &egui::Context) -> Option<Request> {
        let confirm = self.confirm?;
        let (title, body, button) = match confirm {
            Confirm::StartOver => (
                "Start over?",
                "This deletes every saved answer in the labels file, then labels every row again.",
                "Delete and start over",
            ),
            Confirm::Delete => (
                "Delete the answers?",
                "This deletes every saved answer in the labels file. The table stays as it is.",
                "Delete answers",
            ),
        };
        let mut request = None;
        let modal = Modal::new(Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(title).size(15.0).strong().color(theme::TEXT));
            ui.add_space(6.0);
            ui.label(widgets::weak(body));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let delete = egui::Button::new(RichText::new(button).color(theme::BACKGROUND))
                    .fill(theme::DANGER);
                if ui.add(delete).clicked() {
                    request = Some(match confirm {
                        Confirm::StartOver => Request::StartOver,
                        Confirm::Delete => Request::Delete,
                    });
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = None;
                }
            });
        });
        if request.is_some() || modal.should_close() {
            self.confirm = None;
        }
        request
    }
}

/// The language models LM Studio has, or why they couldn't be listed.
fn list_models() -> Result<Vec<String>, String> {
    let mut client = Client::new(job::HOST, "");
    // A short wait: LM Studio runs on this machine.
    client.timeout = Duration::from_secs(3);
    client.models().map_err(|error| error.to_string())
}

/// How far a run is: a wide bar, how many texts are finished and about how long
/// is left, what each color of the bar counts, and the speeds.
fn progress_report(ui: &mut Ui, progress: &Progress) {
    big_progress_bar(ui, progress.done(), progress.failed(), progress.total());
    ui.add_space(6.0);
    let finished = progress.done() + progress.failed();
    let left = duration(progress.seconds_left());
    ui.label(
        RichText::new(format!(
            "{finished} of {}  ·  about {left} left",
            progress.total()
        ))
        .size(13.0)
        .color(theme::TEXT),
    );
    // The counts in the colors of their parts of the bar.
    ui.horizontal(|ui| {
        let failed_color = if progress.failed() > 0 {
            theme::DANGER
        } else {
            theme::TEXT_TERTIARY
        };
        let counts = [
            (format!("{} answered", progress.done()), theme::ACCENT),
            (format!("{} failed", progress.failed()), failed_color),
            (format!("{} left", progress.left()), theme::TEXT_SECONDARY),
        ];
        for (count, color) in counts {
            ui.label(RichText::new(count).size(12.0).color(color));
        }
    });
    ui.label(
        widgets::weak(format!(
            "{:.1}s per answer  ·  prefill {:.0} tok/s  ·  decode {:.0} tok/s",
            progress.seconds_per_answer(),
            progress.prefill_per_second(),
            progress.decode_per_second()
        ))
        .size(11.5),
    );
}

/// A wide bar for the run: answered in blue, failed in red, still to do in gray.
fn big_progress_bar(ui: &mut Ui, done: usize, failed: usize, total: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), theme::RAISED);
    if total == 0 {
        return;
    }
    let share = |count: usize| rect.width() * count as f32 / total as f32;
    let done_part = Rect::from_min_size(rect.min, vec2(share(done), rect.height()));
    let failed_part =
        Rect::from_min_size(done_part.right_top(), vec2(share(failed), rect.height()));
    painter.rect_filled(done_part, CornerRadius::same(3), theme::ACCENT);
    painter.rect_filled(failed_part, CornerRadius::ZERO, theme::DANGER);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
}

/// A card around the labeling panel, set apart from the values under it.
pub fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::PANE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

#[cfg(test)]
mod made_up {
    //! A made-up labeling panel, for the pictures of the explorer (see the
    //! `screenshots` module of app.rs). Tests must never start a run or ask LM
    //! Studio anything, so the panel gets a made-up list of models and, for the
    //! pictures of a run, a made-up run.

    use super::*;

    impl Labeling {
        /// Lists the model picked as the only one LM Studio has, so the panel
        /// never asks LM Studio for its models.
        pub(crate) fn make_up_models(&mut self) {
            self.models = Some(Ok(vec![self.model.clone()]));
        }

        /// Shows a run that is going: `progress` so far, and the model asked
        /// about `asking` now. No thread works for the run and its channel
        /// never gets a message, so the panel stays like this, and nothing
        /// asks LM Studio anything.
        pub(crate) fn make_up_run(&mut self, progress: Progress, asking: HashSet<String>) {
            let (_sender, messages) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            self.worker = Some(Worker { messages, stop });
            self.status = None;
            self.progress = Some(progress);
            self.asking = asking;
        }
    }
}
