//! The Kaleidoscope design system's tokens, mapped onto egui's light and dark styles.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, AtomExt, Button, Color32, ComboBox, CornerRadius, FontData,
    FontDefinitions, FontFamily, FontId, Label, Response, RichText, Shadow, Stroke, Style,
    TextEdit, TextStyle, Theme, Ui, vec2,
};

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const SOURCE_CODE_PRO_REGULAR: &[u8] = include_bytes!("../assets/fonts/SourceCodePro-Regular.ttf");
const MEDIUM: &str = "medium";
const TITLE: &str = "title";

struct Palette {
    work: Color32,
    chrome: Color32,
    control: Color32,
    hover: Color32,
    border: Color32,
    border_strong: Color32,
    ink: Color32,
    muted: Color32,
    accent: Color32,
    accent_strong: Color32,
    accent_weak: Color32,
    /// Large accent areas drawn over in ink, such as the accent piece of a drawing.
    accent_fill: Color32,
    caution: Color32,
    danger: Color32,
}

const PAPER: Palette = Palette {
    work: Color32::from_rgb(252, 250, 245),
    chrome: Color32::from_rgb(247, 245, 239),
    control: Color32::from_rgb(237, 235, 228),
    hover: Color32::from_rgb(229, 226, 216),
    border: Color32::from_rgb(214, 210, 199),
    border_strong: Color32::from_rgb(141, 138, 127),
    ink: Color32::from_rgb(40, 41, 35),
    muted: Color32::from_rgb(93, 92, 83),
    accent: Color32::from_rgb(196, 190, 230),
    accent_strong: Color32::from_rgb(92, 81, 137),
    accent_weak: Color32::from_rgb(238, 236, 251),
    accent_fill: Color32::from_rgb(196, 190, 230),
    caution: Color32::from_rgb(0x8a, 0x53, 0x00),
    danger: Color32::from_rgb(0xc0, 0x26, 0x1d),
};

const GRAPHITE: Palette = Palette {
    work: Color32::from_rgb(28, 30, 28),
    chrome: Color32::from_rgb(36, 39, 37),
    control: Color32::from_rgb(46, 50, 47),
    hover: Color32::from_rgb(51, 56, 51),
    border: Color32::from_rgb(70, 73, 66),
    border_strong: Color32::from_rgb(114, 120, 111),
    ink: Color32::from_rgb(240, 238, 230),
    muted: Color32::from_rgb(184, 184, 173),
    accent: Color32::from_rgb(190, 183, 226),
    accent_strong: Color32::from_rgb(190, 183, 226),
    accent_weak: Color32::from_rgb(46, 42, 64),
    accent_fill: Color32::from_rgb(92, 81, 137),
    caution: Color32::from_rgb(0xef, 0xa5, 0x3f),
    danger: Color32::from_rgb(0xff, 0x7b, 0x70),
};

/// Text on an accent fill, dark in both themes.
const ON_ACCENT: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);

pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 16.0;
pub const SPACE_4: f32 = 24.0;
pub const SIDE_PANEL_WIDTH: f32 = 200.0;
const TITLE_SIZE: f32 = 24.0;
const HEADING_SIZE: f32 = 18.0;
const CONTROL_HEIGHT: f32 = 24.0;
const STROKE: f32 = 1.0;
const FOCUS_RING: f32 = 2.0;

pub mod inspector {
    use super::*;

    pub fn style(ui: &mut Ui) {
        apply_to(ui.style_mut());
    }

    fn apply_to(style: &mut Style) {
        let p = palette(style.visuals.dark_mode);
        style.spacing.item_spacing = vec2(SPACE_1, 3.0);
        style.spacing.button_padding = vec2(SPACE_1, 3.0);
        style.spacing.icon_width = 10.0;
        style.spacing.icon_spacing = SPACE_1;
        let v = &mut style.visuals;
        v.text_edit_bg_color = Some(Color32::TRANSPARENT);
        v.selection.stroke.width = STROKE;
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_stroke = Stroke::new(STROKE, p.border_strong);
    }

    pub fn dimension_heading(ui: &mut Ui, title: &str) {
        ui.horizontal(|ui| {
            ui.strong(title);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("in").monospace().weak());
            });
        });
        rule(ui);
    }

    pub fn rule(ui: &mut Ui) {
        ui.add(egui::Separator::default().spacing(1.0));
    }

    pub fn row<R>(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui, Response) -> R) -> R {
        const LABEL_WIDTH: f32 = 77.0;
        let row = ui.horizontal(|ui| {
            let label = ui
                .allocate_ui_with_layout(
                    vec2(LABEL_WIDTH, CONTROL_HEIGHT),
                    egui::Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(LABEL_WIDTH);
                        ui.add(Label::new(label).wrap())
                    },
                )
                .inner;
            value(ui, label)
        });
        rule(ui);
        row.inner
    }

    pub fn field(text: &mut String) -> TextEdit<'_> {
        TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .align(Align2::RIGHT_CENTER)
    }

    pub fn number(text: &mut String) -> TextEdit<'_> {
        field(text).font(TextStyle::Monospace)
    }

    pub fn choice<'a>(ui: &Ui, id: impl egui::AsIdSalt, selected: &'a str) -> ComboBox<'a> {
        ComboBox::from_id_salt(id)
            .width(ui.available_width())
            .selected_text(selected.atom_grow(true).atom_align(Align2::RIGHT_CENTER))
            .truncate()
            .popup_style(apply_to.into())
            .icon(|ui, rect, _, _| {
                let c = rect.center();
                let stroke = Stroke::new(1.25, ui.visuals().weak_text_color());
                ui.painter()
                    .line_segment([c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5)], stroke);
                ui.painter()
                    .line_segment([c + vec2(0.0, 1.5), c + vec2(3.0, -1.5)], stroke);
            })
    }
}

