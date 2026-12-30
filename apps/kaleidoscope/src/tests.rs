//! The whole app driven the way a user drives it: widgets are found by label, then clicked or typed into. It runs in memory, with no window and a job database that lives only as long as the test.

use std::path::PathBuf;

use diesel::connection::SimpleConnection;
use diesel::{Connection, SqliteConnection};
use eframe::egui::accesskit::Role;
use eframe::egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use eframe::egui_wgpu::{self, RenderState};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, HarnessBuilder};
use kaleidoscope_commands::Session;
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::cabinet_templates;
use kaleidoscope_model::Job;
use serde_json::json;
use uuid::Uuid;

use crate::store::{Store, TempDb};
use crate::{Kaleidoscope, LOGO_PNG};

fn app() -> Harness<'static, Kaleidoscope> {
    app_at(PathBuf::from(":memory:"))
}

fn app_at(db: PathBuf) -> Harness<'static, Kaleidoscope> {
    build_app(Harness::builder(), db)
}

fn build_app(builder: HarnessBuilder<Kaleidoscope>, db: PathBuf) -> Harness<'static, Kaleidoscope> {
    let logo = eframe::icon_data::from_png_bytes(LOGO_PNG).unwrap();
    let mut app = builder
        .with_size(vec2(1280.0, 800.0))
        .build_eframe(|cc| Kaleidoscope::new(cc, &logo, Some(db)));
    app.run();
    app
}

pub(crate) fn test_render_state() -> Option<RenderState> {
    let setup = egui_kittest::wgpu::default_wgpu_setup();
    let instance = pollster::block_on(setup.new_instance());
    match pollster::block_on(RenderState::create(
        &egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup,
            ..Default::default()
        },
        &instance,
        None,
        egui_wgpu::RendererOptions::PREDICTABLE,
    )) {
        Ok(state) => Some(state),
        Err(egui_wgpu::WgpuError::CustomNativeAdapterSelectionError(message))
            if message == "No adapter found" =>
        {
            eprintln!("Skipping pixel checks: no wgpu adapter");
            None
        }
        Err(error) => panic!("Could not initialize the test renderer: {error}"),
    }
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
    assert!(shows(&app, "Base, 1 door"));
    assert!(!shows(&app, "Vanity"));
    assert!(!shows(&app, "No jobs yet"));
    click(&mut app, "Hardware");
    assert!(shows(&app, "Shelf pin"));
    assert!(!shows(&app, "Base, 1 door"));

    click(&mut app, "Machine");
    assert!(shows(&app, "No machine set up yet"));

    click(&mut app, "Jobs");
    assert!(shows(&app, "No jobs yet"));
    assert!(!shows(&app, "No machine set up yet"));
}

#[test]
fn zoom_shortcuts_leave_the_ui_at_native_display_scale() {
    let mut app = build_app(
        Harness::builder().with_pixels_per_point(1.25),
        PathBuf::from(":memory:"),
    );
    for key in [Key::Plus, Key::Equals, Key::Minus] {
        press(&mut app, Modifiers::COMMAND, key);
        assert_eq!(app.ctx.pixels_per_point(), 1.25);
    }
}

#[test]
fn the_job_name_stays_centered_and_clear_of_the_scrollbar_in_both_themes() {
    use eframe::egui::Theme;
    let mut app = app();
    new_job(&mut app);
    for (label, theme) in [("Light", Theme::Light), ("Dark", Theme::Dark)] {
        app.get_by_label("Theme").click();
        app.run();
        app.get_by_label(label).click();
        app.run();
        assert_eq!(app.ctx.theme(), theme);
        let name = app.get_by_label("Name");
        let text = name.get_by_role(Role::TextRun).rect();
        assert!((text.center().y - name.rect().center().y).abs() <= 1.0);
        assert!(name.rect().right() < app.get_by_role(Role::ScrollBar).rect().left());
    }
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
fn a_failed_save_stays_visible_until_retried_or_explicitly_discarded() {
    let db = TempDb::new();
    let mut app = app_at(db.0.clone());
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "‹ Jobs");

    let mut connection = SqliteConnection::establish(db.0.to_str().unwrap()).unwrap();
    connection
        .batch_execute("UPDATE room SET wall_length = 609600000")
        .unwrap();
    let mut store = Store::open(&db.0).unwrap();
    let summaries = store.jobs().unwrap();
    let id = summaries[0].id;
    let saved = store.job(id).unwrap();
    click(&mut app, "Untitled job");

    let restore_writes = db.refuse_job_saves();
    commit_text_field(&mut app, "Name", "Kitchen to retry");
    assert!(shows(&app, "Changes not saved"));
    click(&mut app, "Retry save");
    assert!(shows(&app, "Changes not saved"));
    restore_writes();
    click(&mut app, "Base, 1 door");
    assert!(shows(
        &app,
        "the cabinet would extend past the right wall end"
    ));
    assert!(shows(&app, "Changes not saved"));
    select(&mut app, "Kitchen");
    assert!(shows(&app, "Changes not saved"));
    click(&mut app, "‹ Jobs");
    assert!(shows(&app, "Leave without saving?"));
    click(&mut app, "Keep editing");
    assert!(!shows(&app, "Leave without saving?"));
    assert!(shows(&app, "Changes not saved"));
    assert_eq!(store.job(id).unwrap(), saved);
    assert_eq!(store.jobs().unwrap(), summaries);

    click(&mut app, "Retry save");
    assert!(!shows(&app, "Changes not saved"));
    let retried = store.job(id).unwrap();
    let retried_summary = store.jobs().unwrap();
    assert_eq!(retried.fields.name, "Kitchen to retry");
    assert_eq!(retried.cabinets, saved.cabinets);

    select(&mut app, "Kitchen"); // Return to the job fields.
    let restore_writes = db.refuse_job_saves();
    type_text_field(&mut app, "Name", "Kitchen to discard");
    app.run();
    click(&mut app, "‹ Jobs"); // Leaving also commits the focused field.
    assert!(shows(&app, "Leave without saving?"));
    restore_writes();
    click(&mut app, "Discard changes");
    click(&mut app, "Kitchen to retry");
    assert!(!shows(&app, "Changes not saved"));
    assert_eq!(text_value(&app, "Name"), "Kitchen to retry");
    assert_eq!(store.job(id).unwrap(), retried);
    assert_eq!(store.jobs().unwrap(), retried_summary);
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

    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    click(&mut app, "Base, 1 door");
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "    3 Base, 1 door",
            "  Wall run",
            "    2 Wall, 2 doors",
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
fn the_front_starts_open_and_opening_selection_edits_and_lists_generated_fronts() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
        ]
    );
    select(&mut app, "Opening 1");
    assert_eq!(selected(&app), ["Opening 1"]);
    assert!(shows(&app, "Kind"));
    assert!(shows(&app, "Height"));
    assert!(shows(&app, "Fronts"));
    assert!(shows(&app, "Door 1 — 23 7/8\" × 30 3/8\""));
    let kind = app.get_by_role_and_label(Role::ComboBox, "Opening Kind");
    assert_eq!(kind.value(), Some("Doors".to_owned()));
    kind.click();
    app.run();
    app.get_by_label("Drawer").click();
    app.run();
    assert!(!shows(&app, "Opening Door count"));
    commit_text_field(&mut app, "Opening Height", "6\"");
    assert!(shows(&app, "Drawer front 1 — 23 7/8\" × 6\""));
}

#[test]
fn selected_later_fixed_opening_uses_its_front_after_a_share_produces_no_front() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    click(&mut app, "Add opening");
    click(&mut app, "Add opening");
    commit_text_field(&mut app, "Opening 3 Height", "30 3/32\"");

    select(&mut app, "Opening 3");
    assert!(shows(&app, "Door 1 — 23 7/8\" × 30 3/32\""));
}

#[test]
fn the_box_starts_folded_and_its_parts_have_a_read_only_inspector() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
        ]
    );

    click(&mut app, "Unfold Box");
    assert_eq!(
        &tree(&app)[6..],
        [
            "        Side",
            "        Bottom",
            "        Front stretcher",
            "        Rear stretcher",
            "        Back",
            "        Toe kick",
            "        Shelf",
            "      Hardware",
        ]
    );
    select(&mut app, "Side");
    assert_eq!(selected(&app), ["Side"]);
    assert!(app.query_by_role_and_label(Role::Label, "Side").is_some());
    for label in [
        "Length: 34 1/2\"",
        "Width: 23 1/4\"",
        "Band: Front",
        "Grain: Along length",
    ] {
        assert!(
            app.query_by_role_and_label(Role::Label, label).is_some(),
            "missing {label}"
        );
    }
    assert!(app.query_all_by_role(Role::TextInput).next().is_none());
}

