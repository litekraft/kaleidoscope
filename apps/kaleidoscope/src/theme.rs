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
    surface_0: Color32,
    surface_1: Color32,
    surface_2: Color32,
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

const LIGHT: Palette = Palette {
    surface_0: Color32::from_rgb(0xff, 0xff, 0xff),
    surface_1: Color32::from_rgb(0xf7, 0xf7, 0xf7),
    surface_2: Color32::from_rgb(0xe9, 0xe9, 0xe9),
    border: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    border_strong: Color32::from_rgb(0x8c, 0x8c, 0x8c),
    ink: Color32::from_rgb(0x1c, 0x1c, 0x1c),
    muted: Color32::from_rgb(0x5c, 0x5c, 0x5c),
    accent: Color32::from_rgb(0xc4, 0xbe, 0xe6),
    accent_strong: Color32::from_rgb(0x5c, 0x51, 0x89),
    accent_weak: Color32::from_rgb(0xee, 0xec, 0xfb),
    accent_fill: Color32::from_rgb(0xc4, 0xbe, 0xe6),
    caution: Color32::from_rgb(0x8a, 0x53, 0x00),
    danger: Color32::from_rgb(0xc0, 0x26, 0x1d),
};

const DARK: Palette = Palette {
    surface_0: Color32::from_rgb(0x0f, 0x0f, 0x0f),
    surface_1: Color32::from_rgb(0x1b, 0x1b, 0x1b),
    surface_2: Color32::from_rgb(0x2e, 0x2e, 0x2e),
    border: Color32::from_rgb(0x36, 0x36, 0x36),
    border_strong: Color32::from_rgb(0x72, 0x72, 0x72),
    ink: Color32::from_rgb(0xec, 0xec, 0xec),
    muted: Color32::from_rgb(0xa3, 0xa3, 0xa3),
    accent: Color32::from_rgb(0xbe, 0xb7, 0xe2),
    accent_strong: Color32::from_rgb(0xbe, 0xb7, 0xe2),
    accent_weak: Color32::from_rgb(0x2e, 0x2a, 0x40),
    accent_fill: Color32::from_rgb(0x5c, 0x51, 0x89),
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

    struct Sheet {
        paper: Color32,
        ink: Color32,
        muted: Color32,
        rule: Color32,
        hover: Color32,
        focus: Color32,
    }

    const PAPER: Sheet = Sheet {
        paper: Color32::from_rgb(247, 245, 239),
        ink: Color32::from_rgb(40, 41, 35),
        muted: Color32::from_rgb(93, 92, 83),
        rule: Color32::from_rgb(214, 210, 199),
        hover: Color32::from_rgb(237, 235, 228),
        focus: Color32::from_rgb(40, 92, 77),
    };
    const GRAPHITE: Sheet = Sheet {
        paper: Color32::from_rgb(36, 39, 37),
        ink: Color32::from_rgb(240, 238, 230),
        muted: Color32::from_rgb(184, 184, 173),
        rule: Color32::from_rgb(70, 73, 66),
        hover: Color32::from_rgb(51, 56, 51),
        focus: Color32::from_rgb(155, 197, 173),
    };

    fn sheet(style: &Style) -> &'static Sheet {
        if style.visuals.dark_mode {
            &GRAPHITE
        } else {
            &PAPER
        }
    }

    pub fn paper(ui: &Ui) -> Color32 {
        sheet(ui.style()).paper
    }

    pub fn style(ui: &mut Ui) {
        apply_to(ui.style_mut());
    }

    fn apply_to(style: &mut Style) {
        let p = sheet(style);
        style.spacing.item_spacing = vec2(SPACE_1, 3.0);
        style.spacing.button_padding = vec2(SPACE_1, 3.0);
        style.spacing.icon_width = 10.0;
        style.spacing.icon_spacing = SPACE_1;
        let v = &mut style.visuals;
        v.override_text_color = Some(p.ink);
        v.weak_text_color = Some(p.muted);
        v.window_fill = p.paper;
        v.window_stroke = Stroke::new(STROKE, p.rule);
        v.text_edit_bg_color = Some(Color32::TRANSPARENT);
        v.selection.stroke = Stroke::new(STROKE, p.focus);
        v.selection.bg_fill = p.focus.gamma_multiply(0.22);
        v.text_cursor.stroke.color = p.focus;
        let w = &mut v.widgets;
        for (widget, fill, outline) in [
            (
                &mut w.noninteractive,
                Color32::TRANSPARENT,
                Stroke::new(STROKE, p.rule),
            ),
            (&mut w.inactive, Color32::TRANSPARENT, Stroke::NONE),
            (&mut w.hovered, p.hover, Stroke::new(STROKE, p.rule)),
            (&mut w.active, p.hover, Stroke::new(STROKE, p.focus)),
            (&mut w.open, p.hover, Stroke::new(STROKE, p.focus)),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = outline;
            widget.fg_stroke.color = p.ink;
            widget.corner_radius = CornerRadius::same(2);
            widget.expansion = 0.0;
        }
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
                let stroke = Stroke::new(1.25, sheet(ui.style()).muted);
                ui.painter()
                    .line_segment([c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5)], stroke);
                ui.painter()
                    .line_segment([c + vec2(0.0, 1.5), c + vec2(3.0, -1.5)], stroke);
            })
    }
}

pub fn apply(ctx: &egui::Context) {
    ctx.style_mut_of(Theme::Light, |style| apply_to(style, &LIGHT));
    ctx.style_mut_of(Theme::Dark, |style| apply_to(style, &DARK));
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
    let p = palette(ui);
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
    let p = palette(ui);
    Drawing {
        ink: p.ink,
        paper: p.surface_1,
        accent: p.accent_fill,
    }
}

fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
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
    v.panel_fill = p.surface_1;
    v.window_fill = p.surface_1;
    v.extreme_bg_color = p.surface_0;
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
    v.warn_fg_color = p.caution;
    v.error_fg_color = p.danger;

    let w = &mut v.widgets;
    for (widget, fill, outline) in [
        (&mut w.noninteractive, p.surface_1, p.border),
        (&mut w.inactive, p.surface_2, p.border_strong),
        (&mut w.hovered, p.surface_2, p.muted),
        (&mut w.active, p.accent_weak, p.border_strong),
        (&mut w.open, p.surface_2, p.border),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::new(STROKE, outline);
        widget.fg_stroke.color = p.ink;
        widget.corner_radius = CornerRadius::ZERO;
    }
    // Checkbox and slider wells read `bg_fill`; they sit on the work ground, like text fields.
    w.inactive.bg_fill = p.surface_0;
}
