//! Domain types as SQLite column values. They are wrappers here because engine crates stay free of database code.

use std::fmt;

use diesel::backend::Backend;
use diesel::deserialize::{self, FromSql, FromSqlRow};
use diesel::expression::AsExpression;
use diesel::serialize::{self, IsNull, Output, ToSql};
use diesel::sql_types::{BigInt, Text};
use diesel::sqlite::Sqlite;
use kaleidoscope_core::Length;
use kaleidoscope_model::{OpeningSpec, Position, Run, Spec, Status};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

/// Stored as a hyphenated UUID.
#[derive(Debug, Clone, Copy, AsExpression, FromSqlRow)]
#[diesel(sql_type = Text)]
pub struct DbUuid(Uuid);

impl From<Uuid> for DbUuid {
    fn from(id: Uuid) -> Self {
        DbUuid(id)
    }
}

impl From<DbUuid> for Uuid {
    fn from(id: DbUuid) -> Self {
        id.0
    }
}

impl ToSql<Text, Sqlite> for DbUuid {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.0.to_string());
        Ok(IsNull::No)
    }
}

impl FromSql<Text, Sqlite> for DbUuid {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let text = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
        Uuid::try_parse(&text)
            .map(DbUuid)
            .map_err(|e| format!("bad id `{text}`: {e}").into())
    }
}

/// Stored as [`Status::key`].
#[derive(Debug, Clone, Copy, AsExpression, FromSqlRow)]
#[diesel(sql_type = Text)]
pub struct DbStatus(Status);

impl From<Status> for DbStatus {
    fn from(status: Status) -> Self {
        DbStatus(status)
    }
}

impl From<DbStatus> for Status {
    fn from(status: DbStatus) -> Self {
        status.0
    }
}

impl ToSql<Text, Sqlite> for DbStatus {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.0.key());
        Ok(IsNull::No)
    }
}

impl FromSql<Text, Sqlite> for DbStatus {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let key = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
        Status::from_key(&key)
            .map(DbStatus)
            .ok_or_else(|| format!("unknown job status `{key}`").into())
    }
}

/// Stored as its key.
#[derive(Debug, Clone, AsExpression, FromSqlRow)]
#[diesel(sql_type = Text)]
pub struct DbPosition(Position);

impl From<Position> for DbPosition {
    fn from(position: Position) -> Self {
        DbPosition(position)
    }
}

impl From<DbPosition> for Position {
    fn from(position: DbPosition) -> Self {
        position.0
    }
}

impl ToSql<Text, Sqlite> for DbPosition {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.0.as_str());
        Ok(IsNull::No)
    }
}

impl FromSql<Text, Sqlite> for DbPosition {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let key = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
        Position::parse(&key)
            .map(DbPosition)
            .ok_or_else(|| format!("bad position `{key}`").into())
    }
}

/// Stored in integer nanometres.
#[derive(FromSqlRow)]
#[diesel(sql_type = BigInt)]
pub struct DbLength(Length);

impl From<DbLength> for Length {
    fn from(length: DbLength) -> Self {
        length.0
    }
}

impl FromSql<BigInt, Sqlite> for DbLength {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let nm = <i64 as FromSql<BigInt, Sqlite>>::from_sql(value)?;
        Ok(DbLength(Length::from_nm(nm)))
    }
}

/// Stored as [`Run::key`].
#[derive(FromSqlRow)]
#[diesel(sql_type = Text)]
pub struct DbRun(Run);

impl From<DbRun> for Run {
    fn from(run: DbRun) -> Self {
        run.0
    }
}

impl FromSql<Text, Sqlite> for DbRun {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let key = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
        Run::from_key(&key)
            .map(DbRun)
            .ok_or_else(|| format!("unknown run `{key}`").into())
    }
}

/// A spec, stored as a JSON object.
#[derive(Debug, Clone, AsExpression, FromSqlRow)]
#[diesel(sql_type = Text)]
pub struct DbJson<T>(pub(super) T);

impl<T> From<T> for DbJson<T> {
    fn from(value: T) -> Self {
        DbJson(value)
    }
}

impl From<DbJson<Spec>> for Spec {
    fn from(spec: DbJson<Spec>) -> Self {
        spec.0
    }
}

impl From<DbJson<OpeningSpec>> for OpeningSpec {
    fn from(spec: DbJson<OpeningSpec>) -> Self {
        spec.0
    }
}

impl<T: Serialize + fmt::Debug> ToSql<Text, Sqlite> for DbJson<T> {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(serde_json::to_string(&self.0)?);
        Ok(IsNull::No)
    }
}

impl<T: DeserializeOwned> FromSql<Text, Sqlite> for DbJson<T> {
    fn from_sql(value: <Sqlite as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
        let text = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
        serde_json::from_str(&text)
            .map(DbJson)
            .map_err(|e| format!("bad spec: {e}").into())
    }
}
