//! The app's SQLite database, through Diesel. Its schema is the native format: the migrations in `apps/kaleidoscope/migrations/`, recorded in Diesel's `__diesel_schema_migrations` table (see `docs/decisions.md`).

mod columns;
mod schema;

use std::env::{home_dir, var_os};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use diesel::migration::MigrationSource;
use diesel::prelude::*;
use diesel::sqlite::Sqlite;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use kaleidoscope_model::{Job, Status};
use uuid::Uuid;

use self::columns::{DbStatus, DbUuid};
use self::schema::job;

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
#[derive(Debug, Clone, PartialEq, Eq, Queryable, Selectable)]
#[diesel(table_name = job, check_for_backend(Sqlite))]
pub struct JobSummary {
    #[diesel(deserialize_as = DbUuid)]
    pub id: Uuid,
    pub name: String,
    #[diesel(deserialize_as = DbStatus)]
    pub status: Status,
    pub updated_at: i64,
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

    /// `now` is Unix time in milliseconds. A new job starts as [`Status::Quoting`].
    pub fn create_job(&mut self, id: Uuid, name: &str, now: i64) -> Result<(), StoreError> {
        diesel::insert_into(job::table)
            .values(NewJob {
                id,
                name,
                status: Status::default(),
                created_at: now,
                updated_at: now,
            })
            .execute(&mut self.conn)?;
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

    /// Saves a job's fields as changed at `now`, which moves it to the top of the job list.
    pub fn update_job(&mut self, id: Uuid, fields: &Job, now: i64) -> Result<(), StoreError> {
        let updated = diesel::update(job::table.find(DbUuid::from(id)))
            .set((
                job::name.eq(&fields.name),
                job::status.eq(DbStatus::from(fields.status)),
                job::updated_at.eq(now),
            ))
            .execute(&mut self.conn)?;
        if updated == 0 {
            return Err(StoreError::Query(diesel::result::Error::NotFound));
        }
        Ok(())
    }

    /// Most recently changed first.
    pub fn jobs(&mut self) -> Result<Vec<JobSummary>, StoreError> {
        Ok(job::table
            .select(JobSummary::as_select())
            .order((job::updated_at.desc(), job::id.desc()))
            .load(&mut self.conn)?)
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
    use diesel::sql_types::{BigInt, Text};

    use super::*;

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

    fn insert(store: &mut Store, id: &str, status: &str, updated_at: i64) -> QueryResult<usize> {
        diesel::sql_query("INSERT INTO job VALUES (?, 'Job', ?, 0, ?)")
            .bind::<Text, _>(id)
            .bind::<Text, _>(status)
            .bind::<BigInt, _>(updated_at)
            .execute(&mut store.conn)
    }

    fn summary(id: Uuid, name: &str, status: Status, updated_at: i64) -> JobSummary {
        JobSummary {
            id,
            name: name.into(),
            status,
            updated_at,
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
                summary(vanity, "Lee vanity", Status::Quoting, 2_000),
                summary(kitchen, "Smith kitchen", Status::Quoting, 1_000),
            ]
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
        store.update_job(kitchen, &edited, 3_000).unwrap();

        assert_eq!(store.job(kitchen).unwrap(), edited);
        assert_eq!(
            store.jobs().unwrap(),
            [
                summary(kitchen, "Smith kitchen and bath", Status::Build, 3_000),
                summary(vanity, "Lee vanity", Status::Quoting, 2_000),
            ]
        );
    }

    #[test]
    fn a_missing_job_is_not_found() {
        let mut store = in_memory();
        let missing = Uuid::from_u128(1);
        let not_found = |r| matches!(r, Err(StoreError::Query(diesel::result::Error::NotFound)));
        assert!(not_found(store.job(missing).map(drop)));
        let fields = Job {
            name: "Smith kitchen".into(),
            status: Status::Quoting,
        };
        assert!(not_found(store.update_job(missing, &fields, 0)));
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
