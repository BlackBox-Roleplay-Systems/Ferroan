// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Compare a pinned SQLite store with the Ferroan writer.
//!
//! The oracle seeds one linkset and the default parcel, then reads that file.
//! Ferroan loads the objects, writes them into a second schema-initialised
//! file with the default parcel, and the oracle reads that file. Remove is
//! checked in both directions. The Q648 land legs run the pinned parcel edit
//! chain (`LandObject.UpdateLandProperties` into
//! `SQLiteSimulationData.StoreLandObject`, then `SetParcelOtherCleanTime`'s
//! second store) against Ferroan's edit port and store writer in both
//! directions: each side's own copy of the seeded file must read and dump the
//! same, and Ferroan's rewrite of the C#-edited file must leave the C# read
//! unchanged. The two sides never open one file together.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use ferroan_db::{Backend, Pool};
use ferroan_scene::{
    BACKUP_COPY_TICKS, DefaultParcel, StoredLand, column_dump, load_objects, remove_group,
    save_groups, stamp_backup_copy, store_default_parcel_if_absent, store_land_object,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const REGION: &str = "00000000-0000-0000-0000-000000000074";
const OWNER: &str = "00000000-0000-0000-0000-000000000210";
const PARCEL: &str = "00000000-0000-0000-0000-0000000000c1";
const CLAIM: i32 = 1_700_000_000;

/// The Q648 edit both legs apply, and the clean time the second store carries
/// (`SetParcelOtherCleanTime`, LandManagementModule.cs 2375-2390).
const EDIT_NAME: &str = "Renamed by the viewer";
const EDIT_DESC: &str = "edited through the pin";
const EDIT_PASS_HOURS: f32 = 1.5;
const CLEAN_SECONDS: i32 = 4242;

/// The two avatars of the access list the land-edit leg hands both stores.
const ACCESS_ONE: &str = "00000000-0000-0000-0000-000000000a11";
const ACCESS_TWO: &str = "00000000-0000-0000-0000-000000000a12";

/// The access list the land-edit leg injects into both stores, in order: a
/// duplicate pair (`ACCESS_ONE` at flags 1 twice — the case the pin's
/// comment at SQLiteSimulationData.cs 1112-1113 describes), an entry for a
/// second avatar, and the same avatar again under different flags, so the
/// dedup key is the `(agent, flags)` pair and not the agent alone. The
/// flags stay off `AccessList.Ban` (2): `HasBanEntry` (LandObject.cs
/// 727-735) and its port set `UseBanList` on either store's flags, and the
/// record's flags assertion is about the edit's own delta. The pin's
/// `StoreLandObject` writes the first occurrence of each pair (1114-1124);
/// `store_land_object` must write the same three rows in the same order.
fn access_list() -> Result<Vec<ferroan_scene::parcels::LandAccess>, String> {
    Ok(vec![
        ferroan_scene::parcels::LandAccess {
            agent: id(ACCESS_ONE)?,
            flags: 1,
            expires: 0,
        },
        ferroan_scene::parcels::LandAccess {
            agent: id(ACCESS_TWO)?,
            flags: 8,
            expires: 0,
        },
        ferroan_scene::parcels::LandAccess {
            agent: id(ACCESS_ONE)?,
            flags: 1,
            expires: 0,
        },
        ferroan_scene::parcels::LandAccess {
            agent: id(ACCESS_ONE)?,
            flags: 8,
            expires: 0,
        },
    ])
}

pub fn verify() -> ExitCode {
    run(false)
}

pub fn generate() -> ExitCode {
    run(true)
}

fn run(generate: bool) -> ExitCode {
    match run_inner(generate) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("persist: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_inner(generate: bool) -> Result<(), String> {
    let root = crate::repo_root();
    scrub_scratch_clone(&root);
    let reference =
        crate::http_oracle::reference_root().and_then(crate::oracle_reference::prepare)?;
    let revision = crate::http_oracle::pinned_and_checked(&root, &reference)?;
    if revision != PIN {
        return Err(format!("pin is {revision}, expected {PIN}"));
    }
    let artifacts = root.join(".scratch/persist-oracle/artifacts");
    fs::create_dir_all(&artifacts).map_err(|error| error.to_string())?;
    let project = root.join("tools/persist-oracle/PersistOracle.csproj");
    let built = dotnet(&root, &reference, &artifacts, &project, "build", false, &[])?;
    if !built.status.success() {
        let stdout = String::from_utf8_lossy(&built.stdout);
        let stderr = String::from_utf8_lossy(&built.stderr);
        return Err(after_failure(
            &reference,
            &format!(
                "C# build failed\n{}\n{}",
                tail(stdout.trim()),
                tail(stderr.trim())
            ),
        ));
    }
    restore_clone(&reference)?;

    let work = root.join(".scratch/persist-swap");
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(&work).map_err(|error| error.to_string())?;
    let seeded = work.join("seeded.db");
    let rewritten = work.join("rewritten.db");
    let removed_by_csharp = work.join("removed-csharp.db");
    let removed_by_rust = work.join("removed-rust.db");

    oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "schema",
        &rewritten,
        &[],
    )?;
    let seeded_snapshot = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "write",
        &seeded,
        &[],
    )?;
    check_snapshot(&seeded_snapshot, 1, true)?;

    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(rewrite(&seeded, &rewritten))?;
    let rewritten_snapshot = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &rewritten,
        &[],
    )?;
    if rewritten_snapshot != seeded_snapshot {
        return Err(differ(
            "Ferroan rewrite",
            &seeded_snapshot,
            &rewritten_snapshot,
            &work,
        ));
    }
    let seeded_columns = block_on(dump_store(&seeded))?;
    let rewritten_columns = block_on(dump_store(&rewritten))?;
    if seeded_columns != rewritten_columns {
        return Err(differ(
            "Ferroan column dump",
            &seeded_columns,
            &rewritten_columns,
            &work,
        ));
    }
    let edited_csharp = work.join("edited-csharp.db");
    let edited_rust = work.join("edited-rust.db");
    fs::copy(&seeded, &edited_csharp).map_err(|error| error.to_string())?;
    fs::copy(&seeded, &edited_rust).map_err(|error| error.to_string())?;
    let ticks = BACKUP_COPY_TICKS.to_string();
    oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "edit",
        &edited_csharp,
        &[ticks],
    )?;
    block_on(dirty_save(&edited_rust))?;
    let csharp_edit = block_on(dump_store(&edited_csharp))?;
    let rust_edit = block_on(dump_store(&edited_rust))?;
    if csharp_edit != rust_edit {
        return Err(differ(
            "Ferroan dirty save",
            &csharp_edit,
            &rust_edit,
            &work,
        ));
    }

    // Q648 direction A: the pinned C# edit chain and Ferroan's edit port each
    // edit their own copy of the seeded file through the same edit. The two
    // files must read and dump the same.
    let land_csharp = work.join("land-csharp.db");
    let land_rust = work.join("land-rust.db");
    fs::copy(&seeded, &land_csharp).map_err(|error| error.to_string())?;
    fs::copy(&seeded, &land_rust).map_err(|error| error.to_string())?;
    let (edit_json, edit_args, access) = build_edit(&snapshot_land(&seeded_snapshot)?)?;
    let edit_path = work.join("land-edit.json");
    fs::write(
        &edit_path,
        serde_json::to_vec_pretty(&edit_json).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let land_after = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "land-edit",
        &land_csharp,
        &[edit_path.display().to_string()],
    )?;
    block_on(land_edit_rust(&land_rust, &edit_args, &access))?;
    let land_csharp_snapshot = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &land_csharp,
        &[],
    )?;
    let land_rust_snapshot = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &land_rust,
        &[],
    )?;
    if land_csharp_snapshot != land_rust_snapshot {
        return Err(differ(
            "Ferroan parcel store",
            &land_csharp_snapshot,
            &land_rust_snapshot,
            &work,
        ));
    }
    let land_csharp_columns = block_on(dump_store(&land_csharp))?;
    let land_rust_columns = block_on(dump_store(&land_rust))?;
    if land_csharp_columns != land_rust_columns {
        return Err(differ(
            "Ferroan parcel column dump",
            &land_csharp_columns,
            &land_rust_columns,
            &work,
        ));
    }

    // The other direction starts from the C# edit: Ferroan loads the file C#
    // wrote and its view of every stored field must match C#'s own read of
    // it, then Ferroan rewrites the parcel and C#'s read must not move.
    let land_back = work.join("land-back.db");
    fs::copy(&land_csharp, &land_back).map_err(|error| error.to_string())?;
    let land_back_before = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &land_back,
        &[],
    )?;
    if land_back_before != land_csharp_snapshot {
        return Err(differ(
            "C# land copy",
            &land_csharp_snapshot,
            &land_back_before,
            &work,
        ));
    }
    block_on(land_direction_b(
        &land_back,
        &snapshot_land(&land_back_before)?,
    ))?;
    let land_back_after = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &land_back,
        &[],
    )?;
    if land_back_after != land_back_before {
        return Err(differ(
            "Ferroan rewrite of the C# store",
            &land_back_before,
            &land_back_after,
            &work,
        ));
    }

    fs::copy(&seeded, &removed_by_csharp).map_err(|error| error.to_string())?;
    let csharp_removed = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "remove",
        &removed_by_csharp,
        &[],
    )?;
    check_snapshot(&csharp_removed, 0, false)?;

    oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "schema",
        &removed_by_rust,
        &[],
    )?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(rewrite_then_remove(&seeded, &removed_by_rust))?;
    let rust_removed = oracle(
        &root,
        &reference,
        &artifacts,
        &project,
        "read",
        &removed_by_rust,
        &[],
    )?;
    if rust_removed != csharp_removed {
        return Err(differ(
            "Ferroan remove",
            &csharp_removed,
            &rust_removed,
            &work,
        ));
    }
    restore_clone(&reference)?;
    if generate {
        write_fixture(
            &root,
            &seeded_snapshot,
            &revision,
            &seeded,
            &csharp_edit,
            &land_after,
        )?;
        println!("persist: wrote fixture for {revision}");
    } else {
        check_fixture(
            &root,
            &seeded_snapshot,
            &revision,
            &seeded,
            &csharp_edit,
            &land_after,
        )?;
        println!("persist: fixture matches {revision}");
    }
    Ok(())
}