#[test]
fn hardware_starts_folded_and_an_item_has_a_read_only_inspector() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
        ]
    );

    click(&mut app, "Unfold Hardware");
    assert_eq!(
        &tree(&app)[7..],
        [
            "        Blum Clip Top Blumotion 110°, full overlay",
            "        Blum Clip mounting plate, 0 mm",
            "        5 mm shelf pin",
            "        Hickory Hardware Bar Pulls",
        ]
    );
    select(&mut app, "Blum Clip Top Blumotion 110°, full overlay");
    assert_eq!(
        selected(&app),
        ["Blum Clip Top Blumotion 110°, full overlay"]
    );
    for label in ["Qty: 2", "Spec: Blum Clip mounting plate, 0 mm"] {
        assert!(
            app.query_by_role_and_label(Role::Label, label).is_some(),
            "missing {label}"
        );
    }
    assert!(app.query_all_by_role(Role::TextInput).next().is_none());
}

#[test]
fn undo_that_reorders_hardware_clears_the_item_selection() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Shelves", "0");
    click(&mut app, "Unfold Hardware");
    select(&mut app, "Hickory Hardware Bar Pulls");
    assert_eq!(selected(&app), ["Hickory Hardware Bar Pulls"]);

    press(&mut app, Modifiers::COMMAND, Key::Z);

    assert_eq!(selected(&app), Vec::<String>::new());
    assert!(shows(&app, "Name"), "the inspector returned to the job");
}

#[test]
fn clicking_a_node_selects_only_it_and_esc_returns_to_nothing_selected() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    assert_eq!(selected(&app), Vec::<String>::new());

    for node in ["1 Base, 1 door", "Kitchen", "Wall run", "2 Wall, 2 doors"] {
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
fn clicking_the_selected_node_again_returns_to_cabinet_templates() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");

    for node in ["Kitchen", "Base run", "1 Base, 1 door"] {
        select(&mut app, node);
        assert_eq!(selected(&app), [node]);
        select(&mut app, node);
        assert_eq!(selected(&app), Vec::<String>::new(), "{node} toggles off");
        app.get_by_role_and_label(Role::Button, "Base, 1 door");
    }
}

#[test]
fn the_sidebar_header_offers_a_direct_way_to_add_another_cabinet() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert!(!shows(&app, "Wall, 2 doors"));

    click(&mut app, "+ Add a cabinet");
    assert!(selected(&app).is_empty());
    assert!(!shows(&app, "Vanity"));
    click(&mut app, "Wall, 2 doors");
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
            "  Wall run",
            "    2 Wall, 2 doors"
        ]
    );
}

#[test]
fn the_panels_ribbon_opens_a_read_only_scrollable_table() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    assert!(shows(&app, "Panels · 9 · 1 cabinet"));
    click(&mut app, "Panels · 9 · 1 cabinet");
    assert!(shows(
        &app,
        "All panels 3/4\" plywood. Length runs with the grain."
    ));
    assert!(shows(&app, "Hardware · 9"));
    assert!(shows(&app, "Item"));
    assert!(shows(&app, "Spec"));
    assert!(shows(&app, "5 mm shelf pin"));
    assert!(shows(&app, "5 mm"));
    assert!(shows(&app, "Part"));
    assert!(shows(&app, "Qty"));
    for label in ["Side", "Door", "30 3/8\"", "23 7/8\"", "All 4"] {
        assert!(shows(&app, label), "the panels table shows {label}");
    }
    for label in ["Side, notched", "Side, notch 4\" × 3\"", "Notch (H × D)"] {
        assert!(!shows(&app, label), "the panels table hides {label}");
    }
    assert!(!shows(&app, "Cabinets"));
    assert_eq!(app.query_all_by_role(Role::TextInput).count(), 1);
    assert!(shows(&app, "Copy preview"));
    assert!(shows(&app, "Copy exact panels"));
    click(&mut app, "Panels · 9 · 1 cabinet");
    click(&mut app, "Wall, 2 doors");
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

fn clipboard_after<'a>(app: &'a mut Harness<'_, Kaleidoscope>, button: &str) -> Option<&'a str> {
    app.get_by_role_and_label(Role::Button, button).click();
    app.step();
    app.output()
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            eframe::egui::OutputCommand::CopyText(text) => Some(text.as_str()),
            _ => None,
        })
}

fn toggle_panels(app: &mut Harness<'_, Kaleidoscope>) {
    let label = panels_label(app);
    click(app, &label);
}

fn assert_exact_disabled(app: &mut Harness<'_, Kaleidoscope>) {
    assert!(
        app.get_by_role_and_label(Role::Button, "Copy exact panels")
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(clipboard_after(app, "Copy exact panels"), None);
}

#[test]
fn exact_copy_is_disabled_for_an_empty_job() {
    let mut app = app();
    new_job(&mut app);
    toggle_panels(&mut app);
    assert_exact_disabled(&mut app);
}

#[test]
fn exact_copy_preserves_fractional_panel_sizes_after_reopening() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    select(&mut app, "Kitchen");
    commit_text_field(&mut app, "Toe setback", "3 1/64\"");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Toe setback", "3\"");
    commit_text_field(&mut app, "Width", "23 1/64\"");
    select(&mut app, "Kitchen");
    toggle_panels(&mut app);
    let text = clipboard_after(&mut app, "Copy exact panels")
        .unwrap()
        .to_owned();
    assert_eq!(text.lines().count(), 17);
    assert!(text.contains("Side\t2\t876.3\t590.55\tPlywood\t19.05\tFront\t101.6\t76.2\t1\n"));
    assert!(text.contains("Side\t2\t876.3\t590.55\tPlywood\t19.05\tFront\t101.6\t76.596875\t2\n"));
    assert!(text.contains("Back\t1\t774.7\t584.596875\tPlywood\t19.05\t—\t\t\t1\n"));
    toggle_panels(&mut app);
    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    toggle_panels(&mut app);
    assert_eq!(
        clipboard_after(&mut app, "Copy exact panels"),
        Some(text.as_str())
    );
}

#[test]
fn a_hardware_warning_appears_once_and_does_not_block_exact_panels() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 3 drawers");
    select(&mut app, "1 Base, 3 drawers");
    commit_text_field(&mut app, "Depth", "10\"");
    toggle_panels(&mut app);
    let warning = "Cabinet 1: No Library slide fits this cabinet's drawers; slides, locking devices and boxes are omitted";
    assert_eq!(app.query_all_by_label(warning).count(), 1);
    assert!(!shows(&app, "Exact copy blocked:"));
    let text = clipboard_after(&mut app, "Copy exact panels").unwrap();
    assert!(text.contains("Side\t2\t876.3\t234.95\t"));
}

#[test]
fn exact_copy_blocks_only_selections_with_an_invalid_opening_and_recovers() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Opening 1 Height", "40\"");
    select(&mut app, "Kitchen");
    toggle_panels(&mut app);
    let reason = "Cabinet 1: The opening stack does not fit on the cabinet face";
    assert_eq!(app.query_all_by_label(reason).count(), 1);
    assert!(shows(&app, "Exact copy blocked:"));
    assert_exact_disabled(&mut app);
    assert!(
        clipboard_after(&mut app, "Copy preview")
            .unwrap()
            .starts_with("Part\tQty")
    );
    toggle_panels(&mut app);
    select(&mut app, "Wall run");
    toggle_panels(&mut app);
    let valid = clipboard_after(&mut app, "Copy exact panels").unwrap();
    assert!(valid.contains("Side\t2\t"));
    assert!(valid.lines().skip(1).all(|row| row.ends_with("\t2")));
    toggle_panels(&mut app);
    select(&mut app, "⚠ 1 Base, 1 door");
    commit_text_field(&mut app, "Opening 1 Height", "30 3/8\"");
    select(&mut app, "Kitchen");
    toggle_panels(&mut app);
    let corrected = clipboard_after(&mut app, "Copy exact panels").unwrap();
    assert!(corrected.contains("Door\t1\t771.525\t606.425\tPlywood\t19.05\tAll 4\t\t\t1\n"));
    assert!(corrected.contains("\t2\n"));
}

#[test]
fn a_saved_stopped_joint_blocks_exact_copy_but_leaves_a_labeled_preview() {
    let db = TempDb::new();
    let mut app = app_at(db.0.clone());
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    drop(app);

    let mut store = Store::open(&db.0).unwrap();
    let id = store.jobs().unwrap()[0].id;
    let mut session = Session::open(
        store.job(id).unwrap().document().unwrap(),
        Box::new(|| EntityId::from_uuid(Uuid::now_v7())),
    );
    session
        .execute(
            "room.set_joint",
            json!({"connection": "bottom", "joint": "stopped"}),
        )
        .unwrap();
    store
        .save_job(&Job::read(session.document()).unwrap(), 1_000)
        .unwrap();
    drop(store);

    let mut app = app_at(db.0.clone());
    click(&mut app, "Untitled job");
    toggle_panels(&mut app);
    assert!(shows(
        &app,
        "Cabinet 1: Bottom uses a stopped joint; its geometry is not implemented and the preview shows a butt joint"
    ));
    assert_exact_disabled(&mut app);
    assert!(
        clipboard_after(&mut app, "Copy preview")
            .unwrap()
            .contains("Bottom\t1\t22 1/2\"")
    );
}

