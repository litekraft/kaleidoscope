use kaleidoscope_model::{Joint, JointConnection, JointOverrides};

use super::*;

fn kitchen_joint(s: &mut Session, connection: &str, joint: &str) {
    s.execute(
        "room.set_joint",
        json!({"connection": connection, "joint": joint}),
    )
    .unwrap();
}

fn cabinet_joint(s: &mut Session, id: EntityId, connection: &str, joint: Option<&str>) {
    s.execute(
        "cabinet.set_joint",
        json!({"id": id, "connection": connection, "joint": joint}),
    )
    .unwrap();
}

#[test]
fn changing_the_kitchen_default_follows_inheritance_and_blocks_checked_panels() {
    let mut s = job_session();
    let inheriting = base_cabinet(&mut s);
    let pinned = base_cabinet(&mut s);
    let butt = report_panels(&mut s, &[inheriting]);
    assert_eq!(butt["ready"], true);
    cabinet_joint(&mut s, pinned, "bottom", Some("butt"));
    kitchen_joint(&mut s, "bottom", "stopped");
    let added = base_cabinet(&mut s);

    let job = Job::read(s.document()).unwrap();
    assert_eq!(
        job.room.joint_defaults,
        JointDefaults {
            bottom: Joint::Stopped,
            full_top: Joint::Butt
        }
    );
    for (id, stored, effective) in [
        (inheriting, None, Joint::Stopped),
        (pinned, Some(Joint::Butt), Joint::Butt),
        (added, None, Joint::Stopped),
    ] {
        let spec = &job.cabinets[&id].spec;
        assert_eq!(
            spec.joint_overrides,
            JointOverrides {
                bottom: stored,
                full_top: None
            }
        );
        assert_eq!(
            spec.effective_joint(JointConnection::Bottom, job.room.joint_defaults),
            Some(effective)
        );
    }
    let affected = report_panels(&mut s, &[inheriting]);
    assert_eq!(affected["ready"], false);
    assert_eq!(affected["lines"], butt["lines"]);
    assert_eq!(affected["diagnostics"][0]["code"], "stopped_joint_pending");
    let mixed = report_panels(&mut s, &[added, pinned, inheriting]);
    assert_eq!(mixed["ready"], false);
    assert_eq!(
        mixed["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| serde_json::from_value::<EntityId>(d["cabinet"].clone()).unwrap())
            .collect::<Vec<_>>(),
        [inheriting, added]
    );
    assert_eq!(report_panels(&mut s, &[pinned])["ready"], true);

    cabinet_joint(&mut s, pinned, "bottom", None);
    assert_eq!(report_panels(&mut s, &[pinned])["ready"], false);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(report_panels(&mut s, &[pinned])["ready"], true);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(report_panels(&mut s, &[pinned])["ready"], false);
    kitchen_joint(&mut s, "bottom", "butt");
    assert_eq!(report_panels(&mut s, &[inheriting]), butt);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(report_panels(&mut s, &[inheriting]), affected);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(report_panels(&mut s, &[inheriting]), butt);
}

#[test]
fn full_top_choice_has_no_effect_on_stretchers_but_is_retained() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    let wall = wall_cabinet(&mut s);
    let stretchers = report_panels(&mut s, &[base]);
    assert_eq!(stretchers["ready"], true);
    kitchen_joint(&mut s, "full_top", "stopped");
    assert_eq!(report_panels(&mut s, &[base]), stretchers);
    assert_eq!(report_panels(&mut s, &[wall])["ready"], false);
    cabinet_joint(&mut s, wall, "full_top", Some("butt"));
    assert_eq!(report_panels(&mut s, &[wall])["ready"], true);

    cabinet_joint(&mut s, base, "full_top", Some("stopped"));
    kitchen_joint(&mut s, "full_top", "butt");
    assert_eq!(report_panels(&mut s, &[base]), stretchers);
    s.execute(
        "cabinet.set",
        json!({"id": base, "key": "top", "value": text("full top")}),
    )
    .unwrap();
    let parts = s.execute("cabinet.parts", json!({"id": base})).unwrap();
    let warnings = parts["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0]
            .as_str()
            .unwrap()
            .starts_with("Top uses a stopped joint")
    );
    assert_eq!(report_panels(&mut s, &[base])["ready"], false);
}

#[test]
fn duplication_preserves_explicit_and_inherited_choices_in_one_edit() {
    let mut s = job_session();
    let source = empty_base_cabinet(&mut s);
    add_opening(&mut s, source, &opening_spec("drawer", 1, Some(6.0)));
    add_opening(&mut s, source, &opening_spec("door", 1, None));
    cabinet_joint(&mut s, source, "bottom", Some("butt"));
    let before = Job::read(s.document()).unwrap();
    let copy = id_of(
        &s.execute("cabinet.duplicate", json!({"id": source}))
            .unwrap(),
    );
    let original_stack = Opening::stack(s.document(), source).unwrap();
    let copy_stack = Opening::stack(s.document(), copy).unwrap();
    assert_eq!(copy_stack.len(), 2);
    for ((original_id, original), (copy_id, copied)) in original_stack.iter().zip(&copy_stack) {
        assert_ne!(original_id, copy_id);
        assert_eq!(copied.cabinet, copy);
        assert_eq!(copied.spec, original.spec);
    }
    let after = Job::read(s.document()).unwrap();
    let mut expected = before.cabinets[&source].clone();
    expected.spec.position.x = Length::from_inches_f64(24.0).unwrap();
    assert_eq!(after.cabinets[&copy], expected);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(Job::read(s.document()).unwrap(), before);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(Job::read(s.document()).unwrap(), after);

    kitchen_joint(&mut s, "bottom", "stopped");
    assert_eq!(report_panels(&mut s, &[source, copy])["ready"], true);
    kitchen_joint(&mut s, "full_top", "stopped");
    s.execute(
        "cabinet.set",
        json!({"id": copy, "key": "top", "value": text("full top")}),
    )
    .unwrap();
    assert_eq!(report_panels(&mut s, &[copy])["ready"], false);
}

#[test]
fn invalid_joint_edits_leave_the_override_and_undo_history_alone() {
    let mut s = job_session();
    let id = base_cabinet(&mut s);
    cabinet_joint(&mut s, id, "bottom", Some("stopped"));
    let before = s.document().clone();
    let history = s.journal.len();
    for (command, params) in [
        (
            "room.set_joint",
            json!({"connection": "bottom", "joint": null}),
        ),
        (
            "room.set_joint",
            json!({"connection": "side", "joint": "butt"}),
        ),
        (
            "cabinet.set_joint",
            json!({"id": id, "connection": "bottom"}),
        ),
        (
            "cabinet.set_joint",
            json!({"id": id, "connection": "bottom", "joint": "dado"}),
        ),
        (
            "cabinet.set_joint",
            json!({"id": KITCHEN_ID, "connection": "bottom", "joint": "butt"}),
        ),
        (
            "cabinet.set",
            json!({"id": id, "key": "joint.bottom", "value": text("butt")}),
        ),
    ] {
        assert!(s.execute(command, params).is_err(), "{command}");
    }
    assert_eq!(s.document(), &before);
    assert_eq!(s.journal.len(), history);
}