async fn rewrite(source: &Path, destination: &Path) -> Result<(), String> {
    let groups = load_closed(source).await?;
    let pool = open_store(destination).await?;
    let region = id(REGION)?;
    save_groups(&pool, region, &groups)
        .await
        .map_err(|error| error.to_string())?;
    let parcel = default_parcel()?;
    store_default_parcel_if_absent(&pool, region, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    store_default_parcel_if_absent(&pool, region, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

async fn rewrite_then_remove(source: &Path, destination: &Path) -> Result<(), String> {
    let groups = load_closed(source).await?;
    let root = groups
        .first()
        .and_then(|group| group.parts.first())
        .map(|part| part.uuid)
        .ok_or_else(|| "loaded linkset has no root".to_owned())?;
    let pool = open_store(destination).await?;
    let region = id(REGION)?;
    save_groups(&pool, region, &groups)
        .await
        .map_err(|error| error.to_string())?;
    let parcel = default_parcel()?;
    store_default_parcel_if_absent(&pool, region, &parcel)
        .await
        .map_err(|error| error.to_string())?;
    remove_group(&pool, region, root)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

async fn dirty_save(path: &Path) -> Result<(), String> {
    let pool = open_store(path).await?;
    let region = id(REGION)?;
    let mut groups = load_objects(&pool, region)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    let group = groups
        .first_mut()
        .ok_or_else(|| "loaded linkset has no group".to_owned())?;
    let root_crc = group
        .parts
        .first()
        .map(|part| part.pseudo_crc)
        .ok_or_else(|| "loaded linkset has no root".to_owned())?;
    let child_crc = group
        .parts
        .get(1)
        .map(|part| part.pseudo_crc)
        .ok_or_else(|| "loaded linkset has no child".to_owned())?;
    if root_crc != Some(7401) || child_crc != Some(7402) {
        return Err(format!(
            "live backup copy started from {root_crc:?} and {child_crc:?}"
        ));
    }
    group
        .parts
        .first_mut()
        .ok_or_else(|| "loaded linkset has no root".to_owned())?
        .name = "edited root".to_owned();
    stamp_backup_copy(group, || BACKUP_COPY_TICKS);
    let pool = open_store(path).await?;
    save_groups(&pool, region, &groups)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(())
}

/// The seeded snapshot's one land row — the table the edit echoes.
fn snapshot_land(snapshot: &str) -> Result<serde_json::Value, String> {
    let value: serde_json::Value =
        serde_json::from_str(snapshot).map_err(|error| format!("snapshot json: {error}"))?;
    value
        .get("land")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.first())
        .cloned()
        .ok_or_else(|| "snapshot has no land row".to_owned())
}

/// The Q648 edit both legs apply: the viewer's echo of the stored row with
/// the name, the description, the pass hours and the SoundLocal bit changed.
/// LLClientView.cs 10908-10930 reads every field from the packet, and the
/// packet carries none of the media details or the avatar settings, so those
/// args stay at their defaults. The JSON is what the oracle reads, the args
/// are what Ferroan's edit port reads — one table, two readers.
fn build_edit(
    land: &serde_json::Value,
) -> Result<
    (
        serde_json::Value,
        ferroan_scene::parcels::edit::LandUpdateArgs,
        Vec<ferroan_scene::parcels::LandAccess>,
    ),
    String,
> {
    let value = |name: &str| -> Result<serde_json::Value, String> {
        land.get(name)
            .cloned()
            .ok_or_else(|| format!("the seeded land row has no {name}"))
    };
    let number = |name: &str| -> Result<u64, String> {
        value(name)?
            .as_u64()
            .ok_or_else(|| format!("the seeded land row has no numeric {name}"))
    };
    let text = |name: &str| -> Result<String, String> {
        value(name)?
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("the seeded land row has no text {name}"))
    };
    let point = |name: &str| -> Result<[f32; 3], String> {
        let array = value(name)?
            .as_array()
            .cloned()
            .ok_or_else(|| format!("the seeded land row has no {name} point"))?;
        if array.len() != 3 {
            return Err(format!("the seeded land row's {name} is not three numbers"));
        }
        let mut out = [0f32; 3];
        for (slot, entry) in out.iter_mut().zip(&array) {
            *slot = entry
                .as_f64()
                .ok_or_else(|| format!("the seeded land row's {name} has a non-number"))?
                as f32;
        }
        Ok(out)
    };
    let flags = number("flags")? as u32 ^ ferroan_scene::parcels::edit::flags::SOUND_LOCAL;
    let access = access_list()?;
    let access_json: Vec<serde_json::Value> = access
        .iter()
        .map(|entry| {
            serde_json::json!({
                "agent": entry.agent.to_string(),
                "flags": entry.flags,
                "expires": entry.expires,
            })
        })
        .collect();
    let json = serde_json::json!({
        "name": EDIT_NAME,
        "desc": EDIT_DESC,
        "parcelFlags": flags,
        "salePrice": value("sale_price")?,
        "authBuyerId": text("auth_buyer")?,
        "groupId": text("group")?,
        "category": number("category")?,
        "userLocation": value("location")?,
        "userLookAt": value("look_at")?,
        "landingType": number("landing_type")?,
        "musicUrl": text("music_url")?,
        "mediaUrl": text("media_url")?,
        "mediaId": text("media_id")?,
        "mediaAutoScale": number("media_auto_scale")?,
        "passPrice": number("pass_price")?,
        "passHours": EDIT_PASS_HOURS,
        "snapshotId": text("snapshot_id")?,
        "cleanSeconds": CLEAN_SECONDS,
        "access": access_json,
    });
    let args = ferroan_scene::parcels::edit::LandUpdateArgs {
        name: EDIT_NAME.to_owned(),
        desc: EDIT_DESC.to_owned(),
        parcel_flags: flags,
        sale_price: number("sale_price")? as i32,
        auth_buyer: id(&text("auth_buyer")?)?,
        group: id(&text("group")?)?,
        category: number("category")? as u8,
        user_location: point("location")?,
        user_look_at: point("look_at")?,
        landing_type: number("landing_type")? as u8,
        music_url: text("music_url")?,
        media_url: text("media_url")?,
        media_id: id(&text("media_id")?)?,
        media_auto_scale: number("media_auto_scale")? as u8,
        pass_price: number("pass_price")? as i32,
        pass_hours: EDIT_PASS_HOURS,
        snapshot: id(&text("snapshot_id")?)?,
        without_media_details: true,
        ..Default::default()
    };
    Ok((json, args, access))
}

/// Direction A's Ferroan leg: the same edit through Ferroan's port of the
/// pin's `UpdateLandProperties` and its `StoreLandObject`, then the clean
/// time's store half. The frame's doors, the queue and the writer task run
/// around these two calls in the region's own end-to-end test; this leg is
/// the edit and the store statements themselves, so it needs no frame thread
/// and runs on every host. `access` is the leg's access list, injected
/// before the edit port runs — as the C# leg injects it into the loaded
/// `LandData` before the pin's chain — so the port's edit carries it and
/// the store dedups it like the pin's.
async fn land_edit_rust(
    path: &Path,
    args: &ferroan_scene::parcels::edit::LandUpdateArgs,
    access: &[ferroan_scene::parcels::LandAccess],
) -> Result<(), String> {
    let region = id(REGION)?;
    let owner = id(OWNER)?;
    let connection = format!("Data Source={};Version=3", path.display());
    let map = ferroan_scene::parcels::open_stored_parcels_at(
        Some(&connection),
        ferroan_scene::ObjectStoreKind::Sqlite,
        region,
        [256, 256],
        owner,
        CLAIM,
    )
    .await
    .map_err(|error| format!("parcel load: {error}"))?;
    let mut current = map
        .default_parcel()
        .cloned()
        .ok_or_else(|| "the store holds no default parcel".to_owned())?;
    // The seeded parcel stores no access rows; the leg's list replaces what
    // loaded, exactly as the C# leg's injection replaces the loaded list
    // before the pin's chain runs.
    current.access = access.to_vec();
    let memberships = |_: Uuid| -> Option<u64> { None };
    let contains = |_: i32, _: i32| -> bool { true };
    let outcome = ferroan_scene::parcels::edit::update_land_properties(
        &current,
        args,
        &ferroan_scene::parcels::edit::EditContext {
            agent: owner,
            memberships: &memberships,
            administrator: false,
            permissions: ferroan_scene::client_flags::PermissionMode::Enforce,
            // The fixture's estate owner is the parcel's owner, as the C#
            // leg's RegionInfo says.
            estate_staff: true,
            allow_land_resell: true,
            tax_free: false,
            deny_minors: false,
            deny_anonymous: false,
            contains: &contains,
        },
    );
    let edited = outcome
        .parcel
        .ok_or_else(|| "the owner edit did not store".to_owned())?;
    let bitmap = map.stored_bitmap(current.local_id).map(<[u8]>::to_vec);
    let pool = open_store(path).await?;
    // The pool closes on every outcome, the way the production writer's
    // `write_land` does for the same statement: a failure returns the error
    // after the close, not before it, so it cannot leave connections open.
    let result = async {
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel: edited.clone(),
                bitmap: bitmap.clone(),
            },
        )
        .await
        .map_err(|error| error.to_string())?;
        // SetParcelOtherCleanTime (LandManagementModule.cs 2375-2390): the
        // permissions gate is the Q647-proven call at 2384; this leg runs the
        // store half — the assignment at 2387 and the same UpdateLandObject the
        // pin reaches at 2389, through the same event chain.
        let mut cleaned = edited;
        cleaned.other_clean_time = CLEAN_SECONDS;
        store_land_object(
            &pool,
            region,
            &StoredLand {
                parcel: cleaned,
                bitmap,
            },
        )
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
    .await;
    pool.close().await;
    result
}

/// Direction B's Ferroan leg: load the file C# edited, check every stored
/// field against C#'s own read of it, then rewrite the parcel from what
/// loaded. C#'s read of the file afterwards must not move — that comparison
/// is the caller's.
async fn land_direction_b(path: &Path, expected: &serde_json::Value) -> Result<(), String> {
    let region = id(REGION)?;
    let owner = id(OWNER)?;
    let connection = format!("Data Source={};Version=3", path.display());
    let map = ferroan_scene::parcels::open_stored_parcels_at(
        Some(&connection),
        ferroan_scene::ObjectStoreKind::Sqlite,
        region,
        [256, 256],
        owner,
        CLAIM,
    )
    .await
    .map_err(|error| format!("parcel load: {error}"))?;
    let parcel = map
        .default_parcel()
        .cloned()
        .ok_or_else(|| "the C# store holds no default parcel".to_owned())?;
    compare_land(&parcel, map.stored_bitmap(parcel.local_id), expected)?;
    let bitmap = map.stored_bitmap(parcel.local_id).map(<[u8]>::to_vec);
    let pool = open_store(path).await?;
    // The pool closes on every outcome, as the production writer's `write_land`
    // does for the same statement.
    let result = store_land_object(&pool, region, &StoredLand { parcel, bitmap })
        .await
        .map_err(|error| error.to_string());
    pool.close().await;
    result
}

/// Every field the pin's read recorded for the parcel, against what
/// Ferroan's loader made of the same file. No field collapses into a count:
/// the access rows compare one by one, in stored order.
fn compare_land(
    parcel: &ferroan_scene::parcels::Parcel,
    bitmap: Option<&[u8]>,
    expected: &serde_json::Value,
) -> Result<(), String> {
    let want = |name: &str| -> Result<serde_json::Value, String> {
        expected
            .get(name)
            .cloned()
            .ok_or_else(|| format!("the pin recorded no {name}"))
    };
    let want_text = |name: &str| -> Result<String, String> {
        want(name)?
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("the pin recorded no text {name}"))
    };
    let want_num = |name: &str| -> Result<f64, String> {
        want(name)?
            .as_f64()
            .ok_or_else(|| format!("the pin recorded no number {name}"))
    };
    let want_bool = |name: &str| -> Result<bool, String> {
        want(name)?
            .as_bool()
            .ok_or_else(|| format!("the pin recorded no boolean {name}"))
    };
    let want_point = |name: &str| -> Result<[f64; 3], String> {
        let array = want(name)?
            .as_array()
            .cloned()
            .ok_or_else(|| format!("the pin recorded no {name} point"))?;
        if array.len() != 3 {
            return Err(format!("the pin's {name} is not three numbers"));
        }
        let mut out = [0f64; 3];
        for (slot, entry) in out.iter_mut().zip(&array) {
            *slot = entry
                .as_f64()
                .ok_or_else(|| format!("the pin's {name} has a non-number"))?;
        }
        Ok(out)
    };
    same_text("uuid", &parcel.id.to_string(), &want_text("uuid")?)?;
    same_num("local_id", parcel.local_id as f64, want_num("local_id")?)?;
    same_text("name", &parcel.name, &want_text("name")?)?;
    same_text(
        "description",
        &parcel.description,
        &want_text("description")?,
    )?;
    same_text("owner", &parcel.owner.to_string(), &want_text("owner")?)?;
    same_text("group", &parcel.group.to_string(), &want_text("group")?)?;
    same_bool("group_owned", parcel.group_owned, want_bool("group_owned")?)?;
    same_num("area", parcel.area as f64, want_num("area")?)?;
    same_num("auction_id", parcel.auction as f64, want_num("auction_id")?)?;
    same_num("category", parcel.category as f64, want_num("category")?)?;
    same_num(
        "claim_date",
        parcel.claim_date as f64,
        want_num("claim_date")?,
    )?;
    same_num(
        "claim_price",
        parcel.claim_price as f64,
        want_num("claim_price")?,
    )?;
    same_num(
        "sale_price",
        parcel.sale_price as f64,
        want_num("sale_price")?,
    )?;
    same_num("status", parcel.status as f64, want_num("status")?)?;
    same_num("flags", parcel.flags as f64, want_num("flags")?)?;
    same_num(
        "landing_type",
        parcel.landing_type as f64,
        want_num("landing_type")?,
    )?;
    same_num(
        "media_auto_scale",
        parcel.media_auto_scale as f64,
        want_num("media_auto_scale")?,
    )?;
    same_text(
        "media_id",
        &parcel.media_id.to_string(),
        &want_text("media_id")?,
    )?;
    same_text("media_url", &parcel.media_url, &want_text("media_url")?)?;
    same_text("music_url", &parcel.music_url, &want_text("music_url")?)?;
    same_num(
        "pass_hours",
        f64::from(parcel.pass_hours),
        want_num("pass_hours")?,
    )?;
    same_num(
        "pass_price",
        parcel.pass_price as f64,
        want_num("pass_price")?,
    )?;
    same_text(
        "snapshot_id",
        &parcel.snapshot.to_string(),
        &want_text("snapshot_id")?,
    )?;
    for (name, loaded) in [
        ("location", parcel.location.map(f64::from)),
        ("look_at", parcel.look_at.map(f64::from)),
    ] {
        let stored = want_point(name)?;
        for axis in 0..3 {
            same_num(&format!("{name}[{axis}]"), loaded[axis], stored[axis])?;
        }
    }
    same_text(
        "auth_buyer",
        &parcel.auth_buyer.to_string(),
        &want_text("auth_buyer")?,
    )?;
    same_num(
        "other_clean_time",
        parcel.other_clean_time as f64,
        want_num("other_clean_time")?,
    )?;
    same_num("dwell", f64::from(parcel.dwell), want_num("dwell")?)?;
    same_text("media_type", &parcel.media_type, &want_text("media_type")?)?;
    same_text(
        "media_description",
        &parcel.media_description,
        &want_text("media_description")?,
    )?;
    same_num(
        "media_width",
        parcel.media_size[0] as f64,
        want_num("media_width")?,
    )?;
    same_num(
        "media_height",
        parcel.media_size[1] as f64,
        want_num("media_height")?,
    )?;
    same_bool("media_loop", parcel.media_loop, want_bool("media_loop")?)?;
    same_bool(
        "obscure_media",
        parcel.obscure_media,
        want_bool("obscure_media")?,
    )?;
    same_bool(
        "obscure_music",
        parcel.obscure_music,
        want_bool("obscure_music")?,
    )?;
    same_bool("see_avs", parcel.see_avs, want_bool("see_avs")?)?;
    same_bool(
        "any_av_sounds",
        parcel.any_av_sounds,
        want_bool("any_av_sounds")?,
    )?;
    same_bool(
        "group_av_sounds",
        parcel.group_av_sounds,
        want_bool("group_av_sounds")?,
    )?;
    let bytes = bitmap.ok_or_else(|| "the loaded parcel carries no stored bitmap".to_owned())?;
    same_text(
        "bitmap_sha256",
        &sha256_hex(bytes),
        &want_text("bitmap_sha256")?,
    )?;
    let rows = want("access_rows")?
        .as_array()
        .cloned()
        .ok_or_else(|| "the pin recorded no access_rows".to_owned())?;
    if rows.len() != parcel.access.len() {
        return Err(format!(
            "land access: Ferroan loaded {} rows, the pin recorded {}",
            parcel.access.len(),
            rows.len()
        ));
    }
    for (index, (row, entry)) in rows.iter().zip(&parcel.access).enumerate() {
        let agent = row
            .get("agent")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("access row {index} has no agent"))?;
        same_text(
            &format!("access_rows[{index}].agent"),
            &entry.agent.to_string(),
            agent,
        )?;
        let flags = row
            .get("flags")
            .and_then(serde_json::Value::as_f64)
            .ok_or_else(|| format!("access row {index} has no flags"))?;
        same_num(
            &format!("access_rows[{index}].flags"),
            entry.flags as f64,
            flags,
        )?;
        let expires = row
            .get("expires")
            .and_then(serde_json::Value::as_f64)
            .ok_or_else(|| format!("access row {index} has no expires"))?;
        same_num(
            &format!("access_rows[{index}].expires"),
            entry.expires as f64,
            expires,
        )?;
    }
    Ok(())
}

