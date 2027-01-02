// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

use std::{fs, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Seed {
    Empty,
    Multi,
    Lone,
    Legacy,
    Hide,
    /// Q893. A west parcel banning the chat account and a free east neighbour.
    BanNeighbour,
    /// Q893. One parcel over every cell, banning the chat account, so no
    /// neighbour is left.
    BanAll,
}

impl Seed {
    pub(super) fn scenario(name: &str) -> Option<Self> {
        match ferroan_bot::register::get(name).and_then(|row| row.seed) {
            Some(ferroan_bot::register::Seed::Empty) => Some(Self::Empty),
            Some(ferroan_bot::register::Seed::Multi) => Some(Self::Multi),
            Some(ferroan_bot::register::Seed::Lone) => Some(Self::Lone),
            Some(ferroan_bot::register::Seed::Legacy) => Some(Self::Legacy),
            Some(ferroan_bot::register::Seed::Hide) => Some(Self::Hide),
            Some(ferroan_bot::register::Seed::BanNeighbour) => Some(Self::BanNeighbour),
            Some(ferroan_bot::register::Seed::BanAll) => Some(Self::BanAll),
            None => None,
        }
    }
    /// The number of `ParcelOverlay` packets [`Seed::install`] seeds are
    /// expected to produce, which is what the `parcel_overlays` arm of the grid
    /// dispatch asserts. The two Q893 seeds never reach that arm -- the row
    /// carrying them dispatches on `Bot::LocalTeleport` ahead of it, in
    /// `xtask/src/grid.rs` -- and the count below is the non-`Legacy` default
    /// rather than a measurement of either, so it says nothing about them.
    pub(super) fn packets(self) -> usize {
        if self == Self::Legacy { 16 } else { 4 }
    }

    pub(super) fn install(self, cwd: &Path) -> Result<(), String> {
        let fixtures = crate::repo_root().join("fixtures");
        let capture = fixtures.join("parcel-overlay");
        let land = cwd.join("OpenSim.db");
        fs::copy(fixtures.join("regionstore/objects.db"), &land).map_err(|e| e.to_string())?;
        let groups = cwd.join("groups.db");
        fs::copy(fixtures.join("db/sqlite/os_groups_Store.db"), &groups)
            .map_err(|e| e.to_string())?;
        let mut scripts = Vec::new();
        match self {
            Self::Empty => {}
            // The east half alone would be absorbed into the one stored parcel
            // (`ParcelMap::fill_unclaimed`). hide.sql covers both halves.
            Self::Hide => {
                scripts.push(fixtures.join("regionstore/hide.sql"));
                scripts.push(capture.join("home-region.sql"));
            }
            // Q893: the ban seeds. Each covers every cell of the region with
            // stored parcels, so -- as the hide seed does and for the same
            // reason -- none is left for `ParcelMap::fill_unclaimed` to give the
            // region a second parcel of its own, and each is followed by the
            // same overlay that rewrites the region id and drops the repeated
            // (LandUUID, AccessUUID) pairs Pin8's startup save aborts on (TB128).
            Self::BanNeighbour | Self::BanAll => {
                let seed = if self == Self::BanNeighbour {
                    fixtures.join("regionstore/ban-neighbour.sql")
                } else {
                    fixtures.join("regionstore/ban-all.sql")
                };
                scripts.push(seed);
                scripts.push(capture.join("home-region.sql"));
            }
            Self::Multi | Self::Lone | Self::Legacy => {
                scripts.push(fixtures.join("regionstore/parcels.sql"));
                if self == Self::Lone {
                    scripts.push(capture.join("lone.sql"));
                }
                if self == Self::Legacy {
                    scripts.push(capture.join("legacy.sql"));
                }
                scripts.push(capture.join("home-region.sql"));
            }
        }
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(async {
                apply(&land, &scripts).await?;
                apply(&groups, &[capture.join("membership.sql")]).await
            })
    }
}

/// The groups store Robust serves for a remote connector. The same membership
/// script the region install applies, on a copy of the unredacted groups file.
pub(super) fn seed_memberships(dest: &Path) -> Result<(), String> {
    let fixtures = crate::repo_root().join("fixtures");
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(fixtures.join("db/sqlite/os_groups_Store.db"), dest).map_err(|e| e.to_string())?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(apply(
            dest,
            &[fixtures.join("parcel-overlay/membership.sql")],
        ))
}

async fn apply(db: &Path, scripts: &[std::path::PathBuf]) -> Result<(), String> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    let mut conn = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(db))
        .await
        .map_err(|e| e.to_string())?;
    for path in scripts {
        let sql = fs::read_to_string(path).map_err(|e| e.to_string())?;
        sqlx::raw_sql(&sql)
            .execute(&mut conn)
            .await
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    conn.close().await.map_err(|e| e.to_string())
}