#[test]
fn copy_sends_the_displayed_panels_then_hardware_as_tsv() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Panels · 9 · 1 cabinet");
    let copied = clipboard_after(&mut app, "Copy preview");
    assert_eq!(
        copied,
        Some(
            "Part\tQty\tLength\tWidth\tBand\nSide\t2\t34 1/2\"\t23 1/4\"\tFront\nBottom\t1\t22 1/2\"\t23 1/4\"\tFront\nFront stretcher\t1\t22 1/2\"\t4\"\tFront\nRear stretcher\t1\t22 1/2\"\t4\"\t—\nBack\t1\t30 1/2\"\t24\"\t—\nToe kick\t1\t22 1/2\"\t4\"\t—\nShelf\t1\t22 7/16\"\t22 3/4\"\tFront\nDoor\t1\t30 3/8\"\t23 7/8\"\tAll 4\nItem\tQty\tSpec\nBlum Clip Top Blumotion 110°, full overlay\t2\tBlum Clip mounting plate, 0 mm\nBlum Clip mounting plate, 0 mm\t2\tBlum Clip mounting plate, 0 mm\n5 mm shelf pin\t4\t5 mm\nHickory Hardware Bar Pulls\t1\t128 mm"
        )
    );
}

#[test]
fn copied_panels_include_the_visible_cabinet_column_for_multiple_cabinets() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    click(&mut app, "Panels · 18 · 2 cabinets");
    let copied = clipboard_after(&mut app, "Copy preview").unwrap();
    assert!(copied.starts_with("Part\tQty\tLength\tWidth\tBand\tCabinets\n"));
    assert!(copied.contains("Side\t4\t34 1/2\"\t23 1/4\"\tFront\t1, 2"));
}

#[test]
fn an_oversized_door_warns_in_the_tree_ribbon_and_panels_table() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Width", "30\"");

    assert_eq!(selected(&app), ["⚠ 1 Base, 1 door"]);
    click(&mut app, "Panels · 9 · 1 warning · 1 Base, 1 door");
    assert!(shows(&app, "Cabinet 1: A door is wider than 24 inches"));
    assert!(shows(&app, "29 7/8\""));

    click(&mut app, "Panels · 9 · 1 warning · 1 Base, 1 door");
    click(&mut app, "+ Add a cabinet");
    click(&mut app, "Wall, 2 doors");
    assert_eq!(panels_label(&app), "Panels · 18 · 1 warning · 2 cabinets");
    select(&mut app, "Wall run");
    assert_eq!(panels_label(&app), "Panels · 9 · 1 cabinet");
    click(&mut app, "Panels · 9 · 1 cabinet");
    assert!(!shows(&app, "Cabinet 1: A door is wider than 24 inches"));
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    ⚠ 1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
            "  Wall run",
            "    2 Wall, 2 doors"
        ]
    );

    click(&mut app, "Panels · 9 · 1 cabinet");
    select(&mut app, "⚠ 1 Base, 1 door");
    commit_text_field(&mut app, "Width", "18\"");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(panels_label(&app), "Panels · 9 · 1 Base, 1 door");
    assert!(!shows(&app, "Cabinet 1: A door is wider than 24 inches"));
}

#[test]
fn an_impossible_shelf_stack_warns_only_in_scope_and_clears_when_fixed() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Height", "18\"");
    commit_text_field(&mut app, "Shelves", "20");

    let warning = "Cabinet 1: The shelf stack does not fit inside the cabinet; shelves are omitted";
    let ribbon = "Panels · 8 · 1 warning · 1 Base, 1 door";
    assert_eq!(selected(&app), ["⚠ 1 Base, 1 door"]);
    assert_eq!(panels_label(&app), ribbon);
    assert!(shows(&app, "Hardware · 5"));
    click(&mut app, ribbon);
    assert!(shows(&app, warning));
    assert!(!shows(&app, "5 mm shelf pin"));
    click(&mut app, ribbon);

    click(&mut app, "+ Add a cabinet");
    click(&mut app, "Wall, 2 doors");
    assert_eq!(panels_label(&app), "Panels · 17 · 1 warning · 2 cabinets");
    select(&mut app, "Wall run");
    assert_eq!(panels_label(&app), "Panels · 9 · 1 cabinet");
    click(&mut app, "Panels · 9 · 1 cabinet");
    assert!(!shows(&app, warning));
    click(&mut app, "Panels · 9 · 1 cabinet");

    select(&mut app, "⚠ 1 Base, 1 door");
    commit_text_field(&mut app, "Shelves", "1");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(panels_label(&app), "Panels · 9 · 1 Base, 1 door");
    assert!(shows(&app, "Hardware · 9"));
    click(&mut app, "Panels · 9 · 1 Base, 1 door");
    assert!(!shows(&app, warning));
    assert!(shows(&app, "5 mm shelf pin"));
}

#[test]
fn the_hardware_total_and_table_follow_the_cabinet_selection() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    assert!(shows(&app, "Hardware · 18"));

    select(&mut app, "1 Base, 1 door");
    assert!(shows(&app, "Hardware · 9"));
    let ribbon = panels_label(&app);
    click(&mut app, &ribbon);
    assert!(!shows(&app, "Cabinets"));
    assert!(shows(&app, "5 mm shelf pin"));

    select(&mut app, "Base run");
    assert!(shows(&app, "Hardware · 18"));
    assert!(shows(&app, "Cabinets"));
    assert!(shows(&app, "1, 2"));
}

#[test]
fn the_panels_ribbon_counts_the_selection_and_steps_in_creation_order() {
    let mut app = app();
    new_job(&mut app);
    assert_eq!(panels_label(&app), "Panels · 0 · 0 cabinets");
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    click(&mut app, "Base, 1 door");
    let whole_job = "Panels · 27 · 3 cabinets";
    assert_eq!(panels_label(&app), whole_job);
    select(&mut app, "Kitchen");
    assert_eq!(panels_label(&app), whole_job);
    select(&mut app, "Base run");
    let base_run = "Panels · 18 · 2 cabinets";
    assert_eq!(panels_label(&app), base_run);
    click(&mut app, base_run);
    assert!(
        shows(&app, "1, 3"),
        "panel rows keep the original cabinet numbers"
    );
    assert!(!shows(&app, "Top"), "the wall cabinet is excluded");

    click(&mut app, "Fold Base run");
    click(&mut app, "Next cabinet ›");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(panels_label(&app), "Panels · 9 · 1 Base, 1 door");
    assert!(shows(&app, "Door"), "the table stays open");
    assert!(
        !shows(&app, "Cabinets"),
        "one cabinet needs no cabinet column"
    );
    click(&mut app, "‹ Previous cabinet");
    assert_eq!(
        selected(&app),
        ["1 Base, 1 door"],
        "no wrapping at first cabinet"
    );

    click(&mut app, "Next cabinet ›");
    assert_eq!(selected(&app), ["2 Wall, 2 doors"]);
    assert_eq!(panels_label(&app), "Panels · 9 · 2 Wall, 2 doors");
    assert!(shows(&app, "Top"), "the open table follows the new cabinet");
    assert!(
        !shows(&app, "Front stretcher"),
        "the previous cabinet's parts are excluded"
    );
    click(&mut app, "Next cabinet ›");
    click(&mut app, "Next cabinet ›");
    assert_eq!(
        selected(&app),
        ["3 Base, 1 door"],
        "no wrapping at last cabinet"
    );
    click(&mut app, "‹ Previous cabinet");
    assert_eq!(selected(&app), ["2 Wall, 2 doors"]);
}

#[test]
fn the_inspector_lists_the_cabinets_of_the_kitchen_and_of_a_run() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    click(&mut app, "Base, 1 door");
    click(&mut app, "Fold Base run");
    click(&mut app, "Fold Wall run");

    select(&mut app, "Kitchen");
    assert!(shows(&app, "3 cabinets"));
    for cabinet in ["1 Base, 1 door", "2 Wall, 2 doors", "3 Base, 1 door"] {
        assert!(shows(&app, cabinet), "the Kitchen lists {cabinet}");
    }

    select(&mut app, "Base run");
    assert!(shows(&app, "2 cabinets"));
    assert!(shows(&app, "1 Base, 1 door"));
    assert!(shows(&app, "3 Base, 1 door"));
    assert!(!shows(&app, "2 Wall, 2 doors"));

    select(&mut app, "Wall run");
    assert!(shows(&app, "1 cabinet"));
    assert!(shows(&app, "2 Wall, 2 doors"));
    assert!(!shows(&app, "1 Base, 1 door"));

    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(shows(&app, "Add a cabinet"));
    assert!(!shows(&app, "1 cabinet"));
}

