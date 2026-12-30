use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{DocError, Entity, EntityId, Op, Value};
use kaleidoscope_model::{
    Cabinet, CabinetPosition, Job, JobFields, JointDefaults, MAX_LENGTH, Opening, OpeningSpec,
    PROPERTIES, PropertyKind, ReadError, Room, Status, layout,
};
use serde_json::{Value as Json, json};

use crate::{CommandError, PlacementBlocker, Session, commands};

mod joints;

/// An entity no session in these tests ever mints.
const MISSING: &str = "ffffffff-ffff-ffff-ffff-ffffffffffff";

/// IDs count up from 1, so results are deterministic.
fn counting_ids() -> crate::IdSource {
    let mut next = 0;
    Box::new(move || {
        next += 1;
        EntityId::from_u128(next)
    })
}

fn session() -> Session {
    Session::new(counting_ids())
}

const JOB_ID: EntityId = EntityId::from_u128(100);
const KITCHEN_ID: EntityId = EntityId::from_u128(99);

/// A session on the job "Smith kitchen", as the app opens it from the store.
fn job_session() -> Session {
    let job = Job {
        id: JOB_ID,
        fields: JobFields {
            name: "Smith kitchen".into(),
            status: Status::Quoting,
        },
        room: Room::kitchen(KITCHEN_ID),
        cabinets: BTreeMap::new(),
        openings: BTreeMap::new(),
    };
    Session::open(job.document().unwrap(), counting_ids())
}

fn fields(s: &Session) -> JobFields {
    JobFields::find(s.document()).unwrap().1
}

fn id_of(result: &Json) -> EntityId {
    serde_json::from_value(result["id"].clone()).unwrap()
}

fn width(s: &Session, id: EntityId) -> Option<Value> {
    s.document().get(id).unwrap().props.get("width").cloned()
}

fn mm(v: i64) -> Value {
    Value::Length(Length::from_mm(v).unwrap())
}

fn inches(v: f64) -> Value {
    Value::Length(Length::from_inches_f64(v).unwrap())
}

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

const BASE_TEMPLATE: &str = "01a14f98-58bf-75ce-a7b2-9ea3f4a14603";
const WALL_TEMPLATE: &str = "01a14f98-58c0-7144-9251-d0c4143aa101";
const TALL_TEMPLATE: &str = "01a14f98-58c1-7020-9ffd-980675023a7d";
const NARROW_WALL_TEMPLATE: &str = "01a14f98-58bf-75ce-a7b2-9ea3f4a14608";
const VANITY_TEMPLATE: &str = "01a14f98-58c2-71bc-bc5f-10d23979ee95";
const KITCHEN_TEMPLATES: [(&str, &str); 8] = [
    (BASE_TEMPLATE, "Base, 1 door"),
    (WALL_TEMPLATE, "Wall, 2 doors"),
    (TALL_TEMPLATE, "Tall pantry"),
    ("01a14f98-58bf-75ce-a7b2-9ea3f4a14604", "Base, 2 doors"),
    (
        "01a14f98-58bf-75ce-a7b2-9ea3f4a14605",
        "Base, drawer and door",
    ),
    ("01a14f98-58bf-75ce-a7b2-9ea3f4a14606", "Base, 3 drawers"),
    ("01a14f98-58bf-75ce-a7b2-9ea3f4a14607", "Sink base"),
    (NARROW_WALL_TEMPLATE, "Wall, 1 door"),
];

#[test]
fn create_set_undo_redo() {
    let mut s = session();
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let wall = id_of(
        &s.execute("entity.create", json!({"kind": "wall", "parent": zone}))
            .unwrap(),
    );
    s.execute(
        "entity.set",
        json!({"id": wall, "key": "width", "value": {"length": 600_000_000}}),
    )
    .unwrap();
    assert_eq!(width(&s, wall), Some(mm(600)));

    assert_eq!(s.undo_label(), Some("Set width"));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(width(&s, wall), None);
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(width(&s, wall), Some(mm(600)));
    assert_eq!(s.journal.len(), 3);
}

#[test]
fn new_entities_take_their_ids_from_the_id_source() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let wall = id_of(&s.execute("entity.create", json!({"kind": "wall"})).unwrap());
    assert_eq!(
        [cab, wall],
        [EntityId::from_u128(1), EntityId::from_u128(3)]
    );
}

#[test]
fn delete_removes_subtree_and_undo_restores_it() {
    let mut s = session();
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    for _ in 0..3 {
        s.execute("entity.create", json!({"kind": "wall", "parent": zone}))
            .unwrap();
    }
    let before = s.document().clone();
    let r = s.execute("entity.delete", json!({"id": zone})).unwrap();
    assert_eq!(r["deleted"], 4);
    assert!(s.document().is_empty());
    s.undo().unwrap();
    assert_eq!(s.document(), &before);
}

#[test]
fn undo_reverts_only_this_users_changes() {
    let mut s = session();
    let wall = id_of(&s.execute("entity.create", json!({"kind": "wall"})).unwrap());
    s.execute(
        "entity.set",
        json!({"id": wall, "key": "width", "value": {"length": 600_000_000}}),
    )
    .unwrap();

    // Another user adds an entity of their own.
    let theirs = EntityId::from_u128(u128::MAX);
    s.apply_remote(&[Op::Insert {
        id: theirs,
        entity: Entity::new("zone"),
    }])
    .unwrap();

    s.undo().unwrap();
    assert_eq!(width(&s, wall), None);
    assert!(
        s.document().get(theirs).is_some(),
        "remote edit must survive a local undo"
    );
}