fn same_text(name: &str, loaded: &str, stored: &str) -> Result<(), String> {
    if loaded != stored {
        return Err(format!(
            "land {name}: Ferroan loaded {loaded:?}, the pin recorded {stored:?}"
        ));
    }
    Ok(())
}

fn same_num(name: &str, loaded: f64, stored: f64) -> Result<(), String> {
    if loaded != stored {
        return Err(format!(
            "land {name}: Ferroan loaded {loaded}, the pin recorded {stored}"
        ));
    }
    Ok(())
}

fn same_bool(name: &str, loaded: bool, stored: bool) -> Result<(), String> {
    if loaded != stored {
        return Err(format!(
            "land {name}: Ferroan loaded {loaded}, the pin recorded {stored}"
        ));
    }
    Ok(())
}

async fn dump_store(path: &Path) -> Result<String, String> {
    let pool = open_store(path).await?;
    let dump = column_dump(&pool)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(dump)
}

fn block_on<T>(future: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(future)
}

async fn load_closed(path: &Path) -> Result<Vec<ferroan_scene::ObjectGroup>, String> {
    let pool = open_store(path).await?;
    let groups = load_objects(&pool, id(REGION)?)
        .await
        .map_err(|error| error.to_string())?;
    pool.close().await;
    Ok(groups)
}

