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

use ferroan_services::regions::{NullRegionData, RegionData, RegionFlag, RegionStore};
use uuid::Uuid;

/// The figure [docs/LIMITS.md](../../../docs/LIMITS.md) publishes for
/// `regions.null-regions`, written out because the constant that fills it is not
/// public, so raising the provider's ceiling fails this test. It is the stricter
/// of the two bounds on a flag list — `regions.results` stands above it — so a
/// flag list answers every flagged region the provider holds and reports no cut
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

/// How many times one limit id has dropped a bound, read off the counter the
/// readout keeps. The readout is process-global, so the assertion compares the
/// count before and after the call rather than reading for zero: a neighbour's
/// hit must not pass this test, and a `drop_bound` this test depends on must
/// fail it when the call is removed.
fn drops(id: &str) -> u64 {
    let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"drop\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&needle))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// A flag list counts the rows it answers, not the rows it visits, and the
/// provider's own ceiling is below the results ceiling, so the list is whole.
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
}
