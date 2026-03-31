//! Explore a table and the labels that the `label` tool saved for it.
//!
//!     cargo run --release -- table.csv labels.jsonl
//!
//! Give the table, the labels, or both, in any order: a `.jsonl` file is taken
//! as the labels. Files dropped on the window open too. While `label` is still
//! writing the labels, the explorer loads them again as they change.

mod app;
mod data;
mod explain;
mod facets;
mod highlight;
mod inspector;
mod labeling;
mod table;
mod theme;
mod view;
mod widgets;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Explorer")
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([960.0, 600.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "Explorer",
        options,
        Box::new(|cc| Ok(Box::new(app::Explorer::new(cc, paths)))),
    )
}
