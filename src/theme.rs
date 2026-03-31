//! The colors, and the egui style and fonts built from them.
//!
//! The colors are those of GitHub Primer's dark theme, as published in version
//! 11.6.0 of the `@primer/primitives` package on 25 March 2026. Each constant
//! names the Primer token it comes from, as `dist/css/functional/themes/dark.css`
//! in that package spells it, and gives its hex code the way Primer writes it.
//! A few overlays are not Primer tokens: they say which Primer color they thin out.
//!
//! Primer primitives is Copyright (c) 2018 GitHub Inc., under the MIT license,
//! which THIRD-PARTY-NOTICES at the root of this repository reproduces.
//!
//! The look is flat on purpose: solid surfaces, 1 px borders, small corner
//! radii, and color only where it carries meaning.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Theme, vec2,
};

/// A color from its six-digit hex code, as Primer writes it: `rgb(0x0d1117)`
/// is `#0d1117`.
const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// A see-through color from its eight-digit hex code, whose last two digits
/// are how opaque it is: `rgba(0x388bfd1a)` is `#388bfd1a`, about 10 % opaque.
const fn rgba(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(
        (hex >> 24) as u8,
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
    )
}

/// Surfaces. The table, the text fields and the card around the labeling
/// panel sit on Primer's page color; the toolbar, the status bar and the
/// sidebars on its muted color, a step lighter; chips, buttons and popups on
/// the color of its controls, a step lighter again.
pub const BACKGROUND: Color32 = rgb(0x0d1117); // --bgColor-default
pub const CODE_BACKGROUND: Color32 = rgb(0x0d1117); // --bgColor-default
pub const PANE: Color32 = rgb(0x0d1117); // --bgColor-default
pub const SIDEBAR: Color32 = rgb(0x151b23); // --bgColor-muted
pub const RAISED: Color32 = rgb(0x212830); // --control-bgColor-rest

/// Lines: the usual border, and a stronger one for popups and hovered controls.
pub const BORDER: Color32 = rgba(0x3d444db3); // --borderColor-muted
pub const BORDER_STRONG: Color32 = rgb(0x3d444d); // --borderColor-default

/// Text, in three levels: main, secondary and the least important.
pub const TEXT: Color32 = rgb(0xf0f6fc); // --fgColor-default
pub const TEXT_SECONDARY: Color32 = rgb(0x9198a1); // --fgColor-muted
pub const TEXT_TERTIARY: Color32 = rgb(0x656c76); // --fgColor-disabled

/// The main text color laid thinly over a surface: hover, controls at rest and
/// selection. These are not Primer tokens; the last two hex digits are how
/// opaque each one is.
pub const HOVER: Color32 = rgba(0xf0f6fc0b); // --fgColor-default at 4 %
pub const CONTROL: Color32 = rgba(0xf0f6fc05); // --fgColor-default at 2 %
pub const SELECTED: Color32 = rgba(0xf0f6fc13); // --fgColor-default at 7 %

/// The accent, a blue, with the thin versions of it that mark selected text
/// and chosen rows.
pub const ACCENT: Color32 = rgb(0x4493f8); // --fgColor-accent
pub const ACCENT_DIM: Color32 = rgba(0x4493f826); // --fgColor-accent at 15 %
pub const ACCENT_DIM_SUBTLE: Color32 = rgba(0x388bfd1a); // --bgColor-accent-muted

/// The table's faint line under each row. egui 0.34's tables have no colors of
/// their own, so table.rs paints them: the header on SIDEBAR with a BORDER line
/// under it, this line under each row, and chosen and hovered rows in
/// ACCENT_DIM_SUBTLE and HOVER.
pub const ROW_LINE: Color32 = rgb(0x151b23); // --bgColor-muted

/// The tint of the columns that come from the model, so they stand apart from
/// the table's own columns: faint over the cells, stronger over the header.
pub const MODEL_COLUMN: Color32 = rgba(0x4493f809); // --fgColor-accent at 3.5 %
pub const MODEL_HEADER: Color32 = rgba(0x388bfd1a); // --bgColor-accent-muted

