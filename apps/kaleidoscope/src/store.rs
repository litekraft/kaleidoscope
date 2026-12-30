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
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{
    Cabinet, Job, JobFields, JointDefaults, KITCHEN, Opening, OpeningSpec, Position, Reservation,
    Room, Run, Spec, Status, Stock,
};
use uuid::Uuid;

use self::columns::{DbJson, DbLength, DbPosition, DbRun, DbStatus, DbUuid};
use self::schema::{cabinet, job, opening, reservation, room};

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
    wall_length: Option<DbLength>,
    stock: DbJson<Stock>,
    joint_defaults: DbJson<JointDefaults>,
}

#[derive(Insertable)]
#[diesel(table_name = room)]
struct NewRoom<'a> {
    #[diesel(serialize_as = DbUuid)]
    id: Uuid,
    #[diesel(serialize_as = DbUuid)]
    job_id: Uuid,
    name: &'a str,
    stock: DbJson<Stock>,
    joint_defaults: DbJson<JointDefaults>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = reservation, check_for_backend(Sqlite))]
struct ReservationRow {
    #[diesel(deserialize_as = DbUuid)]
    id: Uuid,
    name: String,
    #[diesel(deserialize_as = DbRun)]
    run: Run,
    #[diesel(deserialize_as = DbLength)]
    start_x: Length,
    #[diesel(deserialize_as = DbLength)]
    end_x: Length,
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
#[derive(PartialEq, Queryable, Selectable, Insertable, AsChangeset)]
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
    #[diesel(serialize_as = DbJson<Spec>, deserialize_as = DbJson<Spec>)]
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

    fn of_job(conn: &mut SqliteConnection, job_id: Uuid) -> QueryResult<Vec<CabinetRow>> {
        cabinet::table
            .filter(cabinet::job_id.eq(DbUuid::from(job_id)))
            .select(CabinetRow::as_select())
            .load(conn)
    }
}

/// One opening of one cabinet, as the `opening` table holds it.
#[derive(PartialEq, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = opening, check_for_backend(Sqlite))]
struct OpeningRow {
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    id: Uuid,
    #[diesel(serialize_as = DbUuid, deserialize_as = DbUuid)]
    cabinet_id: Uuid,
    #[diesel(serialize_as = DbPosition, deserialize_as = DbPosition)]
    position: Position,
    #[diesel(serialize_as = DbJson<OpeningSpec>, deserialize_as = DbJson<OpeningSpec>)]
    spec: OpeningSpec,
}

impl OpeningRow {
    fn new(id: EntityId, o: &Opening) -> Self {
        OpeningRow {
            id: id.uuid(),
            cabinet_id: o.cabinet.uuid(),
            position: o.position.clone(),
            spec: o.spec.clone(),
        }
    }

    fn into_opening(self) -> (EntityId, Opening) {
        let opening = Opening {
            cabinet: EntityId::from_uuid(self.cabinet_id),
            position: self.position,
            spec: self.spec,
        };
        (EntityId::from_uuid(self.id), opening)
    }

    /// The openings of every cabinet in the job `job_id`.
    fn of_job(conn: &mut SqliteConnection, job_id: Uuid) -> QueryResult<Vec<OpeningRow>> {
        opening::table
            .inner_join(cabinet::table)
            .filter(cabinet::job_id.eq(DbUuid::from(job_id)))
            .select(OpeningRow::as_select())
            .load(conn)
    }
}

/// What a save writes to one table so it holds `rows`: the rows to insert, the rows to update in place, and the IDs of the rows to delete.
struct Changes<Row> {
    added: Vec<Row>,
    changed: Vec<(Uuid, Row)>,
    deleted: Vec<DbUuid>,
}

impl<Row: PartialEq> Changes<Row> {
    /// From the rows the table holds for a job and the rows it should hold, each keyed by ID.
    fn between(
        stored: impl IntoIterator<Item = (Uuid, Row)>,
        rows: impl IntoIterator<Item = (Uuid, Row)>,
    ) -> Self {
        let mut stored: BTreeMap<Uuid, Row> = stored.into_iter().collect();
        let (mut added, mut changed) = (Vec::new(), Vec::new());
        for (id, row) in rows {
            match stored.remove(&id) {
                None => added.push(row),
                Some(old) if old != row => changed.push((id, row)),
                Some(_) => {}
            }
        }
        Changes {
            added,
            changed,
            deleted: stored.into_keys().map(DbUuid::from).collect(),
        }
    }
}