#[test]
fn undo_that_conflicts_with_a_remote_edit_fails_cleanly() {
    let mut s = session();
    let wall = id_of(&s.execute("entity.create", json!({"kind": "wall"})).unwrap());
    s.execute(
        "entity.set",
        json!({"id": wall, "key": "width", "value": {"length": 600_000_000}}),
    )
    .unwrap();

    // Another user changes the same property.
    s.apply_remote(&[Op::Set {
        id: wall,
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
    let mut s = session();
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
    let mut s = session();
    assert_eq!(
        s.execute("no.such", json!({})),
        Err(CommandError::UnknownCommand("no.such".into()))
    );
}

#[test]
fn setting_the_same_value_adds_no_undo_step() {
    let mut s = session();
    let wall = id_of(&s.execute("entity.create", json!({"kind": "wall"})).unwrap());
    s.execute(
        "entity.set",
        json!({"id": wall, "key": "windows", "value": {"int": 2}}),
    )
    .unwrap();
    s.execute(
        "entity.set",
        json!({"id": wall, "key": "windows", "value": {"int": 2}}),
    )
    .unwrap();
    s.undo().unwrap();
    assert!(s.document().get(wall).unwrap().props.is_empty());
}

#[test]
fn bad_params_fail_gracefully() {
    let cases = [
        ("entity.create", json!({})),
        ("entity.create", json!({"kind": 3})),
        ("entity.create", json!({"kind": "x", "extra": 1})),
        ("entity.create", json!({"kind": "x", "props": {"w": 1.5}})),
        ("entity.create", json!({"kind": "x", "parent": MISSING})),
        (
            "entity.set",
            json!({"id": "nope", "key": "w", "value": null}),
        ),
        (
            "entity.set",
            json!({"id": MISSING, "key": "w", "value": null}),
        ),
        ("entity.delete", json!({"id": MISSING})),
        ("entity.delete", json!([1, 2, 3])),
    ];
    for (id, p) in cases {
        let mut s = session();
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
        json!({"id": MISSING, "kind": ""}),
    ];
    for spec in commands() {
        for p in &junk {
            let mut s = session();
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

    let mut s = session();
    let listed = s.execute("command.list", Json::Null).unwrap();
    assert_eq!(listed.as_array().map(Vec::len), Some(n));
}

#[test]
fn inspect_reports_entities() {
    let mut s = session();
    s.execute(
        "entity.create",
        json!({"kind": "zone", "props": {"name": {"text": "Corner"}}}),
    )
    .unwrap();
    let r = s.execute("document.inspect", json!({})).unwrap();
    assert_eq!(r["revision"], 1);
    assert_eq!(
        r["document"]["entities"][EntityId::from_u128(1).to_string()]["props"]["name"]["text"],
        "Corner"
    );
}

#[test]
fn cabinet_from_template_copies_its_values() {
    let mut s = job_session();
    let cab = id_of(
        &s.execute("cabinet.create", json!({"template": BASE_TEMPLATE}))
            .unwrap(),
    );
    let cabinet = s.document().get(cab).unwrap();
    assert_eq!(cabinet.kind, "cabinet");
    assert_eq!(
        cabinet.props,
        BTreeMap::from([
            ("template_ref".into(), text(BASE_TEMPLATE)),
            ("name".into(), text("Base, 1 door")),
            ("type".into(), text("base")),
            ("size.width".into(), inches(24.0)),
            ("size.height".into(), inches(34.5)),
            ("size.depth".into(), inches(24.0)),
            ("toe.height".into(), inches(4.0)),
            ("toe.setback".into(), inches(3.0)),
            ("top".into(), text("stretchers")),
            ("shelves".into(), Value::Int(1)),
            ("position.x".into(), inches(0.0)),
            ("position.y".into(), inches(0.0)),
            ("position.z".into(), inches(0.0)),
            ("stock.carcass".into(), inches(0.75)),
            ("stock.back".into(), inches(0.75)),
            ("stock.shelf".into(), inches(0.75)),
            ("stock.front".into(), inches(0.75)),
            ("stock.drawer_box".into(), inches(0.5)),
            ("stock.drawer_bottom".into(), inches(0.5)),
        ])
    );
    assert_eq!(s.undo_label(), Some("Create Base, 1 door"));
}

#[test]
fn cabinet_create_puts_it_in_the_kitchen_and_undo_keeps_the_kitchen() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    assert_eq!(s.document().get(cab).unwrap().parent, Some(KITCHEN_ID));

    s.undo().unwrap();
    assert!(s.document().get(cab).is_none());
    assert_eq!(
        Room::find(s.document()),
        Some(Room::kitchen(KITCHEN_ID)),
        "the Kitchen comes with the job, not the cabinet"
    );
}

/// A key added to `PROPERTIES` but not to `Cabinet` would be accepted by `cabinet.set` and lost on save.
#[test]
fn every_cabinet_property_reads_back_from_the_document() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    for (n, property) in (1..).zip(PROPERTIES) {
        let value = match property.kind {
            PropertyKind::Length { .. } => mm(100 + n),
            PropertyKind::Count { .. } => Value::Int(n),
            PropertyKind::Text | PropertyKind::Choice(_) => text(property.key),
        };
        s.execute(
            "cabinet.set",
            json!({"id": cab, "key": property.key, "value": value}),
        )
        .unwrap();
        let cabinets = Cabinet::all(s.document()).unwrap();
        assert_eq!(
            cabinets[&cab].props().get(property.key),
            Some(&value),
            "`{}` must read back",
            property.key
        );
    }
}

#[test]
fn a_job_reopens_with_its_cabinets_and_openings() {
    let mut s = job_session();
    let cab = empty_base_cabinet(&mut s);
    empty_base_cabinet(&mut s);
    add_opening(&mut s, cab, &opening_spec("drawer", 1, Some(6.0)));
    add_opening(&mut s, cab, &opening_spec("doors", 2, None));
    let job = Job::read(s.document()).unwrap();
    assert_eq!(job.cabinets.len(), 2);
    assert_eq!(job.openings.len(), 2);
    assert_eq!(&job.document().unwrap(), s.document());
}

#[test]
fn a_cabinet_broken_by_a_remote_edit_is_reported() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.apply_remote(&[Op::Set {
        id: cab,
        key: "size.width".into(),
        old: Some(inches(24.0)),
        new: Some(text("wide")),
    }])
    .unwrap();
    assert_eq!(Job::read(s.document()), Err(ReadError::Cabinet(cab)));
}

#[test]
fn an_opening_broken_by_a_remote_edit_is_reported() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let id = add_opening(&mut s, cab, &opening_spec("drawer", 1, None));
    s.apply_remote(&[Op::Set {
        id,
        key: "share".into(),
        old: Some(Value::Int(1)),
        new: Some(Value::Int(2)),
    }])
    .unwrap();
    assert_eq!(Job::read(s.document()), Err(ReadError::Opening(id)));
    let before = s.document().clone();
    let unreadable = Err(CommandError::BadParams {
        id: "opening.add".into(),
        msg: format!("opening {id} has a value that cannot be read"),
    });
    assert_eq!(
        s.execute(
            "opening.add",
            json!({"cabinet": cab, "kind": "drawer", "doors": 1})
        ),
        unreadable
    );
    assert!(
        s.execute("opening.set", json!({"id": id, "doors": 2}))
            .is_err()
    );
    assert_eq!(s.document(), &before);
}

#[test]
fn templates_list_the_library_and_property_suggestions() {
    let mut s = session();
    let listed = s.execute("cabinet.templates", json!({})).unwrap();
    let templates = listed["templates"].as_array().unwrap();
    let remaining: Vec<_> = templates
        .iter()
        .filter(|t| is_kitchen_template(t))
        .map(|t| (t["id"].as_str().unwrap(), t["name"].as_str().unwrap()))
        .collect();
    assert_eq!(remaining, KITCHEN_TEMPLATES);
    assert!(
        templates
            .iter()
            .all(|t| t["id"] != VANITY_TEMPLATE && t["name"] != "Vanity")
    );
    let wall = templates.iter().find(|t| t["id"] == WALL_TEMPLATE).unwrap();
    assert_eq!(wall["props"]["size.width"], json!({"length": 762_000_000}));
    assert_eq!(
        listed["properties"],
        json!({
            "name": {"kind": "text"},
            "type": {"kind": "choice", "suggestions": ["base", "wall", "tall"]},
            "size.width": {"kind": "length", "allows_zero": false},
            "size.height": {"kind": "length", "allows_zero": false},
            "size.depth": {"kind": "length", "allows_zero": false},
            "toe.height": {"kind": "length", "allows_zero": true},
            "toe.setback": {"kind": "length", "allows_zero": true},
            "top": {"kind": "choice", "suggestions": ["stretchers", "full top"]},
            "shelves": {"kind": "count", "max": 20},
            "position.y": {"kind": "length", "allows_zero": true},
            "stock.carcass": {"kind": "length", "allows_zero": false},
            "stock.back": {"kind": "length", "allows_zero": false},
            "stock.shelf": {"kind": "length", "allows_zero": false},
            "stock.front": {"kind": "length", "allows_zero": false},
            "stock.drawer_box": {"kind": "length", "allows_zero": false},
            "stock.drawer_bottom": {"kind": "length", "allows_zero": false},
        })
    );
}

fn is_kitchen_template(template: &Json) -> bool {
    KITCHEN_TEMPLATES
        .iter()
        .any(|(id, _)| template["id"] == *id)
}

#[test]
fn retired_vanity_template_cannot_create_a_new_cabinet() {
    let mut s = job_session();
    let before = s.document().clone();
    assert_eq!(
        s.execute("cabinet.create", json!({"template": VANITY_TEMPLATE})),
        Err(CommandError::BadParams {
            id: "cabinet.create".into(),
            msg: format!("no cabinet template {VANITY_TEMPLATE} in the Library"),
        })
    );
    assert_eq!(s.document(), &before);
}

#[test]
fn every_listed_template_creates_a_matching_cabinet_in_an_empty_kitchen() {
    let listed = session().execute("cabinet.templates", json!({})).unwrap();
    for t in listed["templates"].as_array().unwrap() {
        let mut s = job_session();
        let cab = id_of(
            &s.execute("cabinet.create", json!({"template": t["id"]}))
                .unwrap(),
        );
        let props = serde_json::to_value(&s.document().get(cab).unwrap().props).unwrap();
        assert_eq!(props, t["props"], "template {}", t["id"]);
    }
}

#[test]
fn templates_carry_toe_top_shelves_and_off_floor_by_type() {
    let mut s = session();
    let listed = s.execute("cabinet.templates", json!({})).unwrap();
    let keys = [
        "type",
        "toe.height",
        "toe.setback",
        "top",
        "shelves",
        "position.y",
    ];
    let carried: Vec<Vec<Value>> = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| is_kitchen_template(t))
        .map(|t| {
            keys.iter()
                .map(|key| serde_json::from_value(t["props"][key].clone()).unwrap())
                .collect()
        })
        .collect();
    let (stretchers, full_top) = (text("stretchers"), text("full top"));
    let (toe, setback, none) = (inches(4.0), inches(3.0), inches(0.0));
    assert_eq!(
        carried,
        [
            [
                text("base"),
                toe.clone(),
                setback.clone(),
                stretchers.clone(),
                Value::Int(1),
                none.clone()
            ],
            [
                text("wall"),
                none.clone(),
                none.clone(),
                full_top.clone(),
                Value::Int(2),
                inches(54.0)
            ],
            [
                text("tall"),
                toe.clone(),
                setback.clone(),
                full_top.clone(),
                Value::Int(4),
                none.clone()
            ],
            [
                text("base"),
                toe.clone(),
                setback.clone(),
                stretchers.clone(),
                Value::Int(1),
                none.clone()
            ],
            [
                text("base"),
                toe.clone(),
                setback.clone(),
                stretchers.clone(),
                Value::Int(1),
                none.clone()
            ],
            [
                text("base"),
                toe.clone(),
                setback.clone(),
                stretchers.clone(),
                Value::Int(0),
                none.clone()
            ],
            [
                text("base"),
                toe.clone(),
                setback.clone(),
                stretchers.clone(),
                Value::Int(0),
                none.clone()
            ],
            [
                text("wall"),
                none.clone(),
                none.clone(),
                full_top,
                Value::Int(2),
                inches(54.0)
            ],
        ]
    );
}

/// 24" wide, on the floor.
fn base_cabinet(s: &mut Session) -> EntityId {
    id_of(
        &s.execute("cabinet.create", json!({"template": BASE_TEMPLATE}))
            .unwrap(),
    )
}

/// A cabinet with its shipped opening removed, for tests that construct a stack from empty.
fn empty_base_cabinet(s: &mut Session) -> EntityId {
    let cab = base_cabinet(s);
    let opening = stack(s, cab).into_iter().next().unwrap().0;
    s.execute("entity.delete", json!({"id": opening})).unwrap();
    cab
}

/// 30" wide, 54" off the floor.
fn wall_cabinet(s: &mut Session) -> EntityId {
    id_of(
        &s.execute("cabinet.create", json!({"template": WALL_TEMPLATE}))
            .unwrap(),
    )
}

fn cabinet_corners(s: &Session) -> Vec<(EntityId, [i64; 3])> {
    let cabinets = Cabinet::all(s.document()).unwrap();
    layout(&cabinets, &BTreeMap::new(), JointDefaults::default())
        .iter()
        .map(|c| (c.id, c.bounds.min.map(Length::nm)))
        .collect()
}

#[test]
fn wall_quick_add_fits_above_a_low_base_skips_a_tall_cabinet_and_keeps_appending() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    let tall = id_of(
        &s.execute("cabinet.create", json!({"template": TALL_TEMPLATE}))
            .unwrap(),
    );
    let above_base = id_of(
        &s.execute("cabinet.create", json!({"template": NARROW_WALL_TEMPLATE}))
            .unwrap(),
    );
    let past_tall = wall_cabinet(&mut s);
    assert_eq!(
        cabinet_corners(&s),
        [
            (base, [0, 0, 0]),
            (tall, [609_600_000, 0, 0]),
            (above_base, [0, 1_371_600_000, 0]),
            (past_tall, [1_219_200_000, 1_371_600_000, 0]),
        ]
    );

    s.execute("entity.delete", json!({"id": above_base}))
        .unwrap();
    let appended = wall_cabinet(&mut s);
    assert_eq!(
        cabinet_corners(&s),
        [
            (base, [0, 0, 0]),
            (tall, [609_600_000, 0, 0]),
            (past_tall, [1_219_200_000, 1_371_600_000, 0]),
            (appended, [1_981_200_000, 1_371_600_000, 0]),
        ]
    );
}

#[test]
fn move_preview_checks_only_the_destination_without_editing() {
    let mut s = job_session();
    base_cabinet(&mut s);
    let tall = id_of(
        &s.execute("cabinet.create", json!({"template": TALL_TEMPLATE}))
            .unwrap(),
    );
    let wall = id_of(
        &s.execute("cabinet.create", json!({"template": NARROW_WALL_TEMPLATE}))
            .unwrap(),
    );
    let before = s.document().clone();
    let revision = s.revision();
    let journal = s.journal.clone();
    let preview = |s: &mut Session, x: i64| {
        s.execute("cabinet.preview_move", json!({"id": wall, "x": x}))
            .unwrap()
    };

    // The wall cabinet fits over the low base and flush with the tall cabinet.
    assert_eq!(preview(&mut s, 152_400_000), json!({"blocker": null}));
    assert_eq!(
        preview(&mut s, 152_400_001),
        json!({"blocker": {"kind": "cabinet", "id": tall, "name": "Tall pantry"}})
    );
    // The tall cabinet is in the way only along the path, not at the destination.
    assert_eq!(preview(&mut s, 2_744_787_500), json!({"blocker": null}));
    for command in ["cabinet.preview_move", "cabinet.move"] {
        assert!(matches!(
            s.execute(command, json!({"id": wall, "x": 0.5})),
            Err(CommandError::BadParams { .. })
        ));
    }
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.journal, journal);
    assert_eq!(s.undo_label(), Some("Create Wall, 1 door"));
}

#[test]
fn move_commit_rechecks_a_previously_clear_destination() {
    let mut s = job_session();
    let moving = base_cabinet(&mut s);
    let blocker = base_cabinet(&mut s);
    let x = 2_744_787_500_i64;
    let proposal = json!({"id": moving, "x": x});
    assert_eq!(
        s.execute("cabinet.preview_move", proposal.clone()).unwrap(),
        json!({"blocker": null})
    );
    s.execute("cabinet.move", json!({"id": blocker, "x": x}))
        .unwrap();
    let before = s.document().clone();
    let revision = s.revision();
    let journal = s.journal.clone();

    assert_eq!(
        s.execute("cabinet.move", proposal),
        Err(CommandError::PlacementBlocked(PlacementBlocker::Cabinet {
            id: blocker,
            name: "Base, 1 door".into(),
        }))
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.journal, journal);
    s.execute("edit.undo", Json::Null).unwrap();
    assert_eq!(
        cabinet_corners(&s),
        [(moving, [0, 0, 0]), (blocker, [609_600_000, 0, 0])]
    );
}