async fn open_store(path: &Path) -> Result<Pool, String> {
    let connection = format!("Data Source={};Version=3", path.display());
    Pool::open(Backend::Sqlite, &connection, &["RegionStore"])
        .await
        .map_err(|error| error.to_string())
}

fn default_parcel() -> Result<DefaultParcel, String> {
    Ok(DefaultParcel {
        id: id(PARCEL)?,
        owner: id(OWNER)?,
        claim_date: CLAIM,
        local_id: 1,
    })
}

fn id(text: &str) -> Result<Uuid, String> {
    Uuid::parse_str(text).map_err(|error| format!("uuid {text}: {error}"))
}

fn check_snapshot(text: &str, objects: usize, child_note: bool) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("snapshot json: {error}"))?;
    let stored = value
        .get("objects")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "snapshot has no objects array".to_owned())?;
    if stored.len() != objects {
        return Err(format!(
            "snapshot has {} objects, expected {objects}",
            stored.len()
        ));
    }
    let land = value
        .get("land")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "snapshot has no land array".to_owned())?;
    if land.len() != 1 {
        return Err(format!("snapshot has {} land rows, expected 1", land.len()));
    }
    let access = value
        .get("access")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| "snapshot has no access count".to_owned())?;
    if access != 0 {
        return Err(format!("snapshot access count is {access}"));
    }
    if !child_note {
        return Ok(());
    }
    let parts = stored
        .first()
        .and_then(|group| group.get("parts"))
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "snapshot linkset has no parts".to_owned())?;
    if parts.len() != 2 {
        return Err(format!(
            "snapshot linkset has {} parts, expected 2",
            parts.len()
        ));
    }
    let mut found = false;
    for part in parts {
        let Some(items) = part.get("items").and_then(serde_json::Value::as_array) else {
            continue;
        };
        found |= items
            .iter()
            .any(|item| item.get("name").and_then(serde_json::Value::as_str) == Some("child-note"));
    }
    if found {
        Ok(())
    } else {
        Err("snapshot child inventory has no child-note".to_owned())
    }
}

