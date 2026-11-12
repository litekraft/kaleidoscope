//! The app's SQLite database, through Diesel. Its schema is the native format: the migrations in `apps/kaleidoscope/migrations/`, recorded in Diesel's `__diesel_schema_migrations` table (see `docs/decisions.md`).

mod columns;
mod schema;

use std::collections::BTreeMap;
use std::env::{home_dir, var_os};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use diesel::migration::MigrationSource;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};
use diesel::sqlite::Sqlite;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Cabinet, Job, KITCHEN, Room, Spec, Status};
use uuid::Uuid;

use self::columns::{DbSpec, DbStatus, DbUuid};
use self::schema::{cabinet, job, room};

const FILE: &str = "kaleidoscope.db";

/// A released migration never changes; schema changes are new migrations.
const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

/// Where the OS keeps per-user app data, or `None` if it has nowhere.
pub fn default_path() -> Option<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        home_dir().map(|h| h.join("Library/Application Support/Kaleidoscope"))
    } else if cfg!(windows) {
        var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Kaleidoscope"))
    } else {
        var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|d| d.is_absolute())
            .or_else(|| home_dir().map(|h| h.join(".local/share")))
            .map(|d| d.join("kaleidoscope"))
    };
    dir.map(|d| d.join(FILE))
}

#[derive(Debug)]
pub enum StoreError {
    Connect(ConnectionError),
    Query(diesel::result::Error),
    Migration(Box<dyn Error + Send + Sync>),
    /// The database has a migration this app does not know, most likely from a newer Kaleidoscope. It is left untouched.
    UnknownMigration(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Connect(e) => write!(f, "cannot open the job database: {e}"),
            StoreError::Query(e) => write!(f, "job database error: {e}"),
            StoreError::Migration(e) => write!(f, "cannot update the job database: {e}"),
            StoreError::UnknownMigration(v) => write!(
                f,
                "the job database has schema change {v}, which this Kaleidoscope does not know. It may have been written by a newer Kaleidoscope."
            ),
        }
    }
}

impl From<ConnectionError> for StoreError {
    fn from(e: ConnectionError) -> Self {
        StoreError::Connect(e)
    }
}

impl From<diesel::result::Error> for StoreError {
    fn from(e: diesel::result::Error) -> Self {
        StoreError::Query(e)
    }
}

impl From<Box<dyn Error + Send + Sync>> for StoreError {
    fn from(e: Box<dyn Error + Send + Sync>) -> Self {
        StoreError::Migration(e)
    }
}

/// What the job list shows, read without loading the job itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSummary {
    pub id: Uuid,
    pub name: String,
    pub status: Status,
    pub updated_at: i64,
    /// How many cabinets the job has of each type.
    pub cabinets: BTreeMap<String, u32>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = job, check_for_backend(Sqlite))]
struct JobRow {
    #[diesel(deserialize_as = DbUuid)]
    id: Uuid,
    name: String,
    #[diesel(deserialize_as = DbStatus)]
    status: Status,
    updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = job)]
struct NewJob<'a> {
    #[diesel(serialize_as = DbUuid)]
    id: Uuid,
    name: &'a str,
    #[diesel(serialize_as = DbStatus)]
    status: Status,
    created_at: i64,
    updated_at: i64,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = room, check_for_backend(Sqlite))]
struct RoomRow {
    #[diesel(deserialize_as = DbUuid)]
    id: Uuid,
    name: String,
}

#[derive(Insertable)]
#[diesel(table_name = room)]
struct NewRoom<'a> {
    #[diesel(serialize_as = DbUuid)]
    id: Uuid,
    #[diesel(serialize_as = DbUuid)]
    job_id: Uuid,
    name: &'a str,
}

/// How many cabinets of one type one job has. A spec without a readable type counts under the empty type.
#[derive(QueryableByName)]
struct CabinetCount {
    #[diesel(sql_type = Text, deserialize_as = DbUuid)]
    job_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    cabinet_type: Option<String>,
    #[diesel(sql_type = BigInt)]
    count: i64,
}

/// One cabinet of one job, as the `cabinet` table holds it.
#[derive(Queryable, Selectable, Insertable)]
#[diesel(table_name = cabinet, check_for_backend(Sqlite))]
struct CabinetRow {
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    id: Uuid,
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    job_id: Uuid,
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    room_id: Uuid,
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    template_ref: Uuid,
    #[diesel(serialize_as = DbSpec, deserialize_as = DbSpec)]
    spec: Spec,
}