#[test]
fn blocked_tall_quick_add_does_not_fill_an_earlier_gap_or_touch_the_kitchen() {
    let mut s = job_session();
    let [first, gap, last] = [(); 3].map(|_| base_cabinet(&mut s));
    let [left_wall, middle_wall, blocker] = [(); 3].map(|_| wall_cabinet(&mut s));
    for id in [gap, left_wall, middle_wall] {
        s.execute("entity.delete", json!({"id": id})).unwrap();
    }
    let before = s.document().clone();
    let (revision, journal_len) = (s.revision(), s.journal.len());
    assert_eq!(
        s.execute("cabinet.create", json!({"template": TALL_TEMPLATE})),
        Err(CommandError::BadParams {
            id: "cabinet.create".into(),
            msg: "the cabinet would overlap Wall, 2 doors".into(),
        })
    );
    assert_eq!(s.document(), &before);
    assert_eq!((s.revision(), s.journal.len()), (revision, journal_len));
    assert_eq!(s.undo_label(), Some("Delete cabinet"));

    let [next, further, beyond] = [(); 3].map(|_| base_cabinet(&mut s));
    assert_eq!(
        cabinet_corners(&s),
        [
            (first, [0, 0, 0]),
            (last, [1_219_200_000, 0, 0]),
            (blocker, [1_524_000_000, 1_371_600_000, 0]),
            (next, [1_828_800_000, 0, 0]),
            (further, [2_438_400_000, 0, 0]),
            (beyond, [3_048_000_000, 0, 0]),
        ]
    );
    assert_eq!(Room::find(s.document()), Room::find(&before));
}

#[test]
fn a_bulk_off_floor_edit_checks_for_collisions_between_the_edited_cabinets() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    let wall = wall_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": wall, "key": "position.y", "value": inches(100.0)}),
    )
    .unwrap();
    let before = s.document().clone();
    let revision = s.revision();
    assert_eq!(
        s.execute(
            "cabinet.set_many",
            json!({"ids": [base, wall], "key": "position.y", "value": inches(50.0)})
        ),
        Err(CommandError::BadParams {
            id: "cabinet.set_many".into(),
            msg: "the cabinet would overlap Wall, 2 doors".into(),
        })
    );
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
}

#[test]
fn quick_add_cannot_commit_a_box_whose_end_overflows_room_coordinates() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    s.apply_remote(&[Op::Set {
        id: base,
        key: "position.x".into(),
        old: Some(inches(0.0)),
        new: Some(Value::Length(Length::from_nm(i64::MAX - 609_600_000))),
    }])
    .unwrap();
    let before = s.document().clone();
    assert_eq!(
        s.execute("cabinet.create", json!({"template": BASE_TEMPLATE})),
        Err(CommandError::BadParams {
            id: "cabinet.create".into(),
            msg: "the cabinet box exceeds the range of room coordinates".into(),
        })
    );
    assert_eq!(s.document(), &before);
}

#[test]
fn a_size_edit_that_fits_keeps_its_neighbours_and_one_nanometre_of_overlap_is_refused() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    let tall = id_of(
        &s.execute("cabinet.create", json!({"template": TALL_TEMPLATE}))
            .unwrap(),
    );
    let wall = id_of(
        &s.execute("cabinet.create", json!({"template": NARROW_WALL_TEMPLATE}))
            .unwrap(),
    );
    let corners = cabinet_corners(&s);
    let original = Cabinet::all(s.document()).unwrap();
    s.execute(
        "cabinet.set",
        json!({"id": base, "key": "size.height", "value": inches(54.0)}),
    )
    .unwrap();
    assert_eq!(cabinet_corners(&s), corners);
    let edited = Cabinet::all(s.document()).unwrap();
    assert_eq!(edited[&base].spec.size.height.nm(), 1_371_600_000);
    assert_eq!(edited[&tall], original[&tall]);
    assert_eq!(edited[&wall], original[&wall]);

    let before = s.document().clone();
    let (revision, journal_len) = (s.revision(), s.journal.len());
    for (key, nanometres, blocker) in [
        ("size.height", 1_371_600_001_i64, "Wall, 1 door"),
        ("size.width", 609_600_001, "Tall pantry"),
    ] {
        assert_eq!(
            s.execute(
                "cabinet.set",
                json!({"id": base, "key": key, "value": {"length": nanometres}})
            ),
            Err(CommandError::BadParams {
                id: "cabinet.set".into(),
                msg: format!("the cabinet would overlap {blocker}"),
            })
        );
        assert_eq!(s.document(), &before);
    }
    assert_eq!((s.revision(), s.journal.len()), (revision, journal_len));
    assert_eq!(s.undo_label(), Some("Set size.height"));
}

#[test]
fn a_depth_edit_checks_the_back_of_the_next_cabinet_in_room_space() {
    let mut s = job_session();
    let [near, far] = [(); 2].map(|_| base_cabinet(&mut s));
    s.apply_remote(&[
        Op::Set {
            id: far,
            key: "position.x".into(),
            old: Some(inches(24.0)),
            new: Some(inches(0.0)),
        },
        Op::Set {
            id: far,
            key: "position.z".into(),
            old: Some(inches(0.0)),
            new: Some(inches(24.0)),
        },
    ])
    .unwrap();
    for depth in [inches(23.0), inches(24.0)] {
        s.execute(
            "cabinet.set",
            json!({"id": near, "key": "size.depth", "value": depth}),
        )
        .unwrap();
    }
    let before = s.document().clone();
    assert_eq!(
        s.execute(
            "cabinet.set",
            json!({"id": near, "key": "size.depth", "value": {"length": 609_600_001}})
        ),
        Err(CommandError::BadParams {
            id: "cabinet.set".into(),
            msg: "the cabinet would overlap Base, 1 door".into(),
        })
    );
    assert_eq!(s.document(), &before);
}

#[test]
fn cabinet_set_takes_checked_lengths_and_free_text_choices() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "size.width", "value": {"length": 457_200_000}}),
    )
    .unwrap();
    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "type", "value": {"text": "sink base"}}),
    )
    .unwrap();
    let props = &s.document().get(cab).unwrap().props;
    assert_eq!(props["size.width"], inches(18.0));
    assert_eq!(props["type"], text("sink base"));

    assert_eq!(s.undo_label(), Some("Set type"));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.document().get(cab).unwrap().props["type"], text("base"));
}

#[test]
fn cabinet_set_takes_zero_toe_and_off_floor_and_up_to_20_shelves() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let edits = [
        ("toe.height", inches(0.0)),
        ("toe.setback", inches(0.0)),
        ("position.y", inches(54.0)),
        ("position.y", inches(0.0)),
        ("top", text("full top")),
        ("shelves", Value::Int(0)),
        ("shelves", Value::Int(20)),
    ];
    for (key, value) in edits {
        s.execute(
            "cabinet.set",
            json!({"id": cab, "key": key, "value": value}),
        )
        .unwrap();
        assert_eq!(s.document().get(cab).unwrap().props[key], value, "{key}");
    }
    assert_eq!(s.undo_label(), Some("Set shelves"));
}

#[test]
fn cabinet_set_rejects_values_that_break_the_cabinet() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let cases = [
        json!({"id": cab, "key": "size.width", "value": {"length": 0}}),
        json!({"id": cab, "key": "size.depth", "value": {"length": 0}}),
        json!({"id": cab, "key": "size.width", "value": {"length": -25_400_000}}),
        json!({"id": cab, "key": "position.y", "value": {"length": -1}}),
        json!({"id": cab, "key": "position.x", "value": {"length": 1}}),
        json!({"id": cab, "key": "position.z", "value": {"length": 1}}),
        json!({"id": cab, "key": "toe.height", "value": {"length": 5_000_000_001_i64}}),
        json!({"id": cab, "key": "toe.setback", "value": {"int": 3}}),
        json!({"id": cab, "key": "top", "value": {"int": 1}}),
        json!({"id": cab, "key": "shelves", "value": {"int": 21}}),
        json!({"id": cab, "key": "shelves", "value": {"int": -1}}),
        json!({"id": cab, "key": "shelves", "value": {"length": 1}}),
        json!({"id": cab, "key": "shelves", "value": {"text": "two"}}),
        json!({"id": cab, "key": "size.height", "value": {"length": 5_000_000_001_i64}}),
        json!({"id": cab, "key": "size.width", "value": {"text": "wide"}}),
        json!({"id": cab, "key": "name", "value": {"length": 1}}),
        json!({"id": cab, "key": "type", "value": {"int": 2}}),
        json!({"id": cab, "key": "size.width", "value": null}),
        json!({"id": cab, "key": "template_ref", "value": {"text": "wall"}}),
        json!({"id": cab, "key": "colour", "value": {"text": "red"}}),
        json!({"id": zone, "key": "size.width", "value": {"length": 1}}),
        json!({"id": MISSING, "key": "size.width", "value": {"length": 1}}),
    ];
    let before = s.document().clone();
    for p in cases {
        assert!(
            s.execute("cabinet.set", p.clone()).is_err(),
            "{p} should fail"
        );
        assert_eq!(s.document(), &before, "{p} must not change the document");
    }
    assert_eq!(s.undo_label(), Some("Create zone"));
}

fn toe_heights(s: &Session, cabs: &[EntityId]) -> Vec<Value> {
    cabs.iter()
        .map(|&id| s.document().get(id).unwrap().props["toe.height"].clone())
        .collect()
}

fn fixed_top_drawer(s: &mut Session, cabinet: EntityId) -> EntityId {
    let id = Opening::stack(s.document(), cabinet).unwrap()[0].0;
    s.execute(
        "opening.set",
        json!({"id": id, "kind": "drawer", "height": 152_400_000_i64}),
    )
    .unwrap();
    id
}

#[test]
fn bulk_top_drawer_height_changes_all_eligible_openings_as_one_undo_step() {
    let mut s = job_session();
    let cabs = [(); 2].map(|_| base_cabinet(&mut s));
    let opening_ids = cabs.map(|cabinet| fixed_top_drawer(&mut s, cabinet));
    s.execute(
        "opening.set_top_drawer_height_many",
        json!({"ids": opening_ids, "height": 203_200_000_i64}),
    )
    .unwrap();
    assert_eq!(s.undo_label(), Some("Set top drawer height"));
    assert_eq!(
        opening_ids.map(
            |id| Opening::read(s.document(), s.document().get(id).unwrap())
                .unwrap()
                .spec
                .height
        ),
        [Some(Length::from_inches_f64(8.0).unwrap()); 2]
    );

    s.undo().unwrap();
    assert_eq!(
        opening_ids.map(
            |id| Opening::read(s.document(), s.document().get(id).unwrap())
                .unwrap()
                .spec
                .height
        ),
        [Some(Length::from_inches_f64(6.0).unwrap()); 2]
    );
}

#[test]
fn bulk_top_drawer_height_validates_every_target_before_writing() {
    let mut s = job_session();
    let cabinet = base_cabinet(&mut s);
    let top = Opening::stack(s.document(), cabinet).unwrap()[0].0;
    let bottom = id_of(
        &s.execute(
            "opening.add",
            json!({"cabinet": cabinet, "kind": "drawer", "doors": 1, "height": 127_000_000_i64}),
        )
        .unwrap(),
    );
    s.execute(
        "opening.set",
        json!({"id": top, "kind": "drawer", "height": 152_400_000_i64}),
    )
    .unwrap();
    s.execute("opening.set", json!({"id": top, "kind": "doors"}))
        .unwrap();
    let before_door_rejection = s.document().clone();
    assert!(
        s.execute(
            "opening.set_top_drawer_height_many",
            json!({"ids": [top], "height": 203_200_000_i64})
        )
        .is_err()
    );
    assert_eq!(s.document(), &before_door_rejection);
    s.execute("opening.set", json!({"id": top, "kind": "drawer"}))
        .unwrap();
    let before = s.document().clone();
    for (ids, height) in [
        (json!([top, bottom]), 203_200_000_i64),
        (json!([top]), 0),
        (json!([top]), -1),
    ] {
        assert!(
            s.execute(
                "opening.set_top_drawer_height_many",
                json!({"ids": ids, "height": height})
            )
            .is_err()
        );
        assert_eq!(s.document(), &before);
    }
}

