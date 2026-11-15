//! The whole app driven the way a user drives it: widgets are found by label, then clicked or typed into. It runs in memory, with no window and a job database that lives only as long as the test.

use std::path::PathBuf;

use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use kaleidoscope_library::cabinet_templates;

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

/// Cabinets in the job's list named `name`. A template tile shares its template's name, so only the list's labels count.
fn cabinets(app: &Harness<'_, Kaleidoscope>, name: &str) -> usize {
    app.query_all_by_role_and_label(Role::Label, name).count()
}

#[test]
fn each_template_tile_click_adds_one_cabinet_as_one_undo_step() {
    let mut app = app();
    click(&mut app, "New job");
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Pick a template to add a cabinet"));
    for template in cabinet_templates().unwrap() {
        app.get_by_role_and_label(Role::Button, &template.name);
    }

    click(&mut app, "Base cabinet");
    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    assert_eq!(cabinets(&app, "Base cabinet"), 2);
    assert_eq!(cabinets(&app, "Wall cabinet"), 1);
    assert!(!shows(&app, "Pick a template to add a cabinet"));

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(cabinets(&app, "Base cabinet"), 2);
    assert_eq!(cabinets(&app, "Wall cabinet"), 0);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(cabinets(&app, "Base cabinet"), 1);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(cabinets(&app, "Base cabinet"), 2);

    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    assert_eq!(cabinets(&app, "Base cabinet"), 2);
    assert_eq!(cabinets(&app, "Wall cabinet"), 0);
}