/// Status colors, each with the see-through background a chip of it sits on.
/// Primer has no info color of its own: it uses the accent.
pub const DANGER: Color32 = rgb(0xf85149); // --fgColor-danger
pub const DANGER_CONTAINER: Color32 = rgba(0xf851491a); // --bgColor-danger-muted
pub const SUCCESS: Color32 = rgb(0x3fb950); // --fgColor-success
pub const SUCCESS_CONTAINER: Color32 = rgba(0x2ea04326); // --bgColor-success-muted
pub const WARNING: Color32 = rgb(0xd29922); // --fgColor-attention
pub const WARNING_CONTAINER: Color32 = rgba(0xbb800926); // --bgColor-attention-muted
pub const INFO: Color32 = rgb(0x4493f8); // --fgColor-accent
pub const INFO_CONTAINER: Color32 = rgba(0x388bfd1a); // --bgColor-accent-muted

/// The drop shadow under popups and windows, the color of Primer's
/// `--shadow-floating-small`: black at 40 %.
const SHADOW: Color32 = rgba(0x01040966); // --bgColor-black at 40 %

/// The colors that mark the evidence of each field of an answer: Primer's
/// colors for labels on a dark background. The first six are far-apart hues;
/// the next six fall between them, placed so that no color sits next to one
/// like it.
const FIELD_COLORS: [Color32; 12] = [
    rgb(0x4da0ff), // --display-blue-fgColor
    rgb(0xb687f7), // --display-purple-fgColor
    rgb(0x1cb0ab), // --display-teal-fgColor
    rgb(0xd3910d), // --display-yellow-fgColor
    rgb(0x41b445), // --display-green-fgColor
    rgb(0xf27d83), // --display-red-fgColor
    rgb(0x9899ec), // --display-indigo-fgColor
    rgb(0xed8326), // --display-orange-fgColor
    rgb(0x07ace4), // --display-cyan-fgColor
    rgb(0xe57bb2), // --display-pink-fgColor
    rgb(0x7dae37), // --display-lime-fgColor
    rgb(0xb69a6d), // --display-brown-fgColor
];

/// The color that marks the evidence of the `index`-th field of an answer.
/// After twelve fields the colors start over.
pub fn field_color(index: usize) -> Color32 {
    FIELD_COLORS[index % FIELD_COLORS.len()]
}

/// How a value reads, which sets the colors of its chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Good,
    Middle,
    Bad,
    /// Something is there, such as "yes": worth a look, neither good nor bad.
    Present,
    /// Nothing to report, such as "no" or "not mentioned".
    Absent,
    Plain,
}

impl Tone {
    /// The tone of a value, from common answer words. Other values are plain.
    pub fn of(value: &str) -> Tone {
        match value {
            "positive" | "good value" | "well" | "easy" | "none" | "outstanding" | "very good" => {
                Tone::Good
            }
            "mixed" | "fair" | "medium" | "good" => Tone::Middle,
            "negative" | "poor value" | "badly" | "hard" | "ordinary" => Tone::Bad,
            "yes" | "offered" => Tone::Present,
            "no" | "not mentioned" | "not stated" | "not offered" | "unclear" => Tone::Absent,
            _ => Tone::Plain,
        }
    }

    /// The text and background colors of a chip in this tone.
    pub fn colors(self) -> (Color32, Color32) {
        match self {
            Tone::Good => (SUCCESS, SUCCESS_CONTAINER),
            Tone::Middle => (WARNING, WARNING_CONTAINER),
            Tone::Bad => (DANGER, DANGER_CONTAINER),
            Tone::Present => (INFO, INFO_CONTAINER),
            Tone::Absent => (TEXT_TERTIARY, CONTROL),
            Tone::Plain => (TEXT_SECONDARY, RAISED),
        }
    }
}

