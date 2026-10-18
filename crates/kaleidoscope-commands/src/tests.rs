use kaleidoscope_core::Length;
use kaleidoscope_doc::{Entity, EntityId, Op, Value};
use serde_json::{Value as Json, json};

use crate::{CommandError, Session, commands};

fn id_of(result: &Json) -> EntityId {
    serde_json::from_value(result["id"].clone()).unwrap()
}

fn width(s: &Session, id: EntityId) -> Option<Value> {
    s.document().get(id).unwrap().props.get("width").cloned()
}

fn mm(v: i64) -> Value {
    Value::Length(Length::from_mm(v).unwrap())
}

#[test]
fn create_set_undo_redo() {
    let mut s = Session::new(1);
    let room = id_of(&s.execute("entity.create", json!({"kind": "room"})).unwrap());
    let cab = id_of(
        &s.execute("entity.create", json!({"kind": "cabinet", "parent": room}))
            .unwrap(),
    );
    s.execute(
        "entity.set",
        json!({"id": cab, "key": "width", "value": {"length": 600_000}}),
    )
    .unwrap();
    assert_eq!(width(&s, cab), Some(mm(600)));

    assert_eq!(s.undo_label(), Some("Set width"));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(width(&s, cab), None);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(width(&s, cab), Some(mm(600)));
    assert_eq!(s.journal.len(), 3);
}

#[test]
fn ids_are_client_scoped_and_sequential() {
    let mut s = Session::new(7);
    assert_eq!(s.new_id(), EntityId::new(7, 1));
    assert_eq!(s.new_id(), EntityId::new(7, 2));
}

#[test]
fn delete_removes_subtree_and_undo_restores_it() {
    let mut s = Session::new(1);
    let room = id_of(&s.execute("entity.create", json!({"kind": "room"})).unwrap());
    for _ in 0..3 {
        s.execute("entity.create", json!({"kind": "cabinet", "parent": room}))
            .unwrap();
    }
    let before = s.document().clone();
    let r = s.execute("entity.delete", json!({"id": room})).unwrap();
    assert_eq!(r["deleted"], 4);
    assert!(s.document().is_empty());
    s.undo().unwrap();
    assert_eq!(s.document(), &before);
}

#[test]
fn undo_reverts_only_this_users_changes() {
    let mut s = Session::new(1);
    let cab = id_of(
        &s.execute("entity.create", json!({"kind": "cabinet"}))
            .unwrap(),
    );
    s.execute(
        "entity.set",
        json!({"id": cab, "key": "width", "value": {"length": 600_000}}),
    )
    .unwrap();

    // Another user adds an entity of their own.
    let theirs = EntityId::new(2, 1);
    s.apply_remote(&[Op::Insert {
        id: theirs,
        entity: Entity::new("room"),
    }])
    .unwrap();

    s.undo().unwrap();
    assert_eq!(width(&s, cab), None);
    assert!(
        s.document().get(theirs).is_some(),
        "remote edit must survive a local undo"
    );
}

#[test]
fn undo_that_conflicts_with_a_remote_edit_fails_cleanly() {
    let mut s = Session::new(1);
    let cab = id_of(
        &s.execute("entity.create", json!({"kind": "cabinet"}))
            .unwrap(),
    );
    s.execute(
        "entity.set",
        json!({"id": cab, "key": "width", "value": {"length": 600_000}}),
    )
    .unwrap();

    // Another user changes the same property.
    s.apply_remote(&[Op::Set {
        id: cab,
        key: "width".into(),
        old: Some(mm(600)),
        new: Some(mm(450)),
    }])
    .unwrap();

    let before = s.document().clone();
    assert!(matches!(s.undo(), Err(CommandError::Doc(_))));
    assert_eq!(
        s.document(),
        &before,
        "a failed undo must not change the document"
    );
    assert_eq!(
        s.undo_label(),
        Some("Set width"),
        "a failed undo must keep its history entry"
    );
}

#[test]
fn undo_and_redo_are_disabled_when_empty() {
    let mut s = Session::new(1);
    assert!(!s.is_enabled("edit.undo"));
    assert!(matches!(
        s.execute("edit.undo", json!({})),
        Err(CommandError::Disabled { .. })
    ));
    assert!(matches!(
        s.execute("edit.redo", json!({})),
        Err(CommandError::Disabled { .. })
    ));
}

#[test]
fn unknown_command_is_an_error() {
    let mut s = Session::new(1);
    assert_eq!(
        s.execute("no.such", json!({})),
        Err(CommandError::UnknownCommand("no.such".into()))
    );
}

#[test]
fn setting_the_same_value_adds_no_undo_step() {
    let mut s = Session::new(1);
    let cab = id_of(
        &s.execute("entity.create", json!({"kind": "cabinet"}))
            .unwrap(),
    );
    s.execute(
        "entity.set",
        json!({"id": cab, "key": "doors", "value": {"int": 2}}),
    )
    .unwrap();
    s.execute(
        "entity.set",
        json!({"id": cab, "key": "doors", "value": {"int": 2}}),
    )
    .unwrap();
    s.undo().unwrap();
    assert!(s.document().get(cab).unwrap().props.is_empty());
}

#[test]
fn bad_params_fail_gracefully() {
    let cases = [
        ("entity.create", json!({})),
        ("entity.create", json!({"kind": 3})),
        ("entity.create", json!({"kind": "x", "extra": 1})),
        ("entity.create", json!({"kind": "x", "props": {"w": 1.5}})),
        ("entity.create", json!({"kind": "x", "parent": "9:9"})),
        (
            "entity.set",
            json!({"id": "nope", "key": "w", "value": null}),
        ),
        (
            "entity.set",
            json!({"id": "9:9", "key": "w", "value": null}),
        ),
        ("entity.delete", json!({"id": "9:9"})),
        ("entity.delete", json!([1, 2, 3])),
    ];
    for (id, p) in cases {
        let mut s = Session::new(1);
        let r = s.execute(id, p.clone());
        assert!(r.is_err(), "{id} {p} should fail");
        assert!(
            s.document().is_empty() && !s.can_undo(),
            "{id} {p} must not change the session"
        );
    }
}

#[test]
fn every_command_survives_hostile_params() {
    let junk = [
        Json::Null,
        json!({}),
        json!([]),
        json!(1),
        json!("x"),
        json!({"id": "1:1", "kind": ""}),
    ];
    for spec in commands() {
        for p in &junk {
            let mut s = Session::new(1);
            let _ = s.execute(spec.id, p.clone());
        }
    }
}

#[test]
fn command_ids_are_unique_and_listed() {
    let mut ids: Vec<&str> = commands().map(|c| c.id).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "duplicate command id");

    let mut s = Session::new(1);
    let listed = s.execute("command.list", Json::Null).unwrap();
    assert_eq!(listed.as_array().map(Vec::len), Some(n));
}

#[test]
fn inspect_reports_entities() {
    let mut s = Session::new(1);
    s.execute(
        "entity.create",
        json!({"kind": "room", "props": {"name": {"text": "Kitchen"}}}),
    )
    .unwrap();
    let r = s.execute("document.inspect", json!({})).unwrap();
    assert_eq!(r["revision"], 1);
    assert_eq!(
        r["document"]["entities"]["1:1"]["props"]["name"]["text"],
        "Kitchen"
    );
}