#[test]
fn a_selected_cabinet_shows_its_values_with_editable_name_and_lengths() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    for (label, value) in [
        ("Name", "Base, 1 door"),
        ("Width", "24"),
        ("Height", "34 1/2"),
        ("Depth", "24"),
        ("Toe height", "4"),
        ("Toe setback", "3"),
        ("Off floor", "0"),
        ("Shelves", "1"),
    ] {
        assert!(shows(&app, label), "the cabinet shows {label}");
        assert_eq!(
            app.get_by_role_and_label(Role::TextInput, label)
                .value()
                .as_deref(),
            Some(value),
            "{label} reads {value}"
        );
    }
    assert_eq!(choice_value(&app, "Type"), "base");
    assert_eq!(choice_value(&app, "Top"), "Stretchers");
    assert!(shows(&app, "Dimensions"));
    assert!(shows(&app, "in"));
    assert!(!shows(&app, "Choices"));
}

#[test]
fn kitchen_bulk_toe_edits_reach_only_eligible_cabinets_and_undo_together() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    click(&mut app, "Base, 1 door");
    select(&mut app, "Kitchen");

    assert!(shows(&app, "2 cabinets"));
    assert!(shows(&app, "1 cabinet"));
    commit_text_field(&mut app, "Toe height", "5");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(text_value(&app, "Toe height"), "5");
    commit_text_field(&mut app, "Toe height", "6");
    assert_eq!(text_value(&app, "Toe height"), "6");
    select(&mut app, "Kitchen");
    assert!(shows(&app, "Mixed"));
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Toe height"), "5");
    select(&mut app, "2 Wall, 2 doors");
    assert!(!shows(&app, "Toe height"));
    select(&mut app, "Kitchen");
    focus_text_field(&mut app, "Toe setback");
    press(&mut app, Modifiers::COMMAND, Key::A);
    app.get_by_role_and_label(Role::TextInput, "Toe setback")
        .type_text("0");
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Toe setback must be above zero"));

    press(&mut app, Modifiers::COMMAND, Key::Z);
    select(&mut app, "1 Base, 1 door");
    assert_eq!(text_value(&app, "Toe height"), "4");
    select(&mut app, "3 Base, 1 door");
    assert_eq!(text_value(&app, "Toe height"), "4");
}

#[test]
fn kitchen_bulk_top_drawer_height_edits_only_fixed_top_drawers_and_undoes_together() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");

    for (cabinet, height) in [("1 Base, 1 door", "6"), ("2 Base, 1 door", "8")] {
        select(&mut app, cabinet);
        select(&mut app, "Opening 1");
        app.get_by_role_and_label(Role::ComboBox, "Opening Kind")
            .click();
        app.run();
        app.get_by_label("Drawer").click();
        app.run();
        commit_text_field(&mut app, "Opening Height", height);
    }

    select(&mut app, "Kitchen");
    assert!(shows(&app, "Top drawer height"));
    assert!(shows(&app, "2 cabinets"));
    assert!(shows(&app, "Mixed"));
    commit_text_field(&mut app, "Top drawer height", "9");
    select(&mut app, "1 Base, 1 door");
    select(&mut app, "Opening 1");
    assert_eq!(text_value(&app, "Opening Height"), "9");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Opening Height"), "6");
    select(&mut app, "Base run");
    assert!(shows(&app, "2 cabinets"));
    commit_text_field(&mut app, "Top drawer height", "10");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    select(&mut app, "1 Base, 1 door");
    select(&mut app, "Opening 1");
    assert_eq!(text_value(&app, "Opening Height"), "6");
    select(&mut app, "3 Wall, 2 doors");
    select(&mut app, "Opening 1");
    assert!(!shows(&app, "Top drawer height"));
}

#[test]
fn off_floor_keeps_the_last_fitting_height_when_the_kitchen_reopens() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    select(&mut app, "2 Wall, 2 doors");
    commit_text_field(&mut app, "Off floor", "54 1/16");
    assert_eq!(text_value(&app, "Off floor"), "54 1/16");

    commit_text_field(&mut app, "Off floor", "34");
    assert!(shows(&app, "the cabinet would overlap Base, 1 door"));
    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    select(&mut app, "2 Wall, 2 doors");
    assert_eq!(text_value(&app, "Off floor"), "54 1/16");
}

#[test]
fn a_rejected_height_can_be_retried_without_retyping_after_clearing_the_overlap() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    select(&mut app, "2 Wall, 2 doors");
    commit_text_field(&mut app, "Off floor", "34");
    assert!(shows(&app, "the cabinet would overlap Base, 1 door"));
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Height", "33");
    select(&mut app, "2 Wall, 2 doors");
    assert_eq!(text_value(&app, "Off floor"), "34");
    focus_text_field(&mut app, "Off floor");
    press(&mut app, Modifiers::NONE, Key::Enter);
    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    select(&mut app, "2 Wall, 2 doors");
    assert_eq!(text_value(&app, "Off floor"), "34");
}

#[test]
fn run_bulk_edits_follow_the_cabinets_current_off_floor_value() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 2 doors");
    click(&mut app, "Wall, 2 doors");
    click(&mut app, "Base, 1 door");
    select(&mut app, "3 Base, 1 door");
    commit_text_field(&mut app, "Off floor", "5");

    select(&mut app, "Base run");
    assert!(!shows(&app, "Off floor"));
    commit_text_field(&mut app, "Toe height", "6");
    select(&mut app, "3 Base, 1 door");
    assert_eq!(text_value(&app, "Toe height"), "4");
    select(&mut app, "1 Base, 2 doors");
    assert_eq!(text_value(&app, "Toe height"), "6");

    select(&mut app, "Wall run");
    assert!(shows(&app, "Mixed"));
    commit_text_field(&mut app, "Off floor", "60");
    assert_eq!(text_value(&app, "Off floor"), "60");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    select(&mut app, "3 Base, 1 door");
    assert_eq!(text_value(&app, "Off floor"), "5");
    select(&mut app, "2 Wall, 2 doors");
    assert_eq!(text_value(&app, "Off floor"), "54");
}

#[test]
fn editing_a_cabinet_name_saves_and_can_be_undone() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    app.get_by_role_and_label(Role::TextInput, "Name").click();
    press(&mut app, Modifiers::COMMAND, Key::A);
    app.get_by_role_and_label(Role::TextInput, "Name")
        .type_text("Sink base");
    app.run();
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert_eq!(selected(&app), ["1 Sink base"]);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
}

#[test]
fn the_type_dropdown_changes_the_value_and_saves_it() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    pick_choice(&mut app, "Type", "wall");
    assert_eq!(choice_value(&app, "Type"), "wall");

    click(&mut app, "‹ Jobs");
    click(&mut app, "Untitled job");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(choice_value(&app, "Type"), "wall");
}

#[test]
fn a_custom_cabinet_type_survives_reopening_the_job() {
    let mut app = app();
    click(&mut app, "New job");
    app.get_by_label("Name").type_text("Custom types");
    press(&mut app, Modifiers::NONE, Key::Enter);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    pick_choice(&mut app, "Type", "Custom…");
    assert!(
        app.get_by_role_and_label(Role::TextInput, "Type")
            .is_focused()
    );
    commit_text_field(&mut app, "Type", "custom");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(choice_value(&app, "Type"), "base");
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(choice_value(&app, "Type"), "custom");

    pick_choice(&mut app, "Type", "Custom…");
    type_text_field(&mut app, "Type", "sink base");
    app.run();
    select(&mut app, "Kitchen");

    click(&mut app, "‹ Jobs");
    click(&mut app, "Custom types");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(choice_value(&app, "Type"), "sink base");
}

fn choice_value(app: &Harness<'_, Kaleidoscope>, label: &str) -> String {
    app.get_by_role_and_label(Role::ComboBox, label)
        .value()
        .unwrap_or_default()
}

fn pick_choice(app: &mut Harness<'_, Kaleidoscope>, label: &str, value: &str) {
    app.get_by_role_and_label(Role::ComboBox, label).click();
    app.run();
    app.get_by_label(value).click();
    app.run();
}

/// A text field, ready to be typed into: focused, then its text selected.
fn focus_text_field(app: &mut Harness<'_, Kaleidoscope>, label: &str) {
    app.get_by_role_and_label(Role::TextInput, label)
        .scroll_to_me();
    app.run();
    app.get_by_role_and_label(Role::TextInput, label).click();
    app.run();
    press(app, Modifiers::COMMAND, Key::A);
}

/// Types `text` into a field and commits it with Enter.
fn commit_text_field(app: &mut Harness<'_, Kaleidoscope>, label: &str, text: &str) {
    type_text_field(app, label, text);
    press(app, Modifiers::NONE, Key::Enter);
}

/// Types `text` into a field and leaves it as it is, with no Enter.
fn type_text_field(app: &mut Harness<'_, Kaleidoscope>, label: &str, text: &str) {
    focus_text_field(app, label);
    app.get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
}

fn text_value(app: &Harness<'_, Kaleidoscope>, label: &str) -> String {
    app.get_by_role_and_label(Role::TextInput, label)
        .value()
        .unwrap_or_default()
}