#[test]
fn selecting_every_cabinet_does_not_edit_kitchen_stock() {
    let mut s = job_session();
    let ids = [base_cabinet(&mut s), base_cabinet(&mut s)];
    let before = s.document().clone();
    let measured = Value::Length(Length::from_nm(18_000_001));
    s.execute(
        "cabinet.set_many",
        json!({"ids": ids, "key": "stock.drawer_box", "value": measured}),
    )
    .unwrap();
    for id in ids {
        let props = &s.document().get(id).unwrap().props;
        assert_eq!(props["stock.drawer_box"], measured);
        assert_eq!(props["stock.drawer_bottom"], inches(0.5));
    }
    assert_eq!(s.document().get(KITCHEN_ID), before.get(KITCHEN_ID));
    s.undo().unwrap();
    assert_eq!(s.document(), &before);
}

#[test]
fn kitchen_stock_edit_without_cabinets_sets_the_next_cabinet_starting_value() {
    let mut s = job_session();
    s.execute(
        "room.set_stock",
        json!({"key": "stock.back", "value": inches(0.5)}),
    )
    .unwrap();
    let cab = base_cabinet(&mut s);
    assert_eq!(
        s.document().get(cab).unwrap().props["stock.back"],
        inches(0.5)
    );
}

#[test]
fn invalid_stock_edits_change_nothing() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let before = s.document().clone();
    for (command, params) in [
        (
            "room.set_stock",
            json!({"key": "stock.back", "value": text("18 mm")}),
        ),
        (
            "room.set_stock",
            json!({"key": "stock.back", "value": inches(0.0)}),
        ),
        (
            "room.set_stock",
            json!({"key": "toe.height", "value": inches(1.0)}),
        ),
        (
            "cabinet.set",
            json!({"id": cab, "key": "stock.unknown", "value": inches(0.5)}),
        ),
        (
            "cabinet.set_many",
            json!({"ids": [cab, MISSING], "key": "stock.back", "value": inches(0.5)}),
        ),
    ] {
        assert!(matches!(
            s.execute(command, params),
            Err(CommandError::BadParams { .. } | CommandError::Doc(DocError::NotFound(_)))
        ));
        assert_eq!(s.document(), &before);
    }
}

#[test]
fn cabinet_set_many_sets_every_cabinet_as_one_undo_step() {
    let mut s = job_session();
    let cabs = [(); 3].map(|_| base_cabinet(&mut s));
    s.execute(
        "cabinet.set_many",
        json!({"ids": cabs, "key": "toe.height", "value": inches(3.0)}),
    )
    .unwrap();
    assert_eq!(toe_heights(&s, &cabs), vec![inches(3.0); 3]);
    assert_eq!(s.undo_label(), Some("Set toe.height"));

    s.undo().unwrap();
    assert_eq!(toe_heights(&s, &cabs), vec![inches(4.0); 3]);
    assert_eq!(s.undo_label(), Some("Create Base, 1 door"));
}

#[test]
fn cabinet_set_many_leaves_a_cabinet_already_holding_the_value_out_of_its_undo_step() {
    let mut s = job_session();
    let [changed, kept] = [(); 2].map(|_| base_cabinet(&mut s));
    s.execute(
        "cabinet.set",
        json!({"id": kept, "key": "toe.height", "value": inches(3.0)}),
    )
    .unwrap();
    s.execute(
        "cabinet.set_many",
        json!({"ids": [changed, kept], "key": "toe.height", "value": inches(3.0)}),
    )
    .unwrap();

    // Another user changes the cabinet this edit left alone, so undoing the edit has nothing there to conflict with.
    s.apply_remote(&[Op::Set {
        id: kept,
        key: "toe.height".into(),
        old: Some(inches(3.0)),
        new: Some(inches(2.0)),
    }])
    .unwrap();

    s.undo().unwrap();
    assert_eq!(
        toe_heights(&s, &[changed, kept]),
        [inches(4.0), inches(2.0)]
    );
}

#[test]
fn cabinet_set_many_that_changes_nothing_adds_no_undo_step() {
    let mut s = job_session();
    let cabs = [(); 2].map(|_| base_cabinet(&mut s));
    for ids in [json!(cabs), json!([])] {
        s.execute(
            "cabinet.set_many",
            json!({"ids": ids, "key": "toe.height", "value": inches(4.0)}),
        )
        .unwrap();
        assert_eq!(s.undo_label(), Some("Create Base, 1 door"), "{ids}");
    }
}

#[test]
fn cabinet_set_many_sets_a_cabinet_listed_twice_once() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.execute(
        "cabinet.set_many",
        json!({"ids": [cab, cab], "key": "toe.height", "value": inches(3.0)}),
    )
    .unwrap();
    s.undo().unwrap();
    assert_eq!(toe_heights(&s, &[cab]), [inches(4.0)]);
}

#[test]
fn cabinet_set_many_refuses_a_bad_value_property_or_id_and_changes_nothing() {
    let mut s = job_session();
    let [cab, other] = [(); 2].map(|_| base_cabinet(&mut s));
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let missing: EntityId = MISSING.parse().unwrap();
    let bad = |msg: String| {
        Err(CommandError::BadParams {
            id: "cabinet.set_many".into(),
            msg,
        })
    };
    let cases = [
        (
            json!({"ids": [cab, other], "key": "toe.height", "value": {"length": -1}}),
            bad("`toe.height` must be zero or more".into()),
        ),
        (
            json!({"ids": [cab, other], "key": "colour", "value": {"text": "red"}}),
            bad("no cabinet property `colour`".into()),
        ),
        (
            json!({"ids": [cab, zone, other], "key": "toe.height", "value": inches(3.0)}),
            bad(format!("{zone} is a zone, not a cabinet")),
        ),
        (
            json!({"ids": [cab, missing, other], "key": "toe.height", "value": inches(3.0)}),
            Err(CommandError::Doc(DocError::NotFound(missing))),
        ),
    ];
    let before = s.document().clone();
    for (p, expected) in cases {
        assert_eq!(s.execute("cabinet.set_many", p.clone()), expected, "{p}");
        assert_eq!(s.document(), &before, "{p} must not change the document");
    }
    assert_eq!(s.undo_label(), Some("Create zone"));
}

#[test]
fn cabinet_needs_a_template_from_the_library() {
    for template in ["base", "01a14f98-58bf-75ce-a7b2-000000000000", ""] {
        let mut s = job_session();
        let before = s.document().clone();
        let r = s.execute("cabinet.create", json!({ "template": template }));
        assert!(
            matches!(r, Err(CommandError::BadParams { .. })),
            "{template} should fail"
        );
        assert!(s.document() == &before && !s.can_undo());
    }
}

#[test]
fn cabinet_create_needs_a_room() {
    let mut s = session();
    assert!(!s.is_enabled("cabinet.create"));
    assert!(matches!(
        s.execute("cabinet.create", json!({"template": BASE_TEMPLATE})),
        Err(CommandError::Disabled { .. })
    ));
    assert!(job_session().is_enabled("cabinet.create"));
}

#[test]
fn generic_entity_commands_leave_cabinets_to_cabinet_commands() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let before = s.document().clone();
    let cases = [
        ("entity.create", json!({"kind": "cabinet"})),
        (
            "entity.set",
            json!({"id": cab, "key": "size.width", "value": {"text": "wide"}}),
        ),
        (
            "entity.set",
            json!({"id": cab, "key": "template_ref", "value": null}),
        ),
    ];
    for (id, p) in cases {
        assert!(s.execute(id, p.clone()).is_err(), "{id} {p} should fail");
        assert_eq!(
            s.document(),
            &before,
            "{id} {p} must not change the document"
        );
    }
}

/// A session on the job "Smith kitchen" whose IDs count down, so an order by ID runs opposite to creation order.
fn job_session_counting_down() -> Session {
    let job = Job::read(job_session().document()).unwrap();
    let mut next = u128::from(u32::MAX);
    let ids = Box::new(move || {
        next -= 1;
        EntityId::from_u128(next)
    });
    Session::open(job.document().unwrap(), ids)
}

fn opening_spec(kind: &str, doors: u8, height: Option<f64>) -> OpeningSpec {
    OpeningSpec {
        kind: kind.into(),
        doors,
        height: height.map(|h| Length::from_inches_f64(h).unwrap()),
    }
}

/// Adds an opening to the bottom of `cab` and returns its ID. A `None` height takes an equal share.
fn add_opening(s: &mut Session, cab: EntityId, spec: &OpeningSpec) -> EntityId {
    let mut p = json!({"cabinet": cab, "kind": spec.kind, "doors": spec.doors});
    if let Some(height) = spec.height {
        p["height"] = json!(height);
    }
    id_of(&s.execute("opening.add", p).unwrap())
}

/// `cab`'s openings top to bottom.
fn stack(s: &Session, cab: EntityId) -> Vec<(EntityId, OpeningSpec)> {
    Opening::stack(s.document(), cab)
        .unwrap()
        .into_iter()
        .map(|(id, o)| (id, o.spec))
        .collect()
}

#[test]
fn opening_add_puts_each_opening_at_the_bottom_of_its_cabinet() {
    let mut s = job_session_counting_down();
    let (cab, other) = (empty_base_cabinet(&mut s), empty_base_cabinet(&mut s));
    let specs = [
        opening_spec("drawer", 1, Some(6.0)),
        opening_spec("drawer", 1, None),
        opening_spec("doors", 2, None),
    ];
    let mut added = Vec::new();
    for spec in &specs {
        added.push((add_opening(&mut s, cab, spec), spec.clone()));
        add_opening(&mut s, other, &opening_spec("doors", 1, None));
    }
    assert_eq!(stack(&s, cab), added);
    assert_eq!(stack(&s, other).len(), 3);
    assert_eq!(s.undo_label(), Some("Add opening"));

    s.undo().unwrap();
    s.undo().unwrap();
    added.pop();
    assert_eq!(stack(&s, cab), added);
}

#[test]
fn openings_keep_the_order_they_were_added_in_however_many_there_are() {
    let mut s = job_session_counting_down();
    let cab = empty_base_cabinet(&mut s);
    let added: Vec<(EntityId, OpeningSpec)> = (1..=200)
        .map(|n| {
            let spec = opening_spec("drawer", 1, Some(f64::from(n) / 32.0));
            (add_opening(&mut s, cab, &spec), spec)
        })
        .collect();
    assert_eq!(stack(&s, cab), added);
}