impl CabinetRow {
    fn new(job_id: Uuid, room_id: Uuid, id: EntityId, c: &Cabinet) -> Self {
        CabinetRow {
            id: id.uuid(),
            job_id,
            room_id,
            template_ref: c.template_ref,
            spec: c.spec.clone(),
        }
    }

    fn into_cabinet(self) -> (EntityId, Cabinet) {
        let cabinet = Cabinet {
            template_ref: self.template_ref,
            spec: self.spec,
        };
        (EntityId::from_uuid(self.id), cabinet)
    }
}

pub struct Store {
    conn: SqliteConnection,
}

impl Store {
    /// Opens the database at `path`, creating it if needed, and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let url = path.to_str().ok_or_else(|| {
            StoreError::Connect(ConnectionError::InvalidConnectionUrl(format!(
                "{} is not valid UTF-8",
                path.display()
            )))
        })?;
        Store::connect(url)
    }

    fn connect(url: &str) -> Result<Self, StoreError> {
        let mut conn = SqliteConnection::establish(url)?;
        refuse_unknown_migrations(&mut conn)?;
        conn.run_pending_migrations(MIGRATIONS)?;
        Ok(Store { conn })
    }

    /// `now` is Unix time in milliseconds. A new job starts as [`Status::Quoting`] with one room, its Kitchen.
    pub fn create_job(&mut self, id: Uuid, name: &str, now: i64) -> Result<(), StoreError> {
        let kitchen = Uuid::now_v7();
        self.conn.transaction(|conn| {
            diesel::insert_into(job::table)
                .values(NewJob {
                    id,
                    name,
                    status: Status::default(),
                    created_at: now,
                    updated_at: now,
                })
                .execute(conn)?;
            diesel::insert_into(room::table)
                .values(NewRoom {
                    id: kitchen,
                    job_id: id,
                    name: KITCHEN,
                })
                .execute(conn)?;
            Ok::<(), diesel::result::Error>(())
        })?;
        Ok(())
    }

    pub fn job(&mut self, id: Uuid) -> Result<Job, StoreError> {
        let (name, status) = job::table
            .find(DbUuid::from(id))
            .select((job::name, job::status))
            .first::<(String, DbStatus)>(&mut self.conn)?;
        Ok(Job {
            name,
            status: status.into(),
        })
    }

    /// The job's Kitchen, where its cabinets stand.
    pub fn kitchen(&mut self, job_id: Uuid) -> Result<Room, StoreError> {
        let row = room::table
            .filter(room::job_id.eq(DbUuid::from(job_id)))
            .filter(room::name.eq(KITCHEN))
            .select(RoomRow::as_select())
            .first(&mut self.conn)?;
        Ok(Room {
            id: EntityId::from_uuid(row.id),
            name: row.name,
        })
    }

    /// A job's cabinets, keyed by their entity IDs. A cabinet that `cabinet.set` would refuse, such as one edited outside the app, is an error.
    pub fn cabinets(&mut self, job_id: Uuid) -> Result<BTreeMap<EntityId, Cabinet>, StoreError> {
        cabinet::table
            .filter(cabinet::job_id.eq(DbUuid::from(job_id)))
            .select(CabinetRow::as_select())
            .load(&mut self.conn)?
            .into_iter()
            .map(|row| {
                let (id, cabinet) = row.into_cabinet();
                cabinet.check().map(|()| (id, cabinet)).map_err(|e| {
                    StoreError::Query(diesel::result::Error::DeserializationError(
                        format!("cabinet {id}: {e}").into(),
                    ))
                })
            })
            .collect()
    }

    /// Saves a job's fields and replaces its cabinets in one transaction, as changed at `now`, which moves it to the top of the job list.
    pub fn save_job(
        &mut self,
        id: Uuid,
        fields: &Job,
        cabinets: &BTreeMap<EntityId, Cabinet>,
        now: i64,
    ) -> Result<(), StoreError> {
        let room = self.kitchen(id)?.id.uuid();
        let rows: Vec<CabinetRow> = cabinets
            .iter()
            .map(|(&cabinet_id, c)| CabinetRow::new(id, room, cabinet_id, c))
            .collect();
        self.conn.transaction(|conn| {
            let updated = diesel::update(job::table.find(DbUuid::from(id)))
                .set((
                    job::name.eq(&fields.name),
                    job::status.eq(DbStatus::from(fields.status)),
                    job::updated_at.eq(now),
                ))
                .execute(conn)?;
            if updated == 0 {
                return Err(diesel::result::Error::NotFound);
            }
            diesel::delete(cabinet::table.filter(cabinet::job_id.eq(DbUuid::from(id))))
                .execute(conn)?;
            if !rows.is_empty() {
                diesel::insert_into(cabinet::table)
                    .values(rows)
                    .execute(conn)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Most recently changed first.
    pub fn jobs(&mut self) -> Result<Vec<JobSummary>, StoreError> {
        let mut cabinets: BTreeMap<Uuid, BTreeMap<String, u32>> = BTreeMap::new();
        for row in diesel::sql_query(
            "SELECT job_id, json_extract(spec, '$.type') AS cabinet_type, COUNT(*) AS count
             FROM cabinet GROUP BY job_id, cabinet_type",
        )
        .load::<CabinetCount>(&mut self.conn)?
        {
            let count = cabinets
                .entry(row.job_id)
                .or_default()
                .entry(row.cabinet_type.unwrap_or_default())
                .or_default();
            *count = count.saturating_add(u32::try_from(row.count).unwrap_or(u32::MAX));
        }
        Ok(job::table
            .select(JobRow::as_select())
            .order((job::updated_at.desc(), job::id.desc()))
            .load(&mut self.conn)?
            .into_iter()
            .map(|row| JobSummary {
                cabinets: cabinets.remove(&row.id).unwrap_or_default(),
                id: row.id,
                name: row.name,
                status: row.status,
                updated_at: row.updated_at,
            })
            .collect())
    }
}

fn refuse_unknown_migrations(conn: &mut SqliteConnection) -> Result<(), StoreError> {
    let known: Vec<String> = MigrationSource::<Sqlite>::migrations(&MIGRATIONS)?
        .iter()
        .map(|m| m.name().version().to_string())
        .collect();
    for applied in conn.applied_migrations()? {
        let applied = applied.to_string();
        if !known.contains(&applied) {
            return Err(StoreError::UnknownMigration(applied));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use diesel::connection::SimpleConnection;
    use diesel::migration::MigrationConnection;
    use diesel::sql_types::{BigInt, Text};

    use super::*;
    use kaleidoscope_core::Length;
    use kaleidoscope_model::{Size, Toe};

    /// A database file of its own, deleted when the test ends.
    struct TempDb(PathBuf);

    impl TempDb {
        fn new() -> Self {
            TempDb(std::env::temp_dir().join(format!("kaleidoscope-test-{}.db", Uuid::now_v7())))
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn in_memory() -> Store {
        Store::connect(":memory:").unwrap()
    }

    fn room_of(store: &mut Store, job_id: Uuid) -> Uuid {
        diesel::sql_query("SELECT room_id AS id FROM cabinet WHERE job_id = ?")
            .bind::<Text, _>(job_id.to_string())
            .load::<RoomId>(&mut store.conn)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .next()
            .unwrap()
    }

    fn insert(store: &mut Store, id: &str, status: &str, updated_at: i64) -> QueryResult<usize> {
        diesel::sql_query("INSERT INTO job VALUES (?, 'Job', ?, 0, ?)")
            .bind::<Text, _>(id)
            .bind::<Text, _>(status)
            .bind::<BigInt, _>(updated_at)
            .execute(&mut store.conn)
    }

    #[derive(QueryableByName)]
    struct RoomId {
        #[diesel(sql_type = Text, deserialize_as = DbUuid)]
        id: Uuid,
    }

    fn table_count(store: &mut Store, table: &str) -> i64 {
        #[derive(QueryableByName)]
        struct Count {
            #[diesel(sql_type = BigInt)]
            count: i64,
        }
        diesel::sql_query(format!("SELECT COUNT(*) AS count FROM {table}"))
            .load::<Count>(&mut store.conn)
            .unwrap()
            .first()
            .map(|c| c.count)
            .unwrap_or(0)
    }

    fn summary(
        id: Uuid,
        name: &str,
        status: Status,
        updated_at: i64,
        cabinets: &[(&str, u32)],
    ) -> JobSummary {
        JobSummary {
            id,
            name: name.into(),
            status,
            updated_at,
            cabinets: cabinets.iter().map(|&(t, n)| (t.into(), n)).collect(),
        }
    }

    #[test]
    fn jobs_persist_across_opens_newest_first() {
        let db = TempDb::new();
        let (kitchen, vanity) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut store = Store::open(&db.0).unwrap();
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        drop(store);

        assert_eq!(
            Store::open(&db.0).unwrap().jobs().unwrap(),
            [
                summary(vanity, "Lee vanity", Status::Quoting, 2_000, &[]),
                summary(kitchen, "Smith kitchen", Status::Quoting, 1_000, &[]),
            ]
        );
    }

    fn quoting(name: &str) -> Job {
        Job {
            name: name.into(),
            status: Status::Quoting,
        }
    }

    fn cabinet(name: &str, width_mm: i64) -> Cabinet {
        Cabinet {
            template_ref: Uuid::from_u128(9),
            spec: Spec {
                name: name.into(),
                cabinet_type: "base".into(),
                size: Size {
                    width: Length::from_mm(width_mm).unwrap(),
                    height: Length::from_nm(876_300_000),
                    depth: Length::from_nm(609_600_000),
                },
                toe: Toe {
                    height: Length::from_nm(101_600_000),
                    setback: Length::from_nm(76_200_000),
                },
                top: "stretchers".into(),
                shelves: 1,
                elevation: Length::ZERO,
            },
        }
    }

    /// Writes a cabinet row directly, past the store's own checks.
    fn insert_cabinet(
        store: &mut Store,
        id: u128,
        job_id: Uuid,
        room_id: Uuid,
        spec: &str,
    ) -> QueryResult<usize> {
        diesel::sql_query(
            "INSERT INTO cabinet (id, job_id, room_id, template_ref, spec) VALUES (?, ?, ?, ?, ?)",
        )
        .bind::<Text, _>(Uuid::from_u128(id).to_string())
        .bind::<Text, _>(job_id.to_string())
        .bind::<Text, _>(room_id.to_string())
        .bind::<Text, _>(Uuid::from_u128(9).to_string())
        .bind::<Text, _>(spec)
        .execute(&mut store.conn)
    }

    const SINK_BASE_SPEC: &str = r#"{"name":"Sink base","type":"base","size":{"width":914000000,"height":876300000,"depth":609600000},"toe":{"height":101600000,"setback":76200000},"top":"stretchers","shelves":1,"elevation":0}"#;

    #[test]
    fn a_new_job_has_exactly_one_kitchen() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();

        let room = store.kitchen(kitchen).unwrap();
        assert_eq!(room.name, KITCHEN);
        let rooms: Vec<Uuid> = diesel::sql_query("SELECT id FROM room WHERE job_id = ?")
            .bind::<Text, _>(kitchen.to_string())
            .load::<RoomId>(&mut store.conn)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(rooms, [room.id.uuid()]);
    }

    #[test]
    fn a_saved_cabinet_keeps_its_kitchen_link() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let room = store.kitchen(kitchen).unwrap();
        let cabinets = BTreeMap::from([(EntityId::from_u128(10), cabinet("Sink base", 914))]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &cabinets, 0)
            .unwrap();

        assert_eq!(room_of(&mut store, kitchen), room.id.uuid());
    }

    #[test]
    fn deleting_a_job_deletes_its_kitchen_and_cabinets() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let cabinets = BTreeMap::from([(EntityId::from_u128(10), cabinet("Sink base", 914))]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &cabinets, 0)
            .unwrap();

        diesel::sql_query("DELETE FROM job WHERE id = ?")
            .bind::<Text, _>(kitchen.to_string())
            .execute(&mut store.conn)
            .unwrap();

        assert_eq!(table_count(&mut store, "room"), 0);
        assert_eq!(table_count(&mut store, "cabinet"), 0);
    }

    #[test]
    fn the_kitchen_migration_gives_saved_jobs_a_kitchen_and_moves_their_cabinets_into_it() {
        let db = TempDb::new();
        let url = db.0.to_str().unwrap();
        let (kitchen, closet) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let cabinet_id = Uuid::from_u128(10);
        {
            let mut old = SqliteConnection::establish(url).unwrap();
            old.batch_execute(
                "CREATE TABLE __diesel_schema_migrations (version VARCHAR(50) PRIMARY KEY NOT NULL, run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP);",
            )
            .unwrap();
            let before: Vec<_> = MigrationSource::<Sqlite>::migrations(&MIGRATIONS)
                .unwrap()
                .into_iter()
                .filter(|m| m.name().version().to_string().as_str() < "20261112000000")
                .collect();
            old.run_migrations(&before).unwrap();
            old.batch_execute(&format!(
                "INSERT INTO job VALUES ('{kitchen}', 'Smith kitchen', 'quoting', 0, 0);
                 INSERT INTO job VALUES ('{closet}', 'Park closet', 'quoting', 0, 0);
                 INSERT INTO cabinet VALUES ('{cabinet_id}', '{kitchen}', '{}', '{{}}');",
                Uuid::from_u128(9)
            ))
            .unwrap();
        }

        let mut store = Store::open(&db.0).unwrap();
        let room = store.kitchen(kitchen).unwrap();
        assert_eq!(room.name, KITCHEN);
        assert_eq!(room_of(&mut store, kitchen), room.id.uuid());
        assert_eq!(table_count(&mut store, "cabinet"), 1);
        assert_eq!(
            store.kitchen(closet).unwrap().name,
            KITCHEN,
            "every saved job gets a Kitchen, cabinet or not"
        );
    }

    #[test]
    fn an_edited_job_saves_and_moves_to_the_top() {
        let mut store = in_memory();
        let (kitchen, vanity) = (Uuid::from_u128(1), Uuid::from_u128(2));
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        let edited = Job {
            name: "Smith kitchen and bath".into(),
            status: Status::Build,
        };
        store
            .save_job(kitchen, &edited, &BTreeMap::new(), 3_000)
            .unwrap();

        assert_eq!(store.job(kitchen).unwrap(), edited);
        assert_eq!(
            store.jobs().unwrap(),
            [
                summary(kitchen, "Smith kitchen and bath", Status::Build, 3_000, &[]),
                summary(vanity, "Lee vanity", Status::Quoting, 2_000, &[]),
            ]
        );
    }

    #[test]
    fn a_missing_job_is_not_found() {
        let mut store = in_memory();
        let missing = Uuid::from_u128(1);
        let not_found = |r| matches!(r, Err(StoreError::Query(diesel::result::Error::NotFound)));
        assert!(not_found(store.job(missing).map(drop)));
        let cabinets = BTreeMap::from([(EntityId::from_u128(10), cabinet("Sink base", 914))]);
        assert!(not_found(store.save_job(
            missing,
            &quoting("Smith kitchen"),
            &cabinets,
            0
        )));
        assert_eq!(store.cabinets(missing).unwrap(), BTreeMap::new());
    }

    #[test]
    fn saving_replaces_only_that_jobs_cabinets_and_moves_it_to_the_top() {
        let mut store = in_memory();
        let (kitchen, vanity) = (Uuid::from_u128(1), Uuid::from_u128(2));
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        let vanity_cabinets = BTreeMap::from([(EntityId::from_u128(20), cabinet("Vanity", 762))]);
        store
            .save_job(vanity, &quoting("Lee vanity"), &vanity_cabinets, 3_000)
            .unwrap();
        let (sink, drawers) = (EntityId::from_u128(10), EntityId::from_u128(11));
        let first = BTreeMap::from([
            (sink, cabinet("Sink base", 914)),
            (drawers, cabinet("Drawer base", 457)),
        ]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &first, 4_000)
            .unwrap();

        let edited = BTreeMap::from([(drawers, cabinet("Drawer base", 610))]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &edited, 5_000)
            .unwrap();

        assert_eq!(store.cabinets(kitchen).unwrap(), edited);
        assert_eq!(store.cabinets(vanity).unwrap(), vanity_cabinets);
        assert_eq!(
            store.jobs().unwrap(),
            [
                summary(
                    kitchen,
                    "Smith kitchen",
                    Status::Quoting,
                    5_000,
                    &[("base", 1)]
                ),
                summary(vanity, "Lee vanity", Status::Quoting, 3_000, &[("base", 1)]),
            ]
        );
    }

    #[test]
    fn the_job_list_counts_each_jobs_cabinets_by_type() {
        let mut store = in_memory();
        let (kitchen, vanity, closet) =
            (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        store.create_job(closet, "Park closet", 3_000).unwrap();
        let typed = |name, cabinet_type: &str| {
            let mut c = cabinet(name, 610);
            c.spec.cabinet_type = cabinet_type.into();
            c
        };
        let kitchen_cabinets = BTreeMap::from([
            (EntityId::from_u128(10), typed("Sink base", "base")),
            (EntityId::from_u128(11), typed("Drawer base", "base")),
            (EntityId::from_u128(12), typed("Upper", "wall")),
        ]);
        let vanity_cabinets =
            BTreeMap::from([(EntityId::from_u128(20), typed("Vanity", "vanity"))]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &kitchen_cabinets, 4_000)
            .unwrap();
        store
            .save_job(vanity, &quoting("Lee vanity"), &vanity_cabinets, 5_000)
            .unwrap();

        assert_eq!(
            store.jobs().unwrap(),
            [
                summary(
                    vanity,
                    "Lee vanity",
                    Status::Quoting,
                    5_000,
                    &[("vanity", 1)]
                ),
                summary(
                    kitchen,
                    "Smith kitchen",
                    Status::Quoting,
                    4_000,
                    &[("base", 2), ("wall", 1)]
                ),
                summary(closet, "Park closet", Status::Quoting, 3_000, &[]),
            ]
        );
    }

    /// Changing this JSON needs a migration that rewrites every saved spec (see `docs/decisions.md`, a cabinet's parameters are a JSON spec).
    #[test]
    fn a_cabinet_spec_is_stored_as_readable_json() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let cabinets = BTreeMap::from([(EntityId::from_u128(10), cabinet("Sink base", 914))]);
        store
            .save_job(kitchen, &quoting("Smith kitchen"), &cabinets, 0)
            .unwrap();
        let stored: Vec<String> = cabinet::table
            .select(cabinet::spec)
            .load(&mut store.conn)
            .unwrap();
        assert_eq!(stored, [SINK_BASE_SPEC]);
    }

    /// A database file with every migration before `version` applied, as an older app left it.
    fn database_before(version: &str) -> (TempDb, Store) {
        let db = TempDb::new();
        let mut conn = SqliteConnection::establish(db.0.to_str().unwrap()).unwrap();
        conn.setup().unwrap();
        for migration in MigrationSource::<Sqlite>::migrations(&MIGRATIONS).unwrap() {
            if migration.name().version().to_string().as_str() < version {
                conn.run_migration(&*migration).unwrap();
            }
        }
        (db, Store { conn })
    }

    #[test]
    fn saved_cabinets_gain_toe_top_shelves_and_elevation_by_type() {
        let (db, mut store) = database_before("20261111000000");
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        for (n, cabinet_type) in (10..).zip(["base", "wall", "tall", "vanity", "closet"]) {
            let spec = format!(
                r#"{{"name":"Cabinet","type":"{cabinet_type}","size":{{"width":914000000,"height":876300000,"depth":609600000}}}}"#
            );
            insert_cabinet(&mut store, n, kitchen, &spec).unwrap();
        }
        drop(store);

        let cabinets = Store::open(&db.0).unwrap().cabinets(kitchen).unwrap();
        let inches = |v| Length::from_inches_f64(v).unwrap();
        let carried: Vec<_> = cabinets
            .values()
            .map(|c| {
                let s = &c.spec;
                (
                    s.cabinet_type.as_str(),
                    s.toe,
                    s.top.as_str(),
                    s.shelves,
                    s.elevation,
                )
            })
            .collect();
        let (toe, none) = (
            Toe {
                height: inches(4.0),
                setback: inches(3.0),
            },
            Toe {
                height: Length::ZERO,
                setback: Length::ZERO,
            },
        );
        assert_eq!(
            carried,
            [
                ("base", toe, "stretchers", 0, Length::ZERO),
                ("wall", none, "full top", 0, inches(54.0)),
                ("tall", toe, "full top", 0, Length::ZERO),
                ("vanity", toe, "stretchers", 0, Length::ZERO),
                ("closet", toe, "stretchers", 0, Length::ZERO),
            ]
        );
    }

    #[test]
    fn a_cabinet_spec_the_model_refuses_does_not_load() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        insert_cabinet(&mut store, 100, kitchen, SINK_BASE_SPEC).unwrap();
        assert_eq!(store.cabinets(kitchen).unwrap().len(), 1);

        let edited = |from, to| SINK_BASE_SPEC.replace(from, to);
        let refused = [
            edited(r#""width":914000000"#, r#""width":6000000000"#),
            edited(r#""width":914000000"#, r#""width":0"#),
            edited(r#""toe":{"height":101600000"#, r#""toe":{"height":-1"#),
            edited(r#""shelves":1"#, r#""shelves":21"#),
            edited(r#""top":"stretchers""#, r#""top":1"#),
            edited(r#","elevation":0"#, ""),
            edited(r#""elevation":0"#, r#""elevation":0,"colour":"red""#),
            r#"[]"#.into(),
        ];
        for (n, spec) in (2..).zip(&refused) {
            let job_id = Uuid::from_u128(n);
            store.create_job(job_id, "Smith kitchen", 0).unwrap();
            let room = store.kitchen(job_id).unwrap().id.uuid();
            insert_cabinet(&mut store, 100 + n, job_id, room, spec).unwrap();
            assert!(
                matches!(
                    store.cabinets(job_id),
                    Err(StoreError::Query(
                        diesel::result::Error::DeserializationError(_)
                    ))
                ),
                "{spec} must not load"
            );
        }
    }

    #[test]
    fn schema_rejects_a_cabinet_without_a_job_or_with_malformed_json() {
        use diesel::result::DatabaseErrorKind::{CheckViolation, ForeignKeyViolation};
        use diesel::result::Error::DatabaseError;

        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let room = store.kitchen(kitchen).unwrap().id.uuid();
        assert!(matches!(
            insert_cabinet(&mut store, 10, Uuid::from_u128(2), room, SINK_BASE_SPEC),
            Err(DatabaseError(ForeignKeyViolation, _))
        ));
        assert!(matches!(
            insert_cabinet(&mut store, 11, kitchen, room, r#"{"name":"#),
            Err(DatabaseError(CheckViolation, _))
        ));
        assert!(matches!(
            insert_cabinet(&mut store, 12, kitchen, room, SINK_BASE_SPEC),
            Ok(1)
        ));
    }

    #[test]
    fn schema_accepts_every_status() {
        let mut store = in_memory();
        for (n, status) in (0u8..).zip(Status::ALL) {
            let id = Uuid::from_u128(n.into()).to_string();
            insert(&mut store, &id, status.key(), -i64::from(n)).unwrap();
        }
        let statuses: Vec<Status> = store.jobs().unwrap().iter().map(|j| j.status).collect();
        assert_eq!(statuses, Status::ALL);
    }

    #[test]
    fn schema_rejects_an_unknown_status() {
        let mut store = in_memory();
        let id = Uuid::from_u128(1).to_string();
        assert!(insert(&mut store, &id, "shipped", 0).is_err());
        assert_eq!(store.jobs().unwrap(), []);
    }

    #[test]
    fn a_database_from_a_newer_app_is_refused_and_left_untouched() {
        let db = TempDb::new();
        let url = db.0.to_str().unwrap();
        let mut newer = SqliteConnection::establish(url).unwrap();
        newer
            .batch_execute(
                "CREATE TABLE __diesel_schema_migrations (version VARCHAR(50) PRIMARY KEY NOT NULL, run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP);
                 INSERT INTO __diesel_schema_migrations (version) VALUES ('20991231000000');",
            )
            .unwrap();

        assert!(matches!(
            Store::open(&db.0),
            Err(StoreError::UnknownMigration(v)) if v == "20991231000000"
        ));
        let tables: Vec<String> =
            diesel::sql_query("SELECT name FROM sqlite_schema WHERE type = 'table'")
                .load::<TableName>(&mut newer)
                .unwrap()
                .into_iter()
                .map(|t| t.name)
                .collect();
        assert_eq!(tables, ["__diesel_schema_migrations"]);
    }

    #[derive(QueryableByName)]
    struct TableName {
        #[diesel(sql_type = Text)]
        name: String,
    }

    #[test]
    fn a_malformed_id_is_an_error() {
        let mut store = in_memory();
        insert(&mut store, "7:42", "quoting", 0).unwrap();
        assert!(matches!(
            store.jobs(),
            Err(StoreError::Query(
                diesel::result::Error::DeserializationError(_)
            ))
        ));
    }
}
