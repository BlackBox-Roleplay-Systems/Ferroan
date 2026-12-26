// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `llSetObjectDesc` past 127 bytes reports `object.update-field`, and the
//! handler hands the text over uncut so that the store's bound is the one that
//! cuts it.
//!
//! A separate test binary, and one test inside it, for the reason
//! `bot_persistence_cap_readout.rs` and `stored_field_truncation.rs` give:
//! `ferroan_diag`'s counters are process global and cargo runs the tests of one
//! binary in parallel threads. `src/frame/tests/identity_getters_replay.rs`
//! replays this same recording beside four other sections, in a library binary
//! whose `object.update-field` counter other tests raise concurrently —
//! `docs/found/Q416.md` 24 names `prim_update::check_size_reported`,
//! `prim_update::short_text` and the objects loader, and rejects a counter
//! delta measured in that binary for exactly this reason — so a delta read
//! there counts their hits as well. Here the caps script is the only thing
//! that runs.
//!
//! The script is the recording's own caps section,
//! `fixtures/script-oracle/identity-getters-caps.lsl`, written by
//! `tools/script-oracle/Sets/IdentityGetters.cs` at the pin
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` and re-run by
//! `cargo xtask script-oracle verify`. Eight writes, two of them past the
//! bound: `desc_ascii`'s 200 bytes and `desc_split`'s 129. `desc_empty`'s 0 and
//! the five `llSetObjectName` writes report nothing, because the name keeps its
//! own 63-UTF-16-unit cut in the LSL body (`CapPrimName`, `LSLSystemAPI.cs`
//! 1821-1825) and `ScriptFieldEdit::Name` stores what it is given — the pin's
//! `Name` getter serves the uncapped `osUTF8LargeName`
//! (`SceneObjectPart.cs` 692-698) and only the description has a stored bound
//! (`SceneObjectPart.cs` 1156-1157's `new osUTF8(value, 127)`). The delta is
//! therefore exactly two.
//!
//! What the count guards is the shape `606984d5e` took out of the handler: a
//! `CapPrimDesc` applied there as a silent byte cut leaves both stored values
//! and all eight said lines the same and the readout at zero, and the library's
//! caps section stays green on that edit, so this binary is the only place the
//! two designs differ. A handler-side cut that reports instead —
//! `cut_stored_text` — leaves the delta at two as well, the report moving to the
//! handler's own call, which is why the silent cut and not the second cut is the
//! regression named here.
//!
//! The two read-backs are compared beside the count, so a run that never wrote
//! cannot reach the assertion: 127 `d`s is what the 200-byte cut leaves, and
//! the split case reads its 126 back with the two-byte character dropped whole
//! (`CapPrimDesc` walks back over continuation bytes, 1832-1840, the pin's test
//! `PrimParamsFaceAndValidationTests.cs` 225-236).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use ferroan_scene::notecard::ASSET_TYPE_LSL_TEXT;
use ferroan_scene::{
    EngineLayout, HostSay, INV_TYPE_LSL, ObjectGroup, RegionScriptItem, RegionScriptOutcome,
    RegionSink, TerrainFrame, blank_item, blank_part,
};
use uuid::Uuid;

/// The part this binary runs the caps script in, the rezzed item it runs from,
/// and the owner. The part's and the item's ids are past the six
/// `tools/script-oracle/Sets/IdentityGetters.cs` pins the library replay's
/// fixture carries, so the two binaries share no scene state; the owner is the
/// one every harness shares (`Program.cs`'s `Owner`), the key the frame
/// resolves the calling part through. No case in the caps section reads a key,
/// so nothing here addresses the two ids by name.
const CAPS_PART: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0007;
const CAPS_ITEM: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0007;
const CAPS_OWNER: u128 = 0x0000_0000_0000_0000_0000_0000_0000_2222;

/// The recording's caps section, the same bytes the library replay runs.
const CAPS_SCRIPT: &str = include_str!("../../../fixtures/script-oracle/identity-getters-caps.lsl");

/// The `object.update-field` truncate hits, counted from the diag metrics.
///
/// `ferroan_diag::metrics` renders every counter the process has raised, so the
/// prefix is the whole series name and a bound that never fired reads as 0
/// rather than as a missing line.
fn truncate_hits() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"object.update-field\",action=\"truncate\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// One solo prim carrying the caps script's item. No case in this section reads
/// a link number, so `link_num` carries no witness here; 1 is the state the pin's
/// `LinksetNameNumberBreakTests.cs` 71-77 leaves a delinked root in.
fn caps_frame() -> TerrainFrame {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(CAPS_PART);
    part.link_num = 1;
    part.name = "IdentityCaps".to_owned();
    part.description = "Description before the run".to_owned();
    part.owner_id = Uuid::from_u128(CAPS_OWNER);
    part.creator_id = Uuid::from_u128(CAPS_OWNER).to_string();
    let mut item = blank_item(0);
    item.item_id = Uuid::from_u128(CAPS_ITEM);
    // The type `llGetScriptName`'s inventory search reads: LSLText, 10.
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = ASSET_TYPE_LSL_TEXT;
    item.name = "script1".to_owned();
    item.owner_id = part.owner_id;
    part.items.push(item);
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .unwrap()
}

/// One said line's text, or the run's own length when the run said fewer.
fn said(says: &[HostSay], index: usize) -> String {
    let say = says
        .get(index)
        .unwrap_or_else(|| panic!("the caps script said {} lines", says.len()));
    assert_eq!(
        say.channel, 0,
        "the caps line {index} did not say on channel 0"
    );
    String::from_utf8_lossy(&say.message).into_owned()
}

#[test]
fn an_object_desc_past_the_cap_reports_the_update_field_bound() {
    let frame = caps_frame();
    let sink: RegionSink = Box::new(|_note| {});
    let before = truncate_hits();
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(CAPS_ITEM),
                part_id: Uuid::from_u128(CAPS_PART),
                asset_id: Uuid::nil(),
            },
            CAPS_SCRIPT.as_bytes(),
            true,
            sink,
            EngineLayout::from_region("InWorldz.Phlox", true, true),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let RegionScriptOutcome::Started { says, finished, .. } = outcome else {
        panic!("the caps script did not start: {outcome:?}");
    };
    assert!(finished, "the caps script did not finish");

    // The run wrote, and the two past-cap writes read their cut back.
    assert_eq!(says.len(), 8, "the caps section records eight said lines");
    assert_eq!(
        said(&says, 3),
        format!("desc_ascii {}", "d".repeat(127)),
        "the 200-byte write did not read back the 127-byte cut"
    );
    assert_eq!(
        said(&says, 4),
        format!("desc_split {}", "d".repeat(126)),
        "the split character was not dropped whole"
    );

    let after = truncate_hits();
    assert_eq!(
        after.saturating_sub(before),
        2,
        "the two past-cap description writes raised {} {id} hits, and the pin's \
         200-byte and 129-byte writes each report one through the store's bound \
         ({id} is docs/limits/object.update-field.md)",
        after.saturating_sub(before),
        id = "object.update-field",
    );
}
