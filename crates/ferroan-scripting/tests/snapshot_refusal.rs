// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The state document's two log reports are proved here: a snapshot that carries stack
//! frames is refused, and a foreign migration version warns — each names its item in the
//! log (Q279).
//!
//! The fixture comparison binary (`snapshot_wrapper_oracle.rs`) refuses the pin's real
//! frames capture too, so a ring assertion inside it cannot prove this call reported: the
//! diagnostic ring is process-wide and keeps a route's first line per minute
//! (`ferroan_diag`'s `take_log`), and a sibling's line under the same route would satisfy
//! it. This is its own test binary, so the ring's one `script.snapshot-frames` line is this
//! call's, and the unique item id names it — the pattern `yengine_report.rs` sets for the
//! routing port's refusal. The binary's second proof, the version-mismatch warning, reports
//! through `push_log`, which appends to the ring ungated, and its own unique item id keeps
//! the two proofs from satisfying each other.
//!
//! The document here is the port's own minimal one: the required wrapper children and a
//! blob whose frame loop finds a name that is neither the empty terminator nor the pending
//! new-state-code marker. The blob's bytes are the handler stream's leading shape — the
//! version byte and the lead byte 16 `MigrateOutEventHandler` writes
//! (`XMRInstCapture.cs` 225-232), then the null ehArgs, the doGblInit flag, the state and
//! event codes and the eleven null array slots `MigrateOut` writes before its frame loop
//! (`XMRInstAbstract.cs` 1491-1500) — so what this test proves is the refusal and its
//! report, on a blob whose frame the port reads by name and stops at without reading
//! callNo or the rest of the chain, the name read the way `MigrateIn`'s loop reads it
//! (`XMRInstAbstract.cs` 1833).

use base64::Engine as _;
use uuid::Uuid;

use ferroan_scripting::{LoadFailure, SNAPSHOT_FRAMES_ROUTE, load_snapshot};

/// The item id no other test in this binary can emit: free of every id the recording set
/// pins (`RestoredQueue.cs` and `Snapshot.cs` between them hold the …5555 through …d4d4
/// stems and the …1111 through …9d9d ones) and of every id another test binary uses.
const ITEM: &str = "00000000-0000-0000-0000-000000002799";

/// The warning proof's item id: unique in this binary beside ITEM, and free of every id the
/// recording sets and the other test binaries use.
const WARNING_ITEM: &str = "00000000-0000-0000-0000-000000002798";

/// The minimal `.state` document around a blob whose frame loop finds `touch_start`.
fn frames_document() -> String {
    // The handler stream's leading shape: version 12, the lead byte 16, a null ehArgs,
    // doGblInit, state code 3, event code -1 and the eleven null array slots.
    let mut blob = vec![12u8, 16, 0, 1, 3, 0, 0, 0, 255, 255, 255, 255];
    blob.extend(std::iter::repeat_n(0u8, 11));
    // One frame whose name is neither the terminator nor the marker: refused, unread past
    // the name, the way the port stops at the first frame.
    blob.push(b"touch_start".len() as u8);
    blob.extend_from_slice(b"touch_start");
    let snapshot = base64::engine::general_purpose::STANDARD.encode(blob);
    format!(
        r#"<ScriptState Engine="YEngine" Asset="asset-2799" SourceHash="hash-2799" StateSchemaVersion="1" MigrationVersion="12" GlobalsSignature="sig-2799" ApiFingerprint="fp-2799"><Snapshot>{snapshot}</Snapshot><Running>True</Running><DoGblInit>False</DoGblInit><Permissions granter="00000000-0000-0000-0000-000000000009" mask="7"/><Plugins/></ScriptState>"#
    )
}

#[test]
fn the_frame_refusal_names_the_item_in_the_log() {
    let item: Uuid = ITEM.parse().expect("an item that is not a UUID");
    let document = frames_document();

    let before = ferroan_diag::render();
    assert!(
        !before.contains(ITEM),
        "the ring already carries this item's line, so this test would prove nothing"
    );

    let failure = load_snapshot(item, document.as_bytes())
        .expect_err("a snapshot carrying stack frames must be refused");
    let LoadFailure::Frames(refusal) = failure else {
        panic!("the load answered {failure:?}, not the frame refusal");
    };
    assert_eq!(refusal.item, item, "the refusal names a different item");
    assert_eq!(refusal.route, SNAPSHOT_FRAMES_ROUTE);
    assert!(
        refusal.message.contains(ITEM),
        "the refusal's message does not name the item: {}",
        refusal.message
    );

    // The call reported: the ring gained its line, exactly once, under the route. Without
    // the `log_boundary` call in `refuse_frames` the count stays 0 and this test fails.
    let after = ferroan_diag::render();
    assert_eq!(after.matches(ITEM).count(), 1);
    let line = after
        .lines()
        .find(|line| line.contains(ITEM))
        .expect("the refusal is in the diagnostic ring");
    assert!(line.contains(SNAPSHOT_FRAMES_ROUTE), "{line}");
}

/// The minimal `.state` document around a version-13 blob: no frame, so the decode answers
/// and the load warns under the item and reads on, best-effort.
fn foreign_version_document() -> String {
    // The handler stream's leading shape at version 13: the lead byte 16, a null ehArgs,
    // doGblInit, state code 3, event code -1, the eleven null array slots and the
    // empty-string terminator that ends the text loop.
    let mut blob = vec![13u8, 16, 0, 1, 3, 0, 0, 0, 255, 255, 255, 255];
    blob.extend(std::iter::repeat_n(0u8, 11));
    blob.push(0);
    let snapshot = base64::engine::general_purpose::STANDARD.encode(blob);
    format!(
        r#"<ScriptState Engine="YEngine" Asset="asset-2798" SourceHash="hash-2798" StateSchemaVersion="1" MigrationVersion="12" GlobalsSignature="sig-2798" ApiFingerprint="fp-2798"><Snapshot>{snapshot}</Snapshot><Running>True</Running><DoGblInit>False</DoGblInit><Permissions granter="00000000-0000-0000-0000-000000000009" mask="7"/><Plugins/></ScriptState>"#
    )
}

#[test]
fn the_version_mismatch_warning_names_the_item_in_the_log() {
    let item: Uuid = WARNING_ITEM.parse().expect("an item that is not a UUID");
    let document = foreign_version_document();

    let before = ferroan_diag::render();
    assert!(
        !before.contains(WARNING_ITEM),
        "the ring already carries this item's line, so this test would prove nothing"
    );

    let loaded = load_snapshot(item, document.as_bytes())
        .expect("a foreign migration version warns and reads on");
    assert_eq!(loaded.handler.migration_version, 13);

    // The call reported: the ring gained its line, exactly once, naming the item and both
    // versions. Without the `push_log` in `load_snapshot` the count stays 0 and this test
    // fails — the lib test that reads on proves the restore, not the report.
    let after = ferroan_diag::render();
    assert_eq!(after.matches(WARNING_ITEM).count(), 1);
    let line = after
        .lines()
        .find(|line| line.contains(WARNING_ITEM))
        .expect("the warning is in the diagnostic ring");
    assert!(line.contains("migration version mismatch"), "{line}");
    assert!(line.contains("incoming=13"), "{line}");
    assert!(line.contains("current=12"), "{line}");
}