/// Sets the fonts and the style built from the colors above, and selects the
/// dark theme.
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(15.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();

        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 6.0);
        spacing.button_padding = vec2(8.0, 3.0);
        spacing.interact_size.y = 24.0;
        spacing.menu_margin = Margin::same(6);
        spacing.window_margin = Margin::same(10);
        spacing.tooltip_width = 460.0;
        spacing.scroll.floating = true;
        spacing.scroll.bar_width = 8.0;

        let visuals = &mut style.visuals;
        visuals.dark_mode = true;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = RAISED;
        visuals.window_stroke = Stroke::new(1.0, BORDER_STRONG);
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.menu_corner_radius = CornerRadius::same(6);
        // A soft drop shadow only, to lift popups off the table.
        visuals.window_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: SHADOW,
        };
        visuals.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: SHADOW,
        };
        visuals.extreme_bg_color = CODE_BACKGROUND;
        visuals.text_edit_bg_color = Some(CODE_BACKGROUND);
        visuals.faint_bg_color = PANE;
        visuals.hyperlink_color = ACCENT;
        visuals.warn_fg_color = WARNING;
        visuals.error_fg_color = DANGER;
        visuals.selection.bg_fill = ACCENT_DIM;
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        visuals.text_cursor.stroke = Stroke::new(2.0, ACCENT);
        visuals.code_bg_color = CODE_BACKGROUND;

        let widgets = &mut visuals.widgets;
        let radius = CornerRadius::same(5);
        widgets.noninteractive.bg_fill = BACKGROUND;
        widgets.noninteractive.weak_bg_fill = BACKGROUND;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.noninteractive.corner_radius = radius;

        widgets.inactive.bg_fill = RAISED;
        widgets.inactive.weak_bg_fill = CONTROL;
        widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
        widgets.inactive.corner_radius = radius;

        widgets.hovered.bg_fill = RAISED;
        widgets.hovered.weak_bg_fill = HOVER;
        widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.hovered.corner_radius = radius;
        widgets.hovered.expansion = 0.0;

        widgets.active.bg_fill = RAISED;
        widgets.active.weak_bg_fill = SELECTED;
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.active.corner_radius = radius;
        widgets.active.expansion = 0.0;

        widgets.open.bg_fill = RAISED;
        widgets.open.weak_bg_fill = SELECTED;
        widgets.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.open.corner_radius = radius;

        visuals.striped = false;
    });
}

/// Uses the system's San Francisco fonts when they are there, as on macOS,
/// and egui's own fonts otherwise.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let system_fonts = [
        (
            "sf",
            "/System/Library/Fonts/SFNS.ttf",
            FontFamily::Proportional,
        ),
        (
            "sf-mono",
            "/System/Library/Fonts/SFNSMono.ttf",
            FontFamily::Monospace,
        ),
    ];
    for (name, path, family) in system_fonts {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_string());
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_words_have_tones() {
        let good = [
            "positive",
            "good value",
            "well",
            "easy",
            "none",
            "outstanding",
            "very good",
        ];
        for word in good {
            assert_eq!(Tone::of(word), Tone::Good, "{word}");
        }
        for word in ["mixed", "fair", "medium", "good"] {
            assert_eq!(Tone::of(word), Tone::Middle, "{word}");
        }
        for word in ["negative", "poor value", "badly", "hard", "ordinary"] {
            assert_eq!(Tone::of(word), Tone::Bad, "{word}");
        }
        for word in ["yes", "offered"] {
            assert_eq!(Tone::of(word), Tone::Present, "{word}");
        }
        for word in [
            "no",
            "not mentioned",
            "not stated",
            "not offered",
            "unclear",
        ] {
            assert_eq!(Tone::of(word), Tone::Absent, "{word}");
        }
        // Other words, and words in other cases, stay plain.
        for word in ["remote", "Positive", ""] {
            assert_eq!(Tone::of(word), Tone::Plain, "{word}");
        }
    }

    #[test]
    fn hex_codes_read_as_primer_writes_them() {
        assert_eq!(rgb(0x0d1117), Color32::from_rgb(13, 17, 23));
        assert_eq!(
            rgba(0x388bfd1a),
            Color32::from_rgba_unmultiplied(56, 139, 253, 26)
        );
    }

    #[test]
    fn neighbouring_fields_have_colors_far_apart() {
        // How far apart two colors are, as the distance between their red,
        // green and blue values.
        fn distance(a: Color32, b: Color32) -> f32 {
            let [a, b] = [a, b].map(|color| color.to_array().map(f32::from));
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
        }
        for index in 0..FIELD_COLORS.len() {
            let (this, next) = (field_color(index), field_color(index + 1));
            assert!(
                distance(this, next) > 60.0,
                "fields {index} and {}",
                index + 1
            );
        }
    }
}
