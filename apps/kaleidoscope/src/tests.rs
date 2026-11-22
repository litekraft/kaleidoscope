//! The whole app driven the way a user drives it: widgets are found by label, then clicked or typed into. It runs in memory, with no window and a job database that lives only as long as the test.

use std::path::PathBuf;

use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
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

/// Creates a job and keeps its name, leaving it open.
fn new_job(app: &mut Harness<'_, Kaleidoscope>) {
    click(app, "New job");
    press(app, Modifiers::NONE, Key::Enter);
}

fn shows(app: &Harness<'_, Kaleidoscope>, text: &str) -> bool {
    app.query_all_by_label(text).next().is_some()
}

fn panels_label(app: &Harness<'_, Kaleidoscope>) -> String {
    app.query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .find(|label| label.starts_with("Panels · "))
        .expect("panels ribbon is visible")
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

/// The object tree as it reads, each node indented two spaces for each level below Kitchen.
fn tree(app: &Harness<'_, Kaleidoscope>) -> Vec<String> {
    app.query_all_by_role(Role::TreeItem)
        .map(|node| {
            let node = node.accesskit_node();
            let depth = node.data().level().unwrap_or_default().saturating_sub(1);
            format!("{}{}", "  ".repeat(depth), node.label().unwrap_or_default())
        })
        .collect()
}

#[test]
fn the_tree_reads_kitchen_then_each_run_and_its_cabinets_numbered_in_creation_order() {
    let mut app = app();
    new_job(&mut app);
    assert_eq!(tree(&app), ["Kitchen"]);

    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    click(&mut app, "Base cabinet");
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base cabinet",
            "    3 Base cabinet",
            "  Wall run",
            "    2 Wall cabinet",
        ]
    );
}

fn select(app: &mut Harness<'_, Kaleidoscope>, node: &str) {
    app.get_by_role_and_label(Role::TreeItem, node).click();
    app.run();
}

fn selected(app: &Harness<'_, Kaleidoscope>) -> Vec<String> {
    app.query_all_by_role(Role::TreeItem)
        .map(|node| node.accesskit_node())
        .filter(|node| node.is_selected() == Some(true))
        .filter_map(|node| node.label())
        .collect()
}

#[test]
fn clicking_a_node_selects_only_it_and_esc_returns_to_nothing_selected() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    assert_eq!(selected(&app), Vec::<String>::new());

    for node in ["1 Base cabinet", "Kitchen", "Wall run", "2 Wall cabinet"] {
        select(&mut app, node);
        assert_eq!(selected(&app), [node]);
    }
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&app), Vec::<String>::new());

    select(&mut app, "Base run");
    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    assert_eq!(
        selected(&app),
        Vec::<String>::new(),
        "a job opens with nothing selected"
    );
}

#[test]
fn the_panels_ribbon_opens_a_read_only_scrollable_table() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    assert!(shows(&app, "Panels · 8"));
    click(&mut app, "Panels · 8");
    assert!(shows(
        &app,
        "All panels 3/4\" plywood. Length runs with the grain."
    ));
    assert!(shows(&app, "Part"));
    assert!(shows(&app, "Qty"));
    assert!(!shows(&app, "Cabinets"));
    assert_eq!(app.query_all_by_role(Role::TextInput).count(), 1);
    click(&mut app, "Panels · 8");
    click(&mut app, "Wall cabinet");
    let ribbon = panels_label(&app);
    click(&mut app, &ribbon);
    assert!(shows(&app, "Cabinets"));
    assert!(shows(
        &app,
        "All panels 3/4\" plywood. Length runs with the grain."
    ));
    click(&mut app, &ribbon);
    assert!(!shows(
        &app,
        "All panels 3/4\" plywood. Length runs with the grain."
    ));
}