#[test]
fn mixed_shelf_stock_stays_separate_in_both_clipboard_outputs_after_reopen() {
    let db = TempDb::new();
    let mut store = Store::open(&db.0).unwrap();
    let id = Uuid::from_u128(1);
    store.create_job(id, "Mixed stock", 1_000).unwrap();
    let mut ids = (10..).map(EntityId::from_u128);
    let mut session = Session::open(
        store.job(id).unwrap().document().unwrap(),
        Box::new(move || ids.next().unwrap()),
    );
    let template = cabinet_templates()
        .unwrap()
        .iter()
        .find(|t| t.name == "Base, 1 door")
        .unwrap();
    let add = |s: &mut Session| {
        s.execute("cabinet.create", json!({"template": template.id}))
            .unwrap()
    };
    add(&mut session);
    let second = add(&mut session);
    session
        .execute(
            "cabinet.set",
            json!({"id": second["id"], "key": "stock.shelf", "value": {"length": 18_000_000}}),
        )
        .unwrap();
    store
        .save_job(&Job::read(session.document()).unwrap(), 2_000)
        .unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, "Mixed stock");
    click(&mut app, "Panels · 18 · 2 cabinets");
    assert!(shows(&app, "Thickness (mm)"));
    assert!(!shows(
        &app,
        "All panels 3/4\" plywood. Length runs with the grain."
    ));
    for (action, expected) in [
        (
            "Copy preview",
            [
                "Shelf\t1\t22 7/16\"\t22 3/4\"\tFront\t18\t2",
                "Shelf\t1\t22 7/16\"\t22 3/4\"\tFront\t19.05\t1",
            ],
        ),
        (
            "Copy exact panels",
            [
                "Shelf\t1\t569.9125\t577.85\tPlywood\t18\tFront\t\t\t2",
                "Shelf\t1\t569.9125\t577.85\tPlywood\t19.05\tFront\t\t\t1",
            ],
        ),
    ] {
        let text = clipboard_after(&mut app, action).unwrap();
        assert_eq!(
            text.lines()
                .filter(|row| row.starts_with("Shelf\t"))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

const LEFT_EDGE: &str = "From left wall end (in)";
const PLACEMENT_KITCHEN: &str = "Placement Kitchen";
const MOVING_CABINET: &str = "3 Wall, 1 door";

fn placement_kitchen() -> (TempDb, Job, EntityId) {
    let db = TempDb::new();
    let mut store = Store::open(&db.0).unwrap();
    let id = Uuid::from_u128(1);
    store.create_job(id, PLACEMENT_KITCHEN, 1_000).unwrap();
    let mut ids = (10..).map(EntityId::from_u128);
    let mut kitchen = Session::open(
        store.job(id).unwrap().document().unwrap(),
        Box::new(move || ids.next().unwrap()),
    );
    let catalog = cabinet_templates().unwrap();
    let [_, _, moving] = ["Base, 1 door", "Tall pantry", "Wall, 1 door"].map(|name| {
        let template = catalog.iter().find(|t| t.name == name).unwrap();
        let added = kitchen
            .execute("cabinet.create", json!({"template": template.id}))
            .unwrap();
        serde_json::from_value::<EntityId>(added["id"].clone()).unwrap()
    });
    let mut job = Job::read(kitchen.document()).unwrap();
    // Make an accidental reset of Y or Z, or interpreting a signed X as a delta, observable.
    let origin = &mut job.cabinets.get_mut(&moving).unwrap().spec.position;
    origin.x = Length::from_nm(152_400_000);
    origin.z = Length::from_nm(396_875);
    store.save_job(&job, 2_000).unwrap();
    (db, job, moving)
}

fn move_handle(app: &Harness<'_, Kaleidoscope>) -> Pos2 {
    app.get_by_role_and_label(Role::Button, "↔ Move")
        .rect()
        .center()
}

fn drag_pointer(app: &mut Harness<'_, Kaleidoscope>, pos: Pos2, pressed: Option<bool>) {
    app.event(Event::PointerMoved(pos));
    if let Some(pressed) = pressed {
        app.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    app.run();
}

#[test]
fn move_handle_crosses_a_blocker_and_commits_only_the_final_snapped_position() {
    let (db, mut before, moving) = placement_kitchen();
    let id = before.id.uuid();
    let mut store = Store::open(&db.0).unwrap();
    before.cabinets.get_mut(&moving).unwrap().spec.position.x = Length::from_nm(153_987_500);
    store.save_job(&before, 3_000).unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    let start = move_handle(&app);
    let blocked = start + vec2(135.0, 0.0);
    let past = start + vec2(300.0, 0.0);

    drag_pointer(&mut app, start, Some(true));
    drag_pointer(&mut app, blocked, None);
    assert!(shows(&app, "Blocked by: Tall pantry"));
    assert_eq!(store.job(id).unwrap(), before, "preview does not write");
    drag_pointer(&mut app, past, None);
    assert!(!shows(&app, "Blocked by: Tall pantry"));
    assert_eq!(store.job(id).unwrap(), before, "crossing does not write");
    let readout = |app: &Harness<'_, Kaleidoscope>, text: &str| {
        let number = app.get_by_role_and_label(Role::Label, text);
        (
            number.get_by_role(Role::TextRun).rect().min,
            number.rect(),
            app.get_by_label("Proposed position").rect(),
        )
    };
    let whole = readout(&app, "77″");
    drag_pointer(&mut app, past + vec2(3.0, 0.0), None);
    assert_eq!(readout(&app, "77 1/2″"), whole);
    drag_pointer(&mut app, past + vec2(1.0, 0.0), Some(false));
    let actual = store.job(id).unwrap();
    let new_x = actual.cabinets[&moving].spec.position.x;
    assert_eq!(
        new_x,
        Length::from_nm(1_962_150_000),
        "release snaps from the left wall end, even when the last preview was different"
    );
    let mut after = before.clone();
    after.cabinets.get_mut(&moving).unwrap().spec.position.x = new_x;
    assert_eq!(actual, after, "only X moves");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(store.job(id).unwrap(), before, "one undo restores the job");
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(store.job(id).unwrap(), after);
    assert_eq!(selected(&app), [MOVING_CABINET]);
}

#[test]
fn blocked_and_cancelled_handle_drags_keep_the_camera_and_cabinet_in_place() {
    let (db, before, _) = placement_kitchen();
    let id = before.id.uuid();
    let mut store = Store::open(&db.0).unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    let start = move_handle(&app);
    let blocked = start + vec2(135.0, 0.0);
    drag_pointer(&mut app, start, Some(true));
    drag_pointer(&mut app, blocked, None);
    assert!(shows(&app, "Blocked by: Tall pantry"));
    drag_pointer(&mut app, blocked, Some(false));
    assert!(!shows(&app, "Proposed position"));
    assert_eq!(store.job(id).unwrap(), before);
    assert_eq!(move_handle(&app), start, "the handle drag did not orbit");

    let past = start + vec2(300.0, 0.0);
    drag_pointer(&mut app, start, Some(true));
    drag_pointer(&mut app, past, None);
    assert!(shows(&app, "Proposed position"));
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(!shows(&app, "Proposed position"));
    drag_pointer(&mut app, past - vec2(16.0, 0.0), Some(false));
    assert_eq!(store.job(id).unwrap(), before);
    assert_eq!(selected(&app), [MOVING_CABINET]);
    assert_eq!(move_handle(&app), start);

    let outside = app.get_by_label("3D view").rect().left_top() + vec2(100.0, 80.0);
    drag_pointer(&mut app, outside, Some(true));
    drag_pointer(&mut app, outside + vec2(50.0, 0.0), None);
    drag_pointer(&mut app, outside + vec2(50.0, 0.0), Some(false));
    assert!(!shows(&app, "Proposed position"));
    assert_ne!(
        move_handle(&app),
        start,
        "drag outside the handle still orbits"
    );
    assert_eq!(store.job(id).unwrap(), before);
}

#[test]
fn move_handle_preserves_camera_gestures() {
    let (db, before, _) = placement_kitchen();
    let mut store = Store::open(&db.0).unwrap();
    let mut app = build_app(
        Harness::builder()
            .with_max_steps(12)
            .with_pixels_per_point(1.25),
        db.0.clone(),
    );
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);

    let start = move_handle(&app);
    drag_pointer(&mut app, start, None);
    app.event(Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Line,
        source: eframe::egui::MouseWheelSource::Wheel,
        phase: eframe::egui::TouchPhase::Move,
        delta: vec2(0.0, 1.0),
        modifiers: Modifiers::NONE,
    });
    app.run();
    assert_ne!(move_handle(&app), start, "wheel over the handle zooms");
    assert_eq!(app.ctx.pixels_per_point(), 1.25);

    let start = move_handle(&app);
    drag_pointer(&mut app, start, None);
    app.event(Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        source: eframe::egui::MouseWheelSource::Trackpad,
        phase: eframe::egui::TouchPhase::Move,
        delta: vec2(50.0, 0.0),
        modifiers: Modifiers::NONE,
    });
    app.run();
    assert!(move_handle(&app).x > start.x, "trackpad scroll pans");

    for (button, modifiers) in [
        (PointerButton::Secondary, Modifiers::NONE),
        (PointerButton::Middle, Modifiers::NONE),
        (PointerButton::Primary, Modifiers::SHIFT),
    ] {
        click(&mut app, "Reset view");
        let start = move_handle(&app);
        let end = start + vec2(50.0, 0.0);
        let button_event = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        };
        app.event(Event::PointerMoved(start));
        app.event_modifiers(button_event(start, true), modifiers);
        app.run();
        app.event_modifiers(Event::PointerMoved(end), modifiers);
        app.run();
        assert!(!shows(&app, "Proposed position"));
        app.event_modifiers(button_event(end, false), modifiers);
        app.run();
        let moved = move_handle(&app) - start;
        assert!(
            moved.x > 0.0 && moved.y.abs() < 0.01,
            "{button:?} with {modifiers:?} pans horizontally, got {moved:?}"
        );
    }
    assert_eq!(store.job(before.id.uuid()).unwrap(), before);
}