#[test]
fn opening_add_takes_any_kind_and_refuses_values_that_break_the_opening() {
    let mut s = job_session();
    let cab = empty_base_cabinet(&mut s);
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let cases = [
        json!({"cabinet": cab, "kind": "doors", "doors": 0}),
        json!({"cabinet": cab, "kind": "doors", "doors": 3}),
        json!({"cabinet": cab, "kind": "doors", "doors": -1}),
        json!({"cabinet": cab, "kind": "drawer", "doors": 1, "height": 0}),
        json!({"cabinet": cab, "kind": "drawer", "doors": 1, "height": -25_400_000}),
        json!({"cabinet": cab, "kind": "drawer", "doors": 1, "height": 5_000_000_001_i64}),
        json!({"cabinet": cab, "kind": "drawer", "doors": 1, "height": "6\""}),
        json!({"cabinet": cab, "kind": "drawer", "doors": 1, "share": 2}),
        json!({"cabinet": cab, "kind": 2, "doors": 1}),
        json!({"cabinet": cab, "kind": "drawer"}),
        json!({"cabinet": cab, "doors": 1}),
        json!({"kind": "drawer", "doors": 1}),
        json!({"cabinet": zone, "kind": "drawer", "doors": 1}),
        json!({"cabinet": MISSING, "kind": "drawer", "doors": 1}),
    ];
    let before = s.document().clone();
    for p in cases {
        assert!(
            s.execute("opening.add", p.clone()).is_err(),
            "{p} should fail"
        );
        assert_eq!(s.document(), &before, "{p} must not change the document");
    }
    assert_eq!(s.undo_label(), Some("Create zone"));

    let tip_out = OpeningSpec {
        height: Some(MAX_LENGTH),
        ..opening_spec("tip-out", 2, None)
    };
    let id = add_opening(&mut s, cab, &tip_out);
    assert_eq!(stack(&s, cab), [(id, tip_out)]);
}

#[test]
fn opening_set_edits_kind_doors_and_height_in_place_as_undo_steps() {
    let mut s = job_session();
    let cab = empty_base_cabinet(&mut s);
    let top = add_opening(&mut s, cab, &opening_spec("drawer", 1, Some(6.0)));
    let bottom = add_opening(&mut s, cab, &opening_spec("doors", 1, None));
    let mut set = |p: Json| s.execute("opening.set", p).unwrap();
    set(json!({"id": bottom, "doors": 2}));
    set(json!({"id": top, "height": null}));
    set(json!({"id": bottom, "kind": "drawer", "height": nm(12.0)}));
    set(json!({"id": top, "kind": "drawer", "doors": 1}));
    assert_eq!(
        stack(&s, cab),
        [
            (top, opening_spec("drawer", 1, None)),
            (bottom, opening_spec("drawer", 2, Some(12.0))),
        ]
    );

    let steps = [
        (bottom, opening_spec("doors", 2, None)),
        (top, opening_spec("drawer", 1, Some(6.0))),
        (bottom, opening_spec("doors", 1, None)),
    ];
    for (id, spec) in steps {
        assert_eq!(s.undo_label(), Some("Edit opening"));
        s.undo().unwrap();
        let undone = stack(&s, cab);
        assert!(
            undone.contains(&(id, spec.clone())),
            "undo restores {spec:?}"
        );
    }
    assert_eq!(s.undo_label(), Some("Add opening"));
}

#[test]
fn opening_set_refuses_values_that_break_the_opening_and_changes_nothing() {
    let mut s = job_session();
    let cab = empty_base_cabinet(&mut s);
    let id = add_opening(&mut s, cab, &opening_spec("drawer", 1, Some(6.0)));
    let cases = [
        json!({"id": id, "doors": 0}),
        json!({"id": id, "doors": 3}),
        json!({"id": id, "height": 0}),
        json!({"id": id, "height": -25_400_000}),
        json!({"id": id, "height": 5_000_000_001_i64}),
        json!({"id": id, "height": {"length": 152_400_000}}),
        json!({"id": id, "kind": 2}),
        json!({"id": id, "share": 1}),
        json!({"id": id, "position": "a"}),
        json!({"id": id, "cabinet": cab}),
        json!({"id": cab, "doors": 2}),
        json!({"id": MISSING, "doors": 2}),
        json!({"doors": 2}),
    ];
    let before = s.document().clone();
    for p in cases {
        assert!(
            s.execute("opening.set", p.clone()).is_err(),
            "{p} should fail"
        );
        assert_eq!(s.document(), &before, "{p} must not change the document");
    }
    assert_eq!(s.undo_label(), Some("Add opening"));
}

#[test]
fn deleting_a_cabinet_deletes_its_openings_and_one_undo_restores_both() {
    let mut s = job_session();
    let (cab, kept) = (empty_base_cabinet(&mut s), empty_base_cabinet(&mut s));
    add_opening(&mut s, cab, &opening_spec("drawer", 1, Some(6.0)));
    add_opening(&mut s, cab, &opening_spec("doors", 2, None));
    let other = add_opening(&mut s, kept, &opening_spec("doors", 1, None));
    let before = s.document().clone();

    let deleted = s.execute("entity.delete", json!({"id": cab})).unwrap();
    assert_eq!(deleted["deleted"], 3);
    let left: Vec<EntityId> = Opening::all(s.document()).unwrap().into_keys().collect();
    assert_eq!(left, [other]);
    assert_eq!(s.undo_label(), Some("Delete cabinet"));
    s.undo().unwrap();
    assert_eq!(s.document(), &before);
}

#[test]
fn deleting_an_opening_leaves_the_rest_in_order_and_adding_still_goes_to_the_bottom() {
    let mut s = job_session_counting_down();
    let cab = empty_base_cabinet(&mut s);
    let [top, middle, bottom] = [6.0, 9.0, 12.0].map(|h| opening_spec("drawer", 1, Some(h)));
    let top = (add_opening(&mut s, cab, &top), top);
    let middle = add_opening(&mut s, cab, &middle);
    let bottom = (add_opening(&mut s, cab, &bottom), bottom);
    s.execute("entity.delete", json!({"id": middle})).unwrap();
    s.execute("entity.delete", json!({"id": bottom.0})).unwrap();
    let doors = opening_spec("doors", 2, None);
    let added = (add_opening(&mut s, cab, &doors), doors);
    assert_eq!(stack(&s, cab), [top, added]);
}

#[test]
fn generic_entity_commands_leave_openings_to_opening_commands() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let id = add_opening(&mut s, cab, &opening_spec("drawer", 1, None));
    let before = s.document().clone();
    let cases = [
        ("entity.create", json!({"kind": "opening", "parent": cab})),
        (
            "entity.set",
            json!({"id": id, "key": "doors", "value": {"int": 7}}),
        ),
        (
            "entity.set",
            json!({"id": id, "key": "position", "value": null}),
        ),
    ];
    for (command, p) in cases {
        assert!(
            s.execute(command, p.clone()).is_err(),
            "{command} {p} should fail"
        );
        assert_eq!(
            s.document(),
            &before,
            "{command} {p} must not change the document"
        );
    }
}

fn cabinet_parts(s: &mut Session, cab: EntityId) -> Json {
    s.execute("cabinet.parts", json!({"id": cab})).unwrap()
}

const DRAWER_TEMPLATE: &str = "01a14f98-58bf-75ce-a7b2-9ea3f4a14606";

#[test]
fn mvp_job_builds_and_reports_the_two_worked_example_cabinets() {
    let mut s = job_session();
    s.execute("job.set", json!({"name": "MVP kitchen"}))
        .unwrap();
    let door = id_of(
        &s.execute("cabinet.create", json!({"template": BASE_TEMPLATE}))
            .unwrap(),
    );
    let drawers = id_of(
        &s.execute("cabinet.create", json!({"template": DRAWER_TEMPLATE}))
            .unwrap(),
    );

    let cabinets = Cabinet::all(s.document()).unwrap();
    let placed = layout(
        &cabinets,
        &Opening::all(s.document()).unwrap(),
        JointDefaults::default(),
    );
    assert_eq!(
        placed
            .iter()
            .map(|c| (c.id, c.bounds.min[0]))
            .collect::<Vec<_>>(),
        [
            (door, Length::from_inches_f64(0.0).unwrap()),
            (drawers, Length::from_inches_f64(24.0).unwrap())
        ]
    );

    let side = |qty, depth, cabinets: &[u32]| {
        notched(line("Side", qty, 34.5, depth, "Front", cabinets), 4.0, 3.0)
    };
    let [bottom, front, rear, back, toe, shelf, door_front] = [
        line("Bottom", 1, 22.5, 23.25, "Front", &[1]),
        line("Front stretcher", 1, 22.5, 4.0, "Front", &[1]),
        line("Rear stretcher", 1, 22.5, 4.0, "—", &[1]),
        line("Back", 1, 30.5, 24.0, "—", &[1]),
        line("Toe kick", 1, 22.5, 4.0, "—", &[1]),
        line("Shelf", 1, 22.4375, 22.75, "Front", &[1]),
        line("Door", 1, 30.375, 23.875, "All 4", &[1]),
    ];
    let drawer_panels = |depth| {
        [
            line("Bottom", 1, 16.5, depth, "Front", &[2]),
            line("Front stretcher", 1, 16.5, 4.0, "Front", &[2]),
            line("Rear stretcher", 1, 16.5, 4.0, "—", &[2]),
            line("Back", 1, 30.5, 18.0, "—", &[2]),
            line("Toe kick", 1, 16.5, 4.0, "—", &[2]),
            line("Drawer front", 2, 17.875, 12.0625, "All 4", &[2]),
            line("Drawer front", 1, 17.875, 6.0, "All 4", &[2]),
        ]
    };
    let expected_door_panels = json!({"lines": [side(2,23.25,&[1]), bottom,front,rear,back,toe,shelf,door_front], "diagnostics": [], "ready": true});
    let expected_drawer_panels = |depth| {
        let mut lines = vec![side(2, depth, &[2])];
        lines.extend(drawer_panels(depth));
        json!({"lines": lines, "diagnostics": [], "ready": true})
    };
    let hardware = |s: &mut Session, ids: &[EntityId]| {
        s.execute("report.hardware", json!({"ids":ids})).unwrap()
    };
    let item = |name: &str, qty, spec: &str| json!({"item":name,"qty":qty,"spec":spec});
    let plate_name = "Blum Clip mounting plate, 0 mm";
    let hinges = item("Blum Clip Top Blumotion 110°, full overlay", 2, plate_name);
    let plates = item(plate_name, 2, plate_name);
    let pins = item("5 mm shelf pin", 4, "5 mm");
    let pulls = |qty| item("Hickory Hardware Bar Pulls", qty, "128 mm");
    let drawer_hardware = |length| {
        let drawer_box = |height| {
            item(
                "Drawer box",
                1,
                &format!("16 3/32\" W × {length}\" L × {height}\" H"),
            )
        };
        [
            item(
                "Blum Tandem 563H, full extension, for 5/8\" box sides",
                3,
                &format!("{length}\" pair"),
            ),
            item("Blum T51.1901 locking device, left and right", 3, "pair"),
            drawer_box("11"),
            drawer_box("10 1/2"),
            drawer_box("4 1/2"),
        ]
    };
    let expected_door_hardware = json!({"lines":[hinges,plates,pins,pulls(1)],"warnings":[]});
    let expected_drawer_hardware = |length| {
        let mut lines = drawer_hardware(length).to_vec();
        lines.push(pulls(3));
        json!({"lines":lines,"warnings":[]})
    };
    assert_eq!(report_panels(&mut s, &[door]), expected_door_panels);
    assert_eq!(hardware(&mut s, &[door]), expected_door_hardware);

    for (inside_depth, slide_length) in [(23.25, 21), (21.25, 18)] {
        if slide_length == 18 {
            s.execute(
                "cabinet.set",
                json!({"id":drawers,"key":"size.depth","value":{"length":nm(22.0)}}),
            )
            .unwrap();
        }
        assert_eq!(
            report_panels(&mut s, &[drawers]),
            expected_drawer_panels(inside_depth)
        );
        assert_eq!(
            hardware(&mut s, &[drawers]),
            expected_drawer_hardware(slide_length)
        );

        let [
            drawer_bottom,
            drawer_front_stretcher,
            drawer_rear,
            drawer_back,
            drawer_toe,
            large_fronts,
            small_front,
        ] = drawer_panels(inside_depth);
        let mut all_panels = if slide_length == 21 {
            vec![side(4, 23.25, &[1, 2])]
        } else {
            vec![side(2, 23.25, &[1]), side(2, 21.25, &[2])]
        };
        all_panels.extend([
            bottom.clone(),
            drawer_bottom,
            front.clone(),
            drawer_front_stretcher,
            rear.clone(),
            drawer_rear,
            back.clone(),
            drawer_back,
            toe.clone(),
            drawer_toe,
            shelf.clone(),
            door_front.clone(),
            large_fronts,
            small_front,
        ]);
        assert_eq!(
            report_panels(&mut s, &[drawers, door]),
            json!({"lines":all_panels, "diagnostics": [], "ready": true})
        );
        let mut all_hardware = vec![hinges.clone(), plates.clone()];
        all_hardware.extend(drawer_hardware(slide_length));
        all_hardware.extend([pins.clone(), pulls(4)]);
        assert_eq!(
            hardware(&mut s, &[drawers, door]),
            json!({"lines":all_hardware,"warnings":[]})
        );
    }
}

