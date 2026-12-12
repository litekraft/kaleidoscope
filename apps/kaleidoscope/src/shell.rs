//! The frame every view shares: a top bar that switches views, a side panel on chrome and the work
//! area on the work ground.

use eframe::egui::{
    self, Align, Atom, Button, CornerRadius, CursorIcon, Frame, Layout, Margin, Rect, Response,
    RichText, Role, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use kaleidoscope_core::Length;

use crate::theme::{self, SIDE_PANEL_WIDTH, SPACE_1, SPACE_3, SPACE_4};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Jobs,
    Machine,
    Library,
}

pub fn top_bar(ui: &mut Ui, view: &mut View) {
    let frame = Frame::side_top_panel(ui.style())
        .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_1 as i8));
    egui::Panel::top("top_bar").frame(frame).show(ui, |ui| {
        ui.spacing_mut().interact_size.y = 32.0;
        ui.horizontal(|ui| {
            let home = Button::new(RichText::new("Kaleidoscope").heading()).frame(false);
            if ui.add(home).clicked() {
                *view = View::Jobs;
            }
            ui.separator();
            for (target, label) in [
                (View::Jobs, "Jobs"),
                (View::Machine, "Machine"),
                (View::Library, "Library"),
            ] {
                let selected = *view == target;
                let button = Button::new((icon(target), label)).frame_when_inactive(selected);
                if ui.add(theme::select(ui, button, selected)).clicked() {
                    *view = target;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("Theme", |ui| {
                    use egui::ThemePreference::{Dark, Light, System};
                    let current = ui.ctx().options(|o| o.theme_preference);
                    for (theme, label) in [(System, "System"), (Light, "Light"), (Dark, "Dark")] {
                        if ui.selectable_label(current == theme, label).clicked() {
                            ui.ctx().set_theme(theme);
                            ui.close();
                        }
                    }
                });
            });
        });
    });
}

fn icon(view: View) -> Atom<'static> {
    Atom::paint(vec2(18.0, 18.0), move |ui, args| {
        let painter = ui.painter();
        let stroke = Stroke::new(1.5, ui.visuals().text_color());
        let point = |x, y| args.rect.min + vec2(x, y);
        let line = |x, y, a, b| {
            painter.line_segment([point(x, y), point(a, b)], stroke);
        };
        let outline = |x, y, w, h| {
            let rect = Rect::from_min_size(point(x, y), vec2(w, h));
            painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Middle);
        };
        match view {
            View::Jobs => {
                outline(1.0, 5.0, 16.0, 11.0);
                line(1.0, 5.0, 1.0, 2.0);
                line(1.0, 2.0, 7.0, 2.0);
                line(7.0, 2.0, 10.0, 5.0);
            }
            View::Machine => {
                outline(1.0, 2.0, 16.0, 11.0);
                line(9.0, 13.0, 9.0, 16.0);
                line(5.0, 16.0, 13.0, 16.0);
            }
            View::Library => {
                outline(1.0, 2.0, 4.0, 14.0);
                outline(7.0, 2.0, 4.0, 14.0);
                line(13.0, 2.0, 17.0, 16.0);
            }
        }
    })
}

pub fn side_panel(ui: &mut Ui, id: &str, add_contents: impl FnOnce(&mut Ui)) {
    let frame = Frame::side_top_panel(ui.style()).inner_margin(SPACE_3 as i8);
    egui::Panel::left(id)
        .frame(frame)
        .resizable(false)
        .exact_size(SIDE_PANEL_WIDTH)
        .show(ui, add_contents);
}

pub fn work_area(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    work_ground(ui, SPACE_4, add_contents);
}

/// The work area edge to edge, for a view that fills it with its own picture.
pub fn canvas(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    work_ground(ui, 0.0, add_contents);
}

fn work_ground(ui: &mut Ui, margin: f32, add_contents: impl FnOnce(&mut Ui)) {
    let frame = Frame::central_panel(ui.style())
        .fill(ui.visuals().extreme_bg_color)
        .inner_margin(margin as i8);
    egui::CentralPanel::default()
        .frame(frame)
        .show(ui, add_contents);
}

/// The logo at `size`, tinted `color` so it follows the theme.
pub fn logo(texture: &egui::TextureHandle, size: f32, color: egui::Color32) -> egui::Image<'_> {
    egui::Image::new(texture)
        .max_size(egui::Vec2::splat(size))
        .tint(color)
}

/// Makes a clickable tile a button labelled `label`, outlined in accent-strong under the pointer or focus, with the pointing hand over it.
pub fn tile_button(ui: &Ui, rect: Rect, response: Response, label: &str) -> Response {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let visuals = ui.visuals();
    let stroke = if response.hovered() || response.has_focus() {
        Stroke::new(
            visuals.widgets.noninteractive.bg_stroke.width,
            visuals.selection.stroke.color,
        )
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    ui.painter()
        .rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Width × height × depth, each showing its exact value on hover.
pub fn size_label(ui: &mut Ui, lengths: [Length; 3]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, length) in lengths.iter().enumerate() {
            if i > 0 {
                ui.weak(RichText::new(" × ").monospace());
            }
            ui.weak(RichText::new(length.to_string()).monospace())
                .on_hover_text(length.to_exact_string());
        }
    });
}

/// Centres `text` in the remaining space, under `image` when there is one.
pub fn empty_state(ui: &mut Ui, image: Option<egui::Image<'_>>, text: &str) {
    let text = RichText::new(text).text_style(theme::title());
    let mut height = ui.text_style_height(&theme::title());
    if let Some(image) = &image {
        height += image.calc_size(ui.available_size(), None).y + SPACE_4;
    }
    ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
    ui.vertical_centered(|ui| {
        if let Some(image) = image {
            ui.add(image);
            ui.add_space(SPACE_4 - ui.spacing().item_spacing.y);
        }
        ui.label(text);
    });
}