struct FixtureText {
    snapshot: String,
    digest: String,
    revision: String,
    columns: String,
    land_after: String,
    land_digest: String,
    readme: String,
}

fn fixture_text(
    snapshot: &str,
    revision: &str,
    edited_columns: &str,
    land_after: &str,
) -> FixtureText {
    let snapshot = format!("{snapshot}\n");
    let digest = format!("{}\n", sha256_hex(snapshot.as_bytes()));
    let land_after = format!("{land_after}\n");
    let land_digest = format!("{}\n", sha256_hex(land_after.as_bytes()));
    FixtureText {
        snapshot,
        digest,
        revision: format!("{revision}\n"),
        columns: edited_columns.to_owned(),
        land_after,
        land_digest,
        readme: fixture_readme(),
    }
}

fn fixture_readme() -> String {
    "\
# Persist fixture

`snapshot.json` is the pinned `LoadObjects` and `LoadLandObjects` snapshot of one seeded linkset and the default parcel, every stored land field and each parcel's access rows included. `digest.txt` is the SHA-256 of that file, including its trailing newline. `revision.txt` is the Tranquillity pin that produced it.

`seeded.db` is that linkset as the pinned `StoreObject` wrote it. `edited-columns.txt` is `quote()` of every column of `prims`, `primshapes`, `primitems`, `land` and `landaccesslist` after the pin loads that file, sets the root name to `edited root`, and assigns every part's `PseudoCRC` to the low 32 bits of one shared UTC tick count, then stores the group and its task inventory. A REAL whose `%!.15g` text does not read back exactly is written as its shortest exact digits in `quote()`'s `d.ddde-XX` form instead of SQLite's `%!.20e` fallback, whose digits differ between x86 Linux and macOS or Windows. A Ferroan save of the same edit matches that text. That shared stamp is the `edit` comparison. A live backup samples the clock inside each part copy and leaves the live stored revision unchanged.

`land-after.json` is the pinned `LandObject.UpdateLandProperties` and `SQLiteSimulationData.StoreLandObject` record of the Q648 viewer edit: the `LandData` the first store received, the record after `SetParcelOtherCleanTime`'s second store, and whether the edit stored. The edit renames the parcel, sets its description, moves the pass hours to 1.5 and toggles the SoundLocal bit; the clean time is 4242. The record's `access` lists are the four-entry list the leg hands both stores — a duplicate pair plus two distinct entries, in injection order — before the pin's first-occurrence dedup writes three rows; the direction-A column dump and snapshot comparisons check that Ferroan's store wrote the same three rows from the same list. `land-digest.txt` is the SHA-256 of that file, including its trailing newline.

The linkset is a parent and a child. The child's task inventory holds a notecard named `child-note`. The parcel is the 256 m whole-region parcel: 512 bytes of `0xFF`, area 65536, local id 1, and no access row. A removed group is absent from a second snapshot and the parcel remains. That second snapshot is checked by `cargo xtask persist verify` and is not stored here.

`cargo test -p xtask --bin xtask the_persist_fixture_matches_the_pin` checks both digests. `cargo xtask persist verify` compares these files with a fresh pinned run and does not replace them. `cargo xtask persist generate` writes them. The build uses `.scratch/oracle-sources` and `.scratch/persist-oracle/artifacts`.
"
    .to_owned()
}