#[test]
fn changing_only_room_positions_leaves_numbers_parts_hardware_and_cut_list_unchanged() {
    let mut s = job_session();
    let door = base_cabinet(&mut s);
    let drawers = id_of(
        &s.execute("cabinet.create", json!({"template": DRAWER_TEMPLATE}))
            .unwrap(),
    );
    let parts_and_lists = |s: &mut Session| {
        [
            cabinet_parts(s, door),
            cabinet_parts(s, drawers),
            report_panels(s, &[door, drawers]),
            s.execute("report.hardware", json!({"ids": [door, drawers]}))
                .unwrap(),
        ]
    };
    let before = parts_and_lists(&mut s);
    assert_eq!(
        cabinet_corners(&s),
        [(door, [0, 0, 0]), (drawers, [609_600_000, 0, 0])]
    );

    let mut job = Job::read(s.document()).unwrap();
    job.cabinets.get_mut(&door).unwrap().spec.position.x = Length::from_nm(1_524_000_000);
    job.cabinets.get_mut(&drawers).unwrap().spec.position = CabinetPosition {
        x: Length::ZERO,
        y: Length::from_nm(1_587_500),
        z: Length::from_nm(396_875),
    };
    let mut reopened = Session::open(job.document().unwrap(), counting_ids());
    // Spatial order and one run changed, but the IDs still put the door cabinet first.
    assert_eq!(parts_and_lists(&mut reopened), before);
    assert_eq!(
        cabinet_corners(&reopened),
        [
            (door, [1_524_000_000, 0, 0]),
            (drawers, [0, 1_587_500, 396_875]),
        ]
    );
}

fn nm(inches: f64) -> i64 {
    Length::from_inches_f64(inches).unwrap().nm()
}

/// A part as `cabinet.parts` lists it, with sizes in inches.
fn part(name: &str, count: u32, length: f64, width: f64, band: &str) -> Json {
    json!({
        "name": name,
        "count": count,
        "length": nm(length),
        "width": nm(width),
        "thickness": nm(0.75),
        "band": band,
        "notch": null,
    })
}

fn notched(mut part: Json, height: f64, depth: f64) -> Json {
    part["notch"] = json!({"height": nm(height), "depth": nm(depth)});
    part
}

/// The worked example in "How the MVP cabinet is built" (`docs/decisions.md`).
#[test]
fn a_base_with_one_shelf_builds_the_worked_example_with_length_along_the_grain() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    assert_eq!(
        cabinet_parts(&mut s, cab),
        json!({
            "parts": [
                notched(part("Side", 2, 34.5, 23.25, "front"), 4.0, 3.0),
                part("Bottom", 1, 22.5, 23.25, "front"),
                part("Front stretcher", 1, 22.5, 4.0, "front"),
                part("Rear stretcher", 1, 22.5, 4.0, "none"),
                part("Back", 1, 30.5, 24.0, "none"),
                part("Toe kick", 1, 22.5, 4.0, "none"),
                part("Shelf", 1, 22.4375, 22.75, "front"),
                part("Door", 1, 30.375, 23.875, "all"),
            ],
            "warnings": [],
        })
    );
}

#[test]
fn a_full_top_and_no_toe_build_no_stretchers_toe_kick_or_notch() {
    let mut s = job_session();
    let cab = id_of(
        &s.execute("cabinet.create", json!({"template": WALL_TEMPLATE}))
            .unwrap(),
    );
    assert_eq!(
        cabinet_parts(&mut s, cab),
        json!({
            "parts": [
                part("Side", 2, 30.0, 11.25, "front"),
                part("Bottom", 1, 28.5, 11.25, "front"),
                part("Top", 1, 28.5, 11.25, "front"),
                part("Back", 1, 30.0, 30.0, "none"),
                part("Shelf", 2, 28.4375, 10.75, "front"),
                part("Door", 1, 29.875, 14.875, "all"),
                part("Door", 1, 29.875, 14.875, "all"),
            ],
            "warnings": [],
        })
    );
}

#[test]
fn doors_and_drawers_list_finished_dimensions_along_their_grain() {
    let mut s = job_session();
    let templates = s.execute("cabinet.templates", json!({})).unwrap();
    for (template, name, expected) in [
        (
            "Base, 2 doors",
            "Door",
            vec![part("Door", 1, 30.375, 17.875, "all"); 2],
        ),
        (
            "Base, 3 drawers",
            "Drawer front",
            vec![
                part("Drawer front", 1, 17.875, 6.0, "all"),
                part("Drawer front", 1, 17.875, 12.0625, "all"),
                part("Drawer front", 1, 17.875, 12.0625, "all"),
            ],
        ),
    ] {
        let template = templates["templates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == template)
            .unwrap();
        let cabinet = id_of(
            &s.execute("cabinet.create", json!({"template": template["id"]}))
                .unwrap(),
        );
        let parts = cabinet_parts(&mut s, cabinet);
        let fronts: Vec<_> = parts["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|part| part["name"] == name)
            .cloned()
            .collect();
        assert_eq!(fronts, expected);
        assert_eq!(parts["warnings"], json!([]));
    }
}

#[test]
fn oversized_doors_and_a_partly_fitting_stack_warn_without_rejecting_edits() {
    let mut s = job_session();
    let cabinet = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": cabinet, "key": "size.width", "value": {"length": nm(30.0)}}),
    )
    .unwrap();
    assert_eq!(
        cabinet_parts(&mut s, cabinet)["warnings"],
        json!(["A door is wider than 24 inches"])
    );

    add_opening(&mut s, cabinet, &opening_spec("drawer", 1, Some(6.0)));
    add_opening(&mut s, cabinet, &opening_spec("drawer", 1, Some(30.0)));
    let parts = cabinet_parts(&mut s, cabinet);
    assert_eq!(
        parts["warnings"],
        json!(["The opening stack does not fit on the cabinet face"])
    );
    let fronts: Vec<_> = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|part| part["name"] == "Drawer front" || part["name"] == "Door")
        .cloned()
        .collect();
    assert_eq!(fronts, [part("Drawer front", 1, 29.875, 6.0, "all")]);
}

#[test]
fn cabinet_parts_lists_stretchers_with_a_warning_until_they_fit() {
    let mut s = job_session();
    let cabinet = base_cabinet(&mut s);
    for (depth, warnings) in [
        (
            8.0,
            json!(["Cabinet is 3/4\" too shallow for the front and rear stretchers"]),
        ),
        (8.75, json!([])),
    ] {
        s.execute(
            "cabinet.set",
            json!({"id": cabinet, "key": "size.depth", "value": inches(depth)}),
        )
        .unwrap();
        let parts = cabinet_parts(&mut s, cabinet);
        assert_eq!(parts["warnings"], warnings);
        let stretchers: Vec<_> = parts["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|part| part["name"] == "Front stretcher" || part["name"] == "Rear stretcher")
            .cloned()
            .collect();
        assert_eq!(
            stretchers,
            [
                part("Front stretcher", 1, 22.5, 4.0, "front"),
                part("Rear stretcher", 1, 22.5, 4.0, "none")
            ]
        );
    }
}

#[test]
fn every_type_name_builds_the_same_parts() {
    let listed = session().execute("cabinet.templates", json!({})).unwrap();
    for t in listed["templates"].as_array().unwrap() {
        let mut s = job_session();
        let cab = id_of(
            &s.execute("cabinet.create", json!({"template": t["id"]}))
                .unwrap(),
        );
        let parts = cabinet_parts(&mut s, cab);
        for name in ["base", "wall", "tall", "vanity", "Sink base"] {
            s.execute(
                "cabinet.set",
                json!({"id": cab, "key": "type", "value": text(name)}),
            )
            .unwrap();
            assert_eq!(s.document().get(cab).unwrap().props["type"], text(name));
            assert_eq!(
                cabinet_parts(&mut s, cab),
                parts,
                "{} typed `{name}`",
                t["name"]
            );
        }
    }
}

#[test]
fn parts_that_work_out_to_zero_or_less_stay_off_with_a_warning() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "size.width", "value": inches(1.5)}),
    )
    .unwrap();
    assert_eq!(
        s.document().get(cab).unwrap().props["size.width"],
        inches(1.5)
    );
    assert_eq!(
        cabinet_parts(&mut s, cab),
        json!({
            "parts": [
                notched(part("Side", 2, 34.5, 23.25, "front"), 4.0, 3.0),
                part("Back", 1, 30.5, 1.5, "none"),
                part("Door", 1, 30.375, 1.375, "all"),
            ],
            "warnings": [
                "Bottom works out to 0\" × 23 1/4\", too small to cut",
                "Front stretcher works out to 0\" × 4\", too small to cut",
                "Rear stretcher works out to 0\" × 4\", too small to cut",
                "Toe kick works out to 0\" × 4\", too small to cut",
                "Shelf works out to -1/16\" × 22 3/4\", too small to cut",
            ],
        })
    );
}

#[test]
fn a_cabinet_with_no_shelves_lists_and_warns_of_none() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "shelves", "value": {"int": 0}}),
    )
    .unwrap();
    assert_eq!(
        cabinet_parts(&mut s, cab),
        json!({
            "parts": [
                notched(part("Side", 2, 34.5, 23.25, "front"), 4.0, 3.0),
                part("Bottom", 1, 22.5, 23.25, "front"),
                part("Front stretcher", 1, 22.5, 4.0, "front"),
                part("Rear stretcher", 1, 22.5, 4.0, "none"),
                part("Back", 1, 30.5, 24.0, "none"),
                part("Toe kick", 1, 22.5, 4.0, "none"),
                part("Door", 1, 30.375, 23.875, "all"),
            ],
            "warnings": [],
        })
    );

    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "size.width", "value": inches(1.5)}),
    )
    .unwrap();
    assert_eq!(
        cabinet_parts(&mut s, cab)["warnings"],
        json!([
            "Bottom works out to 0\" × 23 1/4\", too small to cut",
            "Front stretcher works out to 0\" × 4\", too small to cut",
            "Rear stretcher works out to 0\" × 4\", too small to cut",
            "Toe kick works out to 0\" × 4\", too small to cut",
        ])
    );
}

