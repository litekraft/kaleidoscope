//! The whole app driven the way a user drives it: widgets are found by label, then clicked or typed into. It runs in memory, with no window and a job database that lives only as long as the test.

use std::path::PathBuf;

use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::{Kaleidoscope, LOGO_PNG};

fn app() -> Harness<'static, Kaleidoscope> {
    let logo = eframe::icon_data::from_png_bytes(LOGO_PNG).unwrap();
    let mut app = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_eframe(|cc| Kaleidoscope::new(cc, &logo, Some(PathBuf::from(":memory:"))));
    app.run();
    app
}

fn click(app: &mut Harness<'_, Kaleidoscope>, button: &str) {
    app.get_by_role_and_label(Role::Button, button).click();
    app.run();
}

fn press(app: &mut Harness<'_, Kaleidoscope>, modifiers: Modifiers, key: Key) {
    app.key_press_modifiers(modifiers, key);
    app.run();
}

fn shows(app: &Harness<'_, Kaleidoscope>, text: &str) -> bool {
    app.query_all_by_label(text).next().is_some()
}

#[test]
fn the_top_bar_switches_views() {
    let mut app = app();
    assert!(shows(&app, "No jobs yet"));

    click(&mut app, "Library");
    assert!(shows(&app, "Base cabinet"));
    assert!(!shows(&app, "No jobs yet"));
    click(&mut app, "Hardware");
    assert!(shows(&app, "Shelf pin"));
    assert!(!shows(&app, "Base cabinet"));

    click(&mut app, "Machine");
    assert!(shows(&app, "No machine set up yet"));

    click(&mut app, "Jobs");
    assert!(shows(&app, "No jobs yet"));
    assert!(!shows(&app, "No machine set up yet"));
}

#[test]
fn a_new_job_is_named_by_typing_and_listed_with_its_status() {
    let mut app = app();
    click(&mut app, "New job");
    let name = app.get_by_label("Name");
    assert!(name.is_focused());
    assert_eq!(name.value().as_deref(), Some("Untitled job"));
    name.type_text("Smith kitchen");
    press(&mut app, Modifiers::NONE, Key::Enter);

    app.get_by_label("Status").click();
    app.run();
    app.get_by_label("Design").click();
    app.run();
    click(&mut app, "‹ Jobs");

    let tile = app.get_by_role_and_label(Role::Button, "Smith kitchen");
    assert!(tile.query_by_label("Design").is_some());
    assert!(!shows(&app, "Untitled job"));
}

#[test]
fn a_cabinet_from_a_template_undoes_redoes_and_reopens_with_its_job() {
    let mut app = app();
    click(&mut app, "New job");
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Pick a template to add a cabinet"));
    click(&mut app, "Add cabinet");
    click(&mut app, "Base cabinet");
    assert!(shows(&app, "Base cabinet"));
    assert!(!shows(&app, "Pick a template to add a cabinet"));

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert!(shows(&app, "Pick a template to add a cabinet"));
    assert!(!shows(&app, "Base cabinet"));
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert!(shows(&app, "Base cabinet"));

    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    assert!(shows(&app, "Base cabinet"));
    assert!(!shows(&app, "Pick a template to add a cabinet"));
}
