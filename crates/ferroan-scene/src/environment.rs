// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/ViewerEnvironment.cs (FromOSD, FromWLOSD)
//   Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs
//     (RegionLoaded, StoreOnRegion)
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//   (StoreOnRegion recorded at 7dbaf74dd6d4c520d31875b7e37a31fade29323a)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One region's environment settings row.
//!
//! `LoadRegionEnvironmentSettings`, `StoreRegionEnvironmentSettings` and
//! `RemoveRegionEnvironmentSettings` at Pin8 `c401bceecd`:
//! `SQLiteSimulationData.cs` 425–476, `MySQLSimulationData.cs` 818–882 and
//! `PGSQLSimulationData.cs` 829–889. Pin9 does not change those three
//! functions. The cell is the string the caller passes.
//! `StoreOnRegion` (`EnvironmentModule.cs` 222) passes
//! `SerializeLLSDNotationFull` of the environment, or removes the row when
//! the environment is null. [`apply_region_environment`] is the
//! `RegionLoaded` parse. It does not rewrite a WindLight array.
//!
//! The table is `regionenvironment`, created by each backend's `RegionStore`
//! migrations. SQLite version 31 stores `region_id` as varchar and
//! `llsd_settings` as text. MySQL version 31 does the same and version 62
//! widens the settings column to `MEDIUMTEXT`. PostgreSQL version 37 stores
//! `region_id` as uuid and `llsd_settings` as varchar. SQLite and PostgreSQL
//! declare `llsd_settings NOT NULL`, and `region_id` is the primary key on
//! each backend. MySQL version 62's `MODIFY llsd_settings MEDIUMTEXT` drops
//! `NOT NULL`, so only MySQL can hold a NULL cell. Ferroan does not run
//! those migrations. A store it opens is already at the pinned `RegionStore`
//! version, which includes the table.
//!
//! SQLite and MySQL key the row by `UUID.ToString()`, the lowercase
//! hyphenated form. PostgreSQL keys it by the uuid column. A missing row
//! loads as an empty string. MySQL `REPLACE`s the row. SQLite updates the
//! existing row or inserts one; Ferroan deletes and inserts in one
//! transaction, which leaves the same cells. PostgreSQL deletes and then
//! inserts on two connections (TB205). Ferroan runs those two statements in
//! one transaction (D140), and the terrain writer already does the same, so
//! a failed insert does not leave the row missing. A cell longer than
//! [`ENVIRONMENT_BYTES`] is refused (`region.environment-bytes`), and a day
//! cycle above [`MAX_ENVIRONMENT_FRAMES`] is refused before it is serialized
//! (`region.environment-frames`).

use ferroan_db::{Backend, Pool};
use ferroan_diag::{Kind, REGION_ENVIRONMENT_BYTES, REGION_ENVIRONMENT_FRAMES};
use ferroan_llsd::Llsd;
use thiserror::Error;
use uuid::Uuid;

use crate::objects::ObjectStoreKind;
use crate::viewer_environment::ViewerEnvironment;

/// What `RegionLoaded` installs for one stored document.
///
/// `applied` is false and `version` is -1 when the cell is empty or the
/// document does not deserialize. A map uses `FromOSD`. An array is the
/// legacy WindLight body: the scalars stay at the fresh `ViewerEnvironment`
/// and `windlight` is set. This does not call `StoreOnRegion`.
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedRegionEnvironment {
    pub applied: bool,
    pub version: i32,
    pub day_length: i32,
    pub day_offset: i32,
    pub flags: i32,
    pub altitudes: [f32; 3],
    pub windlight: bool,
}

impl AppliedRegionEnvironment {
    /// No row, an empty cell, or a document that did not deserialize.
    pub fn absent() -> Self {
        Self {
            applied: false,
            version: -1,
            day_length: 14_400,
            day_offset: 57_600,
            flags: 0,
            altitudes: [1000.0, 2000.0, 3000.0],
            windlight: false,
        }
    }

    fn fresh() -> Self {
        Self {
            applied: true,
            version: 0,
            ..Self::absent()
        }
    }
}

/// `RegionLoaded` after `LoadRegionEnvironmentSettings`.
pub fn apply_region_environment(text: &str) -> AppliedRegionEnvironment {
    if text.is_empty() {
        return AppliedRegionEnvironment::absent();
    }
    let body = match deserialize_document(text) {
        Ok(body) => body,
        Err(()) => return AppliedRegionEnvironment::absent(),
    };
    if matches!(body, Osd::Array(_)) {
        return AppliedRegionEnvironment {
            windlight: true,
            ..AppliedRegionEnvironment::fresh()
        };
    }
    let mut environment = AppliedRegionEnvironment::fresh();
    from_osd(&mut environment, &body);
    environment
}

/// Open the region store and load one region's environment text.
/// A missing SQLite file is an empty string, the same as a missing row.
pub async fn open_region_environment(
    connection: &str,
    kind: ObjectStoreKind,
    region: Uuid,
) -> Result<String, EnvironmentError> {
    if kind == ObjectStoreKind::Sqlite {
        let path = ferroan_db::sqlite_filename(connection)
            .map_err(|error| EnvironmentError::Store(error.to_string()))?;
        if !path.exists() {
            return Ok(String::new());
        }
    }
    let backend = match kind {
        ObjectStoreKind::Sqlite => Backend::Sqlite,
        ObjectStoreKind::Mysql => Backend::Mysql,
        ObjectStoreKind::Postgres => Backend::Postgres,
    };
    let pool = Pool::open(backend, connection, &["RegionStore"])
        .await
        .map_err(|error| EnvironmentError::Store(error.to_string()))?;
    let result = load_region_environment(&pool, region).await;
    pool.close().await;
    result
}

/// One parsed LLSD document. [`Osd::Map`] keeps the document's key order,
/// the order `OSDMap` enumerates.
pub(crate) enum Osd {
    Undef,
    Bool(bool),
    Int(i32),
    Long(i64),
    Real(f64),
    String(String),
    Array(Vec<Osd>),
    Map(Vec<(String, Osd)>),
}