fn write_fixture(
    root: &Path,
    snapshot: &str,
    revision: &str,
    seeded: &Path,
    edited_columns: &str,
    land_after: &str,
) -> Result<(), String> {
    let dir = root.join("fixtures/persist");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let text = fixture_text(snapshot, revision, edited_columns, land_after);
    fs::write(dir.join("snapshot.json"), &text.snapshot).map_err(|error| error.to_string())?;
    fs::write(dir.join("digest.txt"), &text.digest).map_err(|error| error.to_string())?;
    fs::write(dir.join("revision.txt"), &text.revision).map_err(|error| error.to_string())?;
    fs::copy(seeded, dir.join("seeded.db")).map_err(|error| error.to_string())?;
    fs::write(dir.join("edited-columns.txt"), &text.columns).map_err(|error| error.to_string())?;
    fs::write(dir.join("land-after.json"), &text.land_after).map_err(|error| error.to_string())?;
    fs::write(dir.join("land-digest.txt"), &text.land_digest).map_err(|error| error.to_string())?;
    fs::write(dir.join("README.md"), &text.readme).map_err(|error| error.to_string())?;
    Ok(())
}

fn check_fixture(
    root: &Path,
    snapshot: &str,
    revision: &str,
    seeded: &Path,
    edited_columns: &str,
    land_after: &str,
) -> Result<(), String> {
    let dir = root.join("fixtures/persist");
    let text = fixture_text(snapshot, revision, edited_columns, land_after);
    let seeded_bytes = fs::read(seeded).map_err(|error| error.to_string())?;
    compare_named(&dir, "snapshot.json", text.snapshot.as_bytes())?;
    compare_named(&dir, "digest.txt", text.digest.as_bytes())?;
    compare_named(&dir, "revision.txt", text.revision.as_bytes())?;
    compare_named(&dir, "seeded.db", &seeded_bytes)?;
    compare_named(&dir, "edited-columns.txt", text.columns.as_bytes())?;
    compare_named(&dir, "land-after.json", text.land_after.as_bytes())?;
    compare_named(&dir, "land-digest.txt", text.land_digest.as_bytes())?;
    compare_named(&dir, "README.md", text.readme.as_bytes())?;
    Ok(())
}

