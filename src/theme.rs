//! The colors, and the egui style and fonts built from them.
//!
//! The colors are this app's own, each made by a rule in OKLCH: a color space
//! where equal steps of lightness look equal. The surfaces share one
//! midnight-blue hue (258) and step up in lightness. The text is a cool white
//! with a hue of its own (248). The colors that carry meaning are bright
//! enough to read on every surface. Each constant gives its
//! OKLCH lightness, chroma and hue, or the color it thins out.
//!
//! The look is flat on purpose: solid surfaces, 1 px borders, small corner
//! radii, and color only where it carries meaning.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Theme, vec2,
};

/// A color from its six-digit hex code, as CSS writes it: `rgb(0x01091a)`
/// is `#01091a`.
const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// A see-through color from its eight-digit hex code, whose last two digits
/// are how opaque it is: `rgba(0x05b2f31a)` is `#05b2f31a`, about 10 % opaque.
const fn rgba(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(
        (hex >> 24) as u8,
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
    )
}

/// Surfaces. The table, the text fields and the card around the labeling
/// panel sit on the page color; the toolbar, the status bar and the sidebars
/// on a step lighter; chips, buttons and popups on a step lighter again.
pub const BACKGROUND: Color32 = rgb(0x01091a); // L 0.140, C 0.042, H 258
pub const CODE_BACKGROUND: Color32 = BACKGROUND;
pub const PANE: Color32 = BACKGROUND;
pub const SIDEBAR: Color32 = rgb(0x051124); // L 0.178, C 0.044, H 258
pub const RAISED: Color32 = rgb(0x0f1d31); // L 0.230, C 0.044, H 258

/// Lines: the usual border, and a stronger one for popups and hovered controls.
pub const BORDER: Color32 = rgba(0x25364fb3); // BORDER_STRONG at 70 %
pub const BORDER_STRONG: Color32 = rgb(0x25364f); // L 0.330, C 0.050, H 258

/// Text, in three levels: main, secondary and the least important.
pub const TEXT: Color32 = rgb(0xe4edf7); // L 0.943, C 0.016, H 248
pub const TEXT_SECONDARY: Color32 = rgb(0x98a7b5); // L 0.720, C 0.027, H 248
pub const TEXT_TERTIARY: Color32 = rgb(0x617283); // L 0.545, C 0.033, H 248

/// The main text color laid thinly over a surface: hover, controls at rest and
/// selection. The last two hex digits are how opaque each one is.
pub const HOVER: Color32 = rgba(0xe4edf70b); // TEXT at 4 %
pub const CONTROL: Color32 = rgba(0xe4edf705); // TEXT at 2 %
pub const SELECTED: Color32 = rgba(0xe4edf713); // TEXT at 7 %

/// The accent, a sky blue, with the thin versions of it that mark selected
/// text and chosen rows.
pub const ACCENT: Color32 = rgb(0x05b2f3); // L 0.720, C 0.150, H 234
pub const ACCENT_DIM: Color32 = rgba(0x05b2f326); // ACCENT at 15 %
pub const ACCENT_DIM_SUBTLE: Color32 = rgba(0x05b2f31a); // ACCENT at 10 %

/// The table's faint line under each row. egui 0.34's tables have no colors of
/// their own, so table.rs paints them: the header on SIDEBAR with a BORDER line
/// under it, this line under each row, and chosen and hovered rows in
/// ACCENT_DIM_SUBTLE and HOVER.
pub const ROW_LINE: Color32 = SIDEBAR;

/// The tint of the columns that come from the model, so they stand apart from
/// the table's own columns: faint over the cells, stronger over the header.
pub const MODEL_COLUMN: Color32 = rgba(0x05b2f309); // ACCENT at 3.5 %
pub const MODEL_HEADER: Color32 = ACCENT_DIM_SUBTLE;

/// Status colors, each with the see-through background a chip of it sits on.
/// Info has no color of its own: it uses the accent.
pub const DANGER: Color32 = rgb(0xf6684f); // L 0.690, C 0.180, H 32
pub const DANGER_CONTAINER: Color32 = rgba(0xf6684f1a); // DANGER at 10 %
pub const SUCCESS: Color32 = rgb(0x19d493); // L 0.770, C 0.165, H 162
pub const SUCCESS_CONTAINER: Color32 = rgba(0x19d49326); // SUCCESS at 15 %
pub const WARNING: Color32 = rgb(0xe8b616); // L 0.800, C 0.160, H 88
pub const WARNING_CONTAINER: Color32 = rgba(0xe8b61626); // WARNING at 15 %
pub const INFO: Color32 = ACCENT;
pub const INFO_CONTAINER: Color32 = ACCENT_DIM_SUBTLE;

/// The drop shadow under popups and windows: black at 40 %.
const SHADOW: Color32 = rgba(0x00000066);

/// The colors that mark the evidence of each field of an answer. All twelve
/// have the same lightness and chroma (L 0.755, C 0.126), with hues 30 degrees
/// apart. Each one's hue is at least 90 degrees from the one before it, so no
/// color sits next to one like it.
const FIELD_COLORS: [Color32; 12] = [
    rgb(0x7ab1fe), // H 257, cornflower
    rgb(0xdca449), // H 77, amber
    rgb(0x16c8cb), // H 197, teal
    rgb(0xd096e4), // H 317, orchid
    rgb(0x41bfed), // H 227, sky
    rgb(0xe98dbf), // H 347, rose
    rgb(0xb9b54d), // H 107, olive
    rgb(0xaaa2fb), // H 287, lavender
    rgb(0xf09567), // H 47, apricot
    rgb(0x4ec99f), // H 167, jade
    rgb(0xf58d93), // H 17, coral
    rgb(0x89c271), // H 137, green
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
    fn hex_codes_read_as_css_writes_them() {
        assert_eq!(rgb(0x01091a), Color32::from_rgb(1, 9, 26));
        assert_eq!(
            rgba(0x05b2f31a),
            Color32::from_rgba_unmultiplied(5, 178, 243, 26)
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
