// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The flag lists of the Null provider's process instance, and the two bounds
//! that stand on them.
//!
//! A separate binary on purpose, for the reason [regions_null.rs](regions_null.rs)
//! gives: a flag list reads the process-wide `Instance`, so the test that fills
//! one cannot share a process with the test that replays the recording.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ferroan_services::regions::{
    NullRegionData, RegionData, RegionFlag, RegionStore, RegionStoreError,
};
use uuid::Uuid;

/// The figure [docs/LIMITS.md](../../../docs/LIMITS.md) publishes for
/// `regions.null-regions`, written out because the constant that fills it is not
/// public. The test below fills the provider to exactly this many rows and then
/// has one more refused under that id, so the figure pins the ceiling in both
/// directions: lowering it makes the fills fail and raising it makes the refusal
/// fail. It is the stricter of the two bounds on a flag list — `regions.results`
/// stands above it, which `regions/mod.rs` proves at compile time — so a flag
/// list answers every flagged region the provider holds and reports no cut
/// (Q823). The cut itself is witnessed on the two SQL providers, at
/// `mysql_regions_lookup_bound_answers_what_it_read` and
/// `postgres_regions_lookup_bound_answers_what_it_read`.
const HELD: usize = 4096;

/// `flags` is the cell the lists read. Every row sits in the same place, so only
/// the bit separates the matches from the rest.
fn row(index: u128, flags: &str) -> Arc<RegionData> {
    let mut data = BTreeMap::new();
    data.insert("flags".to_owned(), Some(flags.to_owned()));
    Arc::new(RegionData::new(
        Uuid::from_u128(index),
        Uuid::nil(),
        format!("Bulk {index}"),
        4200,
        4200,
        256,
        256,
        data,
    ))
}

/// How many times one limit id has reported under one action, read off the
/// counter the readout keeps, and `None` when the readout carries no such
/// line. The readout is process-global, so the assertion compares the count
/// before and after the call rather than reading for zero; `None` is not zero,
/// and the test's own refusal witnesses that the readout carries lines at all
/// before the no-cut comparison reads it. The library copy carries the full
/// rationale, in `regions/mod.rs`.
fn hits(id: &str, action: &str) -> Option<u64> {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle))
        .and_then(|count| count.trim().parse().ok())
}

/// How many times one limit id has dropped a bound, or `None` when the readout
/// carries no such line. See [`hits`].
fn drops(id: &str) -> Option<u64> {
    hits(id, "drop")
}

/// A flag list counts the rows it answers, not the rows it visits, and the
/// provider's own ceiling is below the results ceiling, so the list is whole;
/// the row past that ceiling is refused under the ceiling's own id and figure,
/// and that refusal's report is the witness that the readout the no-cut
/// comparison reads carries lines at all.
#[tokio::test]
async fn the_flag_lists_count_matches_not_rows_visited() {
    let store = NullRegionData::shared();
    let held = HELD - 2;
    for index in 0..held as u128 {
        assert!(store.store(row(index, "4")).await.unwrap());
    }
    // Two rows the flag refuses, stored after the matches.
    for index in held as u128..HELD as u128 {
        assert!(store.store(row(index, "0")).await.unwrap());
    }

    let before = drops("regions.results");
    let found = store
        .get_flagged(RegionFlag::RegionOnline, Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        found.len(),
        held,
        "the rows the flag refuses are not visited as results"
    );
    assert_eq!(
        drops("regions.results"),
        before,
        "the provider's ceiling is the stricter of the two, so no flag list is cut"
    );

    // The ceiling in the other direction. The fills above left the instance
    // exactly full, so one more distinct id is refused under the null bound and
    // reports that bound's own figure: `maximum` is the constant itself, so a
    // raised `regions.null-regions` cannot leave this file's figure untested.
    match store.store(row(HELD as u128, "0")).await {
        Err(RegionStoreError::Limit(limit)) => {
            assert_eq!(limit.id, "regions.null-regions");
            assert_eq!(limit.maximum, HELD);
            assert_eq!(limit.observed, HELD + 1);
        }
        Ok(stored) => {
            panic!("the provider's ceiling did not refuse the row past it, stored={stored}")
        }
        Err(other) => {
            panic!("the row past the ceiling was refused under another bound, got {other:?}")
        }
    }

    // The refusal above is this binary's only report, and the no-cut comparison
    // above can pass with `None` at both ends: this asserts the readout really
    // carries the refused row's line, so a readout whose line shape has drifted
    // fails here instead of passing both comparisons vacuously.
    assert_eq!(
        hits("regions.null-regions", "refuse"),
        Some(1),
        "the refused row is reported once under its own id"
    );
}