fn compare_named(dir: &Path, name: &str, expected: &[u8]) -> Result<(), String> {
    let path = dir.join(name);
    let found = fs::read(&path).map_err(|error| format!("{name}: {error}"))?;
    if found == expected {
        return Ok(());
    }
    Err(format!(
        "{name} differs from the fresh pinned result ({} bytes and {} bytes)",
        expected.len(),
        found.len()
    ))
}

fn differ(label: &str, left: &str, right: &str, dir: &Path) -> String {
    let left_path = dir.join("left.json");
    let right_path = dir.join("right.json");
    let _ = fs::write(&left_path, left);
    let _ = fs::write(&right_path, right);
    format!(
        "{label}: snapshots differ ({} bytes and {} bytes). Compared files are under .scratch/persist-swap",
        left.len(),
        right.len()
    )
}

fn oracle(
    root: &Path,
    reference: &Path,
    artifacts: &Path,
    project: &Path,
    action: &str,
    database: &Path,
    extra: &[String],
) -> Result<String, String> {
    let mut args = vec![action.to_owned(), database.display().to_string()];
    args.extend(extra.iter().cloned());
    let output = dotnet(root, reference, artifacts, project, "run", true, &args)?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(after_failure(
            reference,
            &format!("oracle {action} failed: {}", tail(stderr.trim())),
        ));
    }
    restore_clone(reference)?;
    if action == "schema" || action == "edit" {
        return Ok(String::new());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let snapshot = stdout.trim();
    if snapshot.is_empty() || snapshot.lines().count() != 1 {
        return Err(format!("oracle {action} did not print one snapshot line"));
    }
    Ok(snapshot.to_owned())
}

fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    text
}

fn tail(text: &str) -> &str {
    const LIMIT: usize = 4_000;
    if text.len() <= LIMIT {
        return text;
    }
    let start = text.len() - LIMIT;
    let aligned = text
        .char_indices()
        .map(|(index, _)| index)
        .find(|index| *index >= start)
        .unwrap_or(text.len());
    &text[aligned..]
}

fn after_failure(reference: &Path, message: &str) -> String {
    match restore_clone(reference) {
        Ok(()) => message.to_owned(),
        Err(error) => format!("{message}; {error}"),
    }
}

fn scrub_scratch_clone(root: &Path) {
    let checkout = root.join(".scratch/oracle-sources/OpenSim-Tranquillity");
    if !checkout.join(".git").is_dir() {
        return;
    }
    let _ = git(&checkout, &["checkout", "--", "."]);
    let _ = git(&checkout, &["clean", "-fd"]);
}

fn restore_clone(reference: &Path) -> Result<(), String> {
    let checkout = reference.join("OpenSim-Tranquillity");
    if !checkout.join(".git").is_dir() {
        return Ok(());
    }
    let status = git(&checkout, &["status", "--porcelain"])?;
    if status.is_empty() {
        return Ok(());
    }
    eprintln!("persist: restoring scratch clone edits:\n{status}");
    git(&checkout, &["checkout", "--", "."])?;
    git(&checkout, &["clean", "-fd"])?;
    let status = git(&checkout, &["status", "--porcelain"])?;
    if status.is_empty() {
        Ok(())
    } else {
        Err(format!("oracle clone stayed dirty:\n{status}"))
    }
}