#[test]
fn move_handle_reports_a_blocker_at_release_not_the_last_preview() {
    let (db, before, _) = placement_kitchen();
    let mut store = Store::open(&db.0).unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    let start = move_handle(&app);
    let past = start + vec2(300.0, 0.0);
    let rejected = "Move blocked: the cabinet would overlap Tall pantry";

    drag_pointer(&mut app, start, Some(true));
    drag_pointer(&mut app, past, None);
    assert!(shows(&app, "Proposed position"));
    assert!(!shows(&app, "Blocked by: Tall pantry"));
    drag_pointer(&mut app, start + vec2(135.0, 0.0), Some(false));
    assert!(shows(&app, rejected));
    assert!(!shows(&app, "Proposed position"));
    assert_eq!(store.job(before.id.uuid()).unwrap(), before);
    assert_eq!(selected(&app), [MOVING_CABINET]);

    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(!shows(&app, rejected));
    assert_eq!(selected(&app), [MOVING_CABINET]);
}

#[test]
fn exact_entry_previews_then_places_only_the_selected_cabinet_in_one_undo_step() {
    let (db, before, moving) = placement_kitchen();
    let id = before.id.uuid();
    let mut store = Store::open(&db.0).unwrap();
    let summaries = store.jobs().unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);

    type_text_field(&mut app, LEFT_EDGE, "108 1/16″");
    app.run();
    assert!(shows(&app, "Proposed position"));
    app.get_by_role_and_label(Role::Label, "108 1/16″");
    assert_eq!(store.job(id).unwrap(), before, "typing does not write");
    assert_eq!(store.jobs().unwrap(), summaries);

    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(!shows(&app, "Proposed position"));
    assert_eq!(selected(&app), [MOVING_CABINET]);
    assert_eq!(text_value(&app, LEFT_EDGE), "108 1/16″");
    let mut after = before.clone();
    after.cabinets.get_mut(&moving).unwrap().spec.position.x = Length::from_nm(2_744_787_500);
    assert_eq!(store.job(id).unwrap(), after);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        store.job(id).unwrap(),
        before,
        "one undo restores the whole job"
    );
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(store.job(id).unwrap(), after);

    click(&mut app, "‹ Jobs");
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    assert_eq!(text_value(&app, LEFT_EDGE), "108 1/16″");
}

#[test]
fn a_loaded_off_grid_position_can_move_to_the_rounded_value() {
    let (db, mut before, moving) = placement_kitchen();
    let id = before.id.uuid();
    let mut store = Store::open(&db.0).unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    type_text_field(&mut app, LEFT_EDGE, "108 1/64″");
    app.run();
    app.get_by_role_and_label(Role::Label, "108 1/64″");
    click(&mut app, "Place");
    let exact = Length::from_nm(2_743_596_875);
    before.cabinets.get_mut(&moving).unwrap().spec.position.x = exact;
    assert_eq!(store.job(id).unwrap(), before);
    let summaries = store.jobs().unwrap();

    click(&mut app, "‹ Jobs");
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    let loaded_text = text_value(&app, LEFT_EDGE);
    type_text_field(&mut app, LEFT_EDGE, "108.015625″");
    app.run();
    assert!(
        !shows(&app, "Proposed position"),
        "same coordinate, different text"
    );

    type_text_field(&mut app, LEFT_EDGE, "108″");
    app.run();
    assert!(
        shows(&app, "Proposed position"),
        "108″ is a different destination"
    );
    app.get_by_role_and_label(Role::Label, "108″");
    assert_eq!(store.job(id).unwrap(), before);
    assert_eq!(store.jobs().unwrap(), summaries);
    assert_eq!(loaded_text, "108 1/64″");
    assert_eq!(Length::parse_coordinate(&loaded_text), Ok(exact));

    press(&mut app, Modifiers::NONE, Key::Enter);
    let mut after = before.clone();
    after.cabinets.get_mut(&moving).unwrap().spec.position.x = Length::from_nm(2_743_200_000);
    assert_eq!(store.job(id).unwrap(), after);
    assert_eq!(text_value(&app, LEFT_EDGE), "108″");
    assert!(!shows(&app, "Proposed position"));

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(store.job(id).unwrap(), before);
    assert_eq!(text_value(&app, LEFT_EDGE), loaded_text);
}

#[test]
fn exact_placement_can_retry_a_failed_save_without_another_undo_step() {
    let (db, before, moving) = placement_kitchen();
    let id = before.id.uuid();
    let mut store = Store::open(&db.0).unwrap();
    let summaries = store.jobs().unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);

    let restore_writes = db.refuse_job_saves();
    type_text_field(&mut app, LEFT_EDGE, "108 1/64″");
    app.run();
    click(&mut app, "Place");
    assert!(shows(&app, "Changes not saved"));
    assert_eq!(store.job(id).unwrap(), before);
    restore_writes();

    type_text_field(&mut app, LEFT_EDGE, "-1″");
    app.run();
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Blocked by: Left wall end"));
    assert!(shows(&app, "Changes not saved"));
    assert_eq!(store.job(id).unwrap(), before);
    assert_eq!(store.jobs().unwrap(), summaries);

    click(&mut app, "Retry save");
    assert!(!shows(&app, "Changes not saved"));
    let mut after = before.clone();
    after.cabinets.get_mut(&moving).unwrap().spec.position.x = Length::from_nm(2_743_596_875);
    assert_eq!(store.job(id).unwrap(), after);
    press(&mut app, Modifiers::NONE, Key::Escape);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        store.job(id).unwrap(),
        before,
        "one undo restores the original position"
    );
}

#[test]
fn whole_and_fractional_previews_keep_the_readout_and_controls_anchored() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    let anchors = |app: &Harness<'_, Kaleidoscope>, number: &str| {
        [
            (Role::Label, "Proposed position"),
            (Role::Label, number),
            (Role::TextInput, LEFT_EDGE),
            (Role::Button, "Place"),
            (Role::Button, "Reset view"),
        ]
        .map(|(role, label)| app.get_by_role_and_label(role, label).rect())
    };
    type_text_field(&mut app, LEFT_EDGE, "108");
    app.run();
    let whole = anchors(&app, "108″");
    let digit_origin = |app: &Harness<'_, Kaleidoscope>, number: &str| {
        app.get_by_role_and_label(Role::Label, number)
            .get_by_role(Role::TextRun)
            .rect()
            .min
    };
    let whole_origin = digit_origin(&app, "108″");
    type_text_field(&mut app, LEFT_EDGE, "108 1/16″");
    app.run();
    assert_eq!(anchors(&app, "108 1/16″"), whole);
    assert_eq!(digit_origin(&app, "108 1/16″"), whole_origin);
}

#[test]
fn exact_placement_shows_the_inch_unit_and_marks_the_left_wall_end() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert!(!shows(&app, "0″"));

    focus_text_field(&mut app, LEFT_EDGE);
    let origin = app.get_by_role_and_label(Role::Label, "0″").rect();
    let viewport = app.get_by_label("3D view").rect();
    let location = (origin.center() - viewport.min) / viewport.size();
    // The home view puts X=0 inside the slab, to the right of its decorative edge.
    assert!(
        (0.36..=0.39).contains(&location.x),
        "origin at {location:?}"
    );
    assert!(viewport.contains_rect(origin));
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(!shows(&app, "0″"));
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
}

#[test]
fn a_framed_cabinet_gets_an_offscreen_preview_cue_until_reset_view() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    press(&mut app, Modifiers::NONE, Key::F);
    type_text_field(&mut app, LEFT_EDGE, "108 1/16″");
    app.run();
    assert!(shows(&app, "Proposed position"));
    let cue = "Preview offscreen. Use Reset view.";
    assert!(shows(&app, cue));

    click(&mut app, "Reset view");
    assert!(!shows(&app, cue));
    assert!(shows(&app, "Proposed position"));
    assert_eq!(text_value(&app, LEFT_EDGE), "108 1/16″");
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(text_value(&app, LEFT_EDGE), "0″");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
}

const BLOCKER_INK: Color32 = Color32::MAGENTA;