#[test]
fn the_inspector_lists_the_cabinets_of_the_kitchen_and_of_a_run() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    click(&mut app, "Base cabinet");
    click(&mut app, "Fold Base run");
    click(&mut app, "Fold Wall run");

    select(&mut app, "Kitchen");
    assert!(shows(&app, "3 cabinets"));
    for cabinet in ["1 Base cabinet", "2 Wall cabinet", "3 Base cabinet"] {
        assert!(shows(&app, cabinet), "the Kitchen lists {cabinet}");
    }

    select(&mut app, "Base run");
    assert!(shows(&app, "2 cabinets"));
    assert!(shows(&app, "1 Base cabinet"));
    assert!(shows(&app, "3 Base cabinet"));
    assert!(!shows(&app, "2 Wall cabinet"));

    select(&mut app, "Wall run");
    assert!(shows(&app, "1 cabinet"));
    assert!(shows(&app, "2 Wall cabinet"));
    assert!(!shows(&app, "1 Base cabinet"));

    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(shows(&app, "Add a cabinet"));
    assert!(!shows(&app, "1 cabinet"));
}

#[test]
fn a_selected_cabinet_shows_its_values_with_an_editable_name() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    select(&mut app, "1 Base cabinet");

    for (label, value) in [
        ("Name", "Base cabinet"),
        ("Type", "base"),
        ("Width", "24\""),
        ("Height", "34 1/2\""),
        ("Depth", "24\""),
        ("Toe height", "4\""),
        ("Toe setback", "3\""),
        ("Top", "stretchers"),
        ("Shelves", "1"),
        ("Off floor", "0\""),
    ] {
        assert!(shows(&app, label), "the cabinet shows {label}");
        assert!(shows(&app, value), "{label} reads {value}");
    }
    assert_eq!(app.query_all_by_role(Role::TextInput).count(), 1);
    assert_eq!(app.query_all_by_label("Name").count(), 2);
}

#[test]
fn editing_a_cabinet_name_saves_and_can_be_undone() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    select(&mut app, "1 Base cabinet");
    app.query_all_by_role(Role::TextInput)
        .next()
        .unwrap()
        .click();
    press(&mut app, Modifiers::COMMAND, Key::A);
    app.query_all_by_role(Role::TextInput)
        .next()
        .unwrap()
        .type_text("Sink base");
    app.run();
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Sink base"));
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert!(shows(&app, "Base cabinet"));
}

#[test]
fn an_arrow_folds_a_node_without_selecting_it() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    select(&mut app, "Wall run");

    click(&mut app, "Fold Base run");
    assert_eq!(
        tree(&app),
        ["Kitchen", "  Base run", "  Wall run", "    2 Wall cabinet"]
    );
    click(&mut app, "Fold Kitchen");
    assert_eq!(tree(&app), ["Kitchen"]);
    click(&mut app, "Unfold Kitchen");
    assert_eq!(
        tree(&app),
        ["Kitchen", "  Base run", "  Wall run", "    2 Wall cabinet"],
        "Base run stays folded"
    );
    click(&mut app, "Unfold Base run");
    assert_eq!(tree(&app)[2], "    1 Base cabinet");
    assert_eq!(selected(&app), ["Wall run"]);
}

#[test]
fn an_undone_node_leaves_no_selection_or_fold_behind() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base cabinet");
    click(&mut app, "Base cabinet");
    select(&mut app, "2 Base cabinet");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(selected(&app), Vec::<String>::new());

    click(&mut app, "Fold Kitchen");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    click(&mut app, "Wall cabinet");
    assert_eq!(tree(&app), ["Kitchen", "  Wall run", "    1 Wall cabinet"]);
}

#[test]
fn each_template_tile_click_adds_one_cabinet_as_one_undo_step() {
    let mut app = app();
    new_job(&mut app);
    assert!(shows(&app, "Pick a template to add a cabinet"));
    for template in cabinet_templates().unwrap() {
        app.get_by_role_and_label(Role::Button, &template.name);
    }

    let two_bases = [
        "Kitchen",
        "  Base run",
        "    1 Base cabinet",
        "    2 Base cabinet",
    ];
    click(&mut app, "Base cabinet");
    click(&mut app, "Base cabinet");
    click(&mut app, "Wall cabinet");
    assert_eq!(
        tree(&app),
        [&two_bases[..], &["  Wall run", "    3 Wall cabinet"]].concat()
    );
    assert!(!shows(&app, "Pick a template to add a cabinet"));

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(tree(&app), two_bases);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(tree(&app), two_bases[..3]);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(tree(&app), two_bases);

    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    assert_eq!(tree(&app), two_bases);
}