#[test]
fn a_top_the_parts_do_not_know_lists_no_top_with_a_warning() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": cab, "key": "top", "value": text("open")}),
    )
    .unwrap();
    assert_eq!(
        cabinet_parts(&mut s, cab),
        json!({
            "parts": [
                notched(part("Side", 2, 34.5, 23.25, "front"), 4.0, 3.0),
                part("Bottom", 1, 22.5, 23.25, "front"),
                part("Back", 1, 30.5, 24.0, "none"),
                part("Toe kick", 1, 22.5, 4.0, "none"),
                part("Shelf", 1, 22.4375, 22.75, "front"),
                part("Door", 1, 30.375, 23.875, "all"),
            ],
            "warnings": ["Top `open` is unknown, so no top or stretchers are listed"],
        })
    );
}

#[test]
fn cabinet_parts_stores_and_journals_nothing() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let (before, revision, journal) = (s.document().clone(), s.revision(), s.journal.clone());
    cabinet_parts(&mut s, cab);
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.journal, journal);
    assert_eq!(s.undo_label(), Some("Create Base, 1 door"));
}

#[test]
fn cabinet_parts_needs_a_readable_cabinet() {
    let mut s = job_session();
    let cab = base_cabinet(&mut s);
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let missing: EntityId = MISSING.parse().unwrap();
    let bad = |msg: String| {
        Err(CommandError::BadParams {
            id: "cabinet.parts".into(),
            msg,
        })
    };
    assert_eq!(
        s.execute("cabinet.parts", json!({"id": zone})),
        bad(format!("{zone} is a zone, not a cabinet"))
    );
    assert_eq!(
        s.execute("cabinet.parts", json!({"id": missing})),
        Err(CommandError::Doc(DocError::NotFound(missing)))
    );
    s.apply_remote(&[Op::Set {
        id: cab,
        key: "size.width".into(),
        old: Some(inches(24.0)),
        new: Some(text("wide")),
    }])
    .unwrap();
    assert_eq!(
        s.execute("cabinet.parts", json!({"id": cab})),
        bad(format!("cabinet {cab} has a value that cannot be read"))
    );
}

#[test]
fn job_set_renames_and_sets_status_as_undo_steps() {
    let mut s = job_session();
    assert!(!s.can_undo(), "opening a job is not an undo step");
    s.execute("job.set", json!({"name": "Smith kitchen"}))
        .unwrap();
    assert!(!s.can_undo(), "an unchanged name is not an undo step");

    s.execute("job.set", json!({"name": "  Smith kitchen and bath "}))
        .unwrap();
    s.execute("job.set", json!({"status": "on_hold"})).unwrap();
    assert_eq!(
        fields(&s),
        JobFields {
            name: "Smith kitchen and bath".into(),
            status: Status::OnHold,
        }
    );

    assert_eq!(s.undo_label(), Some("Set job status"));
    s.undo().unwrap();
    assert_eq!(fields(&s).status, Status::Quoting);
    assert_eq!(s.undo_label(), Some("Rename job"));
    s.undo().unwrap();
    assert_eq!(fields(&s).name, "Smith kitchen");
    assert!(!s.can_undo());
}

#[test]
fn job_set_rejects_fields_that_break_the_job() {
    let cases = [
        json!({"name": ""}),
        json!({"name": "   "}),
        json!({"name": 3}),
        json!({"status": "shipped"}),
        json!({"status": "On Hold"}),
        json!({"name": "Lee vanity", "status": "shipped"}),
        json!({"colour": "red"}),
    ];
    for p in cases {
        let mut s = job_session();
        let before = s.document().clone();
        assert!(s.execute("job.set", p.clone()).is_err(), "{p} should fail");
        assert_eq!(s.document(), &before, "{p} must not change the job");
        assert!(!s.can_undo());
    }
}

#[test]
fn job_set_needs_an_open_job() {
    let mut s = session();
    assert!(matches!(
        s.execute("job.set", json!({"name": "Smith kitchen"})),
        Err(CommandError::Disabled { .. })
    ));
}

#[test]
fn generic_commands_cannot_touch_the_job() {
    let mut s = job_session();
    let before = s.document().clone();
    let cases = [
        ("entity.create", json!({"kind": "job"})),
        (
            "entity.set",
            json!({"id": JOB_ID, "key": "name", "value": {"text": "Lee vanity"}}),
        ),
        ("entity.delete", json!({"id": JOB_ID})),
    ];
    for (id, p) in cases {
        assert!(s.execute(id, p.clone()).is_err(), "{id} {p} should fail");
        assert_eq!(s.document(), &before, "{id} {p} must not change the job");
    }
}

#[test]
fn generic_commands_cannot_touch_the_kitchen() {
    let mut s = job_session();
    base_cabinet(&mut s);
    let before = s.document().clone();
    let cases = [
        ("entity.create", json!({"kind": "room"})),
        (
            "entity.set",
            json!({"id": KITCHEN_ID, "key": "name", "value": {"text": "Pantry"}}),
        ),
        ("entity.delete", json!({"id": KITCHEN_ID})),
    ];
    for (id, p) in cases {
        assert!(s.execute(id, p.clone()).is_err(), "{id} {p} should fail");
        assert_eq!(
            s.document(),
            &before,
            "{id} {p} must not change the Kitchen"
        );
    }
}

#[test]
fn report_hardware_merges_selected_shelf_pins_without_journalling() {
    let mut s = job_session();
    let first = base_cabinet(&mut s);
    let second = base_cabinet(&mut s);
    let empty = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": empty, "key": "shelves", "value": {"int": 0}}),
    )
    .unwrap();
    for cabinet in [first, second, empty] {
        let openings = Opening::stack(s.document(), cabinet).unwrap();
        for (id, _) in openings {
            s.execute("entity.delete", json!({"id": id})).unwrap();
        }
    }
    let before = (s.document().clone(), s.revision(), s.journal.clone());
    let query = |s: &mut Session, ids: &[EntityId]| {
        s.execute("report.hardware", json!({"ids": ids})).unwrap()
    };
    assert_eq!(
        query(&mut s, &[empty]),
        json!({"lines": [], "warnings": []})
    );
    assert_eq!(
        query(&mut s, &[first, empty]),
        json!({"lines": [{"item": "5 mm shelf pin", "qty": 4, "spec": "5 mm"}], "warnings": []})
    );
    assert_eq!(
        query(&mut s, &[second, first, first]),
        json!({"lines": [{"item": "5 mm shelf pin", "qty": 8, "spec": "5 mm"}], "warnings": []})
    );
    assert_eq!(s.document(), &before.0);
    assert_eq!(s.revision(), before.1);
    assert_eq!(s.journal, before.2);
}

#[test]
fn report_hardware_counts_hinges_and_plates_per_door_and_warns_above_the_last_band() {
    let mut s = job_session();
    let base = base_cabinet(&mut s);
    let tall = empty_base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": tall, "key": "size.height", "value": {"length": nm(110.0)}}),
    )
    .unwrap();
    let report = |s: &mut Session, ids: &[EntityId]| {
        s.execute("report.hardware", json!({"ids": ids})).unwrap()
    };
    let hinge = "Blum Clip Top Blumotion 110°, full overlay";
    let plate = "Blum Clip mounting plate, 0 mm";
    let first_rows = |qty| {
        [
            json!({"item": hinge, "qty": qty, "spec": plate}),
            json!({"item": plate, "qty": qty, "spec": plate}),
        ]
    };
    let [hinge_row, plate_row] = first_rows(2);
    let expected_base = json!({"lines": [
        hinge_row, plate_row,
        {"item": "5 mm shelf pin", "qty": 4, "spec": "5 mm"},
        {"item": "Hickory Hardware Bar Pulls", "qty": 1, "spec": "128 mm"},
    ], "warnings": []});

    for (height, per_door, warns) in [
        (36.0, 2, false),
        (36.03125, 3, false),
        (64.0, 3, false),
        (64.03125, 4, false),
        (87.0, 4, false),
        (87.03125, 5, false),
        (98.0, 5, false),
        (98.03125, 5, true),
    ] {
        let opening = add_opening(&mut s, tall, &opening_spec("doors", 2, Some(height)));
        let both = report(&mut s, &[base, tall]);
        assert_eq!(
            &both["lines"].as_array().unwrap()[..2],
            &first_rows(2 + 2 * per_door),
            "{height} inch doors"
        );
        let expected_warnings = if warns {
            json!([{"cabinet": tall, "warning": "A door is over 98\" tall; 5 hinges are listed per door"}])
        } else {
            json!([])
        };
        assert_eq!(both["warnings"], expected_warnings, "{height} inch doors");
        assert_eq!(report(&mut s, &[base]), expected_base);
        s.execute("entity.delete", json!({"id": opening})).unwrap();
    }
}