pub fn apply(ctx: &egui::Context) {
    ctx.style_mut_of(Theme::Light, |style| apply_to(style, &PAPER));
    ctx.style_mut_of(Theme::Dark, |style| apply_to(style, &GRAPHITE));
}

/// Puts Inter and Source Code Pro ahead of egui's built-in fonts, which stay as fallbacks for
/// symbols. Call it after the first frame: egui parses fonts at the start of the next pass, so the
/// window opens without waiting on them.
pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let medium = FontFamily::Name(MEDIUM.into());
    fonts.families.insert(medium.clone(), fallbacks);
    for (name, data, family) in [
        ("Inter-Regular", INTER_REGULAR, FontFamily::Proportional),
        ("Inter-Medium", INTER_MEDIUM, medium.clone()),
        (
            "SourceCodePro-Regular",
            SOURCE_CODE_PRO_REGULAR,
            FontFamily::Monospace,
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(data)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_owned());
    }
    ctx.set_fonts(fonts);
    // The medium family exists only from the next pass on, the same pass the fonts arrive in.
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(HEADING_SIZE, medium.clone()),
        );
        style
            .text_styles
            .insert(title(), FontId::new(TITLE_SIZE, medium.clone()));
    });
    ctx.request_repaint();
}

/// Text style for empty states and dialog titles, at most one per screen.
pub fn title() -> TextStyle {
    TextStyle::Name(TITLE.into())
}

/// Marks `button` as selected, outlined in accent-strong; egui's own selected look keeps the grey outline.
pub fn select<'a>(ui: &Ui, button: Button<'a>, selected: bool) -> Button<'a> {
    let button = button.selected(selected);
    if selected {
        button.stroke(Stroke::new(STROKE, ui.visuals().selection.stroke.color))
    } else {
        button
    }
}

/// The one primary action on a screen, filled with accent. Its text is set explicitly, since
/// `override_text_color` wins otherwise.
pub fn primary(ui: &Ui, label: &str) -> Button<'static> {
    let p = palette(ui.visuals().dark_mode);
    Button::new(RichText::new(label).color(ON_ACCENT))
        .fill(p.accent)
        .stroke(Stroke::new(STROKE, p.accent_strong))
}

/// The colours of a line drawing, such as a job thumbnail: ink lines on paper, with one accent piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawing {
    pub ink: Color32,
    pub paper: Color32,
    pub accent: Color32,
}

/// Paper is the panel fill, so a drawing sits on panels like part of them.
pub fn drawing(ui: &Ui) -> Drawing {
    let p = palette(ui.visuals().dark_mode);
    Drawing {
        ink: p.ink,
        paper: p.chrome,
        accent: p.accent_fill,
    }
}

fn palette(dark_mode: bool) -> &'static Palette {
    if dark_mode { &GRAPHITE } else { &PAPER }
}

fn apply_to(style: &mut Style, p: &Palette) {
    style.text_styles = [
        (title(), FontId::proportional(TITLE_SIZE)),
        (TextStyle::Heading, FontId::proportional(HEADING_SIZE)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();

    style.spacing.item_spacing = vec2(SPACE_2, SPACE_1);
    style.spacing.button_padding.x = SPACE_2;
    style.spacing.interact_size.y = CONTROL_HEIGHT;

    let v = &mut style.visuals;
    v.panel_fill = p.chrome;
    v.window_fill = p.chrome;
    v.extreme_bg_color = p.work;
    v.faint_bg_color = p.control;
    v.code_bg_color = p.control;
    v.disabled_alpha = 0.7;
    v.window_stroke = Stroke::new(STROKE, p.border);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.override_text_color = Some(p.ink);
    v.weak_text_color = Some(p.muted);
    v.hyperlink_color = p.accent_strong;
    v.selection.bg_fill = p.accent_weak;
    v.selection.stroke = Stroke::new(FOCUS_RING, p.accent_strong);
    v.text_cursor.stroke.color = p.accent_strong;
    v.warn_fg_color = p.caution;
    v.error_fg_color = p.danger;

    let w = &mut v.widgets;
    for (widget, fill, outline) in [
        (&mut w.noninteractive, p.chrome, p.border),
        (&mut w.inactive, p.control, p.border_strong),
        (&mut w.hovered, p.hover, p.muted),
        (&mut w.active, p.accent_weak, p.accent_strong),
        (&mut w.open, p.hover, p.accent_strong),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::new(STROKE, outline);
        widget.fg_stroke.color = p.ink;
        widget.corner_radius = CornerRadius::same(2);
        widget.expansion = 0.0;
    }
    // Checkbox and slider wells read `bg_fill`; they sit on the work ground, like text fields.
    w.inactive.bg_fill = p.work;
}
