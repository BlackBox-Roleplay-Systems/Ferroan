// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The three bot persistence caps each leave a readout of their own limit id.
//!
//! A separate test binary, and one test inside it, both on purpose, for the
//! reason `crates/ferroan-http/tests/built_query_readout.rs` gives: `ferroan_diag`'s
//! counters are process global and cargo runs the tests of one binary in parallel
//! threads. `src/bot_persistence.rs`'s own test module holds seven tests that drive
//! a cap to its limit — the parcel, owner and region boundary pairs, the order
//! case, the zero-and-negative case, the cap-slot release and the fixture
//! comparison — so a delta measured inside that module counts their hits as
//! well. That is not theoretical: the first parallel run of this measurement
//! read two readouts for its one refusal and failed.
//!
//! One test measuring all three caps in sequence gives each delta exactly one.
//! The three ids are raised in exactly one place, `capacity`'s refusal loop, so
//! no other test in this binary — and no other module — can raise them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scene::AvatarLook;
use ferroan_scene::bot_persistence::{
    AppearanceCell, BotPersistError, BotPersistenceConfig, BotPersistenceStore,
    DEFAULT_DATABASE_FILE, PersistentBotWrite,
};
use ferroan_scene::outfit::{Outfit, wearable_layers};
use ferroan_services::avatar::DEFAULT_ITEMS;
use glam::{Quat, Vec3};
use uuid::Uuid;

/// The refusal readouts of one limit id, counted from the diag metrics.
///
/// `ferroan_diag::refuse` increments the counter even when its log line is
/// suppressed by the rate limit, so the delta across one call is exact and a cap
/// that refuses without reporting reads as zero.
fn refuse_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// The appearance a write carries: the pin's six default wearable slots and
/// nothing else. `set_persistent` packs it with `crate::appearance_data::pack`
/// and charges `region.bot-appearance-bytes` over what the codec wrote, so the
/// look stays far under 1 MiB and this binary keeps measuring the three caps and
/// not the appearance bound (Q899 FIX 4).
fn appearance() -> AppearanceCell {
    AppearanceCell::new(AvatarLook {
        first_name: "Bot".to_owned(),
        last_name: "Resident".to_owned(),
        title: String::new(),
        visual_params: Vec::new(),
        texture: Vec::new(),
        height: 1.9,
        hover: 0.0,
        outfit: Outfit {
            wearables: wearable_layers(
                &DEFAULT_ITEMS
                    .iter()
                    .map(|item| vec![*item])
                    .collect::<Vec<_>>(),
            ),
            attachments: Vec::new(),
        },
    })
}

/// A write with fixed values, so each walk changes the owner and the parcel and
/// nothing else. The appearance is small, the names are short and there are no
/// tags, so none of this crate's own three bounds is anywhere near firing.
fn write(bot: Uuid, owner: Uuid, parcel: Uuid) -> PersistentBotWrite {
    PersistentBotWrite {
        bot_id: bot,
        owner_id: owner,
        creator_script: id(0xC0),
        creator_object: id(0xB0),
        parcel_id: parcel,
        first_name: "Bot".to_owned(),
        last_name: "Resident".to_owned(),
        position: Vec3::new(128.0, 256.0, 300.0),
        rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 1.0),
        appearance: Some(appearance()),
        tags: Vec::new(),
        ttl_seconds: 0,
    }
}

/// An enabled configuration at the pin's defaults: the caps 10, 15 and 50, which
/// are what `docs/LIMITS.md`'s three rows describe.
fn enabled() -> BotPersistenceConfig {
    BotPersistenceConfig {
        enabled: true,
        database_file: Some(DEFAULT_DATABASE_FILE.to_owned()),
        ..BotPersistenceConfig::disabled()
    }
}

/// Drive one cap to its limit and hold its refusal, its code and its readout.
///
/// `which` picks the cap, and every column the cap does not police gets a
/// distinct value, so the cap under test is the one that refuses: the parcel cap
/// with distinct owners on one parcel, the owner cap with distinct parcels on one
/// owner, the region cap with both distinct.
async fn assert_cap_refusal(
    store: &BotPersistenceStore,
    which: &str,
    limit_id: &str,
    limit: i32,
    expected: BotPersistError,
) {
    let before = refuse_hits(limit_id);
    let mut code = BotPersistError::Ok;
    for index in 0..=limit {
        let (owner, parcel) = match which {
            "parcel" => (id(0x20_0000 + index as u128), id(0x30_0000)),
            "owner" => (id(0x20_0000), id(0x30_0000 + index as u128)),
            _ => (id(0x20_0000 + index as u128), id(0x30_0000 + index as u128)),
        };
        code = store
            .set_persistent(&write(id(0x10_0000 + index as u128), owner, parcel))
            .await;
        if code != BotPersistError::Ok {
            break;
        }
    }
    assert_eq!(
        code, expected,
        "the {which} cap did not refuse at its limit of {limit}"
    );
    let reported = refuse_hits(limit_id).saturating_sub(before);
    assert_eq!(
        reported, 1,
        "the {which} cap's refusal left {reported} readouts of {limit_id}, not one"
    );
}

/// All three caps, one readout each, measured in sequence.
///
/// One test and not three: the counters are process global, so three tests here
/// running in parallel would each see the other's hit and no delta would be
/// exactly one. In sequence each refusal is measured on its own.
#[tokio::test]
async fn the_three_cap_refusals_each_leave_one_readout() {
    let dir = ferroan_testkit::TempDir::new("ferroan-bot-persistence-cap-readout");
    // Three stores over one folder, each with its own region id, so each gets
    // its own file and no walk sees another's rows.
    let config = enabled();
    let walks: [(&str, &str, i32, BotPersistError, u128); 3] = [
        (
            "parcel",
            ferroan_diag::BOT_PERSISTENT_PER_PARCEL,
            config.max_per_parcel,
            BotPersistError::ParcelCap,
            0x632_0001,
        ),
        (
            "owner",
            ferroan_diag::BOT_PERSISTENT_PER_OWNER,
            config.max_per_owner,
            BotPersistError::OwnerCap,
            0x632_0002,
        ),
        (
            "region",
            ferroan_diag::BOT_PERSISTENT_PER_REGION,
            config.max_per_region,
            BotPersistError::RegionCap,
            0x632_0003,
        ),
    ];
    for (which, limit_id, limit, expected, seed) in walks {
        let store = BotPersistenceStore::initialize(&config, dir.path(), Uuid::from_u128(seed))
            .await
            .expect("the scratch folder is writable");
        assert_cap_refusal(&store, which, limit_id, limit, expected).await;
        store.close().await;
    }
    dir.assert_removed();
}