#[test]
fn report_hardware_merges_pulls_by_spacing_on_generated_fronts() {
    let mut s = job_session();
    let door = base_cabinet(&mut s);
    let drawers = id_of(
        &s.execute(
            "cabinet.create",
            json!({"template": "01a14f98-58bf-75ce-a7b2-9ea3f4a14606"}),
        )
        .unwrap(),
    );
    let query = |s: &mut Session, ids: &[EntityId]| {
        let result = s.execute("report.hardware", json!({"ids": ids})).unwrap();
        result["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|line| line["item"] == "Hickory Hardware Bar Pulls")
            .cloned()
            .collect::<Vec<_>>()
    };
    let pull = |qty, spec| json!({"item": "Hickory Hardware Bar Pulls", "qty": qty, "spec": spec});
    assert_eq!(query(&mut s, &[door]), [pull(1, "128 mm")]);
    assert_eq!(query(&mut s, &[drawers]), [pull(3, "128 mm")]);
    assert_eq!(query(&mut s, &[door, drawers]), [pull(4, "128 mm")]);
    for (width, expected) in [
        (483_174_999, "128 mm"),
        (483_175_000, "160 mm"),
        (200_000_000, "96 mm"),
    ] {
        s.execute(
            "cabinet.set",
            json!({"id": drawers, "key": "size.width", "value": {"length": width}}),
        )
        .unwrap();
        assert_eq!(query(&mut s, &[drawers]), [pull(3, expected)]);
    }
}

#[test]
fn report_hardware_fits_slides_and_boxes_to_the_selected_drawer_openings() {
    let mut s = job_session();
    let other = base_cabinet(&mut s);
    let drawers = id_of(
        &s.execute(
            "cabinet.create",
            json!({"template": "01a14f98-58bf-75ce-a7b2-9ea3f4a14606"}),
        )
        .unwrap(),
    );
    let report = |s: &mut Session, cabinet| {
        s.execute("report.hardware", json!({"ids": [cabinet]}))
            .unwrap()
    };
    let slide = |qty, spec| json!({"item": "Blum Tandem 563H, full extension, for 5/8\" box sides", "qty": qty, "spec": spec});
    let locks =
        json!({"item": "Blum T51.1901 locking device, left and right", "qty": 3, "spec": "pair"});
    let drawer_box = |spec| json!({"item": "Drawer box", "qty": 1, "spec": spec});
    let pulls = json!({"item": "Hickory Hardware Bar Pulls", "qty": 3, "spec": "128 mm"});
    assert_eq!(
        report(&mut s, drawers),
        json!({"lines": [
        slide(3, "21\" pair"), locks,
        drawer_box("16 3/32\" W × 21\" L × 11\" H"),
        drawer_box("16 3/32\" W × 21\" L × 10 1/2\" H"),
        drawer_box("16 3/32\" W × 21\" L × 4 1/2\" H"), pulls,
    ], "warnings": []})
    );
    let set_size = |s: &mut Session, key, inches| {
        s.execute(
            "cabinet.set",
            json!({"id": drawers, "key": key, "value": {"length": nm(inches)}}),
        )
        .unwrap();
    };
    for (depth, expected) in [(22.5, "21\" pair"), (22.46875, "18\" pair")] {
        set_size(&mut s, "size.depth", depth);
        assert_eq!(report(&mut s, drawers)["lines"][0], slide(3, expected));
    }
    set_size(&mut s, "size.width", 1.75);
    let narrow = report(&mut s, drawers);
    assert_eq!(narrow["lines"].as_array().unwrap().len(), 3);
    assert_eq!(narrow["lines"][0], slide(3, "18\" pair"));
    assert_eq!(narrow["lines"][1], locks);
    assert_eq!(
        narrow["warnings"],
        json!([{"cabinet": drawers, "warning": "A drawer box does not fit and is omitted"}])
    );
    set_size(&mut s, "size.depth", 10.0);
    let panels = report_panels(&mut s, &[drawers]);
    assert_eq!(panels["diagnostics"], json!([]));
    assert_eq!(panels["ready"], true);
    let shallow = report(&mut s, drawers);
    assert_eq!(shallow["lines"].as_array().unwrap().len(), 1);
    assert_eq!(
        shallow["warnings"],
        json!([{"cabinet": drawers, "warning": "No Library slide fits this cabinet's drawers; slides, locking devices and boxes are omitted"}])
    );
    let door = report(&mut s, other);
    assert_eq!(door["lines"].as_array().unwrap().len(), 4);
    assert_eq!(door["warnings"], json!([]));
}

fn report_panels(s: &mut Session, ids: &[EntityId]) -> Json {
    s.execute("report.panels", json!({"ids": ids})).unwrap()
}

/// A line as `report.panels` lists it, with sizes in inches.
fn line(part: &str, qty: u32, length: f64, width: f64, band: &str, cabinets: &[u32]) -> Json {
    json!({
        "part": part,
        "qty": qty,
        "length": nm(length),
        "width": nm(width),
        "thickness": nm(0.75),
        "band": band,
        "notch": null,
        "cabinets": cabinets,
    })
}

#[test]
fn report_panels_scopes_omissions_and_advisories_by_cabinet() {
    let mut s = job_session();
    let fronts = base_cabinet(&mut s);
    add_opening(&mut s, fronts, &opening_spec("drawer", 1, Some(6.0)));
    add_opening(&mut s, fronts, &opening_spec("drawer", 1, Some(30.0)));
    let shelves = base_cabinet(&mut s);
    let wide = base_cabinet(&mut s);
    for (id, key, value) in [
        (shelves, "size.height", inches(12.0)),
        (shelves, "shelves", Value::Int(20)),
        (wide, "size.width", inches(30.0)),
    ] {
        s.execute("cabinet.set", json!({"id": id, "key": key, "value": value}))
            .unwrap();
    }
    let omissions = json!([
        {"cabinet": fronts, "number": 1, "code": "opening_stack_does_not_fit", "message": "The opening stack does not fit on the cabinet face"},
        {"cabinet": shelves, "number": 2, "code": "shelf_stack_does_not_fit", "message": "The shelf stack does not fit inside the cabinet; shelves are omitted"},
    ]);
    for id in [fronts, shelves] {
        let single = report_panels(&mut s, &[id]);
        assert_eq!(single["ready"], false);
        assert_eq!(single["lines"][0]["part"], "Side");
    }
    let report = report_panels(&mut s, &[shelves, fronts, shelves]);
    assert_eq!(report["diagnostics"], omissions);
    assert_eq!(report["ready"], false);
    let lines = report["lines"].as_array().unwrap();
    let rows = |part: &str| {
        lines
            .iter()
            .filter(|row| row["part"] == part)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows("Drawer front"),
        [&line("Drawer front", 1, 23.875, 6.0, "All 4", &[1])]
    );
    assert_eq!(
        rows("Shelf"),
        [&line("Shelf", 1, 22.4375, 22.75, "Front", &[1])]
    );
    let advisory = report_panels(&mut s, &[wide]);
    assert_eq!(advisory["ready"], true);
    assert_eq!(
        advisory["diagnostics"],
        json!([
            {"cabinet": wide, "number": 3, "code": "wide_door", "message": "A door is wider than 24 inches"}
        ])
    );
    assert_eq!(
        report_panels(&mut s, &[]),
        json!({"lines": [], "diagnostics": [], "ready": false})
    );
}

#[test]
fn report_panels_keeps_each_invalid_part_even_when_no_line_survives() {
    let mut s = job_session();
    let cabinet = base_cabinet(&mut s);
    for key in ["size.height", "size.width", "size.depth"] {
        s.execute(
            "cabinet.set",
            json!({"id": cabinet, "key": key, "value": inches(0.5)}),
        )
        .unwrap();
    }
    let report = report_panels(&mut s, &[cabinet, cabinet]);
    assert_eq!(report["lines"], json!([]));
    assert_eq!(report["ready"], false);
    let codes: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "part_too_small",
            "part_too_small",
            "stretcher_depth_conflict",
            "part_too_small",
            "part_too_small",
            "part_too_small",
            "toe_reaches_cabinet_height",
            "toe_setback_too_deep",
            "part_too_small",
            "shelf_stack_does_not_fit",
            "opening_stack_does_not_fit"
        ]
    );
}

#[test]
fn report_panels_keeps_distinct_toe_notches_on_otherwise_identical_sides() {
    let mut s = job_session();
    let first = base_cabinet(&mut s);
    let second = base_cabinet(&mut s);
    s.execute(
        "cabinet.set",
        json!({"id": second, "key": "toe.setback", "value": inches(2.0)}),
    )
    .unwrap();
    let report = report_panels(&mut s, &[first, second]);
    let sides: Vec<_> = report["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["part"] == "Side")
        .cloned()
        .collect();
    assert_eq!(
        sides,
        [
            notched(line("Side", 2, 34.5, 23.25, "Front", &[2]), 4.0, 2.0),
            notched(line("Side", 2, 34.5, 23.25, "Front", &[1]), 4.0, 3.0),
        ]
    );
}

#[test]
fn report_panels_merges_the_chosen_cabinets_numbered_across_the_job_in_creation_order() {
    let mut s = job_session();
    let first = base_cabinet(&mut s);
    s.execute("cabinet.create", json!({"template": WALL_TEMPLATE}))
        .unwrap();
    let third = base_cabinet(&mut s);
    assert_eq!(
        report_panels(&mut s, &[third, first]),
        json!({
            "diagnostics": [],
            "ready": true,
            "lines": [
                notched(line("Side", 4, 34.5, 23.25, "Front", &[1, 3]), 4.0, 3.0),
                line("Bottom", 2, 22.5, 23.25, "Front", &[1, 3]),
                line("Front stretcher", 2, 22.5, 4.0, "Front", &[1, 3]),
                line("Rear stretcher", 2, 22.5, 4.0, "—", &[1, 3]),
                line("Back", 2, 30.5, 24.0, "—", &[1, 3]),
                line("Toe kick", 2, 22.5, 4.0, "—", &[1, 3]),
                line("Shelf", 2, 22.4375, 22.75, "Front", &[1, 3]),
                line("Door", 2, 30.375, 23.875, "All 4", &[1, 3]),
            ],
        })
    );
}

#[test]
fn report_panels_tracks_correction_and_undo_without_changing_the_job() {
    let mut s = job_session();
    let valid = base_cabinet(&mut s);
    let shallow = base_cabinet(&mut s);
    let depth = |s: &mut Session, value| {
        s.execute(
            "cabinet.set",
            json!({"id": shallow, "key": "size.depth", "value": inches(value)}),
        )
        .unwrap();
    };
    depth(&mut s, 8.0);
    let both = [valid, shallow];
    let (before, revision, journal) = (s.document().clone(), s.revision(), s.journal.clone());
    let blocked = report_panels(&mut s, &both);
    assert_eq!(blocked["ready"], false);
    assert_eq!(
        blocked["diagnostics"][0]["code"],
        "stretcher_depth_conflict"
    );
    assert_eq!(blocked["diagnostics"][0]["cabinet"], json!(shallow));
    assert_eq!(report_panels(&mut s, &[valid])["ready"], true);
    assert_eq!(s.document(), &before);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.journal, journal);

    depth(&mut s, 8.75);
    assert_eq!(report_panels(&mut s, &both)["ready"], true);
    s.undo().unwrap();
    assert_eq!(report_panels(&mut s, &both), blocked);
}

#[test]
fn report_panels_blocks_front_stock_that_overflows_the_outer_depth() {
    let mut s = job_session();
    let cabinet = base_cabinet(&mut s);
    let limit = i64::MAX - nm(24.0);
    for thickness in [limit, limit + 1] {
        s.execute(
            "cabinet.set",
            json!({
                "id": cabinet, "key": "stock.front", "value": {"length": thickness}
            }),
        )
        .unwrap();
        let report = report_panels(&mut s, &[cabinet]);
        let door = report["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["part"] == "Door");
        if thickness == limit {
            assert_eq!(report["ready"], true);
            assert_eq!(door.unwrap()["thickness"], limit);
        } else {
            assert_eq!(report["ready"], false);
            assert_eq!(report["diagnostics"][0]["code"], "front_depth_overflow");
            assert_eq!(door, None);
        }
    }
}

#[test]
fn report_panels_refuses_what_it_cannot_read_or_number() {
    let mut s = job_session();
    let zone = id_of(&s.execute("entity.create", json!({"kind": "zone"})).unwrap());
    let broken = base_cabinet(&mut s);
    let wall = id_of(
        &s.execute("cabinet.create", json!({"template": WALL_TEMPLATE}))
            .unwrap(),
    );
    let missing: EntityId = MISSING.parse().unwrap();
    s.apply_remote(&[Op::Set {
        id: broken,
        key: "size.width".into(),
        old: Some(inches(24.0)),
        new: Some(text("wide")),
    }])
    .unwrap();
    let bad = |msg: String| {
        Err(CommandError::BadParams {
            id: "report.panels".into(),
            msg,
        })
    };
    assert_eq!(
        s.execute("report.panels", json!({"ids": [wall, zone]})),
        bad(format!("{zone} is a zone, not a cabinet"))
    );
    assert_eq!(
        s.execute("report.panels", json!({"ids": [wall, missing]})),
        Err(CommandError::Doc(DocError::NotFound(missing)))
    );
    assert_eq!(
        s.execute("report.panels", json!({"ids": [wall, broken]})),
        bad(format!("cabinet {broken} has a value that cannot be read"))
    );
    // Numbers count every cabinet in the job, so one that cannot be read stops the rest too.
    assert_eq!(
        s.execute("report.panels", json!({"ids": [wall]})),
        bad(format!("cabinet {broken} has a value that cannot be read"))
    );
    s.apply_remote(&[Op::Set {
        id: broken,
        key: "size.width".into(),
        old: Some(text("wide")),
        new: Some(inches(24.0)),
    }])
    .unwrap();
    assert_eq!(
        report_panels(&mut s, &[wall])["lines"][0],
        line("Side", 2, 30.0, 11.25, "Front", &[2])
    );
}