fn placement_app(db: &TempDb) -> (Harness<'static, Kaleidoscope>, bool) {
    let builder = Harness::builder().with_render_cursor(false);
    let (builder, renders) = match test_render_state() {
        Some(state) => (
            builder.renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state,
            )),
            true,
        ),
        None => (builder, false),
    };
    let mut app = build_app(builder, db.0.clone());
    app.ctx
        .all_styles_mut(|style| style.visuals.error_fg_color = BLOCKER_INK);
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    (app, renders)
}

/// Bounds of the alert geometry in normalized viewport coordinates, excluding the readout.
fn kitchen_blocker_ink(app: &mut Harness<'_, Kaleidoscope>) -> Option<Rect> {
    let viewport = app.get_by_label("3D view").rect();
    let scale = app.ctx.pixels_per_point();
    let mut ink = Rect::NOTHING;
    for (x, y, pixel) in app.render().unwrap().enumerate_pixels() {
        let point = pos2(x as f32, y as f32) / scale;
        let [r, g, b, _] = pixel.0;
        if viewport.contains(point)
            && point.y > viewport.top() + 0.2 * viewport.height()
            && r > 160
            && b > 160
            && g < 80
        {
            let normalized = (point - viewport.min) / viewport.size();
            ink.extend_with(normalized.to_pos2());
        }
    }
    (!ink.is_negative()).then_some(ink)
}

fn assert_kitchen_highlight(
    app: &mut Harness<'_, Kaleidoscope>,
    blocker: &str,
    [left, top, right, bottom]: [f32; 4],
) {
    let expected = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
    let ink = kitchen_blocker_ink(app).unwrap_or_else(|| panic!("no highlight for {blocker}"));
    // Allow rasterization differences without accepting a different fixture object or wall end.
    let tolerance = 0.025;
    assert!(
        expected.expand(tolerance).contains_rect(ink)
            && ink.expand(tolerance).contains_rect(expected),
        "{blocker}: expected highlight at {expected:?}, found {ink:?}"
    );
}

#[test]
fn a_blocked_destination_names_and_highlights_the_cabinet_and_writes_nothing() {
    let (db, job, _) = placement_kitchen();
    let mut store = Store::open(&db.0).unwrap();
    let summaries = store.jobs().unwrap();
    let (mut app, renders) = placement_app(&db);
    if renders {
        assert_eq!(kitchen_blocker_ink(&mut app), None);
    }

    type_text_field(&mut app, LEFT_EDGE, "42");
    app.run();
    app.get_by_role_and_label(Role::Label, "42″");
    assert!(shows(&app, "Blocked by: Tall pantry"));
    if renders {
        assert_kitchen_highlight(&mut app, "Tall pantry", [0.41, 0.25, 0.55, 0.80]);
    }
    click(&mut app, "Place");
    assert!(shows(&app, "Blocked by: Tall pantry"));
    assert_eq!(selected(&app), [MOVING_CABINET]);
    assert_eq!(store.job(job.id.uuid()).unwrap(), job);
    assert_eq!(store.jobs().unwrap(), summaries);

    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(!shows(&app, "Blocked by: Tall pantry"));
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(selected(&app).is_empty());
    assert!(!shows(&app, "the cabinet would overlap Tall pantry"));
}

#[test]
fn a_reservation_and_both_wall_ends_are_named_and_highlighted() {
    let (db, job, _) = placement_kitchen();
    let room = job.room.id.uuid();
    let reservation = Uuid::from_u128(100);
    SqliteConnection::establish(db.0.to_str().unwrap())
        .unwrap()
        .batch_execute(&format!(
            "UPDATE room SET wall_length = 3657600000 WHERE id = '{room}';
             INSERT INTO reservation (id, room_id, name, run, start_x, end_x)
             VALUES ('{reservation}', '{room}', 'Hood clearance', 'wall', 1828800000, 2286000000);"
        ))
        .unwrap();
    let (mut app, renders) = placement_app(&db);
    for (input, readout, blocker, region) in [
        ("78", "78″", "Hood clearance", [0.64, 0.28, 0.72, 0.48]),
        (
            "126 1/16",
            "126 1/16″",
            "Right wall end",
            [0.74, 0.20, 0.83, 0.94],
        ),
        ("-1/16", "-1/16″", "Left wall end", [0.27, 0.20, 0.38, 0.80]),
    ] {
        type_text_field(&mut app, LEFT_EDGE, input);
        app.run();
        app.get_by_role_and_label(Role::Label, readout);
        assert!(shows(&app, &format!("Blocked by: {blocker}")));
        if renders {
            assert_kitchen_highlight(&mut app, blocker, region);
        }
        press(&mut app, Modifiers::NONE, Key::Escape);
        if renders {
            assert_eq!(kitchen_blocker_ink(&mut app), None, "cancelled {blocker}");
        }
    }
}

#[test]
fn escape_cancels_a_preview_before_it_clears_the_cabinet_selection() {
    let (db, job, _) = placement_kitchen();
    let mut store = Store::open(&db.0).unwrap();
    let summaries = store.jobs().unwrap();
    let mut app = app_at(db.0.clone());
    click(&mut app, PLACEMENT_KITCHEN);
    select(&mut app, MOVING_CABINET);
    type_text_field(&mut app, LEFT_EDGE, "108 1/16″");
    app.run();
    assert!(shows(&app, "Proposed position"));
    assert!(
        app.get_by_role_and_label(Role::TextInput, LEFT_EDGE)
            .is_focused()
    );

    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&app), [MOVING_CABINET]);
    assert_eq!(text_value(&app, LEFT_EDGE), "6″");
    assert!(!shows(&app, "Proposed position"));
    assert_eq!(store.job(job.id.uuid()).unwrap(), job);
    assert_eq!(store.jobs().unwrap(), summaries);
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(selected(&app).is_empty());
}

#[test]
fn a_placement_draft_does_not_commit_on_blur_or_survive_a_selection_change() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    type_text_field(&mut app, LEFT_EDGE, "108 1/16″");
    app.run();
    click(&mut app, "Reset view");
    assert!(shows(&app, "Proposed position"));

    select(&mut app, "Kitchen");
    assert!(!shows(&app, "Proposed position"));
    assert!(!shows(&app, LEFT_EDGE));
    select(&mut app, "1 Base, 1 door");
    assert!(!shows(&app, "Proposed position"));
    assert_eq!(text_value(&app, LEFT_EDGE), "0″");
}

#[test]
fn cabinet_opening_edits_keep_their_order_and_are_undoable() {
    let mut app = app();
    app.set_size(vec2(1280.0, 1300.0));
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    let choose = |app: &mut Harness<'_, Kaleidoscope>, menu: &str, item: &str| {
        app.get_by_role_and_label(Role::ComboBox, menu).click();
        app.run();
        app.get_by_label(item).click();
        app.run();
    };
    choose(&mut app, "Opening 1 Kind", "Drawer");
    assert!(!shows(&app, "Opening 1 Door count"));
    commit_text_field(&mut app, "Opening 1 Height", "6\"");
    click(&mut app, "Add opening");
    assert_eq!(text_value(&app, "Opening 1 Height"), "6");
    assert_eq!(text_value(&app, "Opening 2 Height"), "");
    assert_eq!(choice_value(&app, "Opening 2 Door count"), "1 door");
    choose(&mut app, "Opening 2 Door count", "2 doors");
    assert_eq!(panel_count(&app), 11);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(panel_count(&app), 10);

    focus_text_field(&mut app, "Opening 1 Height");
    press(&mut app, Modifiers::NONE, Key::Backspace);
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert_eq!(text_value(&app, "Opening 1 Height"), "");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Opening 1 Height"), "6");
    click(&mut app, "Delete opening 1");
    assert_eq!(text_value(&app, "Opening 1 Height"), "");
    assert!(!shows(&app, "Delete opening 2"));
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Opening 1 Height"), "6");
    assert_eq!(text_value(&app, "Opening 2 Height"), "");
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
}

fn panel_count(app: &Harness<'_, Kaleidoscope>) -> u32 {
    panels_label(app)
        .split(" · ")
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn the_top_dropdown_supports_keyboard_selection_and_undo() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    assert_eq!(choice_value(&app, "Top"), "Stretchers");
    assert_eq!(panel_count(&app), 9);

    app.get_by_role_and_label(Role::ComboBox, "Top").click();
    app.run();
    assert!(shows(&app, "Solid"));
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert!(!shows(&app, "Solid"));
    assert_eq!(selected(&app), ["1 Base, 1 door"]);

    focus_text_field(&mut app, "Off floor");
    press(&mut app, Modifiers::NONE, Key::Tab);
    assert!(
        app.get_by_role_and_label(Role::ComboBox, "Top")
            .is_focused()
    );
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert!(shows(&app, "Stretchers"));
    press(&mut app, Modifiers::NONE, Key::Tab);
    assert!(app.get_by_label("Stretchers").is_focused());
    press(&mut app, Modifiers::NONE, Key::Tab);
    assert!(app.get_by_label("Solid").is_focused());
    press(&mut app, Modifiers::NONE, Key::Enter);
    assert_eq!(choice_value(&app, "Top"), "Solid");
    assert_eq!(panel_count(&app), 8);

    pick_choice(&mut app, "Top", "Solid");
    assert!(!shows(&app, "Custom…"));
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(choice_value(&app, "Top"), "Stretchers");
    assert_eq!(panel_count(&app), 9);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(choice_value(&app, "Top"), "Solid");
    assert_eq!(panel_count(&app), 8);
}