fn unreadable(detail: String) -> StoreError {
    StoreError::Query(diesel::result::Error::DeserializationError(detail.into()))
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
                    stock: Stock::default().into(),
                    joint_defaults: JointDefaults::default().into(),
                })
                .execute(conn)?;
            Ok::<(), diesel::result::Error>(())
        })?;
        Ok(())
    }

    /// A job with its fields, its room, its cabinets and their openings.
    pub fn job(&mut self, id: Uuid) -> Result<Job, StoreError> {
        let (name, status) = job::table
            .find(DbUuid::from(id))
            .select((job::name, job::status))
            .first::<(String, DbStatus)>(&mut self.conn)?;
        Ok(Job {
            id: EntityId::from_uuid(id),
            fields: JobFields {
                name,
                status: status.into(),
            },
            room: self.room(id)?,
            cabinets: self.cabinets(id)?,
            openings: self.openings(id)?,
        })
    }

    /// The job's room, where its cabinets stand: its Kitchen, since a job has one.
    fn room(&mut self, job_id: Uuid) -> Result<Room, StoreError> {
        let row = room::table
            .filter(room::job_id.eq(DbUuid::from(job_id)))
            .order(room::id)
            .select(RoomRow::as_select())
            .first(&mut self.conn)?;
        Ok(Room {
            id: EntityId::from_uuid(row.id),
            name: row.name,
            wall_length: row.wall_length.map(Into::into),
            stock: row.stock.0,
            joint_defaults: row.joint_defaults.0,
            reservations: self.reservations(row.id)?,
        })
    }

    fn reservations(
        &mut self,
        room_id: Uuid,
    ) -> Result<BTreeMap<EntityId, Reservation>, StoreError> {
        let rows = reservation::table
            .filter(reservation::room_id.eq(DbUuid::from(room_id)))
            .select(ReservationRow::as_select())
            .load(&mut self.conn)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let reserved = Reservation {
                    name: row.name,
                    run: row.run,
                    start_x: row.start_x,
                    end_x: row.end_x,
                };
                (EntityId::from_uuid(row.id), reserved)
            })
            .collect())
    }

    /// A job's cabinets, keyed by their entity IDs. A cabinet that `cabinet.set` would refuse, such as one edited outside the app, is an error.
    fn cabinets(&mut self, job_id: Uuid) -> Result<BTreeMap<EntityId, Cabinet>, StoreError> {
        CabinetRow::of_job(&mut self.conn, job_id)?
            .into_iter()
            .map(|row| {
                let (id, cabinet) = row.into_cabinet();
                cabinet
                    .check()
                    .map(|()| (id, cabinet))
                    .map_err(|e| unreadable(format!("cabinet {id}: {e}")))
            })
            .collect()
    }

    /// A job's openings, keyed by their entity IDs. An opening that `opening.set` would refuse, such as one edited outside the app, is an error.
    fn openings(&mut self, job_id: Uuid) -> Result<BTreeMap<EntityId, Opening>, StoreError> {
        OpeningRow::of_job(&mut self.conn, job_id)?
            .into_iter()
            .map(|row| {
                let (id, opening) = row.into_opening();
                opening
                    .spec
                    .check()
                    .map(|()| (id, opening))
                    .map_err(|e| unreadable(format!("opening {id}: {e}")))
            })
            .collect()
    }

    /// Saves a job in one transaction, as changed at `now`, which moves it to the top of the job list. Its fields are written, and only the cabinets and openings added, changed or deleted, so rows that reference a cabinet stay until it is deleted.
    pub fn save_job(&mut self, job: &Job, now: i64) -> Result<(), StoreError> {
        let (id, room) = (job.id.uuid(), job.room.id.uuid());
        self.conn.transaction(|conn| {
            let updated = diesel::update(job::table.find(DbUuid::from(id)))
                .set((
                    job::name.eq(&job.fields.name),
                    job::status.eq(DbStatus::from(job.fields.status)),
                    job::updated_at.eq(now),
                ))
                .execute(conn)?;
            if updated == 0 {
                return Err(diesel::result::Error::NotFound);
            }
            let updated = diesel::update(room::table.find(DbUuid::from(room)))
                .filter(room::job_id.eq(DbUuid::from(id)))
                .set((
                    room::stock.eq(DbJson::from(job.room.stock)),
                    room::joint_defaults.eq(DbJson::from(job.room.joint_defaults)),
                ))
                .execute(conn)?;
            if updated == 0 {
                return Err(diesel::result::Error::NotFound);
            }
            let cabinets = Changes::between(
                CabinetRow::of_job(conn, id)?.into_iter().map(|r| (r.id, r)),
                job.cabinets
                    .iter()
                    .map(|(&c, cabinet)| (c.uuid(), CabinetRow::new(id, room, c, cabinet))),
            );
            for (cabinet_id, row) in cabinets.changed {
                diesel::update(cabinet::table.find(DbUuid::from(cabinet_id)))
                    .set(row)
                    .execute(conn)?;
            }
            if !cabinets.deleted.is_empty() {
                diesel::delete(cabinet::table.filter(cabinet::id.eq_any(cabinets.deleted)))
                    .execute(conn)?;
            }
            if !cabinets.added.is_empty() {
                diesel::insert_into(cabinet::table)
                    .values(cabinets.added)
                    .execute(conn)?;
            }
            let openings = Changes::between(
                OpeningRow::of_job(conn, id)?.into_iter().map(|r| (r.id, r)),
                job.openings
                    .iter()
                    .map(|(&o, opening)| (o.uuid(), OpeningRow::new(o, opening))),
            );
            for (opening_id, row) in openings.changed {
                diesel::update(opening::table.find(DbUuid::from(opening_id)))
                    .set(row)
                    .execute(conn)?;
            }
            if !openings.deleted.is_empty() {
                diesel::delete(opening::table.filter(opening::id.eq_any(openings.deleted)))
                    .execute(conn)?;
            }
            if !openings.added.is_empty() {
                diesel::insert_into(opening::table)
                    .values(openings.added)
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

/// A database file of its own, deleted when the test ends.
#[cfg(test)]
pub(crate) struct TempDb(pub(crate) PathBuf);

#[cfg(test)]
impl TempDb {
    pub(crate) fn new() -> Self {
        TempDb(std::env::temp_dir().join(format!("kaleidoscope-test-{}.db", Uuid::now_v7())))
    }

    /// Refuse saves on the fixture until the returned function restores writes.
    pub(crate) fn refuse_job_saves(&self) -> impl FnOnce() {
        use diesel::connection::SimpleConnection;

        let mut connection = SqliteConnection::establish(self.0.to_str().unwrap()).unwrap();
        connection
            .batch_execute(
                "CREATE TRIGGER refuse_job_save BEFORE UPDATE ON job
                   BEGIN SELECT RAISE(ABORT, 'fixture refuses writes'); END;",
            )
            .unwrap();
        move || {
            connection
                .batch_execute("DROP TRIGGER refuse_job_save")
                .unwrap();
        }
    }
}

#[cfg(test)]
impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use diesel::connection::SimpleConnection;
    use diesel::sql_types::{BigInt, Text};

    use super::*;
    use kaleidoscope_commands::{CommandError, PlacementBlocker, Session};
    use kaleidoscope_library::cabinet_templates;
    use kaleidoscope_model::{
        CabinetPosition, Joint, JointOverrides, Opening, OpeningSpec, Position, Size, Toe,
    };
    use serde_json::{Value as Json, json};

    fn in_memory() -> Store {
        Store::connect(":memory:").unwrap()
    }

    fn insert(store: &mut Store, id: &str, status: &str, updated_at: i64) -> QueryResult<usize> {
        diesel::sql_query("INSERT INTO job VALUES (?, 'Job', ?, 0, ?)")
            .bind::<Text, _>(id)
            .bind::<Text, _>(status)
            .bind::<BigInt, _>(updated_at)
            .execute(&mut store.conn)
    }

    /// The `text` column of each row `sql` returns.
    fn texts(conn: &mut SqliteConnection, sql: &str) -> Vec<String> {
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = Text)]
            text: String,
        }
        diesel::sql_query(sql)
            .load::<Row>(conn)
            .unwrap()
            .into_iter()
            .map(|r| r.text)
            .collect()
    }

    /// The name of each room the database holds for `job_id`.
    fn room_names(store: &mut Store, job_id: Uuid) -> Vec<String> {
        texts(
            &mut store.conn,
            &format!("SELECT name AS text FROM room WHERE job_id = '{job_id}'"),
        )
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

    fn quoting(name: &str) -> JobFields {
        JobFields {
            name: name.into(),
            status: Status::Quoting,
        }
    }

    /// The job `id` as the store holds it, with `cabinets` in place of its own.
    fn with_cabinets(store: &mut Store, id: Uuid, cabinets: BTreeMap<EntityId, Cabinet>) -> Job {
        Job {
            cabinets,
            ..store.job(id).unwrap()
        }
    }

    fn cabinet(name: &str, width_mm: i64) -> Cabinet {
        Cabinet {
            template_ref: Uuid::from_u128(9),
            spec: Spec {
                name: name.into(),
                stock: Stock::default(),
                joint_overrides: JointOverrides::default(),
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
                position: CabinetPosition::default(),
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

    /// Writes a cabinet row the way an app without rooms saved it.
    fn insert_roomless_cabinet(
        store: &mut Store,
        id: u128,
        job_id: Uuid,
        spec: &str,
    ) -> QueryResult<usize> {
        diesel::sql_query("INSERT INTO cabinet VALUES (?, ?, ?, ?)")
            .bind::<Text, _>(Uuid::from_u128(id).to_string())
            .bind::<Text, _>(job_id.to_string())
            .bind::<Text, _>(Uuid::from_u128(9).to_string())
            .bind::<Text, _>(spec)
            .execute(&mut store.conn)
    }

    #[test]
    fn a_saved_vanity_can_be_edited_reported_and_reopened_without_its_template() {
        let db = TempDb::new();
        let (id, cab) = (Uuid::from_u128(1), EntityId::from_u128(10));
        let template = Uuid::parse_str("01a14f98-58c2-71bc-bc5f-10d23979ee95").unwrap();
        let mut store = Store::open(&db.0).unwrap();
        store.create_job(id, "Lee vanity", 1_000).unwrap();
        let room = store.job(id).unwrap().room.id;
        let spec = json!({
            "name": "Vanity", "type": "vanity",
            "size": {"width": 762_000_000, "height": 800_100_000, "depth": 533_400_000},
            "toe": {"height": 101_600_000, "setback": 76_200_000},
            "top": "stretchers", "shelves": 0,
            "position": {"x": 0, "y": 0, "z": 0}, "stock": Stock::default(),
            "joint_overrides": {"bottom": null, "full_top": null},
        });
        diesel::insert_into(cabinet::table)
            .values((
                cabinet::id.eq(cab.to_string()),
                cabinet::job_id.eq(id.to_string()),
                cabinet::room_id.eq(room.to_string()),
                cabinet::template_ref.eq(template.to_string()),
                cabinet::spec.eq(spec.to_string()),
            ))
            .execute(&mut store.conn)
            .unwrap();
        insert_opening(
            &mut store,
            20,
            10,
            "V",
            r#"{"kind":"doors","doors":2,"share":1}"#,
        )
        .unwrap();
        drop(store);

        let mut store = Store::open(&db.0).unwrap();
        let before = store.job(id).unwrap();
        assert_eq!(before.cabinets[&cab].template_ref, template);
        assert_eq!(json!(before.cabinets[&cab].spec), spec);
        let mut session = Session::open(before.document().unwrap(), Box::new(|| unreachable!()));
        session
            .execute(
                "cabinet.set",
                json!({
                    "id": cab, "key": "size.width", "value": {"length": 787_400_000},
                }),
            )
            .unwrap();
        let edited = Job::read(session.document()).unwrap();
        let mut expected = before.clone();
        expected.cabinets.get_mut(&cab).unwrap().spec.size.width = Length::from_nm(787_400_000);
        assert_eq!(edited, expected);
        let report = session
            .execute("report.panels", json!({"ids": [cab]}))
            .unwrap();
        assert_eq!(report["ready"], true);
        let rows = report["lines"].as_array().unwrap();
        let part = |name| rows.iter().find(|r| r["part"] == name).unwrap();
        assert_eq!(part("Bottom")["length"], 749_300_000);
        assert_eq!(part("Door")["qty"], 2);

        store.save_job(&edited, 2_000).unwrap();
        drop(store);
        assert_eq!(Store::open(&db.0).unwrap().job(id).unwrap(), edited);
        session.execute("edit.undo", json!({})).unwrap();
        assert_eq!(Job::read(session.document()).unwrap(), before);
    }

    const SINK_BASE_SPEC: &str = r#"{"name":"Sink base","type":"base","size":{"width":914000000,"height":876300000,"depth":609600000},"toe":{"height":101600000,"setback":76200000},"top":"stretchers","shelves":1,"position":{"x":914000001,"y":1587500,"z":396875},"stock":{"carcass":19050000,"back":19050000,"shelf":19050000,"front":19050000,"drawer_box":12700000,"drawer_bottom":12700000},"joint_overrides":{"bottom":null,"full_top":null}}"#;

    #[test]
    fn kitchen_joint_defaults_and_explicit_overrides_survive_reopening() {
        let db = TempDb::new();
        let id = Uuid::from_u128(1);
        let pantry = EntityId::from_u128(10);
        let mut store = Store::open(&db.0).unwrap();
        store.create_job(id, "Kitchen", 0).unwrap();
        let template = cabinet_templates()
            .unwrap()
            .iter()
            .find(|template| template.name == "Tall pantry")
            .unwrap();
        let mut job = with_cabinets(
            &mut store,
            id,
            BTreeMap::from([(pantry, Cabinet::from_template(template))]),
        );
        assert_eq!(
            job.room.joint_defaults,
            JointDefaults {
                bottom: Joint::Butt,
                full_top: Joint::Butt,
            }
        );
        job.room.joint_defaults = JointDefaults {
            bottom: Joint::Stopped,
            full_top: Joint::Butt,
        };
        job.cabinets.get_mut(&pantry).unwrap().spec.joint_overrides = JointOverrides {
            bottom: Some(Joint::Stopped),
            full_top: Some(Joint::Butt),
        };
        store.save_job(&job, 1).unwrap();
        drop(store);

        let mut store = Store::open(&db.0).unwrap();
        let mut reopened = store.job(id).unwrap();
        assert_eq!(reopened, job);
        let stored = room::table
            .select(room::joint_defaults)
            .first::<String>(&mut store.conn)
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Json>(&stored).unwrap(),
            json!({"bottom": "stopped", "full_top": "butt"})
        );
        reopened.room.joint_defaults = JointDefaults {
            bottom: Joint::Butt,
            full_top: Joint::Stopped,
        };
        reopened
            .cabinets
            .get_mut(&pantry)
            .unwrap()
            .spec
            .joint_overrides
            .bottom = None;
        store.save_job(&reopened, 2).unwrap();
        drop(store);

        assert_eq!(Store::open(&db.0).unwrap().job(id).unwrap(), reopened);
    }

    #[test]
    fn additions_copy_all_kitchen_stock_and_keep_it_after_reopen() {
        let mut store = in_memory();
        let id = Uuid::from_u128(1);
        store.create_job(id, "Kitchen", 0).unwrap();
        let mut job = store.job(id).unwrap();
        assert_eq!(job.room.stock, Stock::default());
        let measured: Stock = serde_json::from_value(json!({
            "carcass": 18_000_000, "back": 15_875_000, "shelf": 18_000_001,
            "front": 20_000_000, "drawer_box": 12_000_000, "drawer_bottom": 6_000_000
        }))
        .unwrap();
        job.room.stock = measured;
        store.save_job(&job, 1).unwrap();
        let template = cabinet_templates()
            .unwrap()
            .iter()
            .find(|t| t.name == "Base, 1 door")
            .unwrap();
        let mut ids = (10..).map(EntityId::from_u128);
        let mut session = Session::open(
            store.job(id).unwrap().document().unwrap(),
            Box::new(move || ids.next().unwrap()),
        );
        session
            .execute("cabinet.create", json!({"template": template.id}))
            .unwrap();
        let mut added = Job::read(session.document()).unwrap();
        let cab = EntityId::from_u128(10);
        assert_eq!(added.cabinets[&cab].spec.stock, measured);
        let listed = session.execute("cabinet.templates", json!({})).unwrap();
        let preview = listed["templates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == json!(template.id))
            .unwrap();
        assert_eq!(preview["props"], json!(added.cabinets[&cab].props()));
        added.room.stock.back = Length::from_nm(9_000_001).try_into().unwrap();
        store.save_job(&added, 2).unwrap();
        let reopened = store.job(id).unwrap();
        assert_eq!(reopened.room.stock, added.room.stock);
        assert_eq!(reopened.cabinets[&cab].spec.stock, measured);
    }

    #[test]
    fn kitchen_stock_undo_restores_mixed_backs_and_redo_survives_reopen() {
        let db = TempDb::new();
        let id = Uuid::from_u128(1);
        let mut store = Store::open(&db.0).unwrap();
        store.create_job(id, "Kitchen", 0).unwrap();
        let mut ids = (10..).map(EntityId::from_u128);
        let mut session = Session::open(
            store.job(id).unwrap().document().unwrap(),
            Box::new(move || ids.next().unwrap()),
        );
        let add = |s: &mut Session, name: &str| -> EntityId {
            let template = cabinet_templates()
                .unwrap()
                .iter()
                .find(|t| t.name == name)
                .unwrap();
            let result = s
                .execute("cabinet.create", json!({"template": template.id}))
                .unwrap();
            serde_json::from_value(result["id"].clone()).unwrap()
        };
        let first = add(&mut session, "Base, 1 door");
        let pantry = add(&mut session, "Tall pantry");
        session
            .execute(
                "room.set_stock",
                json!({"key": "stock.back", "value": {"length": 15_875_000}}),
            )
            .unwrap();
        assert_eq!(
            Job::read(session.document()).unwrap().cabinets[&pantry]
                .spec
                .stock
                .back
                .length()
                .nm(),
            15_875_000
        );
        session
            .execute(
                "cabinet.set",
                json!({"id": pantry, "key": "stock.back", "value": {"length": 19_050_000}}),
            )
            .unwrap();
        let next = add(&mut session, "Base, 1 door");
        let mixed = Job::read(session.document()).unwrap();
        let backs = |job: &Job| {
            [
                job.room.stock,
                job.cabinets[&first].spec.stock,
                job.cabinets[&pantry].spec.stock,
                job.cabinets[&next].spec.stock,
            ]
            .map(|stock| stock.back.length().nm())
        };
        assert_eq!(
            backs(&mixed),
            [15_875_000, 15_875_000, 19_050_000, 15_875_000]
        );
        session
            .execute(
                "room.set_stock",
                json!({"key": "stock.back", "value": {"length": 12_700_000}}),
            )
            .unwrap();
        let edited = Job::read(session.document()).unwrap();
        assert_eq!(backs(&edited), [12_700_000; 4]);
        session.undo().unwrap();
        assert_eq!(Job::read(session.document()).unwrap(), mixed);
        session.redo().unwrap();
        store
            .save_job(&Job::read(session.document()).unwrap(), 1)
            .unwrap();
        drop(store);
        assert_eq!(Store::open(&db.0).unwrap().job(id).unwrap(), edited);
    }

    #[test]
    fn a_job_edited_through_its_document_saves_and_loads_back() {
        let mut store = in_memory();
        let id = Uuid::from_u128(1);
        store.create_job(id, "Smith kitchen", 1_000).unwrap();
        let loaded = store.job(id).unwrap();
        let cab = EntityId::from_u128(10);
        let mut next = 10;
        let ids = Box::new(move || {
            let id = EntityId::from_u128(next);
            next += 1;
            id
        });
        let mut session = Session::open(loaded.document().unwrap(), ids);
        let template = cabinet_templates().unwrap().first().unwrap();

        session
            .execute(
                "job.set",
                json!({"name": "Smith kitchen and bath", "status": "build"}),
            )
            .unwrap();
        session
            .execute("cabinet.create", json!({"template": template.id}))
            .unwrap();
        let openings = Job::read(session.document()).unwrap().openings;
        let edited = Job {
            fields: JobFields {
                name: "Smith kitchen and bath".into(),
                status: Status::Build,
            },
            cabinets: BTreeMap::from([(cab, Cabinet::from_template(template))]),
            openings,
            ..loaded
        };
        let read = Job::read(session.document()).unwrap();
        assert_eq!(read, edited);
        store.save_job(&read, 2_000).unwrap();

        assert_eq!(store.job(id).unwrap(), edited);
    }

    #[test]
    fn reopening_a_kitchen_after_delete_keeps_the_gap_at_exact_coordinates() {
        use kaleidoscope_model::layout;

        let db = TempDb::new();
        let id = Uuid::from_u128(1);
        let mut store = Store::open(&db.0).unwrap();
        store.create_job(id, "Gap kitchen", 1_000).unwrap();
        let job = store.job(id).unwrap();
        let mut ids = (10..).map(EntityId::from_u128);
        let mut session = Session::open(
            job.document().unwrap(),
            Box::new(move || ids.next().unwrap()),
        );
        let template = cabinet_templates()
            .unwrap()
            .iter()
            .find(|t| t.name == "Base, 1 door")
            .unwrap();
        let add_base = |session: &mut Session| -> EntityId {
            let result = session
                .execute("cabinet.create", json!({"template": template.id}))
                .unwrap();
            serde_json::from_value(result["id"].clone()).unwrap()
        };
        let first = add_base(&mut session);
        session
            .execute(
                "cabinet.set",
                json!({
                    "id": first, "key": "size.width", "value": {"length": 611_187_500} // 24 1/16"
                }),
            )
            .unwrap();
        let [middle, last] = [(); 2].map(|_| add_base(&mut session));
        let placed = |job: &Job| {
            layout(&job.cabinets, &job.openings, job.room.joint_defaults)
                .iter()
                .map(|c| (c.id, c.bounds.min.map(Length::nm)))
                .collect::<Vec<_>>()
        };
        let with_middle = Job::read(session.document()).unwrap();
        assert_eq!(
            placed(&with_middle),
            [
                (first, [0, 0, 0]),
                (middle, [611_187_500, 0, 0]),
                (last, [1_220_787_500, 0, 0]),
            ]
        );
        store.save_job(&with_middle, 2_000).unwrap();
        session
            .execute("entity.delete", json!({"id": middle}))
            .unwrap();
        store
            .save_job(&Job::read(session.document()).unwrap(), 3_000)
            .unwrap();
        drop(store);

        let reopened = Store::open(&db.0).unwrap().job(id).unwrap();
        assert_eq!(reopened.room, job.room);
        assert_eq!(
            placed(&reopened),
            [(first, [0, 0, 0]), (last, [1_220_787_500, 0, 0])]
        );
    }

    #[test]
    fn a_new_job_has_exactly_one_room_named_kitchen() {
        let mut store = in_memory();
        let (smith, lee) = (Uuid::from_u128(1), Uuid::from_u128(2));
        store.create_job(smith, "Smith kitchen", 1_000).unwrap();
        store.create_job(lee, "Lee vanity", 2_000).unwrap();
        assert_eq!(room_names(&mut store, smith), ["Kitchen"]);
        assert_eq!(room_names(&mut store, lee), ["Kitchen"]);
    }

    #[test]
    fn deleting_a_job_deletes_its_kitchen_cabinets_and_openings() {
        let (mut store, job) = saved_kitchen_with_openings();

        diesel::sql_query("DELETE FROM job WHERE id = ?")
            .bind::<Text, _>(job.id.to_string())
            .execute(&mut store.conn)
            .unwrap();

        assert_eq!(table_count(&mut store, "room"), 0);
        assert_eq!(table_count(&mut store, "cabinet"), 0);
        assert_eq!(table_count(&mut store, "opening"), 0);
    }

    #[test]
    fn saved_jobs_gain_a_kitchen_holding_their_cabinets() {
        let mut store = database_before("20261112000000");
        let (smith, park) = (Uuid::from_u128(1), Uuid::from_u128(2));
        for job in [smith, park] {
            insert(&mut store, &job.to_string(), "quoting", 0).unwrap();
        }
        let legacy_spec = r#"{"name":"Sink base","type":"base","size":{"width":914000000,"height":876300000,"depth":609600000},"toe":{"height":101600000,"setback":76200000},"top":"stretchers","shelves":1,"elevation":0}"#;
        for n in [10, 11] {
            insert_roomless_cabinet(&mut store, n, smith, legacy_spec).unwrap();
        }
        store.conn.run_next_migration(MIGRATIONS).unwrap();

        assert_eq!(room_names(&mut store, smith), ["Kitchen"]);
        assert_eq!(room_names(&mut store, park), ["Kitchen"]);
        // Read the ID at this migration's schema version, before placement constraints.
        let kitchen = room::table
            .filter(room::job_id.eq(DbUuid::from(smith)))
            .select(room::id)
            .first::<String>(&mut store.conn)
            .unwrap();
        let stored: Vec<(String, String, String, String)> = cabinet::table
            .order(cabinet::id)
            .select((
                cabinet::id,
                cabinet::room_id,
                cabinet::template_ref,
                cabinet::spec,
            ))
            .load(&mut store.conn)
            .unwrap();
        assert_eq!(
            stored,
            [10, 11].map(|n| (
                Uuid::from_u128(n).to_string(),
                kitchen.clone(),
                Uuid::from_u128(9).to_string(),
                legacy_spec.to_owned(),
            ))
        );
    }

    #[test]
    fn an_edited_job_saves_and_moves_to_the_top() {
        let mut store = in_memory();
        let (kitchen, vanity) = (Uuid::from_u128(1), Uuid::from_u128(2));
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        let edited = Job {
            fields: JobFields {
                name: "Smith kitchen and bath".into(),
                status: Status::Build,
            },
            ..store.job(kitchen).unwrap()
        };
        store.save_job(&edited, 3_000).unwrap();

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
        let job = Job {
            id: EntityId::from_uuid(missing),
            fields: quoting("Smith kitchen"),
            room: Room::kitchen(EntityId::from_u128(2)),
            cabinets: BTreeMap::from([(EntityId::from_u128(10), cabinet("Sink base", 914))]),
            openings: BTreeMap::new(),
        };
        assert!(not_found(store.save_job(&job, 0)));
        assert_eq!(table_count(&mut store, "cabinet"), 0);
    }

    #[test]
    fn saving_sets_only_that_jobs_cabinets_and_moves_it_to_the_top() {
        let mut store = in_memory();
        let (kitchen, vanity) = (Uuid::from_u128(1), Uuid::from_u128(2));
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        store.create_job(vanity, "Lee vanity", 2_000).unwrap();
        let vanity_cabinets = BTreeMap::from([(EntityId::from_u128(20), cabinet("Vanity", 762))]);
        let vanity_job = with_cabinets(&mut store, vanity, vanity_cabinets);
        store.save_job(&vanity_job, 3_000).unwrap();
        let (sink, drawers) = (EntityId::from_u128(10), EntityId::from_u128(11));
        let first = BTreeMap::from([
            (sink, cabinet("Sink base", 914)),
            (drawers, cabinet("Drawer base", 457)),
        ]);
        let first = with_cabinets(&mut store, kitchen, first);
        store.save_job(&first, 4_000).unwrap();

        let edited = Job {
            cabinets: BTreeMap::from([(drawers, cabinet("Drawer base", 610))]),
            ..first
        };
        store.save_job(&edited, 5_000).unwrap();

        assert_eq!(store.job(kitchen).unwrap(), edited);
        assert_eq!(store.job(vanity).unwrap(), vanity_job);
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

    /// A job saved with a sink base (10) and a drawer base (11).
    fn saved_kitchen() -> (Store, Job) {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        let cabinets = BTreeMap::from([
            (EntityId::from_u128(10), cabinet("Sink base", 914)),
            (EntityId::from_u128(11), cabinet("Drawer base", 457)),
        ]);
        let job = with_cabinets(&mut store, kitchen, cabinets);
        store.save_job(&job, 1_000).unwrap();
        (store, job)
    }

    /// An opening on cabinet number `cabinet` at `position`, with a fixed height in inches or `None` for an equal share.
    fn opening(
        cabinet: u128,
        position: &str,
        kind: &str,
        doors: u8,
        height: Option<f64>,
    ) -> Opening {
        Opening {
            cabinet: EntityId::from_u128(cabinet),
            position: Position::parse(position).unwrap(),
            spec: OpeningSpec {
                kind: kind.into(),
                doors,
                height: height.map(|h| Length::from_inches_f64(h).unwrap()),
            },
        }
    }

    /// [`saved_kitchen`] with a 6" drawer (20) over a pair of doors (21) on the sink base, and a door (22) on the drawer base.
    fn saved_kitchen_with_openings() -> (Store, Job) {
        let (mut store, mut job) = saved_kitchen();
        job.openings = BTreeMap::from([
            (
                EntityId::from_u128(20),
                opening(10, "V", "drawer", 1, Some(6.0)),
            ),
            (EntityId::from_u128(21), opening(10, "W", "doors", 2, None)),
            (EntityId::from_u128(22), opening(11, "V", "doors", 1, None)),
        ]);
        store.save_job(&job, 1_000).unwrap();
        (store, job)
    }

    #[test]
    fn openings_save_and_reopen_in_order() {
        let mut store = in_memory();
        let id = Uuid::from_u128(1);
        store.create_job(id, "Smith kitchen", 1_000).unwrap();
        // IDs count down, so an order by ID runs opposite to the order the openings were added in.
        let mut next = u128::MAX;
        let ids = Box::new(move || {
            next -= 1;
            EntityId::from_u128(next)
        });
        let mut session = Session::open(store.job(id).unwrap().document().unwrap(), ids);
        let template = cabinet_templates().unwrap().first().unwrap();
        let created = session
            .execute("cabinet.create", json!({"template": template.id}))
            .unwrap();
        let cab: EntityId = serde_json::from_value(created["id"].clone()).unwrap();
        let default = Opening::stack(session.document(), cab).unwrap()[0].0;
        session
            .execute("entity.delete", json!({"id": default}))
            .unwrap();
        let six_inches = Length::from_inches_f64(6.0).unwrap();
        for p in [
            json!({"cabinet": cab, "kind": "drawer", "doors": 1, "height": six_inches}),
            json!({"cabinet": cab, "kind": "drawer", "doors": 1}),
            json!({"cabinet": cab, "kind": "doors", "doors": 2}),
        ] {
            session.execute("opening.add", p).unwrap();
        }
        let job = Job::read(session.document()).unwrap();
        store.save_job(&job, 2_000).unwrap();

        let reopened = store.job(id).unwrap();
        assert_eq!(reopened, job);
        let doc = reopened.document().unwrap();
        let fronts: Vec<(String, u8, Option<Length>)> = Opening::stack(&doc, cab)
            .unwrap()
            .into_iter()
            .map(|(_, o)| (o.spec.kind, o.spec.doors, o.spec.height))
            .collect();
        assert_eq!(
            fronts,
            [
                ("drawer".into(), 1, Some(six_inches)),
                ("drawer".into(), 1, None),
                ("doors".into(), 2, None),
            ]
        );
    }

    #[test]
    fn a_save_writes_only_the_openings_added_changed_or_deleted() {
        let (mut store, mut job) = saved_kitchen_with_openings();
        record_writes(&mut store, "opening");
        let save = |store: &mut Store, job: &Job| {
            store.save_job(job, 2_000).unwrap();
            writes(store)
        };
        let expected = |op: &str, n| vec![(op.to_string(), n)];

        job.cabinets
            .insert(EntityId::from_u128(10), cabinet("Sink base", 1_000));
        assert_eq!(save(&mut store, &job), []);
        job.openings
            .insert(EntityId::from_u128(23), opening(11, "W", "drawer", 1, None));
        assert_eq!(save(&mut store, &job), expected("insert", 23));
        job.openings.insert(
            EntityId::from_u128(21),
            opening(10, "W", "drawer", 2, Some(12.0)),
        );
        assert_eq!(save(&mut store, &job), expected("update", 21));
        job.openings.remove(&EntityId::from_u128(20));
        assert_eq!(save(&mut store, &job), expected("delete", 20));
        assert_eq!(store.job(job.id.uuid()).unwrap(), job);
    }

    #[test]
    fn deleting_a_cabinet_deletes_its_openings() {
        let (mut store, mut job) = saved_kitchen_with_openings();
        job.cabinets.remove(&EntityId::from_u128(10));
        job.openings
            .retain(|_, o| o.cabinet != EntityId::from_u128(10));
        store.save_job(&job, 2_000).unwrap();

        assert_eq!(store.job(job.id.uuid()).unwrap(), job);
        assert_eq!(table_count(&mut store, "opening"), 1);
    }

    const DRAWER_SPEC: &str = r#"{"kind":"drawer","doors":1,"height":152400000}"#;
    const DOORS_SPEC: &str = r#"{"kind":"doors","doors":2,"share":1}"#;

    /// Changing this JSON needs a migration that rewrites every saved spec (see `docs/decisions.md`, a cabinet's front is a stack of openings).
    #[test]
    fn an_opening_is_stored_with_its_position_and_a_readable_json_spec() {
        let (mut store, _) = saved_kitchen_with_openings();
        let stored = texts(
            &mut store.conn,
            "SELECT position || ' ' || spec AS text FROM opening ORDER BY id",
        );
        assert_eq!(
            stored,
            [
                format!("V {DRAWER_SPEC}"),
                format!("W {DOORS_SPEC}"),
                r#"V {"kind":"doors","doors":1,"share":1}"#.into(),
            ]
        );
    }

    /// Writes an opening row directly, past the store's own checks.
    fn insert_opening(
        store: &mut Store,
        id: u128,
        cabinet: u128,
        position: &str,
        spec: &str,
    ) -> QueryResult<usize> {
        diesel::sql_query(
            "INSERT INTO opening (id, cabinet_id, position, spec) VALUES (?, ?, ?, ?)",
        )
        .bind::<Text, _>(Uuid::from_u128(id).to_string())
        .bind::<Text, _>(Uuid::from_u128(cabinet).to_string())
        .bind::<Text, _>(position)
        .bind::<Text, _>(spec)
        .execute(&mut store.conn)
    }

    #[test]
    fn an_opening_the_model_refuses_does_not_load() {
        let (mut store, job) = saved_kitchen();
        insert_opening(&mut store, 20, 10, "V", DRAWER_SPEC).unwrap();
        insert_opening(&mut store, 21, 10, "W", DOORS_SPEC).unwrap();
        assert_eq!(store.job(job.id.uuid()).unwrap().openings.len(), 2);

        let edited = |from, to| DRAWER_SPEC.replace(from, to);
        let refused = [
            ("", DRAWER_SPEC.into()),
            ("V0", DRAWER_SPEC.into()),
            ("V~", DRAWER_SPEC.into()),
            ("X", edited(r#""doors":1"#, r#""doors":0"#)),
            ("X", edited(r#""doors":1"#, r#""doors":3"#)),
            ("X", edited(r#""height":152400000"#, r#""height":0"#)),
            (
                "X",
                edited(r#""height":152400000"#, r#""height":6000000000"#),
            ),
            ("X", edited(r#""height":152400000"#, r#""share":2"#)),
            (
                "X",
                edited(r#""height":152400000"#, r#""height":152400000,"share":1"#),
            ),
            ("X", edited(r#","height":152400000"#, "")),
            ("X", edited(r#""kind":"drawer""#, r#""kind":1"#)),
            ("X", edited(r#""doors":1"#, r#""doors":1,"colour":"red""#)),
            ("X", "[]".into()),
        ];
        for (position, spec) in &refused {
            insert_opening(&mut store, 30, 11, position, spec).unwrap();
            assert!(
                matches!(
                    store.job(job.id.uuid()),
                    Err(StoreError::Query(
                        diesel::result::Error::DeserializationError(_)
                    ))
                ),
                "{position} {spec} must not load"
            );
            diesel::sql_query("DELETE FROM opening WHERE position = ?")
                .bind::<Text, _>(position)
                .execute(&mut store.conn)
                .unwrap();
        }
    }

    #[test]
    fn schema_rejects_an_opening_without_a_cabinet_or_with_malformed_json() {
        use diesel::result::DatabaseErrorKind::{CheckViolation, ForeignKeyViolation};
        use diesel::result::Error::DatabaseError;

        let (mut store, _) = saved_kitchen();
        assert!(matches!(
            insert_opening(&mut store, 20, 99, "V", DRAWER_SPEC),
            Err(DatabaseError(ForeignKeyViolation, _))
        ));
        assert!(matches!(
            insert_opening(&mut store, 21, 10, "V", r#"{"kind":"#),
            Err(DatabaseError(CheckViolation, _))
        ));
        assert!(matches!(
            insert_opening(&mut store, 22, 10, "V", DRAWER_SPEC),
            Ok(1)
        ));
    }

    /// Adds a table, `note`, that references cabinets the way later tables will.
    fn create_notes(store: &mut Store) {
        store
            .conn
            .batch_execute(
                "CREATE TABLE note (
                     cabinet_id TEXT NOT NULL REFERENCES cabinet (id) ON DELETE CASCADE,
                     text       TEXT NOT NULL
                 ) STRICT;",
            )
            .unwrap();
    }

    fn add_note(store: &mut Store, cabinet: u128, text: &str) {
        diesel::sql_query("INSERT INTO note VALUES (?, ?)")
            .bind::<Text, _>(Uuid::from_u128(cabinet).to_string())
            .bind::<Text, _>(text)
            .execute(&mut store.conn)
            .unwrap();
    }

    fn notes(store: &mut Store) -> Vec<String> {
        texts(&mut store.conn, "SELECT text FROM note ORDER BY text")
    }

    #[test]
    fn rows_referencing_a_cabinet_survive_saves_that_keep_it() {
        let (mut store, mut job) = saved_kitchen();
        create_notes(&mut store);
        add_note(&mut store, 10, "sink: check the plumbing");
        add_note(&mut store, 11, "drawers: soft close");

        job.fields = quoting("Smith kitchen and bath");
        job.cabinets
            .insert(EntityId::from_u128(11), cabinet("Drawer base", 610));
        store.save_job(&job, 2_000).unwrap();

        assert_eq!(store.job(job.id.uuid()).unwrap(), job);
        assert_eq!(
            notes(&mut store),
            ["drawers: soft close", "sink: check the plumbing"]
        );
    }

    /// Records every write to `table` from here on, for [`writes`] to read.
    fn record_writes(store: &mut Store, table: &str) {
        store
            .conn
            .batch_execute(&format!(
                "CREATE TABLE write (op TEXT NOT NULL, id TEXT NOT NULL) STRICT;
                 CREATE TRIGGER write_insert AFTER INSERT ON {table}
                     BEGIN INSERT INTO write VALUES ('insert', NEW.id); END;
                 CREATE TRIGGER write_update AFTER UPDATE ON {table}
                     BEGIN INSERT INTO write VALUES ('update', NEW.id); END;
                 CREATE TRIGGER write_delete AFTER DELETE ON {table}
                     BEGIN INSERT INTO write VALUES ('delete', OLD.id); END;"
            ))
            .unwrap();
    }

    /// The writes recorded since the last call, in order, as (operation, row number).
    fn writes(store: &mut Store) -> Vec<(String, u128)> {
        #[derive(QueryableByName)]
        struct Write {
            #[diesel(sql_type = Text)]
            op: String,
            #[diesel(sql_type = Text, deserialize_as = DbUuid)]
            id: Uuid,
        }
        let writes = diesel::sql_query("SELECT op, id FROM write ORDER BY rowid")
            .load::<Write>(&mut store.conn)
            .unwrap()
            .into_iter()
            .map(|w| (w.op, w.id.as_u128()))
            .collect();
        store.conn.batch_execute("DELETE FROM write").unwrap();
        writes
    }

    #[test]
    fn a_save_writes_only_the_cabinets_added_changed_or_deleted() {
        let (mut store, mut job) = saved_kitchen();
        record_writes(&mut store, "cabinet");
        let save = |store: &mut Store, job: &Job| {
            store.save_job(job, 2_000).unwrap();
            writes(store)
        };
        let expected = |op: &str, n| vec![(op.to_string(), n)];

        job.cabinets
            .insert(EntityId::from_u128(12), cabinet("Upper", 762));
        assert_eq!(save(&mut store, &job), expected("insert", 12));
        job.cabinets.remove(&EntityId::from_u128(10));
        assert_eq!(save(&mut store, &job), expected("delete", 10));
        job.cabinets
            .insert(EntityId::from_u128(11), cabinet("Drawer base", 610));
        assert_eq!(save(&mut store, &job), expected("update", 11));
        job.fields = quoting("Smith kitchen and bath");
        assert_eq!(save(&mut store, &job), []);
        assert_eq!(store.job(job.id.uuid()).unwrap(), job);
    }

    #[test]
    fn a_failed_save_leaves_the_job_as_it_stood() {
        let (mut store, saved) = saved_kitchen();
        let upper = EntityId::from_u128(12);
        store
            .conn
            .batch_execute(&format!(
                "CREATE TRIGGER refuse BEFORE INSERT ON cabinet WHEN NEW.id = '{}'
                     BEGIN SELECT RAISE(ABORT, 'refused'); END",
                upper.uuid()
            ))
            .unwrap();

        let edited = Job {
            fields: quoting("Smith kitchen and bath"),
            cabinets: BTreeMap::from([
                (EntityId::from_u128(11), cabinet("Drawer base", 610)),
                (upper, cabinet("Upper", 762)),
            ]),
            ..saved.clone()
        };
        assert!(matches!(
            store.save_job(&edited, 2_000),
            Err(StoreError::Query(_))
        ));

        assert_eq!(store.job(saved.id.uuid()).unwrap(), saved);
        assert_eq!(
            store.jobs().unwrap(),
            [summary(
                saved.id.uuid(),
                "Smith kitchen",
                Status::Quoting,
                1_000,
                &[("base", 2)]
            )]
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
        let kitchen_job = with_cabinets(&mut store, kitchen, kitchen_cabinets);
        store.save_job(&kitchen_job, 4_000).unwrap();
        let vanity_job = with_cabinets(&mut store, vanity, vanity_cabinets);
        store.save_job(&vanity_job, 5_000).unwrap();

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

    fn preview_move(s: &mut Session, id: EntityId, x: i64) -> Json {
        s.execute("cabinet.preview_move", json!({"id": id, "x": x}))
            .unwrap()
    }

    #[test]
    fn only_a_measured_right_wall_end_limits_moves_and_appends() {
        let db = TempDb::new();
        let mut store = Store::open(&db.0).unwrap();
        let kitchen = Uuid::from_u128(1);
        let base = EntityId::from_u128(10);
        let template = cabinet_templates()
            .unwrap()
            .iter()
            .find(|t| t.name == "Base, 1 door")
            .unwrap();
        store
            .create_job(kitchen, "Kitchen with a wall end", 0)
            .unwrap();
        let job = with_cabinets(
            &mut store,
            kitchen,
            BTreeMap::from([(base, Cabinet::from_template(template))]),
        );
        store.save_job(&job, 0).unwrap();
        let open_session = |store: &mut Store| {
            let mut ids = (20..).map(EntityId::from_u128);
            let doc = store.job(kitchen).unwrap().document().unwrap();
            Session::open(doc, Box::new(move || ids.next().unwrap()))
        };
        let mut unmeasured = open_session(&mut store);
        assert_eq!(
            preview_move(&mut unmeasured, base, 12_000_000_000),
            json!({"blocker": null}),
            "the drawn wall does not limit an unmeasured Kitchen"
        );
        assert_eq!(
            preview_move(&mut unmeasured, base, -1),
            json!({"blocker": {"kind": "left_wall_end"}})
        );

        const WALL_END: i64 = 2_438_400_000; // 96"
        const FLUSH: i64 = 1_828_800_000; // 72", leaving room for a 24" cabinet
        diesel::sql_query("UPDATE room SET wall_length = ? WHERE id = ?")
            .bind::<BigInt, _>(WALL_END)
            .bind::<Text, _>(job.room.id.to_string())
            .execute(&mut store.conn)
            .unwrap();
        drop(store);
        let mut store = Store::open(&db.0).unwrap();
        let mut measured = open_session(&mut store);
        assert_eq!(
            preview_move(&mut measured, base, FLUSH),
            json!({"blocker": null})
        );
        assert_eq!(
            preview_move(&mut measured, base, FLUSH + 1),
            json!({"blocker": {"kind": "right_wall_end", "x": WALL_END}})
        );
        assert_eq!(
            measured.execute("cabinet.move", json!({"id": base, "x": FLUSH + 1})),
            Err(CommandError::PlacementBlocked(
                PlacementBlocker::RightWallEnd {
                    x: Length::from_nm(WALL_END),
                }
            ))
        );
        assert_eq!(measured.revision(), 0);
        assert!(!measured.can_undo());
        assert!(measured.journal.is_empty());
        measured
            .execute("cabinet.move", json!({"id": base, "x": FLUSH}))
            .unwrap();
        let before = measured.document().clone();
        let revision = measured.revision();
        let journal = measured.journal.clone();
        assert_eq!(
            measured.execute("cabinet.create", json!({"template": template.id})),
            Err(CommandError::BadParams {
                id: "cabinet.create".into(),
                msg: "the cabinet would extend past the right wall end".into(),
            }),
            "the append must reject even though the earlier gap fits the new cabinet"
        );
        assert_eq!(measured.document(), &before);
        assert_eq!(measured.revision(), revision);
        assert_eq!(measured.journal, journal);
    }

    #[test]
    fn a_stored_reservation_blocks_its_run_but_not_the_run_above_it() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        let [base, wall, reserved] = [10, 11, 12].map(EntityId::from_u128);
        store
            .create_job(kitchen, "Kitchen with a range clearance", 0)
            .unwrap();
        let cabinets = BTreeMap::from([(base, "Base, 1 door"), (wall, "Wall, 1 door")])
            .into_iter()
            .map(|(id, name)| {
                let template = cabinet_templates()
                    .unwrap()
                    .iter()
                    .find(|t| t.name == name)
                    .unwrap();
                (id, Cabinet::from_template(template))
            })
            .collect();
        let job = with_cabinets(&mut store, kitchen, cabinets);
        store.save_job(&job, 0).unwrap();
        // A fixed span of the base run, with both ends beyond the signed 32-bit range.
        const START: i64 = 2_744_787_500; // 108 1/16"
        const END: i64 = 3_049_587_500; // 120 1/16"
        diesel::sql_query(
            "INSERT INTO reservation (id, room_id, name, run, start_x, end_x)
             VALUES (?, ?, 'Range clearance', 'base', ?, ?)",
        )
        .bind::<Text, _>(reserved.to_string())
        .bind::<Text, _>(job.room.id.to_string())
        .bind::<BigInt, _>(START)
        .bind::<BigInt, _>(END)
        .execute(&mut store.conn)
        .unwrap();

        let job = store.job(kitchen).unwrap();
        let before = job.document().unwrap();
        let mut s = Session::open(before.clone(), Box::new(|| EntityId::from_u128(20)));
        assert_eq!(
            preview_move(&mut s, base, START),
            json!({"blocker": {"kind": "reservation", "id": reserved, "name": "Range clearance"}})
        );
        assert_eq!(preview_move(&mut s, wall, START), json!({"blocker": null}));
        for flush in [START - 609_600_000, END] {
            assert_eq!(preview_move(&mut s, base, flush), json!({"blocker": null}));
        }
        assert_eq!(
            s.execute("cabinet.move", json!({"id": base, "x": START})),
            Err(CommandError::PlacementBlocked(
                PlacementBlocker::Reservation {
                    id: reserved,
                    name: "Range clearance".into(),
                }
            ))
        );
        assert!(matches!(
            s.execute("entity.delete", json!({"id": reserved})),
            Err(CommandError::BadParams { .. })
        ));
        assert_eq!(s.document(), &before);
        assert!(!s.can_undo());
        assert!(s.journal.is_empty());
    }

    /// This JSON is part of the versioned native format (see `docs/decisions.md`, a cabinet's parameters are a JSON spec).
    #[test]
    fn a_cabinet_spec_is_stored_as_readable_json() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let mut sink = cabinet("Sink base", 914);
        sink.spec.position = CabinetPosition {
            x: Length::from_nm(914_000_001),
            y: Length::from_nm(1_587_500),
            z: Length::from_nm(396_875),
        };
        let cabinets = BTreeMap::from([(EntityId::from_u128(10), sink)]);
        let job = with_cabinets(&mut store, kitchen, cabinets);
        store.save_job(&job, 0).unwrap();
        let stored: Vec<String> = cabinet::table
            .select(cabinet::spec)
            .load(&mut store.conn)
            .unwrap();
        assert_eq!(stored, [SINK_BASE_SPEC]);
        let loaded = store.job(kitchen).unwrap();
        let bounds = loaded.cabinets[&EntityId::from_u128(10)].spec.bounds();
        assert_eq!(
            bounds.min.map(Length::nm),
            [914_000_001, 1_587_500, 396_875]
        );
    }

    /// An in-memory database at the historical schema immediately before `version`.
    fn database_before(version: &str) -> Store {
        let mut conn = SqliteConnection::establish(":memory:").unwrap();
        for migration in conn.pending_migrations(MIGRATIONS).unwrap() {
            if migration.name().version().to_string().as_str() >= version {
                break;
            }
            conn.run_migration(&*migration).unwrap();
        }
        Store { conn }
    }

    #[test]
    fn joint_defaults_migration_backfills_butt_defaults_and_inherited_overrides() {
        let mut store = database_before("20261229000000");
        let (id, room) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let pantry = EntityId::from_u128(10);
        insert(&mut store, &id.to_string(), "quoting", 0).unwrap();
        diesel::sql_query("INSERT INTO room (id, job_id, name) VALUES (?, ?, 'Kitchen')")
            .bind::<Text, _>(room.to_string())
            .bind::<Text, _>(id.to_string())
            .execute(&mut store.conn)
            .unwrap();
        let legacy = json!({
            "name": "Tall pantry", "type": "tall",
            "size": {"width": 609_600_000, "height": 2_133_600_000, "depth": 609_600_000},
            "toe": {"height": 101_600_000, "setback": 76_200_000},
            "top": "full top", "shelves": 3, "position": {"x": 1, "y": 0, "z": 0},
            "stock": {"carcass": 19_050_000, "back": 15_875_000, "shelf": 19_050_000,
                      "front": 19_050_000, "drawer_box": 12_700_000, "drawer_bottom": 12_700_000},
        });
        insert_cabinet(&mut store, 10, id, room, &legacy.to_string()).unwrap();
        store.conn.run_pending_migrations(MIGRATIONS).unwrap();

        let job = store.job(id).unwrap();
        assert_eq!(
            job.room.joint_defaults,
            JointDefaults {
                bottom: Joint::Butt,
                full_top: Joint::Butt,
            }
        );
        assert_eq!(
            job.cabinets[&pantry].spec.joint_overrides,
            JointOverrides::default()
        );
        let stored = cabinet::table
            .select(cabinet::spec)
            .first::<String>(&mut store.conn)
            .unwrap();
        let mut expected = legacy;
        expected["joint_overrides"] = json!({"bottom": null, "full_top": null});
        assert_eq!(serde_json::from_str::<Json>(&stored).unwrap(), expected);
    }

    #[test]
    fn stock_migration_preserves_legacy_panels_and_purchased_drawer_fit() {
        use kaleidoscope_model::{DrawerFit, PartName, layout};
        let mut store = database_before("20261216000000");
        let (id, room) = (Uuid::from_u128(1), Uuid::from_u128(2));
        insert(&mut store, &id.to_string(), "quoting", 0).unwrap();
        diesel::sql_query("INSERT INTO room (id, job_id, name) VALUES (?, ?, 'Kitchen')")
            .bind::<Text, _>(room.to_string())
            .bind::<Text, _>(id.to_string())
            .execute(&mut store.conn)
            .unwrap();
        let legacy = r#"{"name":"Drawer base","type":"base","size":{"width":381000000,"height":876300000,"depth":609600000},"toe":{"height":101600000,"setback":76200000},"top":"stretchers","shelves":1,"position":{"x":1,"y":0,"z":0}}"#;
        insert_cabinet(&mut store, 10, id, room, legacy).unwrap();
        insert_opening(&mut store, 20, 10, "V", DRAWER_SPEC).unwrap();
        insert_opening(
            &mut store,
            21,
            10,
            "W",
            r#"{"kind":"doors","doors":1,"share":1}"#,
        )
        .unwrap();
        store.conn.run_pending_migrations(MIGRATIONS).unwrap();
        let job = store.job(id).unwrap();
        let placed = layout(&job.cabinets, &job.openings, job.room.joint_defaults);
        let base = &placed[0];
        assert_eq!(base.cabinet.spec.stock, job.room.stock);
        assert_eq!(
            serde_json::to_value(job.room.stock).unwrap(),
            json!({
                "carcass": 19_050_000, "back": 19_050_000, "shelf": 19_050_000,
                "front": 19_050_000, "drawer_box": 12_700_000, "drawer_bottom": 12_700_000
            })
        );
        let bottom = base
            .parts()
            .iter()
            .find(|part| part.name == PartName::Bottom)
            .unwrap();
        assert_eq!(
            [bottom.length.nm(), bottom.width.nm()],
            [342_900_000, 590_550_000]
        );
        let [
            DrawerFit::Slide {
                size: Some(size), ..
            },
        ] = base.hardware().drawers.as_slice()
        else {
            panic!("expected a purchased drawer");
        };
        assert_eq!(size[0].nm(), 332_581_250);
        assert_eq!(base.parts().len(), 9);
        store.save_job(&job, 1).unwrap();
        assert_eq!(store.job(id).unwrap(), job);
    }

    #[test]
    fn saved_cabinets_gain_toe_top_shelves_and_elevation_by_type() {
        let mut store = database_before("20261111000000");
        let kitchen = Uuid::from_u128(1);
        insert(&mut store, &kitchen.to_string(), "quoting", 0).unwrap();
        for (n, cabinet_type) in (10..).zip(["base", "wall", "tall", "vanity", "closet"]) {
            let spec = format!(
                r#"{{"name":"Cabinet","type":"{cabinet_type}","size":{{"width":914000000,"height":876300000,"depth":609600000}}}}"#
            );
            insert_roomless_cabinet(&mut store, n, kitchen, &spec).unwrap();
        }
        store.conn.run_next_migration(MIGRATIONS).unwrap();

        let carried: Vec<_> = texts(
            &mut store.conn,
            "SELECT spec AS text FROM cabinet ORDER BY id",
        )
        .iter()
        .map(|spec| {
            let spec: serde_json::Value = serde_json::from_str(spec).unwrap();
            json!([
                spec["type"],
                spec["toe"],
                spec["top"],
                spec["shelves"],
                spec["elevation"]
            ])
        })
        .collect();
        let (toe, none) = (
            json!({"height": 101_600_000, "setback": 76_200_000}),
            json!({"height": 0, "setback": 0}),
        );
        assert_eq!(
            carried,
            [
                json!(["base", toe, "stretchers", 0, 0]),
                json!(["wall", none, "full top", 0, 1_371_600_000]),
                json!(["tall", toe, "full top", 0, 0]),
                json!(["vanity", toe, "stretchers", 0, 0]),
                json!(["closet", toe, "stretchers", 0, 0]),
            ]
        );
    }

    #[test]
    fn a_cabinet_spec_the_model_refuses_does_not_load() {
        let mut store = in_memory();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 0).unwrap();
        let room = store.job(kitchen).unwrap().room.id.uuid();
        insert_cabinet(&mut store, 100, kitchen, room, SINK_BASE_SPEC).unwrap();
        assert_eq!(store.job(kitchen).unwrap().cabinets.len(), 1);

        let edited = |from, to| SINK_BASE_SPEC.replace(from, to);
        let refused = [
            edited(r#""width":914000000"#, r#""width":6000000000"#),
            edited(r#""width":914000000"#, r#""width":0"#),
            edited(r#""toe":{"height":101600000"#, r#""toe":{"height":-1"#),
            edited(r#""shelves":1"#, r#""shelves":21"#),
            edited(r#""back":19050000"#, r#""back":0"#),
            edited(r#""drawer_box":12700000"#, r#""drawer_box":-1"#),
            edited(r#","drawer_bottom":12700000"#, ""),
            edited(r#""top":"stretchers""#, r#""top":1"#),
            edited(r#","z":396875"#, ""),
            edited(r#""x":914000001"#, r#""x":0.5"#),
            edited(r#""z":396875"#, r#""z":396875,"elevation":0"#),
            edited(r#""bottom":null"#, r#""bottom":"dado""#),
            edited(r#""full_top":null"#, r#""full_top":null,"back":"stopped""#),
            edited(r#""bottom":null,"#, ""),
            edited(r#","full_top":null"#, ""),
            r#"[]"#.into(),
        ];
        for (n, spec) in (2..).zip(&refused) {
            let job_id = Uuid::from_u128(n);
            store.create_job(job_id, "Smith kitchen", 0).unwrap();
            let room = store.job(job_id).unwrap().room.id.uuid();
            insert_cabinet(&mut store, 100 + n, job_id, room, spec).unwrap();
            assert!(
                matches!(
                    store.job(job_id),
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
        let room = store.job(kitchen).unwrap().room.id.uuid();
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
        assert_eq!(
            texts(
                &mut newer,
                "SELECT name AS text FROM sqlite_schema WHERE type = 'table'"
            ),
            ["__diesel_schema_migrations"]
        );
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