fn git(directory: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn build_properties() -> [&'static str; 5] {
    [
        "-p:UseArtifactsOutput=true",
        "-p:GeneratePackageOnBuild=false",
        "-p:ContinuousIntegrationBuild=true",
        "-p:UseSharedCompilation=false",
        crate::dotnet_ci::CLOUD_BUILD_VERSION_VARS_OFF,
    ]
}

fn dotnet(
    root: &Path,
    reference: &Path,
    artifacts: &Path,
    project: &Path,
    action: &str,
    no_build: bool,
    program_args: &[String],
) -> Result<std::process::Output, String> {
    let mut command = crate::dotnet_ci::command("dotnet");
    command.current_dir(root).arg(action);
    if action == "run" {
        command.arg("--project").arg(project);
    } else {
        command.arg(project);
    }
    command
        .arg("-c")
        .arg("Release")
        .arg("--verbosity")
        .arg("minimal")
        .arg(format!("-p:FerroanRef={}", reference.display()))
        .args(build_properties())
        .arg(format!("-p:ArtifactsPath={}", artifacts.display()));
    if no_build {
        command.arg("--no-build");
    }
    if !program_args.is_empty() {
        command.arg("--");
        command.args(program_args);
    }
    let shown = project.strip_prefix(root).unwrap_or(project);
    if program_args.is_empty() {
        println!("$ dotnet {action} -c Release {}", shown.display());
    } else {
        let action_name = program_args.first().map(String::as_str).unwrap_or("");
        println!(
            "$ dotnet {action} -c Release {} -- {action_name} <database>",
            shown.display()
        );
    }
    command
        .output()
        .map_err(|error| format!("could not run dotnet: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persist_fixture_matches_the_pin() {
        let root = crate::repo_root();
        let dir = root.join("fixtures/persist");
        let snapshot = fs::read(dir.join("snapshot.json")).expect("persist snapshot");
        let digest = fs::read_to_string(dir.join("digest.txt")).expect("persist digest");
        assert_eq!(sha256_hex(&snapshot), digest.trim());
        let revision = fs::read_to_string(dir.join("revision.txt")).expect("persist revision");
        assert_eq!(revision.trim(), PIN);
        let value: serde_json::Value = serde_json::from_slice(&snapshot).expect("persist json");
        assert_eq!(value["objects"].as_array().map(Vec::len), Some(1));
        assert_eq!(value["land"].as_array().map(Vec::len), Some(1));
        assert_eq!(value["access"].as_i64(), Some(0));
        let parts = value["objects"][0]["parts"].as_array().expect("parts");
        assert_eq!(parts.len(), 2);
        let found = parts.iter().any(|part| {
            part["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["name"] == "child-note"))
        });
        assert!(found);
        // The Q648 record: the edit stored, the first store's flags are the
        // seeded flags with SoundLocal toggled, and the second store carries
        // the clean time.
        let land = fs::read(dir.join("land-after.json")).expect("persist land record");
        let land_digest =
            fs::read_to_string(dir.join("land-digest.txt")).expect("persist land digest");
        assert_eq!(sha256_hex(&land), land_digest.trim());
        let record: serde_json::Value = serde_json::from_slice(&land).expect("persist land json");
        assert_eq!(record["updated"].as_bool(), Some(true));
        assert_eq!(record["stored"]["name"].as_str(), Some(EDIT_NAME));
        assert_eq!(record["stored"]["description"].as_str(), Some(EDIT_DESC));
        assert_eq!(record["stored"]["otherCleanTime"].as_i64(), Some(0));
        // The pin's literal, not Ferroan's constant: OpenMetaverse 1.2.9's
        // `ParcelFlags.SoundLocal` — the package the pin references, read by
        // probe — is 32768, and the edit JSON toggles Ferroan's port of that
        // bit. If the port ever diverges from the pin, the JSON toggles the
        // wrong bit and the pin stores that wrong toggle, while this
        // assertion — the seeded flags XOR the pin's literal — goes red.
        assert_eq!(
            record["stored"]["flags"].as_u64(),
            Some(value["land"][0]["flags"].as_u64().expect("seeded flags") ^ 32768),
            "the stored flags are the seeded flags with the pin's SoundLocal bit toggled"
        );
        assert_eq!(
            record["cleanStored"]["otherCleanTime"].as_i64(),
            Some(i64::from(CLEAN_SECONDS))
        );
        // The access lists the record carries are the leg's injection: the
        // list handed to the store before its dedup, in injection order — a
        // duplicate pair plus two distinct entries. What the pin's store
        // wrote from it (three rows, first occurrence) is what the direction
        // A column dump and snapshot comparisons check against Ferroan's.
        let access = record["stored"]["access"]
            .as_array()
            .expect("the record carries the injected access list");
        assert_eq!(access.len(), 4);
        for (index, (agent, flags)) in [
            (ACCESS_ONE, 1u64),
            (ACCESS_TWO, 8),
            (ACCESS_ONE, 1),
            (ACCESS_ONE, 8),
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(
                access[index]["agentId"].as_str(),
                Some(*agent),
                "access row {index} is the injected agent"
            );
            assert_eq!(access[index]["flags"].as_u64(), Some(*flags));
            assert_eq!(access[index]["expires"].as_i64(), Some(0));
        }
        assert_eq!(
            record["cleanStored"]["access"].as_array().map(Vec::len),
            Some(4),
            "the clean-time store received the same list"
        );
    }

    #[test]
    fn a_changed_column_dump_fails_without_replacing_it() {
        let dir = ferroan_testkit::TempDir::new("ferroan-persist-compare");
        let path = dir.path().join("edited-columns.txt");
        fs::write(&path, b"expected\n").unwrap();
        assert!(compare_named(dir.path(), "edited-columns.txt", b"expected\n").is_ok());
        fs::write(&path, b"corrupt\n").unwrap();
        let error = compare_named(dir.path(), "edited-columns.txt", b"expected\n").unwrap_err();
        assert!(error.contains("edited-columns"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), b"corrupt\n");
    }
}