#[test]
fn shelves_commit_whole_counts_only_and_undo_updates_panels_and_draft() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Shelves", "0");
    assert_eq!(text_value(&app, "Shelves"), "0");
    assert_eq!(panel_count(&app), 8);
    commit_text_field(&mut app, "Shelves", "20");
    assert_eq!(text_value(&app, "Shelves"), "20");
    assert_eq!(panel_count(&app), 28);

    let hint = "`shelves` must be a whole number from 0 to 20";
    for invalid in ["1.5", "21", "-1", "many"] {
        commit_text_field(&mut app, "Shelves", invalid);
        assert_eq!(text_value(&app, "Shelves"), invalid);
        assert!(shows(&app, hint));
        assert_eq!(panel_count(&app), 28);
    }
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Shelves"), "0");
    assert!(!shows(&app, hint));
    assert_eq!(panel_count(&app), 8);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(text_value(&app, "Shelves"), "20");
    assert_eq!(panel_count(&app), 28);
}

#[test]
fn escape_discards_property_drafts_without_deselecting() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    pick_choice(&mut app, "Top", "Custom…");
    type_text_field(&mut app, "Top", "custom top");
    app.run();
    assert_eq!(text_value(&app, "Top"), "custom top");
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(choice_value(&app, "Top"), "Stretchers");

    type_text_field(&mut app, "Shelves", "3");
    app.run();
    assert_eq!(text_value(&app, "Shelves"), "3");
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(text_value(&app, "Shelves"), "1");
    assert_eq!(panel_count(&app), 9);
}

#[test]
fn cabinet_property_drafts_do_not_follow_the_selection() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 2 doors");
    select(&mut app, "1 Base, 1 door");
    commit_text_field(&mut app, "Shelves", "many");
    pick_choice(&mut app, "Top", "Custom…");
    type_text_field(&mut app, "Top", "custom top");
    app.run();
    select(&mut app, "2 Base, 2 doors");
    assert_eq!(choice_value(&app, "Top"), "Stretchers");
    assert_eq!(text_value(&app, "Shelves"), "1");
    select(&mut app, "⚠ 1 Base, 1 door");
    assert_eq!(choice_value(&app, "Top"), "custom top");
    assert_eq!(text_value(&app, "Shelves"), "1");
}

#[test]
fn toe_fields_hide_only_when_elevated_with_both_toe_dimensions_zero() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");
    for (field, value, visible) in [
        ("Toe height", "0", true),
        ("Toe setback", "0", true),
        ("Off floor", "1\"", false),
        ("Off floor", "0", true),
        ("Toe height", "4\"", true),
        ("Off floor", "1\"", true),
        ("Toe setback", "3\"", true),
        ("Toe height", "0", true),
        ("Toe setback", "0", false),
    ] {
        commit_text_field(&mut app, field, value);
        for label in ["Toe height", "Toe setback"] {
            assert_eq!(
                app.query_by_role_and_label(Role::TextInput, label)
                    .is_some(),
                visible,
                "{label} after setting {field} to {value}"
            );
        }
    }
}

#[test]
fn a_napkin_expression_commits_as_one_undo_step_and_shows_its_exact_result() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    commit_text_field(&mut app, "Width", "36\"/2");
    assert_eq!(text_value(&app, "Width"), "18");

    // The cabinet list reads the same size, so the 3D view and the panels list, which are built from it, follow the edit.
    select(&mut app, "Kitchen");
    assert!(shows(&app, "18\""), "the list shows the new width");

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        tree(&app),
        [
            "Kitchen",
            "  Base run",
            "    1 Base, 1 door",
            "      Front",
            "        Opening 1",
            "      Box",
            "      Hardware",
        ],
        "one undo reverts an expression, which was one undo step"
    );
    select(&mut app, "1 Base, 1 door");
    assert_eq!(text_value(&app, "Width"), "24");

    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(selected(&app), ["1 Base, 1 door"]);
    assert_eq!(text_value(&app, "Width"), "18");
}

#[test]
fn the_dimension_group_displays_inches_but_still_accepts_explicit_metric_input() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    commit_text_field(&mut app, "Width", "457.2 mm");
    assert_eq!(text_value(&app, "Width"), "18");
    commit_text_field(&mut app, "Width", "20");
    assert_eq!(text_value(&app, "Width"), "20");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(text_value(&app, "Width"), "18");
}

#[test]
fn a_leading_operator_adds_to_the_stored_value() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    commit_text_field(&mut app, "Width", "+1/16\"");
    assert_eq!(text_value(&app, "Width"), "24 1/16");
}

#[test]
fn invalid_text_stays_red_with_a_hint_and_commits_nothing() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    commit_text_field(&mut app, "Width", "abc");
    assert!(
        shows(&app, "Unknown unit `abc`"),
        "the field shows its hint"
    );
    assert_eq!(text_value(&app, "Width"), "abc", "the invalid text stays");

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        tree(&app),
        ["Kitchen"],
        "the invalid entry made no undo step, so undo removes the cabinet"
    );
}

#[test]
fn zero_is_refused_where_a_length_must_be_positive() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    commit_text_field(&mut app, "Width", "0");
    assert!(shows(&app, "`size.width` must be greater than zero"));
    select(&mut app, "Kitchen");
    assert!(
        shows(&app, "24\""),
        "the cabinet list keeps the stored width"
    );
}

#[test]
fn esc_puts_the_stored_value_back_without_committing() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    select(&mut app, "1 Base, 1 door");

    type_text_field(&mut app, "Width", "30\"");
    press(&mut app, Modifiers::NONE, Key::Escape);
    assert_eq!(text_value(&app, "Width"), "24");

    press(&mut app, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        tree(&app),
        ["Kitchen"],
        "Esc committed nothing, so undo removes the cabinet"
    );
}

#[test]
fn selecting_a_cabinet_opens_it_and_folds_the_previous_cabinet() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 2 doors");
    let closed = [
        "Kitchen",
        "  Base run",
        "    1 Base, 1 door",
        "    2 Base, 2 doors",
    ];
    assert_eq!(tree(&app), closed);
    select(&mut app, "1 Base, 1 door");
    let children = [
        "      Front",
        "        Opening 1",
        "      Box",
        "      Hardware",
    ];
    assert_eq!(&tree(&app)[3..7], children);
    select(&mut app, "2 Base, 2 doors");
    assert_eq!(tree(&app)[..4], closed);
    assert_eq!(&tree(&app)[4..], children);
    click(&mut app, "Fold 2 Base, 2 doors");
    assert_eq!(selected(&app), ["2 Base, 2 doors"]);
    assert_eq!(tree(&app), closed);
    click(&mut app, "Unfold 1 Base, 1 door");
    assert_eq!(selected(&app), ["2 Base, 2 doors"]);
    assert_eq!(&tree(&app)[3..7], children);
}

#[test]
fn an_arrow_folds_a_node_without_selecting_it() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    select(&mut app, "Wall run");

    click(&mut app, "Fold Base run");
    assert_eq!(
        tree(&app),
        ["Kitchen", "  Base run", "  Wall run", "    2 Wall, 2 doors"]
    );
    click(&mut app, "Fold Kitchen");
    assert_eq!(tree(&app), ["Kitchen"]);
    click(&mut app, "Unfold Kitchen");
    assert_eq!(
        tree(&app),
        ["Kitchen", "  Base run", "  Wall run", "    2 Wall, 2 doors"],
        "Base run stays folded"
    );
    click(&mut app, "Unfold Base run");
    assert_eq!(tree(&app)[2], "    1 Base, 1 door");
    assert_eq!(selected(&app), ["Wall run"]);
}

#[test]
fn an_undone_node_leaves_no_selection_or_fold_behind() {
    let mut app = app();
    new_job(&mut app);
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    select(&mut app, "2 Base, 1 door");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    press(&mut app, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(selected(&app), Vec::<String>::new());

    click(&mut app, "Fold Kitchen");
    press(&mut app, Modifiers::COMMAND, Key::Z);
    press(&mut app, Modifiers::COMMAND, Key::Z);
    click(&mut app, "Wall, 2 doors");
    assert_eq!(tree(&app), ["Kitchen", "  Wall run", "    1 Wall, 2 doors"]);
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
        "    1 Base, 1 door",
        "    2 Base, 1 door",
    ];
    click(&mut app, "Base, 1 door");
    click(&mut app, "Base, 1 door");
    click(&mut app, "Wall, 2 doors");
    assert_eq!(
        tree(&app),
        [&two_bases[..], &["  Wall run", "    3 Wall, 2 doors"]].concat()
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