pub(crate) fn deserialize_document(text: &str) -> Result<Osd, ()> {
    let bytes = text.as_bytes();
    let starts = |prefix: &[u8]| {
        bytes
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    // OSDParser.Deserialize(string). A body with none of these prefixes is JSON.
    if starts(b"<llsd>") || starts(b"<?xml") || starts(b"<? llsd/xml") {
        return ferroan_llsd::from_xml(bytes)
            .map(|value| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    if starts(b"<? llsd/notatio") {
        return ferroan_llsd::from_notation(bytes)
            .map(|value| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    if starts(b"<? llsd/binary") {
        return ferroan_llsd::from_binary(bytes)
            .map(|(value, _)| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    json_document(text)
}

/// `OSDParser.Deserialize(byte[])` — the default day asset's entry
/// (`EnvironmentModule.cs` 159 deserializes `defEnv.Data`, the asset's raw
/// bytes), following the libopenmetaverse tree at `a3596616c`'s
/// `StructuredData.cs` 2395-2415. The 1.2.9 package the pin builds carries no
/// sources, and the JSON arm's recorded answers — the pin deserializing the
/// fixture's day-asset bytes — are what `fixtures/environment-module/module.json`
/// holds.
///
/// The dispatch is the string entry's — the same five headers, case-ignored,
/// read off the first 15 bytes as ASCII — but the body reaches each reader as
/// the original bytes, so a binary LLSD asset is not put through a text
/// conversion on its way to [`ferroan_llsd::from_binary`]. The JSON arm is
/// the one place the bytes and the string entry part company:
/// `DeserializeJson(byte[])` is `Encoding.UTF8.GetString` and then LitJSON
/// (`OSDJson.cs` 20-23), so invalid sequences become U+FFFD before the parse
/// and the lossy conversion here reproduces that — outside a string a
/// U+FFFD fails both parsers, and inside one both read the replacement
/// character as an ordinary one. The `Err` is the pin's throw, which the
/// module's `try` (157-167) catches into the decode warning.
pub(crate) fn deserialize_asset(data: &[u8]) -> Result<Osd, ()> {
    let starts = |prefix: &[u8]| {
        data.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    if starts(b"<llsd>") || starts(b"<?xml") || starts(b"<? llsd/xml") {
        return ferroan_llsd::from_xml(data)
            .map(|value| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    if starts(b"<? llsd/notatio") {
        return ferroan_llsd::from_notation(data)
            .map(|value| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    if starts(b"<? llsd/binary") {
        return ferroan_llsd::from_binary(data)
            .map(|(value, _)| osd_from_llsd(&value))
            .map_err(|_| ());
    }
    json_document(&String::from_utf8_lossy(data))
}

/// The fold a parsed document goes through before the cell reads it. It takes a
/// reference so a caller that already holds the [`Llsd`] — [`ViewerEnvironment::from_wlosd`]
/// does, and the document came from a packet rather than from `Deserialize` —
/// is not made to give it up. The document is still cloned into the cell's own
/// representation, which is the work the owned form used to do by moving.
pub(crate) fn osd_from_llsd(value: &Llsd) -> Osd {
    match value {
        Llsd::Undef => Osd::Undef,
        Llsd::Boolean(bit) => Osd::Bool(*bit),
        Llsd::Integer(number) => Osd::Int(*number),
        Llsd::Real(number) => Osd::Real(*number),
        Llsd::String(text) | Llsd::Uri(text) => Osd::String(text.clone()),
        Llsd::Uuid(id) => Osd::String(id.as_hyphenated().to_string()),
        Llsd::Array(items) => Osd::Array(items.iter().map(osd_from_llsd).collect()),
        Llsd::Map(map) => Osd::Map(
            map.iter()
                .map(|(key, value)| (key.clone(), osd_from_llsd(value)))
                .collect(),
        ),
        Llsd::Date(_) | Llsd::Binary(_) => Osd::Undef,
    }
}

/// The inverse of [`osd_from_llsd`], for the one place that needs it: a frame
/// body of a parsed cell. `DayCycle` reads its frames through [`crate::sky`]
/// and [`crate::water`], which take an [`Llsd`], while the cell itself stays an
/// [`Osd`] because `Osd` carries a JSON integer past `i32` as [`Osd::Long`] and
/// `Llsd` has no such variant.
///
/// The conversion loses only what `osd_from_llsd` already lost, and nothing
/// the two frame ports read: a parsed uuid comes back as its hyphenated text,
/// which `sky::osd_uuid` reads through `UUID.TryParse` to the same uuid, and a
/// date or a binary comes back undefined, which is what the cell answered
/// before.
///
/// An `Osd::Long` inside a frame body becomes [`Llsd::Real`], not the wrapped
/// [`Llsd::Integer`]. `Llsd` holds no integer wider than `i32`, so wrapping was
/// the only way to keep the variant, and it answered `1` for a cell carrying
/// `4294967297`. Measured against OpenMetaverse 1.2.9 rather than read:
/// `OSDParser.DeserializeJson` makes `2147483648`, `4294967296`, `4294967297`,
/// `-2147483649` and `9223372036854775807` all `OSDType.Long`, and both
/// `AsReal()` and the implicit `(float)` cast answer the exact value —
/// `4.2949673E+09` for `4294967297` — while `2147483647` stays `Integer`. The
/// two frame ports read every numeric slot through `Llsd::as_f32` — 35 calls in
/// `sky.rs` and 7 in `water.rs`, measured — and call no `as_i32`, `as_u32` or
/// `as_u64`; neither `ViewerSky.cs` nor `ViewerWater.cs` contains a single
/// `AsInteger` or `AsLong`. So no slot is read as an integer and carrying the
/// value as a `Real` loses nothing. This is also what `as_real` already answers
/// for the same `Osd::Long` on the cell's own scalar path, so the two paths now
/// agree.
///
/// The LLSD notation path is the opposite case and is left alone, because the
/// pin wraps there too: `OSDParser.DeserializeLLSDNotation` answers
/// `OSDType.Integer` with `AsReal()` `-2147483648` for `i2147483648` and `1`
/// for `i4294967297`. A notation cell therefore reaches a frame body already
/// wrapped, and widening it here would answer a number the pin never sees.
pub(crate) fn osd_to_llsd(value: &Osd) -> Llsd {
    match value {
        Osd::Undef => Llsd::Undef,
        Osd::Bool(bit) => Llsd::Boolean(*bit),
        Osd::Int(number) => Llsd::Integer(*number),
        Osd::Long(number) => Llsd::Real(*number as f64),
        Osd::Real(number) => Llsd::Real(*number),
        Osd::String(text) => Llsd::String(text.clone()),
        Osd::Array(items) => Llsd::Array(items.iter().map(osd_to_llsd).collect()),
        Osd::Map(entries) => Llsd::Map(
            entries
                .iter()
                .map(|(key, item)| (key.clone(), osd_to_llsd(item)))
                .collect(),
        ),
    }
}

fn json_document(text: &str) -> Result<Osd, ()> {
    // LitJSON reads whitespace and, with nothing left, returns a JsonData of
    // type None. DeserializeJson turns that into an undefined OSD, and
    // FromOSD leaves the fresh defaults. serde_json rejects the same text.
    if text.trim().is_empty() {
        return Ok(Osd::Undef);
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| ())?;
    Ok(osd_from_json(value))
}

fn osd_from_json(value: serde_json::Value) -> Osd {
    match value {
        serde_json::Value::Null => Osd::Undef,
        serde_json::Value::Bool(bit) => Osd::Bool(bit),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                match i32::try_from(integer) {
                    Ok(narrow) => Osd::Int(narrow),
                    Err(_) => Osd::Long(integer),
                }
            } else if let Some(unsigned) = number.as_u64() {
                match i64::try_from(unsigned) {
                    Ok(wide) => match i32::try_from(wide) {
                        Ok(narrow) => Osd::Int(narrow),
                        Err(_) => Osd::Long(wide),
                    },
                    Err(_) => Osd::Real(unsigned as f64),
                }
            } else {
                Osd::Real(number.as_f64().unwrap_or(0.0))
            }
        }
        // OSDJson turns an empty JSON string into an undefined OSD.
        serde_json::Value::String(text) if text.is_empty() => Osd::Undef,
        serde_json::Value::String(text) => Osd::String(text),
        serde_json::Value::Array(items) => {
            Osd::Array(items.into_iter().map(osd_from_json).collect())
        }
        serde_json::Value::Object(map) => Osd::Map(
            map.into_iter()
                .map(|(key, value)| (key, osd_from_json(value)))
                .collect(),
        ),
    }
}

fn from_osd(environment: &mut AppliedRegionEnvironment, body: &Osd) {
    let Osd::Map(map) = body else {
        return;
    };
    let field = |key: &str| {
        map.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    if let Some(value) = field("day_length") {
        environment.day_length = as_integer(value);
    }
    if let Some(value) = field("day_offset") {
        environment.day_offset = as_integer(value);
    }
    if let Some(value) = field("flags") {
        environment.flags = as_integer(value);
    }
    if let Some(value) = field("env_version") {
        environment.version = as_integer(value);
    } else {
        environment.version += 1;
    }
    if let Some(Osd::Array(items)) = field("track_altitudes") {
        for (index, item) in items.iter().take(3).enumerate() {
            environment.altitudes[index] = as_real(item) as f32;
        }
        sort_altitudes(&mut environment.altitudes);
    }
}

/// `OSD.AsInteger`. A real uses `Math.Round` (midpoint to even). A string
/// uses `Math.Floor` of a parsed double.
pub(crate) fn as_integer(value: &Osd) -> i32 {
    match value {
        Osd::Bool(bit) => i32::from(*bit),
        Osd::Int(number) => *number,
        Osd::Long(number) => *number as i32,
        Osd::Real(number) => integer_from_real(*number),
        Osd::String(text) => integer_from_text(text),
        Osd::Undef | Osd::Array(_) | Osd::Map(_) => 0,
    }
}

fn integer_from_real(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    if value > f64::from(i32::MAX) {
        return i32::MAX;
    }
    if value < f64::from(i32::MIN) {
        return i32::MIN;
    }
    value.round_ties_even() as i32
}

fn integer_from_text(text: &str) -> i32 {
    let Ok(number) = text.trim().parse::<f64>() else {
        return 0;
    };
    if !number.is_finite() {
        return 0;
    }
    let floored = number.floor();
    if floored > f64::from(i32::MAX) {
        return i32::MAX;
    }
    if floored < f64::from(i32::MIN) {
        return i32::MIN;
    }
    floored as i32
}

/// `OSD.AsReal`. A string parses as a double; anything else that is not a
/// number is 0.
pub(crate) fn as_real(value: &Osd) -> f64 {
    match value {
        Osd::Bool(bit) => {
            if *bit {
                1.0
            } else {
                0.0
            }
        }
        Osd::Int(number) => f64::from(*number),
        Osd::Long(number) => *number as f64,
        Osd::Real(number) => *number,
        Osd::String(text) => text.trim().parse().unwrap_or(0.0),
        Osd::Undef | Osd::Array(_) | Osd::Map(_) => 0.0,
    }
}

fn sort_altitudes(altitudes: &mut [f32; 3]) {
    for index in 0..2 {
        let mut height = altitudes[index];
        for other in (index + 1)..3 {
            if height > altitudes[other] {
                altitudes[index] = altitudes[other];
                altitudes[other] = height;
                height = altitudes[index];
            }
        }
    }
}

/// MySQL `MEDIUMTEXT` holds at most this many bytes. Pin8 has no matching cap.
pub const ENVIRONMENT_BYTES: usize = 16_777_215;

/// The largest day cycle Ferroan serializes: water and sky frames together.
///
/// A frame is the one part of an environment document whose serialized size
/// does not follow its input. `DayCycle.ToOSD` writes every frame's full
/// `SkyData` or `WaterData` map whatever the parsed entry held, so a minimal
/// `{'type':'sky'}` entry — 24 bytes of document, measured 2,143 bytes of
/// notation at the pin's defaults — expands about ninetyfold, and the
/// notation budget (`llsd.parsed-bytes`, an allowance of 16 bytes per input
/// byte) still lets a document inside the 4 MiB `oar.settings-bytes` member
/// cap carry enough of them to serialize past [`ENVIRONMENT_BYTES`]. Pin10
/// has no cap: it builds the whole tree and notation first and lets the
/// column refuse. Ferroan counts before building, and 2,048 frames keep the
/// notation inside the byte cap with room for the tracks and the scalars.
pub const MAX_ENVIRONMENT_FRAMES: usize = 2_048;

/// A region-environment read or write failed.
#[derive(Debug, Error)]
pub enum EnvironmentError {
    /// The database rejected the statement, or the connection is not one of
    /// the three region stores.
    #[error("region environment store: {0}")]
    Store(String),
    /// `llsd_settings` is longer than [`ENVIRONMENT_BYTES`].
    #[error("region environment settings exceed {ENVIRONMENT_BYTES} bytes")]
    TooLarge,
    /// The day cycle carries more than [`MAX_ENVIRONMENT_FRAMES`] frames.
    ///
    /// Its own variant because the byte-cap message would name a limit the
    /// value did not reach: 2,049 minimal frames serialize to about 4.4 MB,
    /// well under [`ENVIRONMENT_BYTES`], and the bound that refused was
    /// `region.environment-frames`. Returning `TooLarge` here hid that bound
    /// behind one the caller could not have hit.
    #[error("region environment day cycle exceeds {MAX_ENVIRONMENT_FRAMES} frames")]
    TooManyFrames,
}

fn refuse_settings(observed: u64) {
    ferroan_diag::refuse(
        REGION_ENVIRONMENT_BYTES,
        Kind::Hard,
        ENVIRONMENT_BYTES as u64,
        observed,
        "region",
    );
}

/// Report a day cycle above [`MAX_ENVIRONMENT_FRAMES`]. The refusal surfaces
/// as [`EnvironmentError::TooManyFrames`], not the byte cap's `TooLarge`: the
/// value is refused by the frame bound before it can be measured against the
/// byte one, so naming the byte cap would state a limit it did not exceed.
fn refuse_frames(observed: usize) {
    ferroan_diag::refuse(
        REGION_ENVIRONMENT_FRAMES,
        Kind::Hard,
        MAX_ENVIRONMENT_FRAMES as u64,
        observed as u64,
        "region",
    );
}

/// Byte length, and the cell when that length is within the cap. NULL is `None`.
type EnvironmentRow = (Option<i64>, Option<String>);

/// `LoadRegionEnvironmentSettings`. A missing row is an empty string.
/// The cell is selected only when its byte length is within
/// [`ENVIRONMENT_BYTES`]; a longer one is refused before sqlx reads it.
pub async fn load_region_environment(
    pool: &Pool,
    region: Uuid,
) -> Result<String, EnvironmentError> {
    let id = region.as_hyphenated().to_string();
    let failed = |error: sqlx::Error| EnvironmentError::Store(error.to_string());
    let cap = i64::try_from(ENVIRONMENT_BYTES).unwrap_or(i64::MAX);
    // A NULL cell is `Convert.ToString` on MySQL and PostgreSQL, which is
    // empty. SQLite casts the cell to string and throws. Only MySQL can
    // store NULL: version 62 drops `NOT NULL`. SQLite and PostgreSQL declare
    // it, so that error cannot occur on a pinned store of those backends.
    let (cell, null_errors) = if let Some(sqlite) = pool.sqlite() {
        // `length()` counts characters for TEXT. The cast measures bytes.
        let cell: Option<EnvironmentRow> = sqlx::query_as(
            "SELECT length(CAST(llsd_settings AS BLOB)), CASE WHEN length(CAST(llsd_settings AS BLOB)) <= ?2 THEN llsd_settings END FROM regionenvironment WHERE region_id = ?1",
        )
        .bind(&id)
        .bind(cap)
        .fetch_optional(sqlite)
        .await
        .map_err(failed)?;
        (cell, true)
    } else if let Some(mysql) = pool.mysql() {
        let cell: Option<EnvironmentRow> = sqlx::query_as(
            "SELECT CAST(LENGTH(llsd_settings) AS SIGNED), CASE WHEN LENGTH(llsd_settings) <= ? THEN llsd_settings END FROM regionenvironment WHERE region_id = ?",
        )
        .bind(cap)
        .bind(&id)
        .fetch_optional(mysql)
        .await
        .map_err(failed)?;
        (cell, false)
    } else if let Some(postgres) = pool.postgres() {
        let cell: Option<EnvironmentRow> = sqlx::query_as(
            "SELECT octet_length(llsd_settings)::int8, CASE WHEN octet_length(llsd_settings) <= $2 THEN llsd_settings END FROM regionenvironment WHERE region_id = $1",
        )
        .bind(region)
        .bind(cap)
        .fetch_optional(postgres)
        .await
        .map_err(failed)?;
        (cell, false)
    } else {
        return Err(EnvironmentError::Store(
            "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
        ));
    };
    match cell {
        // The CASE withheld the cell, so this length is past the cap.
        Some((Some(length), None)) => {
            refuse_settings(u64::try_from(length).unwrap_or(u64::MAX));
            Err(EnvironmentError::TooLarge)
        }
        Some((Some(_), Some(text))) => Ok(text),
        Some((None, _)) if null_errors => {
            Err(EnvironmentError::Store("llsd_settings is null".to_owned()))
        }
        None | Some((None, _)) => Ok(String::new()),
    }
}

/// `StoreRegionEnvironmentSettings`. MySQL uses `REPLACE`. SQLite and
/// PostgreSQL delete the region's row and insert the new one, in one
/// transaction (D140). A value longer than [`ENVIRONMENT_BYTES`] is refused
/// before any write.
pub async fn store_region_environment(
    pool: &Pool,
    region: Uuid,
    settings: &str,
) -> Result<(), EnvironmentError> {
    if settings.len() > ENVIRONMENT_BYTES {
        refuse_settings(u64::try_from(settings.len()).unwrap_or(u64::MAX));
        return Err(EnvironmentError::TooLarge);
    }
    let id = region.as_hyphenated().to_string();
    let failed = |error: sqlx::Error| EnvironmentError::Store(error.to_string());
    if let Some(sqlite) = pool.sqlite() {
        let mut tx = sqlite.begin().await.map_err(failed)?;
        sqlx::query("DELETE FROM regionenvironment WHERE region_id = ?1")
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        sqlx::query("INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?1, ?2)")
            .bind(&id)
            .bind(settings)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        return tx.commit().await.map_err(failed);
    }
    if let Some(mysql) = pool.mysql() {
        sqlx::query("REPLACE INTO regionenvironment (region_id, llsd_settings) VALUES (?, ?)")
            .bind(&id)
            .bind(settings)
            .execute(mysql)
            .await
            .map_err(failed)?;
        return Ok(());
    }
    if let Some(postgres) = pool.postgres() {
        let mut tx = postgres.begin().await.map_err(failed)?;
        sqlx::query("DELETE FROM regionenvironment WHERE region_id = $1")
            .bind(region)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        sqlx::query("INSERT INTO regionenvironment (region_id, llsd_settings) VALUES ($1, $2)")
            .bind(region)
            .bind(settings)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        return tx.commit().await.map_err(failed);
    }
    Err(EnvironmentError::Store(
        "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
    ))
}

/// What [`store_on_region`] did with one environment.
///
/// `version` is the `EnvironmentModule` counter after the call: incremented
/// before a write is attempted and kept when serialization or the store
/// throws, and -1 only when the row removal succeeded. `stored` is the
/// notation text written, `removed` the row removal, and `error` the caught
/// failure the C# logs and moves past.
#[derive(Debug)]
pub struct StoreOnRegionOutcome {
    /// The module counter after the call.
    pub version: i32,
    /// The notation text that was written.
    pub stored: Option<String>,
    /// The row was removed.
    pub removed: bool,
    /// The caught store failure: [`EnvironmentError::Store`],
    /// [`EnvironmentError::TooLarge`] or
    /// [`EnvironmentError::TooManyFrames`].
    pub error: Option<EnvironmentError>,
}

/// `EnvironmentModule.StoreOnRegion` (222): the whole body runs inside one
/// `try`, and every failure is caught, logged and moved past — the counter
/// keeps whatever it reached before the throw. A null environment removes
/// the row and resets the counter to -1, but only once the removal
/// succeeded. A stored environment increments the counter first, writes the
/// environment's `version` into it, and serializes to notation. No parsed
/// state fails that serialization — the null day-cycle name records as the
/// empty string (Pin10 fixture). `error` carries a store failure, or the
/// value being too large to store: [`MAX_ENVIRONMENT_FRAMES`] is checked
/// before the tree and the notation exist, [`ENVIRONMENT_BYTES`] on the
/// finished text. Pin10 checks only the second, after building both.
pub async fn store_on_region(
    pool: &Pool,
    region: Uuid,
    environment: Option<&mut ViewerEnvironment>,
    version: i32,
) -> StoreOnRegionOutcome {
    let Some(environment) = environment else {
        return match remove_region_environment(pool, region).await {
            Ok(()) => StoreOnRegionOutcome {
                version: -1,
                stored: None,
                removed: true,
                error: None,
            },
            Err(error) => StoreOnRegionOutcome {
                version,
                stored: None,
                removed: false,
                error: Some(error),
            },
        };
    };
    // The counter increments before the write is attempted, and C# ints
    // wrap rather than throw.
    let version = version.wrapping_add(1);
    environment.version = version;
    // Refuse a day cycle Ferroan will not serialize before the tree and the
    // notation exist. The counter keeps whatever it reached, as it does for a
    // store that throws, and the refusal reports the frame bound rather than
    // the byte one: the byte cap can only be reached after the build.
    let frames = environment.frame_count();
    if frames > MAX_ENVIRONMENT_FRAMES {
        refuse_frames(frames);
        return StoreOnRegionOutcome {
            version,
            stored: None,
            removed: false,
            error: Some(EnvironmentError::TooManyFrames),
        };
    }
    let text = environment.to_osd_string();
    match store_region_environment(pool, region, &text).await {
        Ok(()) => StoreOnRegionOutcome {
            version,
            stored: Some(text),
            removed: false,
            error: None,
        },
        Err(error) => StoreOnRegionOutcome {
            version,
            stored: None,
            removed: false,
            error: Some(error),
        },
    }
}

/// `RemoveRegionEnvironmentSettings`. A missing row stays missing.
pub async fn remove_region_environment(pool: &Pool, region: Uuid) -> Result<(), EnvironmentError> {
    let id = region.as_hyphenated().to_string();
    let failed = |error: sqlx::Error| EnvironmentError::Store(error.to_string());
    if let Some(sqlite) = pool.sqlite() {
        sqlx::query("DELETE FROM regionenvironment WHERE region_id = ?1")
            .bind(&id)
            .execute(sqlite)
            .await
            .map_err(failed)?;
        return Ok(());
    }
    if let Some(mysql) = pool.mysql() {
        sqlx::query("DELETE FROM regionenvironment WHERE region_id = ?")
            .bind(&id)
            .execute(mysql)
            .await
            .map_err(failed)?;
        return Ok(());
    }
    if let Some(postgres) = pool.postgres() {
        sqlx::query("DELETE FROM regionenvironment WHERE region_id = $1")
            .bind(region)
            .execute(postgres)
            .await
            .map_err(failed)?;
        return Ok(());
    }
    Err(EnvironmentError::Store(
        "connection is not SQLite, MySQL or PostgreSQL".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        ENVIRONMENT_BYTES, EnvironmentError, Llsd, MAX_ENVIRONMENT_FRAMES,
        apply_region_environment, load_region_environment, open_region_environment,
        remove_region_environment, store_on_region, store_region_environment,
    };
    use ferroan_db::{Backend, Pool};
    use ferroan_diag::{REGION_ENVIRONMENT_BYTES, REGION_ENVIRONMENT_FRAMES};
    use uuid::Uuid;

    use crate::estate::open_estate_on;
    use crate::objects::ObjectStoreKind;
    use crate::parcels::open_stored_parcels_at;
    use crate::settings::{SettingsSource, open_region_settings};
    use crate::viewer_environment::ViewerEnvironment;

    const REGION: Uuid = Uuid::from_u128(0x7e45_0000_0000_4000_8000_0000_0000_0001);

    /// The fold's two integer paths, each against the answer OpenMetaverse
    /// 1.2.9 gives it.
    ///
    /// JSON reaches the fold with an `Osd::Long`, because `osd_from_json`
    /// keeps an integer past `i32` whole and `Llsd` has no variant for one.
    /// The pin types `2147483648`, `4294967296`, `4294967297`, `-2147483649`
    /// and `9223372036854775807` as `OSDType.Long` and answers each at its
    /// exact value from `AsReal()` and from the implicit `(float)` cast, while
    /// `2147483647` stays `OSDType.Integer`, so the fold carries a `Long` as a
    /// `Llsd::Real` and an `Int` as the `Llsd::Integer` it already is.
    ///
    /// Notation never reaches the fold with an `Osd::Long`: `Llsd::Integer` is
    /// `i32`, so `osd_from_llsd` can only produce `Osd::Int`, and the pin's
    /// own `DeserializeLLSDNotation` wraps the same values first — measured as
    /// `Integer` answering `-2147483648` for `i2147483648` and `1` for
    /// `i4294967297`. Widening in the fold would answer a number the pin never
    /// sees, so the notation path is asserted unchanged here.
    #[test]
    fn the_fold_carries_a_json_long_and_leaves_a_wrapped_notation_integer() {
        let folded = |text: &str| -> Llsd {
            let document = super::json_document(text).expect("the document parses");
            super::osd_to_llsd(&document)
        };
        assert_eq!(
            folded("2147483647"),
            Llsd::Integer(i32::MAX),
            "i32::MAX is typed Integer by the pin"
        );
        assert_eq!(
            folded("2147483648"),
            Llsd::Real(2147483648.0),
            "i32::MAX + 1 is typed Long and carries its value"
        );
        assert_eq!(
            folded("4294967297"),
            Llsd::Real(4294967297.0),
            "2^32 + 1 carries its value, not the wrapped 1"
        );
        assert_eq!(
            folded("-2147483649"),
            Llsd::Real(-2147483649.0),
            "i32::MIN - 1 carries its value, not i32::MAX"
        );
        assert_eq!(
            folded("9223372036854775807"),
            Llsd::Real(9223372036854775808.0),
            "i64::MAX carries its value, not -1"
        );

        // The same values on the notation path, which the pin wraps in its own
        // parser and which therefore arrives here already narrowed.
        let notation = |text: &str| -> f32 {
            let value = ferroan_llsd::from_notation(text.as_bytes()).expect("it parses");
            super::osd_to_llsd(&super::osd_from_llsd(&value)).as_f32()
        };
        assert_eq!(notation("i2147483647"), 2147483647.0, "i32::MAX is exact");
        assert_eq!(
            notation("i2147483648"),
            -2147483648.0,
            "the pin wraps i32::MAX + 1 and so does this path"
        );
        assert_eq!(
            notation("i4294967297"),
            1.0,
            "the pin answers 1 for i4294967297 and so does this path"
        );

        // The premise the notation half rests on, asserted directly rather than
        // inferred from the answers above. `Llsd::Integer` is `i32`, so
        // `osd_from_llsd` can only produce `Osd::Int`; widening it there would
        // leave every `as_f32` answer in this test unchanged and still be wrong,
        // because the fold would then carry a notation integer across as a
        // `Llsd::Real`. A mutation run found exactly that: the widening passed
        // all three assertions above. `Osd` derives neither `PartialEq` nor
        // `Debug`, so the variant is matched rather than compared.
        assert!(
            matches!(
                super::osd_from_llsd(&Llsd::Integer(i32::MAX)),
                super::Osd::Int(number) if number == i32::MAX
            ),
            "an Llsd::Integer folds to Osd::Int of the same value, never to Osd::Long"
        );
    }

    #[test]
    fn stored_environment_matches_the_pin9_apply_fixture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/environment-apply.json");
        let dump: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let pin = dump["pin"].as_str().unwrap();
        assert!(
            pin.starts_with("41f18f983b"),
            "environment fixture pin {pin}"
        );
        let cases = dump["cases"].as_array().unwrap();
        assert!(cases.len() >= 8);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let text = case["text"].as_str().unwrap();
            let got = apply_region_environment(text);
            assert_eq!(got.applied, case["applied"].as_bool().unwrap(), "{name}");
            assert_eq!(
                i64::from(got.version),
                case["version"].as_i64().unwrap(),
                "{name}"
            );
            assert_eq!(
                got.windlight,
                case["windlight"].as_bool().unwrap(),
                "{name}"
            );
            if !got.applied {
                continue;
            }
            assert_eq!(
                i64::from(got.day_length),
                case["day_length"].as_i64().unwrap(),
                "{name}"
            );
            assert_eq!(
                i64::from(got.day_offset),
                case["day_offset"].as_i64().unwrap(),
                "{name}"
            );
            assert_eq!(
                i64::from(got.flags),
                case["flags"].as_i64().unwrap(),
                "{name}"
            );
            let altitudes = case["altitudes"].as_array().unwrap();
            for index in 0..3 {
                let expected = altitudes[index].as_f64().unwrap() as f32;
                assert_eq!(got.altitudes[index], expected, "{name} altitude {index}");
            }
        }
    }
    const OTHER: Uuid = Uuid::from_u128(0x7e45_0000_0000_4000_8000_0000_0000_0002);

    fn scratch_store(name: &str) -> (ferroan_testkit::TempDir, String) {
        let dir = ferroan_testkit::TempDir::new(&format!("ferroan-environment-{name}"));
        let path = dir.path().join("RegionStore.db");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/db/sqlite/RegionStore.db");
        std::fs::copy(&fixture, &path).unwrap();
        (
            dir,
            format!("URI=file:{};UseUTF16Encoding=True", path.display()),
        )
    }

    async fn open(kind: ObjectStoreKind, connection: &str) -> Pool {
        let backend = match kind {
            ObjectStoreKind::Mysql => Backend::Mysql,
            ObjectStoreKind::Postgres => Backend::Postgres,
            ObjectStoreKind::Sqlite => Backend::Sqlite,
        };
        Pool::open(backend, connection, &["RegionStore"])
            .await
            .unwrap()
    }

    async fn count(pool: &Pool, region: Uuid) -> i64 {
        let id = region.as_hyphenated().to_string();
        if let Some(sqlite) = pool.sqlite() {
            sqlx::query_scalar("SELECT COUNT(*) FROM regionenvironment WHERE region_id = ?1")
                .bind(id)
                .fetch_one(sqlite)
                .await
                .unwrap()
        } else if let Some(mysql) = pool.mysql() {
            sqlx::query_scalar("SELECT COUNT(*) FROM regionenvironment WHERE region_id = ?")
                .bind(id)
                .fetch_one(mysql)
                .await
                .unwrap()
        } else {
            sqlx::query_scalar("SELECT COUNT(*) FROM regionenvironment WHERE region_id = $1")
                .bind(region)
                .fetch_one(pool.postgres().unwrap())
                .await
                .unwrap()
        }
    }

    async fn round_trip(pool: &Pool) {
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), "");
        assert_eq!(count(pool, REGION).await, 0);
        store_region_environment(pool, OTHER, "kept").await.unwrap();
        store_region_environment(pool, REGION, "one").await.unwrap();
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), "one");
        assert_eq!(count(pool, REGION).await, 1);
        let replaced = "second\ncafé \"quote\"";
        store_region_environment(pool, REGION, replaced)
            .await
            .unwrap();
        assert_eq!(
            load_region_environment(pool, REGION).await.unwrap(),
            replaced
        );
        assert_eq!(count(pool, REGION).await, 1);
        assert_eq!(load_region_environment(pool, OTHER).await.unwrap(), "kept");
        store_region_environment(pool, REGION, "").await.unwrap();
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), "");
        assert_eq!(count(pool, REGION).await, 1);
        remove_region_environment(pool, REGION).await.unwrap();
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), "");
        assert_eq!(count(pool, REGION).await, 0);
        remove_region_environment(pool, REGION).await.unwrap();
        assert_eq!(load_region_environment(pool, OTHER).await.unwrap(), "kept");
        remove_region_environment(pool, OTHER).await.unwrap();
        assert_eq!(count(pool, OTHER).await, 0);
    }

    #[tokio::test]
    async fn sqlite_environment_replaces_and_removes_one_region() {
        let (_dir, connection) = scratch_store("unit");
        let pool = open(ObjectStoreKind::Sqlite, &connection).await;
        round_trip(&pool).await;
        pool.close().await;
    }

    /// An environment whose day cycle carries `frames` sky frames, built from
    /// the document a member's `<Environment><data>` holds, so the count comes
    /// through the real parse and not from a field assignment.
    ///
    /// The `pad` key is what makes the document parseable at that count: a
    /// frame costs the notation budget (`llsd.parsed-bytes`) several times its
    /// own length in document bytes, so on its own the budget stops a document
    /// near 143 frames. A long string costs the budget about three per input
    /// byte and buys the rest. This is the shape the measurement used.
    fn framed_environment(frames: usize) -> ViewerEnvironment {
        let mut doc = String::from("<? llsd/notation ?>{'pad':'");
        doc.extend(std::iter::repeat_n('a', 64 * 1024));
        doc.push_str("','day_cycle':{'name':'n','frames':{");
        for index in 0..frames {
            if index > 0 {
                doc.push(',');
            }
            doc.push_str(&format!("'k{index}':{{'type':'sky'}}"));
        }
        doc.push_str("},'tracks':[[],[],[],[],[]]}}");
        ViewerEnvironment::from_osd_string(&doc).expect("the document parses")
    }

    #[tokio::test]
    async fn a_day_cycle_past_the_frame_cap_is_refused_before_it_is_serialized() {
        let (_dir, connection) = scratch_store("frames");
        let pool = open(ObjectStoreKind::Sqlite, &connection).await;
        let before = crate::parcels::limit_hits(REGION_ENVIRONMENT_FRAMES, "refuse");

        // At the cap the store writes, and the counter starts where C# does.
        let mut at_cap = framed_environment(MAX_ENVIRONMENT_FRAMES);
        let outcome = store_on_region(&pool, REGION, Some(&mut at_cap), -1).await;
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(outcome.version, 0);
        assert!(outcome.stored.is_some());
        assert!(!outcome.removed);
        assert_eq!(count(&pool, REGION).await, 1);

        // One past the cap: refused with the frame id, the row untouched, and
        // the counter kept at what it reached, as for a store that throws.
        remove_region_environment(&pool, REGION).await.unwrap();
        assert_eq!(count(&pool, REGION).await, 0);
        let mut over = framed_environment(MAX_ENVIRONMENT_FRAMES + 1);
        assert_eq!(over.frame_count(), MAX_ENVIRONMENT_FRAMES + 1);
        let outcome = store_on_region(&pool, REGION, Some(&mut over), 7).await;
        assert!(
            matches!(outcome.error, Some(EnvironmentError::TooManyFrames)),
            "{:?}",
            outcome.error
        );
        // The message names the bound that fired. The byte cap is not it:
        // 2,049 minimal frames serialize to about 4.4 MB, well under
        // `ENVIRONMENT_BYTES`, so a message citing the byte cap would state a
        // limit the value never reached and hide this one.
        let message = outcome.error.unwrap().to_string();
        assert!(message.contains("frames"), "{message}");
        assert!(!message.contains("bytes"), "{message}");
        assert!(outcome.stored.is_none());
        assert!(!outcome.removed);
        assert_eq!(outcome.version, 8);
        assert_eq!(count(&pool, REGION).await, 0);
        assert_eq!(
            crate::parcels::limit_hits(REGION_ENVIRONMENT_FRAMES, "refuse"),
            before + 1
        );
    }

    #[tokio::test]
    async fn an_environment_past_the_byte_cap_is_refused() {
        let (_dir, connection) = scratch_store("cap");
        let pool = open(ObjectStoreKind::Sqlite, &connection).await;
        let before = crate::parcels::limit_hits(REGION_ENVIRONMENT_BYTES, "refuse");
        let at_cap = "a".repeat(ENVIRONMENT_BYTES);
        store_region_environment(&pool, REGION, &at_cap)
            .await
            .unwrap();
        assert_eq!(
            load_region_environment(&pool, REGION).await.unwrap(),
            at_cap
        );
        drop(at_cap);
        remove_region_environment(&pool, REGION).await.unwrap();
        assert_eq!(count(&pool, REGION).await, 0);

        match store_region_environment(&pool, REGION, &"b".repeat(ENVIRONMENT_BYTES + 1)).await {
            Err(EnvironmentError::TooLarge) => {}
            Err(error) => panic!("store: {error}"),
            Ok(()) => panic!("store wrote past the cap"),
        }
        assert_eq!(count(&pool, REGION).await, 0);
        assert_eq!(
            crate::parcels::limit_hits(REGION_ENVIRONMENT_BYTES, "refuse"),
            before + 1
        );

        // One past the cap in bytes, and half that in characters: `length()`
        // on the text would accept it. Each U+00E9 is two UTF-8 bytes.
        let characters = i64::try_from(ENVIRONMENT_BYTES.div_ceil(2)).unwrap();
        assert_eq!(
            characters * 2,
            i64::try_from(ENVIRONMENT_BYTES).unwrap() + 1
        );
        sqlx::query(
            "INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?1, replace(hex(zeroblob(?2)), '00', char(233)))",
        )
        .bind(REGION.as_hyphenated().to_string())
        .bind(characters)
        .execute(pool.sqlite().unwrap())
        .await
        .unwrap();
        assert_eq!(count(&pool, REGION).await, 1);
        match load_region_environment(&pool, REGION).await {
            Err(EnvironmentError::TooLarge) => {}
            Err(error) => panic!("load: {error}"),
            Ok(text) => panic!("load returned {} bytes", text.len()),
        }
        assert_eq!(count(&pool, REGION).await, 1);
        assert_eq!(
            crate::parcels::limit_hits(REGION_ENVIRONMENT_BYTES, "refuse"),
            before + 2
        );
        pool.close().await;
    }

    struct Cross {
        kind: ObjectStoreKind,
        connection: String,
        ado: String,
        prefix: &'static str,
    }

    fn cross(kind: ObjectStoreKind) -> Option<Cross> {
        if std::env::var("FERROAN_REGIONSTORE_CROSS").ok().as_deref() != Some("1") {
            return None;
        }
        let (url, ado, prefix) = match kind {
            ObjectStoreKind::Mysql => (
                "FERROAN_REGIONSTORE_MYSQL",
                "FERROAN_REGIONSTORE_MYSQL_ADO",
                "mysql-",
            ),
            ObjectStoreKind::Postgres => (
                "FERROAN_REGIONSTORE_POSTGRES",
                "FERROAN_REGIONSTORE_POSTGRES_ADO",
                "postgres-",
            ),
            ObjectStoreKind::Sqlite => return None,
        };
        Some(Cross {
            kind,
            connection: std::env::var(url).ok()?,
            ado: std::env::var(ado).ok()?,
            prefix,
        })
    }

    fn oracle(dll: &str, args: &[&str]) -> serde_json::Value {
        let output = std::process::Command::new("dotnet")
            .arg(dll)
            .args(args)
            .env("MSBUILDDISABLENODEREUSE", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn settings_of(value: &serde_json::Value, pin: &str) -> String {
        assert_eq!(value["pin"].as_str(), Some(pin));
        value["settings"].as_str().unwrap().to_owned()
    }

    fn row_of(value: &serde_json::Value, pin: &str, region: &str) -> String {
        assert_eq!(value["region"].as_str(), Some(region));
        settings_of(value, pin)
    }

    /// Pin8 reopens the store after Ferroan writes and removes, and Ferroan
    /// reads the row Pin8 stored and the empty load after Pin8 removes it.
    async fn pin_swap(pool: &Pool, target: &str, prefix: &str, dll: &str) {
        let pin = ferroan_db::TRANQUILLITY_REVISION;
        let region = REGION.as_hyphenated().to_string();
        let sample = settings_of(&oracle(dll, &["environment-text", pin]), pin);
        assert!(!sample.is_empty());
        store_region_environment(pool, REGION, &sample)
            .await
            .unwrap();
        let loaded = oracle(
            dll,
            &[&format!("{prefix}environment-load"), target, &region, pin],
        );
        assert_eq!(row_of(&loaded, pin, &region), sample);
        let replaced = "second\ncafé \"quote\"";
        store_region_environment(pool, REGION, replaced)
            .await
            .unwrap();
        let loaded = oracle(
            dll,
            &[&format!("{prefix}environment-load"), target, &region, pin],
        );
        assert_eq!(row_of(&loaded, pin, &region), replaced);
        remove_region_environment(pool, REGION).await.unwrap();
        let loaded = oracle(
            dll,
            &[&format!("{prefix}environment-load"), target, &region, pin],
        );
        assert_eq!(row_of(&loaded, pin, &region), "");
        let stored = oracle(
            dll,
            &[&format!("{prefix}environment-store"), target, &region, pin],
        );
        assert_eq!(row_of(&stored, pin, &region), sample);
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), sample);
        let removed = oracle(
            dll,
            &[&format!("{prefix}environment-remove"), target, &region, pin],
        );
        assert_eq!(row_of(&removed, pin, &region), "");
        assert_eq!(load_region_environment(pool, REGION).await.unwrap(), "");
        oracle(
            dll,
            &[&format!("{prefix}environment-store"), target, &region, pin],
        );
        remove_region_environment(pool, REGION).await.unwrap();
        let loaded = oracle(
            dll,
            &[&format!("{prefix}environment-load"), target, &region, pin],
        );
        assert_eq!(row_of(&loaded, pin, &region), "");
        assert_eq!(count(pool, REGION).await, 0);
    }

    #[tokio::test]
    async fn regionstore_environment_round_trip_matches_pin8() {
        if std::env::var("FERROAN_REGIONSTORE").ok().as_deref() != Some("1") {
            eprintln!("regionstore environment oracle load skipped");
            return;
        }
        let dll = std::env::var("FERROAN_REGIONSTORE_ORACLE").unwrap();
        let (_dir, connection) = scratch_store("oracle");
        let pool = open(ObjectStoreKind::Sqlite, &connection).await;
        let path = ferroan_db::sqlite_filename(&connection).unwrap();
        pin_swap(&pool, &path.display().to_string(), "", &dll).await;
        pool.close().await;
    }

    async fn server_swap(cross: Cross) {
        let dll = std::env::var("FERROAN_REGIONSTORE_ORACLE").unwrap();
        let pool = open(cross.kind, &cross.connection).await;
        remove_region_environment(&pool, REGION).await.unwrap();
        remove_region_environment(&pool, OTHER).await.unwrap();
        round_trip(&pool).await;
        pin_swap(&pool, &cross.ado, cross.prefix, &dll).await;
        // Migration 62 drops NOT NULL. Pin8's Convert.ToString of that cell
        // is empty, and so is Ferroan's load. SQLite and PostgreSQL declare
        // NOT NULL, so this step is MySQL only.
        if cross.kind == ObjectStoreKind::Mysql {
            let region = REGION.as_hyphenated().to_string();
            let pin = ferroan_db::TRANQUILLITY_REVISION;
            sqlx::query(
                "INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?, NULL)",
            )
            .bind(&region)
            .execute(pool.mysql().unwrap())
            .await
            .unwrap();
            assert_eq!(load_region_environment(&pool, REGION).await.unwrap(), "");
            let loaded = oracle(
                &dll,
                &[
                    &format!("{}environment-load", cross.prefix),
                    &cross.ado,
                    &region,
                    pin,
                ],
            );
            assert_eq!(row_of(&loaded, pin, &region), "");
            remove_region_environment(&pool, REGION).await.unwrap();
            assert_eq!(count(&pool, REGION).await, 0);
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn regionstore_mysql_environment_matches_the_pin() {
        let Some(cross) = cross(ObjectStoreKind::Mysql) else {
            eprintln!("regionstore mysql environment skipped");
            return;
        };
        server_swap(cross).await;
    }

    #[tokio::test]
    async fn regionstore_postgres_environment_matches_the_pin() {
        let Some(cross) = cross(ObjectStoreKind::Postgres) else {
            eprintln!("regionstore postgres environment skipped");
            return;
        };
        server_swap(cross).await;
    }

    /// The sample document from the Pin9 apply fixture, stored in a copy of
    /// the C#-written settings file and read back through the startup loader.
    #[tokio::test]
    async fn a_pin9_sample_in_settings_db_applies_on_sqlite() {
        let dump = apply_fixture();
        let sample = case(&dump, "sample");
        let text = sample["text"].as_str().unwrap();
        let (_dir, connection) = copied_settings_db();
        let region = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
        let pool = open(ObjectStoreKind::Sqlite, &connection).await;
        sqlx::query(
            "INSERT INTO regionenvironment (region_id, llsd_settings) VALUES (?1, ?2)
             ON CONFLICT(region_id) DO UPDATE SET llsd_settings = excluded.llsd_settings",
        )
        .bind(region.as_hyphenated().to_string())
        .bind(text)
        .execute(pool.sqlite().unwrap())
        .await
        .unwrap();
        pool.close().await;
        let loaded = open_region_environment(&connection, ObjectStoreKind::Sqlite, region)
            .await
            .unwrap();
        assert_eq!(loaded, text);
        assert_applied(&apply_region_environment(&loaded), sample);
    }

    /// Region `33333333-3333-3333-3333-333333333333` is the Pin9 reopen seed.
    /// It is not the object fixture and not the environment round-trip region.
    const REOPEN_REGION: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);

    #[tokio::test]
    async fn regionstore_mysql_reopen_matches_the_pin() {
        reopen_matches(ObjectStoreKind::Mysql).await;
    }

    #[tokio::test]
    async fn regionstore_postgres_reopen_matches_the_pin() {
        reopen_matches(ObjectStoreKind::Postgres).await;
    }

    async fn reopen_matches(kind: ObjectStoreKind) {
        let Some(target) = cross(kind) else {
            eprintln!("regionstore reopen skipped");
            return;
        };
        let dll = std::env::var("FERROAN_REGIONSTORE_ORACLE").unwrap();
        let pin = ferroan_db::TRANQUILLITY_REVISION;
        let region = REOPEN_REGION.as_hyphenated().to_string();
        let backend = match kind {
            ObjectStoreKind::Mysql => "mysql",
            ObjectStoreKind::Postgres => "postgres",
            ObjectStoreKind::Sqlite => unreachable!(),
        };
        let seeded = std::process::Command::new("dotnet")
            .arg(&dll)
            .args(["reopen-seed", backend, &target.ado, &region])
            .env("MSBUILDDISABLENODEREUSE", "1")
            .output()
            .unwrap();
        assert!(
            seeded.status.success(),
            "reopen-seed: {}",
            String::from_utf8_lossy(&seeded.stderr)
        );
        let dump = oracle(&dll, &["reopen-load", backend, &target.ado, &region, pin]);
        assert!(dump["pin"].as_str().unwrap().starts_with("7dbaf74dd6"));
        assert_eq!(dump["region"].as_str(), Some(region.as_str()));

        let SettingsSource::Row(Some(settings)) =
            open_region_settings(&target.connection, REOPEN_REGION, kind)
                .await
                .unwrap()
        else {
            panic!("the seeded region has no settings row");
        };
        assert_eq!(
            settings.water_height,
            dump["water_height"].as_f64().unwrap()
        );
        assert_ne!(settings.water_height, 20.0);
        assert_eq!(
            settings.allow_damage,
            dump["allow_damage"].as_bool().unwrap()
        );
        assert_eq!(
            settings.restrict_pushing,
            dump["restrict_pushing"].as_bool().unwrap()
        );
        assert_eq!(
            settings.allow_land_resell,
            dump["allow_land_resell"].as_bool().unwrap()
        );
        assert!(!settings.allow_land_resell);
        assert_eq!(settings.sandbox, dump["sandbox"].as_bool().unwrap());
        assert!(settings.sandbox);
        assert_eq!(
            i64::from(settings.agent_limit),
            dump["agent_limit"].as_i64().unwrap()
        );
        assert_ne!(settings.agent_limit, 40);
        assert_eq!(
            settings.object_bonus,
            dump["object_bonus"].as_f64().unwrap()
        );
        assert_ne!(settings.object_bonus, 1.0);
        assert_eq!(
            i64::from(settings.maturity),
            dump["maturity"].as_i64().unwrap()
        );
        assert!(!settings.fixed_sun);
        assert!(!dump["fixed_sun"].as_bool().unwrap());
        assert_eq!(
            settings.cache_id.unwrap().as_hyphenated().to_string(),
            dump["cache_id"].as_str().unwrap()
        );
        let textures = dump["terrain_textures"].as_array().unwrap();
        let pbr = dump["terrain_pbr"].as_array().unwrap();
        for index in 0..4 {
            assert_eq!(
                settings.terrain_textures[index].as_hyphenated().to_string(),
                textures[index].as_str().unwrap()
            );
            assert_eq!(
                settings.terrain_pbr[index].as_hyphenated().to_string(),
                pbr[index].as_str().unwrap()
            );
            assert!(!settings.terrain_textures[index].is_nil());
            assert!(!settings.terrain_pbr[index].is_nil());
        }
        let mut got_spawns: Vec<_> = settings
            .spawn_points
            .iter()
            .map(|point| {
                (
                    point.yaw.to_bits(),
                    point.pitch.to_bits(),
                    point.distance.to_bits(),
                )
            })
            .collect();
        got_spawns.sort_unstable();
        let mut want_spawns: Vec<_> = dump["spawn_points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|point| {
                let yaw = point["yaw"].as_f64().unwrap() as f32;
                let pitch = point["pitch"].as_f64().unwrap() as f32;
                let distance = point["distance"].as_f64().unwrap() as f32;
                (yaw.to_bits(), pitch.to_bits(), distance.to_bits())
            })
            .collect();
        want_spawns.sort_unstable();
        assert_eq!(got_spawns, want_spawns);
        assert!(!got_spawns.is_empty());

        let text = open_region_environment(&target.connection, kind, REOPEN_REGION)
            .await
            .unwrap();
        assert_eq!(text, dump["environment"].as_str().unwrap());
        assert_applied(
            &apply_region_environment(&text),
            &dump["environment_applied"],
        );
        assert!(apply_region_environment(&text).applied);
        assert_ne!(apply_region_environment(&text).version, -1);

        let now = 1_700_000_100;
        let map = open_stored_parcels_at(
            Some(&target.connection),
            kind,
            REOPEN_REGION,
            [32, 16],
            Uuid::nil(),
            now,
        )
        .await
        .unwrap();
        let stored = dump["parcels"].as_array().unwrap();
        assert_eq!(stored.len(), 1);
        let want = &stored[0];
        assert_eq!(want["local_id"].as_i64(), Some(91));
        assert_eq!(want["area"].as_i64(), Some(48));
        assert_eq!(want["bitmap"].as_str(), Some("8201"));
        // One stored parcel takes the unclaimed cells (D80). The stored local
        // id and area stay in the C# field dump.
        assert_eq!(map.parcels().len(), 1);
        let parcel = &map.parcels()[0];
        assert_eq!(parcel.local_id, 1);
        assert_eq!(parcel.area, 32 * 16);
        assert_eq!(
            parcel.id.as_hyphenated().to_string(),
            want["id"].as_str().unwrap()
        );
        assert_eq!(parcel.name, want["name"].as_str().unwrap());
        assert_ne!(parcel.name, "Your Parcel");
        assert_eq!(parcel.description, want["description"].as_str().unwrap());
        assert_eq!(
            parcel.owner.as_hyphenated().to_string(),
            want["owner"].as_str().unwrap()
        );
        assert_eq!(parcel.group_owned, want["group_owned"].as_bool().unwrap());
        assert_eq!(parcel.flags, want["flags"].as_u64().unwrap() as u32);
        assert_eq!(
            i64::from(parcel.environment_version),
            want["environment_version"].as_i64().unwrap()
        );
        assert_ne!(parcel.environment_version, -1);
        assert_eq!(parcel.see_avs, want["see_avs"].as_bool().unwrap());
        assert!(!parcel.see_avs);
        assert_eq!(
            parcel.any_av_sounds,
            want["any_av_sounds"].as_bool().unwrap()
        );
        assert_eq!(
            parcel.group_av_sounds,
            want["group_av_sounds"].as_bool().unwrap()
        );
        assert_eq!(
            parcel.location[0],
            want["location"][0].as_f64().unwrap() as f32
        );
        assert_eq!(
            parcel.location[1],
            want["location"][1].as_f64().unwrap() as f32
        );
        assert_eq!(
            parcel.location[2],
            want["location"][2].as_f64().unwrap() as f32
        );
        assert_eq!(
            parcel.look_at[0],
            want["look_at"][0].as_f64().unwrap() as f32
        );
        assert_eq!(
            parcel.claim_date,
            want["claim_date"].as_i64().unwrap() as i32
        );
        assert_eq!(parcel.media_loop, want["media_loop"].as_bool().unwrap());
        assert_eq!(
            parcel.pass_hours,
            want["pass_hours"].as_f64().unwrap() as f32
        );
        let want_access = &want["access"][0];
        assert_eq!(parcel.access.len(), 1);
        assert_eq!(
            parcel.access[0].agent.as_hyphenated().to_string(),
            want_access["agent"].as_str().unwrap()
        );
        assert_eq!(
            u64::from(parcel.access[0].flags),
            want_access["flags"].as_u64().unwrap()
        );
        assert_eq!(
            i64::from(parcel.access[0].expires),
            want_access["expires"].as_i64().unwrap()
        );
        assert_ne!(parcel.access[0].expires, 0);
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(map.at_cell(x, y).unwrap().name, "West", "cell {x},{y}");
            }
        }

        let estate_dump = &dump["estate"];
        assert!(estate_dump["present"].as_bool().unwrap());
        let estate = open_estate_on(&target.connection, kind, REOPEN_REGION)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            estate.owner.unwrap().as_hyphenated().to_string(),
            estate_dump["owner"].as_str().unwrap()
        );
        assert_eq!(estate.tax_free, estate_dump["tax_free"].as_bool().unwrap());
        assert!(estate.tax_free);
        assert_eq!(
            estate.allow_environment_override,
            estate_dump["allow_environment_override"].as_bool().unwrap()
        );
        assert!(estate.allow_environment_override);
        let managers: Vec<_> = estate
            .managers
            .iter()
            .map(|id| id.as_hyphenated().to_string())
            .collect();
        let want_managers: Vec<_> = estate_dump["managers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(managers, want_managers);
        map.set_estate(estate.owner, estate.managers.clone(), estate.tax_free);
        let send = crate::parcels::ParcelRegion::from_handshake(
            0,
            settings.object_bonus,
            15_000,
            estate.tax_free,
            estate.allow_environment_override,
        )
        .element(crate::parcels::PrimCounts::default());
        let element = map.parcel_properties(parcel.local_id, &send).unwrap();
        let xml = String::from_utf8(element).unwrap();
        let bonus = crate::xml::format_f32(settings.object_bonus as f32);
        assert!(
            xml.contains(&format!("<key>ParcelPrimBonus</key><real>{bonus}</real>")),
            "{xml}"
        );
        assert!(
            xml.contains("<key>ParcelEnvironmentVersion</key><integer>7</integer>"),
            "{xml}"
        );
        assert!(xml.contains("<key>RegionAllowEnvironmentOverride</key><boolean>1</boolean>"));
        assert!(xml.contains("<key>RegionAllowAccessOverride</key><boolean>0</boolean>"));
        assert!(xml.contains("<key>Name</key><string>West</string>"));
        assert!(xml.contains("<key>SeeAVs</key><boolean>0</boolean>"));

        let other = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3334);
        assert!(matches!(
            open_region_settings(&target.connection, other, kind)
                .await
                .unwrap(),
            SettingsSource::Row(None)
        ));
        assert_eq!(
            open_region_environment(&target.connection, kind, other)
                .await
                .unwrap(),
            ""
        );
        assert!(
            open_estate_on(&target.connection, kind, other)
                .await
                .unwrap()
                .is_none()
        );

        // Q668: the linkset column on the store the pin wrote. Ferroan reads the
        // column the C# side wrote when it reopens its store (P2.9c, Q383), and
        // the cell is compared as the bytes the server stored rather than as the
        // string the driver decoded: MySQL's `linksetdata` is MEDIUMTEXT and
        // takes its charset from the connection, so a writer whose connection
        // charset differs from the reader's can store different bytes and still
        // answer the same string. The dump's `cell` is that hex.
        let linkset = dump["linkset"].as_array().unwrap();
        assert_eq!(
            linkset.len(),
            3,
            "the reopen region holds the two linksets' three parts"
        );
        let root_uuid = Uuid::parse_str(REOPEN_LINKSET_ROOT).unwrap();
        let child_uuid = Uuid::parse_str(REOPEN_LINKSET_CHILD).unwrap();
        let merge_uuid = Uuid::parse_str(REOPEN_MERGE_ROOT).unwrap();
        let node = |uuid: Uuid| -> &serde_json::Value {
            linkset
                .iter()
                .find(|node| node["uuid"].as_str() == Some(&uuid.as_hyphenated().to_string()))
                .unwrap_or_else(|| panic!("the dump holds no linkset node for {uuid}"))
        };
        let groups = crate::objects::open_objects(&target.connection, REOPEN_REGION, kind)
            .await
            .unwrap();
        assert_eq!(groups.len(), 2, "the reopen region holds two linksets");
        // A part is found by its uuid and not by its group's place: the two
        // groups arrive in the order the store returns them, which is the
        // store's and not this test's.
        let part_of = |uuid: Uuid| -> crate::objects::ObjectPart {
            groups
                .iter()
                .find_map(|group| group.parts.iter().find(|part| part.uuid == uuid))
                .unwrap_or_else(|| panic!("the loaded region has no part {uuid}"))
                .clone()
        };
        let root_part = part_of(root_uuid);
        let child_cell = part_of(child_uuid).raw.linkset_data.clone();
        let merge_part = part_of(merge_uuid);
        let want = node(root_uuid);
        assert!(!want["null_cell"].as_bool().unwrap());
        let hex = want["cell"].as_str().unwrap();
        let stored: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect();
        assert_eq!(stored.len(), want["bytes"].as_u64().unwrap() as usize);
        assert_eq!(
            root_part.raw.linkset_data.as_ref().map(String::as_bytes),
            Some(stored.as_slice()),
            "Ferroan read a different cell than the server stored"
        );

        // The child carries no store, and the two backends spell an absent one
        // differently: MySQL writes NULL (`MySQLSimulationData.cs` 1771) and
        // PostgreSQL writes empty text, because `CreateParameter` turns a null
        // argument into "" (`PGSQLManager.cs` 269).
        let child_node = node(child_uuid);
        assert!(
            !child_node["store"]["present"].as_bool().unwrap(),
            "the pin's BuildPrim answered a store for the child"
        );
        match kind {
            ObjectStoreKind::Mysql => {
                assert!(child_node["null_cell"].as_bool().unwrap());
                assert_eq!(child_cell, None, "MySQL's absent store is not a NULL cell");
            }
            ObjectStoreKind::Postgres => {
                assert!(!child_node["null_cell"].as_bool().unwrap());
                assert_eq!(child_node["bytes"].as_u64(), Some(0));
                assert_eq!(
                    child_cell.as_deref(),
                    Some(""),
                    "PostgreSQL's absent store is not empty text"
                );
            }
            ObjectStoreKind::Sqlite => unreachable!(),
        }

        // The read half of the bridge: admitting the group reads the cell into
        // the overlay, where the pin's `BuildPrim` reads it, so the five
        // `llLinksetData*` figures answer the pin's store and not a null one.
        let scene = crate::stored_scene::StoredScene::admit(
            std::sync::Arc::new(groups),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            {
                let mut next = 10u32;
                move || {
                    let id = next;
                    next += 1;
                    id
                }
            },
        );
        let admitted_root = scene
            .groups
            .iter()
            .map(|group| group.parts.first())
            .find_map(|part| part.filter(|part| part.uuid == root_uuid))
            .expect("the admitted region has no linkset root");
        let root = admitted_root.local_id;
        let want_store = &want["store"];
        assert!(want_store["present"].as_bool().unwrap());
        assert_eq!(
            scene.linkset_account_for_test(root),
            Some((
                want_store["count"].as_i64().unwrap() as i32,
                want_store["bytes_used"].as_i64().unwrap() as i32,
                want_store["bytes_free"].as_i64().unwrap() as i32,
            )),
            "the admitted overlay is not the store the pin's BuildPrim answered"
        );
        // The size-limit key: the pin charges the write that crossed the cap and
        // clamps the account at 0 (TB224, section 5 item 6), so the cell carries
        // a figure past `LINKSETDATA_MAX` and a reader that recomputes it
        // diverges.
        let keys = want_store["keys"].as_array().unwrap();
        assert_eq!(
            scene.linkset_available(Some(root)),
            want_store["bytes_free"].as_i64().unwrap() as i32
        );
        assert!(
            want_store["bytes_used"].as_i64().unwrap()
                > crate::linkset_store::LINKSETDATA_MAX as i64,
            "the size-limit key did not carry the account past the maximum"
        );
        assert_eq!(want_store["bytes_free"].as_i64().unwrap(), 0);
        // The pin's `SortedList` walks a cultural order and `LinksetStore` an
        // ordinal one; these three keys agree, and the agreement is the reason
        // a column re-serialised from a loaded store is byte-identical.
        let want_order: Vec<&str> = keys
            .iter()
            .map(|key| key["key"].as_str().unwrap())
            .collect();
        assert_eq!(want_order, vec!["greeting", "locked", "quota"]);
        let store = crate::linkset_store::LinksetStore::from_column(
            root_part.raw.linkset_data.as_deref().unwrap(),
        )
        .expect("the pin's cell loads");
        let got_order: Vec<&str> = store.keys().collect();
        assert_eq!(
            got_order, want_order,
            "the pin's cultural key order and Ferroan's ordinal one differ"
        );
        let key = |name: &str| {
            keys.iter()
                .find(|entry| entry["key"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the pin's store holds no {name}"))
        };
        // Non-ASCII text: the pin's serializer escapes it to `\uXXXX` and
        // Ferroan's reader answers the characters.
        assert!(
            key("greeting")["value"]
                .as_str()
                .unwrap()
                .contains('\u{65e5}')
        );
        assert_eq!(
            scene.linkset_read(Some(root), "greeting"),
            key("greeting")["value"].as_str().unwrap()
        );
        // A protected key: the password is in the cell and the unprotected read
        // answers nothing against it (Q440).
        assert_eq!(key("locked")["password"].as_str().unwrap(), "reopen pass");
        assert_eq!(scene.linkset_read(Some(root), "locked"), "");
        // The value at the size limit, carried as a length and a digest rather
        // than as 131070 characters of fixture.
        assert!(key("quota").get("value").is_none());
        assert_eq!(
            scene.linkset_read(Some(root), "quota").len(),
            key("quota")["value_bytes"].as_u64().unwrap() as usize
        );
        assert_eq!(scene.linkset_count_keys(Some(root)), 3);

        // The near-full merge (Q667's `merge-near-cap`), whose column the row's
        // first demand is about. The oracle builds the destination through the
        // pin's own `MergeLinksetData` 321-355 and refuses to seed if what it
        // serialises is not the length and digest below, so the figures compared
        // here are Q667's recording of the SQLite column and this backend's
        // stored bytes are held to them: that is what "the same near-full
        // merge's column matches on MySQL and on PostgreSQL" means as a
        // measurement rather than as a reading of two writers.
        let merge_node = node(merge_uuid);
        assert!(!merge_node["null_cell"].as_bool().unwrap());
        assert_eq!(
            merge_node["bytes"].as_u64(),
            Some(REOPEN_MERGE_COLUMN_LENGTH),
            "the merge's column is not the length Q667 recorded"
        );
        assert_eq!(
            merge_node["sha256"].as_str(),
            Some(REOPEN_MERGE_COLUMN_SHA256),
            "the merge's stored bytes are not the column Q667 recorded"
        );
        let merge_hex = merge_node["cell"].as_str().unwrap();
        let merge_stored: Vec<u8> = (0..merge_hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&merge_hex[index..index + 2], 16).unwrap())
            .collect();
        assert_eq!(
            merge_part.raw.linkset_data.as_ref().map(String::as_bytes),
            Some(merge_stored.as_slice()),
            "Ferroan read a different merge cell than the server stored"
        );
        let merge_store = &merge_node["store"];
        assert!(merge_store["present"].as_bool().unwrap());
        assert_eq!(merge_store["count"].as_i64(), Some(2));
        assert_eq!(merge_store["bytes_used"].as_i64(), Some(131_074));
        assert_eq!(merge_store["bytes_free"].as_i64(), Some(0));
        let merge_order: Vec<&str> = merge_store["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key["key"].as_str().unwrap())
            .collect();
        assert_eq!(merge_order, vec!["b0", "z0"]);
        // The bridge reads this cell too: the admitted overlay answers the
        // pin's account, past the maximum and clamped at zero, and not a
        // recomputed one.
        let merge_admitted = scene
            .groups
            .iter()
            .map(|group| group.parts.first())
            .find_map(|part| part.filter(|part| part.uuid == merge_uuid))
            .expect("the admitted region has no merge root");
        assert_eq!(
            scene.linkset_account_for_test(merge_admitted.local_id),
            Some((2, 131_074, 0)),
            "the admitted merge overlay is not the store the pin's BuildPrim answered"
        );
        // And it writes the same column back: `to_column` over the store loaded
        // from the server's bytes reproduces those bytes, which is the figure
        // the swap's Ferroan-written region is held to.
        let merge_reload = crate::linkset_store::LinksetStore::from_column(
            merge_part.raw.linkset_data.as_deref().unwrap(),
        )
        .expect("the pin's merge cell loads");
        let merge_keys: Vec<&str> = merge_reload.keys().collect();
        assert_eq!(merge_keys, merge_order);
        assert_eq!(
            merge_reload
                .to_column()
                .as_deref()
                .map(|text| text.as_bytes()),
            Some(merge_stored.as_slice()),
            "Ferroan re-serialised the merge's column to different bytes"
        );
        assert_eq!(scene.linkset_read(Some(merge_admitted.local_id), "z0"), "v");
        assert_eq!(
            scene
                .linkset_read(Some(merge_admitted.local_id), "b0")
                .len(),
            131_069
        );
    }

    /// Q668's reopen linkset: the two part ids `tools/regionstore-oracle`
    /// seeds into region 33333333-… beside the settings, the environment, the
    /// parcel and the estate, and the near-full merge's root beside them.
    const REOPEN_LINKSET_ROOT: &str = "33333333-3333-3333-3333-000000000765";
    const REOPEN_LINKSET_CHILD: &str = "33333333-3333-3333-3333-000000000766";
    const REOPEN_MERGE_ROOT: &str = "33333333-3333-3333-3333-000000000769";
    /// The merge's column as [Q667's recording](../../../fixtures/linkset-data/cases.json)
    /// carries it — `merge-near-cap`'s `root_column_length` and
    /// `root_column_sha256`, the SQLite column of the same state, held here as
    /// the two figures that fixture carries rather than as 131 KiB of text.
    const REOPEN_MERGE_COLUMN_LENGTH: u64 = 131_177;
    const REOPEN_MERGE_COLUMN_SHA256: &str =
        "d64a3a0aba07f392160e38ee947f12127ca94dafd6d5b4453b6c22eec266c21c";

    /// The two figures above are the recording's, and this is the tie that says
    /// so in code rather than by reading. The reopen tests hold the server's
    /// column against these two constants and the oracle refuses to seed unless
    /// what the pin's `SerializeLinksetData` answers is the same two, so the
    /// chain the found note describes runs recording → pin → fixture → these
    /// constants → the seeded store → the server's column, and every link in it
    /// is enforced except the one between the fixture and the constants: a
    /// literal restated here could drift from `cases.json` and every test would
    /// still pass, because the oracle compares against these same literals and
    /// not against the fixture. This test is that link.
    ///
    /// The step is selected by being the only one in the case that carries a
    /// numeric `root_column_length`, which is a measurement rather than an
    /// index: `merge-near-cap` records its column on its `merge` step and
    /// carries no text for it, the way Q667's note records.
    #[test]
    fn the_merge_column_figures_are_the_recording_s() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/linkset-data/cases.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        let recording: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{} is not the recording: {error}", path.display()));
        let case = recording["cases"]
            .as_array()
            .unwrap_or_else(|| panic!("the recording holds no cases"))
            .iter()
            .find(|case| case["name"].as_str() == Some("merge-near-cap"))
            .unwrap_or_else(|| panic!("the recording holds no merge-near-cap case"));
        let steps: Vec<&serde_json::Value> = case["log"]
            .as_array()
            .unwrap_or_else(|| panic!("merge-near-cap holds no log"))
            .iter()
            .filter(|step| step["root_column_length"].is_number())
            .collect();
        assert_eq!(
            steps.len(),
            1,
            "merge-near-cap records its column on {} steps, not one",
            steps.len()
        );
        assert_eq!(
            steps[0]["root_column_length"].as_u64(),
            Some(REOPEN_MERGE_COLUMN_LENGTH),
            "the reopen tests hold a length that is not the recording's"
        );
        assert_eq!(
            steps[0]["root_column_sha256"].as_str(),
            Some(REOPEN_MERGE_COLUMN_SHA256),
            "the reopen tests hold a digest that is not the recording's"
        );
    }

    fn apply_fixture() -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/environment-apply.json");
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    fn case<'a>(dump: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
        dump["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap()
    }

    fn assert_applied(got: &super::AppliedRegionEnvironment, case: &serde_json::Value) {
        let name = case["name"].as_str().unwrap_or("applied");
        assert_eq!(got.applied, case["applied"].as_bool().unwrap(), "{name}");
        assert_eq!(
            i64::from(got.version),
            case["version"].as_i64().unwrap(),
            "{name}"
        );
        assert_eq!(
            got.windlight,
            case["windlight"].as_bool().unwrap(),
            "{name}"
        );
        if !got.applied {
            return;
        }
        assert_eq!(
            i64::from(got.day_length),
            case["day_length"].as_i64().unwrap(),
            "{name}"
        );
        assert_eq!(
            i64::from(got.day_offset),
            case["day_offset"].as_i64().unwrap(),
            "{name}"
        );
        assert_eq!(
            i64::from(got.flags),
            case["flags"].as_i64().unwrap(),
            "{name}"
        );
        let altitudes = case["altitudes"].as_array().unwrap();
        for index in 0..3 {
            assert_eq!(
                got.altitudes[index],
                altitudes[index].as_f64().unwrap() as f32,
                "{name} altitude {index}"
            );
        }
    }

    fn copied_settings_db() -> (ferroan_testkit::TempDir, String) {
        let dir = ferroan_testkit::TempDir::new("ferroan-environment-settings");
        let path = dir.path().join("settings.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/settings.db"),
            &path,
        )
        .unwrap();
        (dir, format!("Data Source={};Version=3", path.display()))
    }
}
