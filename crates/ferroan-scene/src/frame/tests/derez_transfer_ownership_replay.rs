// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q451's (P4.G6.5) derez and transfer-ownership recording against the pin:
//! `fixtures/script-oracle/derez-transfer-ownership.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame and script thread.
//!
//! # What the recording holds
//!
//! Seventeen blocks in four sections, each its own harness at the pin so no
//! block's object, mask or presence reaches the next:
//!
//! * `own` — the script derez's **its own object**, by both forms. The void
//!   form has no rezzer test and no self test (`LSLSystemAPI.cs` 6576-6587):
//!   the calling object leaves the scene under the call, the script's second
//!   marker still says, and the block's `state (no interpreter)` line is the
//!   witness that the session ended with the object. The two-argument form
//!   tests the target's rezzer (21630): the scripted prim enters with the
//!   rezzer its constructor gave it — the script owner's uuid — which is
//!   neither its own part uuid nor its group's, so the same target the void
//!   form deletes is refused here (0, the box here).
//! * `owner` — another object the script's owner owns. The void form takes
//!   the owner's box; the two-argument form walks the three wiki flags over
//!   boxes the host part rezzed: DIE deletes and answers 1, MAKE_TEMP marks
//!   the box temporary and answers 1 (the block's `temp` line reads the
//!   bit), and TO_INVENTORY is refused without a viewer session (0, the
//!   pin's `LogDebug` is a server-side line no channel carries).
//! * `stranger` — an object the script's owner does **not** own. The stranger's
//!   box carries the host's uuid as its rezzer in both blocks, so the
//!   two-argument form's refusal (0) is the owner test at 21629 and not the
//!   rezzer test behind it; the void form answers nothing and the script
//!   lives.
//! * `transfer` — the nine transfer blocks. Flags 0 hands the calling object
//!   to the present wearer the way the scene sells an object "Original"
//!   (10633 over `GiveToTempWearer` 3977-4010): the owner moves, and the
//!   block's `changed(integer)` handler says the `Changed.OWNER` post
//!   (3999) after the case line. TAKE over a present agent copies to the
//!   agent's inventory and removes the object (10650) — and because the
//!   removed object is the caller's own, the call never returns: the block
//!   records **no say at all**, its state `(no interpreter)`, and that
//!   silence is the block's witness. COPY over the same present agent rides
//!   the same `CopyToInventory` with `DeRezAction.TakeCopy` (10642) and no
//!   removal behind it, 10650's `if (take)` being the whole difference
//!   between the two legs: `copy` answers the pin's 0, and the object is
//!   still in the region under its own owner, which the block's
//!   `box own-box here` and `owner own` lines are the witness of. That 0 is
//!   also the copy landing's own witness, 10645-10648 being the pin's only
//!   other answer for a copy that did not land and that one returning -6; no
//!   kind of this vocabulary holds an inventory item, so the landing has no
//!   line of its own. The two permission gates refuse with -6 (the transfer
//!   bit cleared from both masks for `noperms`, the copy bit for `nocopy` —
//!   the two bits are tested apart, each block keeping the other, and `copy`
//!   keeping both). The three argument tests refuse with -1 before anything
//!   moves: non-empty options, a flag outside TAKE|COPY, and the two flags
//!   together. The one-argument form has no presence test, so it answers 1
//!   and moves the owner for an absent agent exactly as it does for a
//!   present one (21668-21706), while the three-argument form's presence
//!   test (10626) answers -2 bare for the same absent agent.
//!
//! Every `said` line is compared byte for byte, on its own channel, in the
//! pin's order; every `box` line against the frame's own read-back (a uuid
//! the frame no longer resolves *and* a local id it no longer describes is
//! gone, as `return_objects_replay.rs` asserts); every `owner` line against
//! the host's live owner; the `temp` line against the box root's flags; the
//! `state` and `queue` lines against the recording's own discipline. The
//! seventeen LSL sources are the set's fixtures, read beside the recording,
//! and each recorded `script` line is checked against the SHA-256 of the
//! source it names, in the order the rig table runs them — so a recording of
//! a different script, or a fixture that drifted from the one a block ran,
//! fails here by name.
//!
//! # The rig
//!
//! Each block gets its own [`TerrainFrame`], seeded the way
//! `DerezTransferOwnership.cs`'s `DtoScene` seeds it: the scripted prim
//! (`DtoHostPart`) owned by the script owner with the constructor's rezzer —
//! the owner's uuid — at `DtoAtHost`, the owner's own LSL item running; the
//! section's boxes at their stride positions with the pinned rezzer (zero
//! for the box the void form takes, the host part's uuid for the boxes the
//! host "rezzed"); the transfer blocks' host entering with `SeedTarget`'s
//! masks (`DtoAllAndExport`, the named bit cleared for the two permission
//! blocks); and the seven present blocks seating `DtoTarget` as a root agent
//! at `DtoAtTarget`. The script starts through `start_region_script`, the
//! entry the production region start runs, and the three-argument form's
//! calls ride the service lane the frame installs on the script thread at
//! startup — as in production, nothing here registers a factory of its own.
//!
//! # What this replay does NOT compare, and why
//!
//! * **The queue depth.** The pin's `EventTap` counts the script's queued
//!   events at the settle; Ferroan's frame has no queue-depth readout, so
//!   the `queue 0` lines are asserted as the recording's own discipline —
//!   the pin recorded an empty queue in all fifteen non-`recordsState`
//!   blocks — the way `agent_info_replay.rs` and `return_objects_replay.rs`
//!   assert the lines their rig cannot reproduce.
//! * **`present-take`'s owner line, as a live read.** The pin writes it from
//!   the deleted group's own owner field — the C# group object survives its
//!   deletion in memory, and the rig reads it afterwards. Ferroan's read of
//!   a deleted group is nothing at all, so the block asserts the recorded
//!   text names the seeded owner and records that the live read is the one
//!   thing the block cannot witness.
//! * **The start's own `says`.** The seven lane blocks answer late: the first
//!   bounded drive stops where the lane parked the script, and the says the
//!   block records arrive on later drives. The sink the start was handed
//!   carries the first drive's says and every later drive's, so the
//!   comparison is the sink's alone — the union of both — and the start's
//!   `finished` and `ran_state_entry` flags are compared per block instead:
//!   true for the ten blocks whose scene call answers inside the drive,
//!   false for the seven the lane parks (the engine's park stops the drive by
//!   design, `executor.cpp`'s `lane_parked`).
//! * **The pin's `LogDebug` for TO_INVENTORY.** A server-side log line, not
//!   a chat say; Ferroan's counterpart is a `log::debug!` no sink carries.
//!
//! # The rules the recording cannot carry
//!
//! Six side tests sit beside the seventeen blocks, each a gate or a quirk no
//! recorded line witnesses: the one-argument form's raw-mask refusal with
//! the very agent the present blocks transfer to seated (the recording's
//! `absent-1arg` proves the form has no presence test, so a seated agent
//! refusing can only be the mask); the attachment gate on both derez forms
//! and on the three-argument form; the missing-argument refusals of all
//! three scene-call bodies; the nil key — refused by the derez forms' zero
//! tests and admitted by the one-argument form's missing one (21676); and
//! the one-argument write's last-owner quirk (21693-21694, tb453), where
//! every part's `LastOwnerID` names the destination and not the true
//! previous owner.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, RunState, SceneArgs};
use std::sync::Mutex;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const DTO_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The bound on a block's settle poll, as `damage_health_replay.rs`'s run-state
/// waits are.
const DTO_POLL: Duration = Duration::from_secs(10);

/// The bound on the frame's direct answers in the side tests, as
/// `damage_health_replay.rs`'s `DH_WAIT` is.
const DTO_WAIT: Duration = Duration::from_secs(60);

/// The extra window after a block settles, the pin's `PumpFor` analogue at
/// its 500 ms: a say that arrives after the session reads settled is a say
/// the recording does not carry, and the compare below fails on it.
const DTO_SETTLE: Duration = Duration::from_millis(500);

// The pinned keys, as `DerezTransferOwnership.cs` names them. `DtoHostPart`
// is the scripted prim the rig witnesses as `own-box` in every block.
const DTO_OWNER: u128 = 0x4510;
const DTO_OTHER: u128 = 0x4511;
const DTO_TARGET: u128 = 0x4512;
const DTO_ABSENT: u128 = 0x4513;
const DTO_HOST_PART: u128 = 0x4514;
const DTO_OWNER_BOX: u128 = 0x4520;
const DTO_REZ_BOX: u128 = 0x4521;
const DTO_TEMP_BOX: u128 = 0x4522;
const DTO_TOINV_BOX: u128 = 0x4523;
const DTO_STRANGER_BOX: u128 = 0x4524;

/// The scripted prim's LSL item — this replay's own key, over the pinned
/// ones: the recording never prints an item id.
const DTO_ITEM: u128 = 0x451_0000_0000_0000_0100;

/// The three texts the fixtures embed, tied to the keys above in
/// [`dto_recording`].
const DTO_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000004510";
const DTO_TARGET_TEXT: &str = "00000000-0000-0000-0000-000000004512";
const DTO_ABSENT_TEXT: &str = "00000000-0000-0000-0000-000000004513";

/// The rig's positions: the host at `DtoAtHost`, the target seated at
/// `DtoAtTarget`, the boxes one stride east of the host each
/// (`DtoRezSpot(stride)`).
const DTO_AT_HOST: [f32; 3] = [128.0, 128.0, 25.0];
const DTO_AT_TARGET: [f32; 3] = [120.0, 128.0, 25.0];
const DTO_AT_STRIDE_0: [f32; 3] = [132.0, 128.0, 25.0];
const DTO_AT_STRIDE_1: [f32; 3] = [136.0, 128.0, 25.0];
const DTO_AT_STRIDE_2: [f32; 3] = [140.0, 128.0, 25.0];
const DTO_AT_STRIDE_3: [f32; 3] = [144.0, 128.0, 25.0];

/// The masks `SeedTarget` writes: the full export word, and the two the
/// permission blocks clear a bit from.
const DTO_MASKS_ALL: u32 = ferroan_types::PERM_ALL_EFFECTIVE;
const DTO_MASKS_NO_TRANSFER: u32 = DTO_MASKS_ALL & !ferroan_types::PERM_TRANSFER;
const DTO_MASKS_NO_COPY: u32 = DTO_MASKS_ALL & !ferroan_types::PERM_COPY;

/// The set's seventeen sources, named by their fixture files, read beside the
/// recording.
const DTO_SRC_OWN_VOID: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-own-void.lsl");
const DTO_SRC_OWN_2ARG: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-own-2arg.lsl");
const DTO_SRC_OWNER_VOID: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-owner-void.lsl");
const DTO_SRC_OWNER_2ARG_DIE: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-owner-2arg-die.lsl"
);
const DTO_SRC_OWNER_2ARG_TEMP: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-owner-2arg-temp.lsl"
);
const DTO_SRC_OWNER_2ARG_TOINV: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-owner-2arg-toinv.lsl"
);
const DTO_SRC_STRANGER_VOID: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-stranger-void.lsl"
);
const DTO_SRC_STRANGER_2ARG: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-stranger-2arg.lsl"
);
const DTO_SRC_PRESENT_FLAGS0: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-present-flags0.lsl"
);
const DTO_SRC_PRESENT_TAKE: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-present-take.lsl");
const DTO_SRC_PRESENT_NOPERMS: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-present-noperms.lsl"
);
const DTO_SRC_PRESENT_NOCOPY: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-present-nocopy.lsl"
);
const DTO_SRC_PRESENT_COPY: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-present-copy.lsl");
const DTO_SRC_PRESENT_GATES: &str = include_str!(
    "../../../../../fixtures/script-oracle/derez-transfer-ownership-present-gates.lsl"
);
const DTO_SRC_PRESENT_1ARG: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-present-1arg.lsl");
const DTO_SRC_ABSENT_3ARG: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-absent-3arg.lsl");
const DTO_SRC_ABSENT_1ARG: &str =
    include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership-absent-1arg.lsl");

// ── The rig table ────────────────────────────────────────────────────────────

/// One box the rig seeds, as `DerezTransferOwnership.cs`'s `AddBox` seeds it:
/// a pinned key, an owner, a position and the rezzer the block's two-argument
/// cases read — zero for the box the void form takes, or the scripted prim's
/// own uuid for the boxes the host "rezzed".
struct DtoBox {
    name: &'static str,
    owner: u128,
    uuid: u128,
    at: [f32; 3],
    rezzer: u128,
}

static DTO_BOX_OWNER: DtoBox = DtoBox {
    name: "owner-box",
    owner: DTO_OWNER,
    uuid: DTO_OWNER_BOX,
    at: DTO_AT_STRIDE_0,
    rezzer: 0,
};
static DTO_BOX_REZ: DtoBox = DtoBox {
    name: "rez-box",
    owner: DTO_OWNER,
    uuid: DTO_REZ_BOX,
    at: DTO_AT_STRIDE_1,
    rezzer: DTO_HOST_PART,
};
static DTO_BOX_TEMP: DtoBox = DtoBox {
    name: "temp-box",
    owner: DTO_OWNER,
    uuid: DTO_TEMP_BOX,
    at: DTO_AT_STRIDE_2,
    rezzer: DTO_HOST_PART,
};
static DTO_BOX_TOINV: DtoBox = DtoBox {
    name: "toinv-box",
    owner: DTO_OWNER,
    uuid: DTO_TOINV_BOX,
    at: DTO_AT_STRIDE_3,
    rezzer: DTO_HOST_PART,
};
static DTO_BOX_STRANGER: DtoBox = DtoBox {
    name: "stranger-box",
    owner: DTO_OTHER,
    uuid: DTO_STRANGER_BOX,
    at: DTO_AT_STRIDE_0,
    rezzer: DTO_HOST_PART,
};

/// One block's rig, mirroring the set's `DtoRig` entry: the section and the
/// fixture it runs, the channel-0 say count the pin recorded, the masks the
/// host enters with (`None` leaving the part blank, as `EnterHost` alone
/// does), the boxes, whether `DtoTarget` is seated, whether the block records
/// its state (`recordsState`), and whether the start's first drive finishes —
/// false for the seven blocks whose three-argument call parks on the service
/// lane.
struct DtoRig {
    name: &'static str,
    section: &'static str,
    source: &'static str,
    says: usize,
    masks: Option<u32>,
    boxes: &'static [DtoBox],
    present: bool,
    records_state: bool,
    finishes: bool,
}

/// The seventeen blocks, in the order the recording writes them. The rig table
/// is the only place a block is described here, so the fixtures and the
/// blocks the runner drives cannot drift apart.
fn dto_rigs() -> Vec<DtoRig> {
    vec![
        DtoRig {
            name: "own-void",
            section: "own",
            source: DTO_SRC_OWN_VOID,
            says: 2,
            masks: None,
            boxes: &[],
            present: false,
            records_state: true,
            finishes: true,
        },
        DtoRig {
            name: "own-2arg",
            section: "own",
            source: DTO_SRC_OWN_2ARG,
            says: 1,
            masks: None,
            boxes: &[],
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "owner-void",
            section: "owner",
            source: DTO_SRC_OWNER_VOID,
            says: 2,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_OWNER),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "owner-2arg-die",
            section: "owner",
            source: DTO_SRC_OWNER_2ARG_DIE,
            says: 1,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_REZ),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "owner-2arg-temp",
            section: "owner",
            source: DTO_SRC_OWNER_2ARG_TEMP,
            says: 1,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_TEMP),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "owner-2arg-toinv",
            section: "owner",
            source: DTO_SRC_OWNER_2ARG_TOINV,
            says: 1,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_TOINV),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "stranger-void",
            section: "stranger",
            source: DTO_SRC_STRANGER_VOID,
            says: 2,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_STRANGER),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "stranger-2arg",
            section: "stranger",
            source: DTO_SRC_STRANGER_2ARG,
            says: 1,
            masks: None,
            boxes: core::slice::from_ref(&DTO_BOX_STRANGER),
            present: false,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "present-flags0",
            section: "transfer",
            source: DTO_SRC_PRESENT_FLAGS0,
            says: 2,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "present-take",
            section: "transfer",
            source: DTO_SRC_PRESENT_TAKE,
            says: 0,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: true,
            records_state: true,
            finishes: false,
        },
        DtoRig {
            name: "present-noperms",
            section: "transfer",
            source: DTO_SRC_PRESENT_NOPERMS,
            says: 1,
            masks: Some(DTO_MASKS_NO_TRANSFER),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "present-nocopy",
            section: "transfer",
            source: DTO_SRC_PRESENT_NOCOPY,
            says: 1,
            masks: Some(DTO_MASKS_NO_COPY),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "present-copy",
            section: "transfer",
            source: DTO_SRC_PRESENT_COPY,
            says: 1,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "present-gates",
            section: "transfer",
            source: DTO_SRC_PRESENT_GATES,
            says: 3,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "present-1arg",
            section: "transfer",
            source: DTO_SRC_PRESENT_1ARG,
            says: 1,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: true,
            records_state: false,
            finishes: true,
        },
        DtoRig {
            name: "absent-3arg",
            section: "transfer",
            source: DTO_SRC_ABSENT_3ARG,
            says: 1,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: false,
            records_state: false,
            finishes: false,
        },
        DtoRig {
            name: "absent-1arg",
            section: "transfer",
            source: DTO_SRC_ABSENT_1ARG,
            says: 1,
            masks: Some(DTO_MASKS_ALL),
            boxes: &[],
            present: false,
            records_state: false,
            finishes: true,
        },
    ]
}

// ── The recording ────────────────────────────────────────────────────────────

/// One recorded block. Every key is an `Option` or a `Vec` rather than a
/// field, because the shapes differ per block — the two `recordsState` blocks
/// carry a `state` line and no `queue`, the other fifteen the reverse — and
/// the order the lines arrive in is the pin's.
struct DtoBlock {
    section: String,
    engine: String,
    script: String,
    says: Vec<(i32, Vec<u8>)>,
    boxes: Vec<(String, bool)>,
    owner: Option<String>,
    temp: Option<(String, bool)>,
    state: Option<String>,
    queue: Option<usize>,
}

/// The parsed recording: the seventeen blocks in the rig table's order.
struct DtoRecording {
    blocks: Vec<DtoBlock>,
}

/// The block a line belongs to. Every line but the `pin` one belongs to the
/// section above it, as the pose replay's `pose_current` is.
fn dto_current<'a>(blocks: &'a mut [DtoBlock], line: &str) -> &'a mut DtoBlock {
    blocks
        .last_mut()
        .unwrap_or_else(|| panic!("a derez-transfer-ownership.txt line before any section: {line}"))
}

/// The one value a two-word line holds, as a bool.
fn dto_bool(rest: &[&str], key: &str, line: &str) -> bool {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    match rest[0] {
        "on" | "gone" | "true" => true,
        "off" | "here" | "false" => false,
        other => panic!("a {key} line holds {other:?}, not a bool"),
    }
}

/// The one value a two-word line holds, as a count.
fn dto_count(rest: &[&str], key: &str, line: &str) -> usize {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} count is not a number: {error}"))
}

/// One recorded `said` line's hex, decoded over the **bytes** and not over
/// string offsets, as the damage replay's is: a byte-offset slice into a `str`
/// panics with "not a char boundary" when an offset lands inside a multi-byte
/// character, which names nothing about the token.
fn dto_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn dto_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording and its digest and its seventeen sources, every tie checked:
/// the digest over the recording's own bytes, the pin, the seventeen blocks in
/// the rig table's order, each block's section and engine, and every
/// `script` line against the SHA-256 of the source the rig table pairs with
/// it. The three texts the fixtures embed are tied to the keys they name, so
/// a key constant that drifted from the fixtures fails here.
fn dto_recording() -> DtoRecording {
    let bytes =
        include_bytes!("../../../../../fixtures/script-oracle/derez-transfer-ownership.txt");
    let digest =
        include_str!("../../../../../fixtures/script-oracle/derez-transfer-ownership.sha256");
    assert_eq!(
        dto_sha256(bytes),
        digest.trim(),
        "derez-transfer-ownership.sha256 does not cover the recording"
    );

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut blocks: Vec<DtoBlock> = Vec::new();

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (key, rest) = match words.split_first() {
            Some((first, rest)) => (*first, rest),
            None => ("", &[] as &[&str]),
        };
        match key {
            "pin" => {
                assert_eq!(rest.len(), 1, "a pin line has extra words: {line}");
                pin = rest[0].to_owned();
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line has extra words: {line}");
                blocks.push(DtoBlock {
                    section: rest[0].to_owned(),
                    engine: String::new(),
                    script: String::new(),
                    says: Vec::new(),
                    boxes: Vec::new(),
                    owner: None,
                    temp: None,
                    state: None,
                    queue: None,
                });
            }
            "engine" => {
                assert_eq!(rest.len(), 1, "an engine line has extra words: {line}");
                dto_current(&mut blocks, line).engine = rest[0].to_owned();
            }
            "script" => {
                assert_eq!(rest.len(), 1, "a script line has extra words: {line}");
                dto_current(&mut blocks, line).script = rest[0].to_owned();
            }
            "said" => {
                assert_eq!(rest.len(), 2, "a said line has extra words: {line}");
                let channel: i32 = rest[0]
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                dto_current(&mut blocks, line)
                    .says
                    .push((channel, dto_hex_decode(rest[1])));
            }
            "box" => {
                assert_eq!(rest.len(), 2, "a box line has extra words: {line}");
                dto_current(&mut blocks, line)
                    .boxes
                    .push((rest[0].to_owned(), dto_bool(&rest[1..], "box", line)));
            }
            "owner" => {
                assert_eq!(rest.len(), 2, "an owner line has extra words: {line}");
                assert_eq!(
                    rest[0], "own",
                    "an owner line names {:?}, not the owner",
                    rest[0]
                );
                dto_current(&mut blocks, line).owner = Some(rest[1].to_owned());
            }
            "temp" => {
                assert_eq!(rest.len(), 2, "a temp line has extra words: {line}");
                dto_current(&mut blocks, line).temp =
                    Some((rest[0].to_owned(), dto_bool(&rest[1..], "temp", line)));
            }
            "state" => {
                // "(no interpreter)" is the pin's spelling and carries a space,
                // so the line's tail is taken whole and not word by word.
                assert_eq!(rest.len(), 2, "a state line has extra words: {line}");
                let state = line
                    .strip_prefix("state ")
                    .unwrap_or_else(|| panic!("a state line does not start with its key: {line}"));
                dto_current(&mut blocks, line).state = Some(state.to_owned());
            }
            "queue" => {
                dto_current(&mut blocks, line).queue = Some(dto_count(rest, "queue", line));
            }
            other => panic!("unknown line in derez-transfer-ownership.txt: {other:?}"),
        }
    }

    let rigs = dto_rigs();
    assert_eq!(pin, DTO_PIN, "the recording is not the one at the pin");
    assert_eq!(
        blocks.len(),
        rigs.len(),
        "the recording holds {} blocks and the rig table describes {}",
        blocks.len(),
        rigs.len()
    );
    assert_eq!(
        Uuid::from_u128(DTO_OWNER).to_string(),
        DTO_OWNER_TEXT,
        "the owner key constant does not spell the fixtures' text"
    );
    assert_eq!(
        Uuid::from_u128(DTO_TARGET).to_string(),
        DTO_TARGET_TEXT,
        "the target key constant does not spell the fixtures' text"
    );
    assert_eq!(
        Uuid::from_u128(DTO_ABSENT).to_string(),
        DTO_ABSENT_TEXT,
        "the absent key constant does not spell the fixtures' text"
    );
    for (index, (block, rig)) in blocks.iter().zip(rigs.iter()).enumerate() {
        assert!(
            !rig.source.is_empty(),
            "the {} fixture is empty, so its hash proves nothing",
            rig.name
        );
        assert_eq!(
            block.section, rig.section,
            "block {index} ({}) is recorded under section {:?}, not {:?}",
            rig.name, block.section, rig.section
        );
        assert_eq!(
            block.engine, "InWorldz.Phlox",
            "block {index} ({}) ran on {}",
            rig.name, block.engine
        );
        assert_eq!(
            block.script,
            dto_sha256(rig.source.as_bytes()),
            "block {index} ({}) is not the recording of its fixture",
            rig.name
        );
    }
    DtoRecording { blocks }
}

// ── The says ─────────────────────────────────────────────────────────────────

/// Every say a drive handed over, in order, as `(channel, message bytes)`.
type DtoSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// The sink every rig's scripts hand their notes to. The pin's harness keeps
/// one list per harness and reads it at the settle; this one is shared,
/// because the script thread's drives and the comparing thread read the same
/// order.
fn dto_sink_on(log: &DtoSays, what: &str) -> RegionSink {
    let sink_log = Arc::clone(log);
    let what = what.to_owned();
    Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = sink_log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        // The event trace rides the same sink and is not a say. A fault or a
        // kill closes the session, and a block whose session closed has not
        // run the handler its says came from, so both are failures here. A
        // script end is none of those: `end_session` emits no note, and the
        // two blocks whose sessions end with their objects read their says
        // from the log this sink holds.
        RegionNote::Ran(_) => {}
        RegionNote::Fault(text) => panic!("the {what} drive faulted: {text}"),
        RegionNote::Killed { message } => panic!("the {what} session was killed: {message}"),
    })
}

/// The says the log holds from `from` on, as the compare takes them.
fn dto_takes(log: &DtoSays, from: usize) -> Vec<(i32, Vec<u8>)> {
    let log = log.lock().unwrap_or_else(|error| error.into_inner());
    assert!(
        log.len() >= from,
        "the log holds {} lines and the compare reads from {from}",
        log.len()
    );
    log[from..].to_vec()
}

/// One recorded log line: the channel and the message's bytes.
type DtoLine = (i32, Vec<u8>);

/// The log split the way the pin's harness splits it: the channel-0 says the
/// recording carries, the debug-channel shouts the pin's run never made, and
/// any other channel a failure by name.
fn dto_split(what: &str, log: &[DtoLine]) -> (Vec<DtoLine>, Vec<DtoLine>) {
    let mut plain = Vec::new();
    let mut shouts = Vec::new();
    for (channel, message) in log {
        match *channel {
            0 => plain.push((*channel, message.clone())),
            DEBUG_CHANNEL => shouts.push((*channel, message.clone())),
            other => panic!(
                "{what}: the run said on channel {other}, which is neither 0 nor the error channel"
            ),
        }
    }
    (plain, shouts)
}

/// Compare a run's says with the recording's, line for line: the count, the
/// channel and the bytes are all the pin's.
fn dto_compare(what: &str, got: &[(i32, Vec<u8>)], want: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} block said {} lines, the pin recorded {}. Ferroan said [{}], the pin recorded [{}]",
        got.len(),
        want.len(),
        got.iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", "),
        want.iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // The two lines are bound under their own names: a pattern that reused
    // `want` and `got` would shadow the two slices with the pair's own fields
    // and compare a channel against a message.
    for (index, (recorded, said)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            said.0, recorded.0,
            "the {what} says line {index} was on channel {}, the pin recorded {}",
            said.0, recorded.0
        );
        assert_eq!(
            &said.1,
            &recorded.1,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&said.1),
            String::from_utf8_lossy(&recorded.1)
        );
    }
}

// ── The frame rig ────────────────────────────────────────────────────────────

/// The region ini the frame opens on, as the damage replay's frame carries.
fn dto_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n",
    )
    .expect("the region ini parses")
}

/// One stored part for the rig: a blank part with the pinned uuid, owner,
/// name, position, rezzer and masks, at unit scale, holding one running LSL
/// item when it is the scripted prim.
fn dto_blank_part(
    uuid: u128,
    owner: u128,
    name: &str,
    at: [f32; 3],
    rezzer: u128,
    masks: u32,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(owner);
    part.name = name.to_owned();
    part.group_position = at;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.rezzer_id = Uuid::from_u128(rezzer);
    part.base_mask = masks;
    part.owner_mask = masks;
    part
}

/// A frame holding the scripted prim and the rig's boxes, seeded the way the
/// section's setup closure seeds the pin's scene: `EnterHost` for the prim —
/// the owner's uuid as its constructor rezzer, its LSL item running — and one
/// `AddBox` per box the block names. The transfer blocks' masks are
/// `SeedTarget`'s; the derez blocks' host enters blank, as `EnterHost` alone
/// leaves it.
fn dto_side_frame(masks: Option<u32>, boxes: &[DtoBox]) -> TerrainFrame {
    let mut host = dto_blank_part(
        DTO_HOST_PART,
        DTO_OWNER,
        "own-box",
        DTO_AT_HOST,
        DTO_OWNER,
        masks.unwrap_or(0),
    );
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(DTO_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.running = true;
    host.items.push(row);
    let mut groups = vec![dto_group(vec![host])];
    for box_ in boxes {
        let part = dto_blank_part(box_.uuid, box_.owner, box_.name, box_.at, box_.rezzer, 0);
        groups.push(dto_group(vec![part]));
    }
    dto_frame(groups)
}

/// One group holding the given parts.
fn dto_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A frame holding the given groups, as the damage replay's frame is built.
fn dto_frame(groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        dto_config(),
    )
    .expect("the frame opened")
}

/// Attach, log in and arrive, so the presence is a root the frame's own paths
/// treat as one, and hand back the viewer's feed. The copy of
/// `damage_health_replay.rs`'s `dh_rooted`, which lives in a sibling module
/// and so is not reachable from here, seated at the position the argument
/// names — `DtoAtTarget` for the blocks that seat `DtoTarget`.
fn dto_rooted(frame: &TerrainFrame, agent: Uuid, at: [f32; 3]) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: 1 << 7,
        rights: DeleteRights::default(),
        viewer_god: false,
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).unwrap();
    login(frame, agent, pose_at(at));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed
}

/// The frame's own script thread, as the drives reach it.
fn dto_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// Start the rig's script through the frame's region-start entry, the entry
/// the production region start runs, and hand back the start's outcome and
/// the thread whose sessions the start held. The sink is the block's log:
/// it carries the first drive's says and every later drive's, which is the
/// union the compare below reads.
fn dto_start(
    frame: &TerrainFrame,
    rig: &DtoRig,
    log: &DtoSays,
) -> (RegionScriptOutcome, Arc<ScriptThread>) {
    let sink = dto_sink_on(log, rig.name);
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(DTO_ITEM),
                part_id: Uuid::from_u128(DTO_HOST_PART),
                asset_id: Uuid::nil(),
            },
            rig.source.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    (outcome, dto_thread(frame))
}

/// The target uuid the fixtures' texts name.
fn dto_target() -> Uuid {
    Uuid::parse_str(DTO_TARGET_TEXT).expect("the recording's target key parses")
}

/// Seat one part on a present agent, as the attachment blocks wear the rig's
/// boxes and host.
fn dto_wear(frame: &TerrainFrame, part: u128, agent: Uuid, point: u8) {
    let (reply, seated) = mpsc::channel();
    frame
        .request(Request::Wear {
            agent,
            part: Uuid::from_u128(part),
            point,
            reply,
        })
        .expect("the frame is running");
    let seated = seated
        .recv_timeout(DTO_WAIT)
        .expect("the frame did not answer the seat");
    assert!(
        seated,
        "the seat of {part:#x} was refused: the scene holds no such part, or no presence to seat it on"
    );
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn dto_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(DTO_WAIT).expect("the frame did not answer")
}

/// A scene call over the scripted prim, as the side tests raise the three
/// bodies directly.
fn dto_text_call(
    func: i32,
    part: u128,
    item: u128,
    texts: Vec<Vec<u8>>,
    ints: Vec<i32>,
) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::from_u128(item)),
        owner: SceneOwner::Part(Uuid::from_u128(part)),
        item: None,
        args: SceneArgs {
            texts,
            ints,
            ..SceneArgs::default()
        },
    }
}

/// One pinned key as the bytes the bridge carries a key argument in.
fn dto_key_bytes(key: u128) -> Vec<u8> {
    Uuid::from_u128(key).to_string().into_bytes()
}

/// The integer a scene answer carries, as the scene answered it.
fn dto_int(answer: &SceneAnswer, what: &str) -> i32 {
    match answer {
        SceneAnswer::Value(SceneValue::Int(value)) => *value,
        other => panic!("the {what} answer is not an integer: {other:?}"),
    }
}

/// The void a scene answer carries, as the scene answered it.
fn dto_void(answer: &SceneAnswer, what: &str) {
    match answer {
        SceneAnswer::Value(SceneValue::Void) => {}
        other => panic!("the {what} answer is not a void: {other:?}"),
    }
}

/// The refusal text a scene answer carries, as the scene refused it.
fn dto_failed(answer: &SceneAnswer, what: &str) -> String {
    match answer {
        SceneAnswer::Failed(text) => text.to_string(),
        other => panic!("the {what} answer is not a refusal: {other:?}"),
    }
}

/// Wait for the block to settle: the log holding at least the pin's say count
/// and the session reading the state the block's kind promises — gone for the
/// two `recordsState` blocks, whose scripts end with their calls, `Waiting`
/// for the fifteen the pin reads its queue off. The poll is the pin's
/// `PumpUntil`, bounded as `damage_health_replay.rs`'s run-state waits are.
fn dto_await(thread: &ScriptThread, log: &DtoSays, rig: &DtoRig, what: &str) {
    let deadline = Instant::now() + DTO_POLL;
    loop {
        let state = thread
            .session_state(Uuid::from_u128(DTO_ITEM))
            .unwrap_or_else(|error| panic!("the {what} session could not be read: {error}"));
        let settled = if rig.records_state {
            state.is_none()
        } else {
            matches!(&state, Some(session) if session.runstate == RunState::Waiting)
        };
        let len = log.lock().unwrap_or_else(|error| error.into_inner()).len();
        if settled && len >= rig.says {
            return;
        }
        if Instant::now() >= deadline {
            let state_text = match &state {
                Some(session) => session.runstate.name().to_owned(),
                None => "gone".to_owned(),
            };
            panic!(
                "{what}: the block did not settle in ten seconds — the session reads {state_text}{} and the log holds {len} of the pin's {want} said lines",
                if rig.records_state {
                    ""
                } else {
                    ", not Waiting"
                },
                want = rig.says,
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One seeded box, its uuid and the local id it entered under, captured
/// before the run so a gone box's assertion reads the id the frame once held.
struct DtoSeeded {
    name: &'static str,
    uuid: Uuid,
    local: u32,
}

/// The block's boxes plus the scripted prim the rig witnesses as `own-box`,
/// each with the local id it entered under.
fn dto_seeded(rig: &DtoRig, frame: &TerrainFrame, host_local: u32) -> Vec<DtoSeeded> {
    let mut seeded = vec![DtoSeeded {
        name: "own-box",
        uuid: Uuid::from_u128(DTO_HOST_PART),
        local: host_local,
    }];
    for box_ in rig.boxes {
        seeded.push(DtoSeeded {
            name: box_.name,
            uuid: Uuid::from_u128(box_.uuid),
            local: frame
                .objects
                .local_id_of_uuid(Uuid::from_u128(box_.uuid))
                .unwrap_or_else(|| panic!("the rig's {} did not enter the scene", box_.name)),
        });
    }
    seeded
}

/// The block's `box` lines against the frame's own read-back: `gone` is a
/// uuid the frame no longer resolves *and* a local id it no longer describes,
/// `here` is both halves still answering, as `return_objects_replay.rs`'s
/// assertion is.
fn dto_assert_boxes(
    what: &str,
    frame: &TerrainFrame,
    seeded: &[DtoSeeded],
    recorded: &[(String, bool)],
) {
    assert_eq!(
        seeded.len(),
        recorded.len(),
        "{what}: the rig seeded {} boxes and the recording carries {} lines",
        seeded.len(),
        recorded.len()
    );
    for (name, gone) in recorded {
        let box_ = seeded
            .iter()
            .find(|seeded| seeded.name == name)
            .unwrap_or_else(|| panic!("{what}: the frame holds no box named {name}"));
        let resolves = frame.objects.local_id_of_uuid(box_.uuid);
        let describes = frame.objects.describe(box_.local);
        let here = resolves.is_some() && describes.is_some();
        assert_eq!(
            here,
            !*gone,
            "{what}: {name} is recorded {}, and the frame {} the uuid and {} the local id",
            if *gone { "gone" } else { "here" },
            if resolves.is_some() {
                "still resolves"
            } else {
                "no longer resolves"
            },
            if describes.is_some() {
                "still describes"
            } else {
                "no longer describes"
            }
        );
    }
}

/// One block, end to end: the frame the rig table describes, the run through
/// the region-start path, the say lines byte for byte against the recording,
/// the engine's own shouts accounted for, and every box, owner, temp, state
/// and queue line read back through the frame or against the recording's own
/// discipline.
fn dto_run_block(index: usize) {
    let recording = dto_recording();
    let block = &recording.blocks[index];
    let rigs = dto_rigs();
    let rig = &rigs[index];
    let what = rig.name;

    // The ties the recording parser checked in bulk, named here too so a
    // single block's failure reads by name.
    assert_eq!(
        block.script,
        dto_sha256(rig.source.as_bytes()),
        "{what}: the recorded script is not the fixture's hash"
    );
    assert_eq!(block.section, rig.section, "{what}: the recorded section");
    assert_eq!(
        block.engine, "InWorldz.Phlox",
        "{what}: the recorded engine"
    );

    let frame = dto_side_frame(rig.masks, rig.boxes);
    let host_local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
        .unwrap_or_else(|| panic!("{what}: the scripted prim did not enter the scene"));
    let seeded = dto_seeded(rig, &frame, host_local);
    // The feed stays bound for the block's whole run: the presence it carries
    // is the one the seated blocks' lane bodies read.
    let _feed = rig
        .present
        .then(|| dto_rooted(&frame, dto_target(), DTO_AT_TARGET));

    let log: DtoSays = Arc::new(Mutex::new(Vec::new()));
    let (outcome, thread) = dto_start(&frame, rig, &log);
    match &outcome {
        RegionScriptOutcome::Started {
            finished,
            ran_state_entry,
            ..
        } => {
            // The ten blocks whose scene call answers inside the drive finish
            // it; the seven the lane parks stop where the park is, as the
            // engine's lane-park design says. The two flags are the same fact
            // read twice: state_entry completed exactly when the drive did.
            assert_eq!(
                *finished, rig.finishes,
                "{what}: the start's finished flag does not match the block's kind"
            );
            assert_eq!(
                *ran_state_entry, rig.finishes,
                "{what}: state_entry ran to its end exactly when the drive did"
            );
        }
        other => panic!("{what}: the block did not start: {other:?}"),
    }

    dto_await(&thread, &log, rig, what);
    std::thread::sleep(DTO_SETTLE);

    // The says: the sink's log against the recording, and no debug-channel
    // shout anywhere. The pin's run made none — its rig tolerates the two
    // llTransferOwnership refusal texts but records neither, and neither
    // refusal fired in these blocks — so a Ferroan shout here is a divergence
    // the recording cannot otherwise show.
    let lines = dto_takes(&log, 0);
    let (plain, shouts) = dto_split(what, &lines);
    assert!(
        shouts.is_empty(),
        "{what}: Ferroan shouted on the debug channel, where the pin's run shouted nothing: {:?}",
        shouts
            .iter()
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        plain.len(),
        rig.says,
        "{what}: the run said {} lines, the pin recorded {}",
        plain.len(),
        rig.says
    );
    dto_compare(what, &plain, &block.says);

    // The boxes, the owner and the temp witness.
    dto_assert_boxes(what, &frame, &seeded, &block.boxes);
    if let Some(recorded) = block.owner.as_deref() {
        // The root through `parts_of`, the reader the attach gates' own
        // transfer case reads: it consults the runtime layer the commit doors
        // write, while `describe`'s store branch answers the admitted entry
        // alone. The pin's rig reads the group's live owner, and a part the
        // run moved is live in that layer.
        match frame.objects.parts_of(host_local) {
            Some((_, root)) => assert_eq!(
                root.owner_id.to_string(),
                recorded,
                "{what}: the host's owner after the run is not the recorded one"
            ),
            // `present-take`: the pin writes the owner line from the deleted
            // group's own field, the C# group object surviving its deletion in
            // memory. Ferroan's read of a deleted group is nothing, so the
            // block asserts the recorded text names the seeded owner and the
            // gone host above witnesses the deletion itself.
            None => assert_eq!(
                recorded, DTO_OWNER_TEXT,
                "{what}: the host is gone and the recorded owner is not the seeded one"
            ),
        }
    }
    if let Some((name, on)) = block.temp.as_ref() {
        let box_ = seeded
            .iter()
            .find(|seeded| seeded.name == *name)
            .unwrap_or_else(|| panic!("{what}: the frame holds no box named {name}"));
        let (_part, root) = frame.objects.parts_of(box_.local).unwrap_or_else(|| {
            panic!("{what}: the {name} box is gone, and its temp line reads it")
        });
        let temporary = root.flags & crate::prim_flags::TEMPORARY_ON_REZ != 0;
        assert_eq!(
            temporary,
            *on,
            "{what}: {name} is recorded temp {}, and the root part's flags say {}",
            if *on { "on" } else { "off" },
            if temporary { "on" } else { "off" }
        );
    }

    // The state and queue lines, against the recording's own discipline.
    if rig.records_state {
        assert_eq!(
            block.state.as_deref(),
            Some("(no interpreter)"),
            "{what}: the recording's state line is not the pin's released-session spelling"
        );
        assert_eq!(
            block.queue, None,
            "{what}: a recordsState block records no queue line"
        );
    } else {
        assert_eq!(
            block.state, None,
            "{what}: a non-recordsState block records no state line"
        );
        // Ferroan has no queue-depth readout, so the pin's `queue 0` is
        // asserted as the recording's own discipline, the way
        // `return_objects_replay.rs` asserts the lines its rig cannot
        // reproduce.
        assert_eq!(
            block.queue,
            Some(0),
            "{what}: the recording's queue is not empty"
        );
    }
}

// ── The blocks ───────────────────────────────────────────────────────────────

/// The `own` section's two blocks: the script's own object, by both forms.
/// The void form deletes it under the call — the script's second marker says
/// and then the session ends with the object; the two-argument form refuses
/// the same target on the rezzer test the constructor's rezzer fails.
#[test]
fn the_own_blocks_match_the_phlox_recording() {
    dto_run_block(0);
    dto_run_block(1);
}

/// The `owner` section's four blocks: the void form over the owner's box, and
/// the two-argument form over the three wiki flags — die deletes, make-temp
/// marks and its temp line reads the bit, to-inventory is refused and logged
/// server-side.
#[test]
fn the_owner_blocks_match_the_phlox_recording() {
    for index in 2..6 {
        dto_run_block(index);
    }
}

/// The `stranger` section's two blocks: an object the script's owner does not
/// own. The stranger's box carries the host's uuid as its rezzer, so the
/// two-argument form's refusal is the owner test and not the rezzer test
/// behind it; the void form answers nothing and the script lives.
#[test]
fn the_stranger_blocks_match_the_phlox_recording() {
    dto_run_block(6);
    dto_run_block(7);
}

/// The `transfer` section's nine blocks: flags 0's temp-wearer handover with
/// its `Changed.OWNER` say, the TAKE whose copy removes the caller's own
/// object and leaves the block with no say at all, the COPY that rides the
/// same `CopyToInventory` and answers 0 with the object and its owner both
/// untouched, the two permission gates' -6, the three argument tests' -1, and
/// the one-argument form's 1 for a present and an absent agent alike against
/// the three-argument form's -2 for the same absent one.
#[test]
fn the_transfer_blocks_match_the_phlox_recording() {
    for index in 8..17 {
        dto_run_block(index);
    }
}

// ── The rules the recording cannot carry ─────────────────────────────────────

/// The one-argument form's raw-mask transfer bit (21679), with the very agent
/// the present blocks transfer to seated: the recording's `absent-1arg` proves
/// the form has no presence test, so a refusal beside a seated root agent can
/// only be the mask's bit. The host keeps its owner.
#[test]
fn the_one_argument_form_refuses_a_host_without_the_transfer_bit_even_with_the_target_seated() {
    let frame = dto_side_frame(Some(DTO_MASKS_NO_TRANSFER), &[]);
    let host_local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![DTO_TARGET_TEXT.as_bytes().to_vec()],
            Vec::new(),
        ),
    );
    assert_eq!(dto_int(&answer, "one-argument transfer"), 0);
    let facts = frame
        .objects
        .describe(host_local)
        .expect("the host described");
    assert_eq!(
        facts.owner_id,
        Uuid::from_u128(DTO_OWNER),
        "the refused transfer moved the owner"
    );
}

/// The attachment gate on both derez forms (6583, 21628): a worn box is not
/// derezable by either, and the worn box stays in the scene.
#[test]
fn the_derez_forms_refuse_an_attached_target() {
    let frame = dto_side_frame(None, core::slice::from_ref(&DTO_BOX_REZ));
    let box_uuid = Uuid::from_u128(DTO_REZ_BOX);
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    dto_wear(&frame, DTO_REZ_BOX, dto_target(), 1);
    let facts = frame
        .objects
        .describe(
            frame
                .objects
                .local_id_of_uuid(box_uuid)
                .expect("the box entered the scene"),
        )
        .expect("the box described");
    assert!(facts.attachment, "the seat did not mark the box attached");

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_REZ_BOX)],
            Vec::new(),
        ),
    );
    dto_void(&answer, "void derez of an attached box");
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_REZ_BOX)],
            vec![0],
        ),
    );
    assert_eq!(dto_int(&answer, "two-argument derez of an attached box"), 0);
    assert!(
        frame.objects.local_id_of_uuid(box_uuid).is_some(),
        "a refused derez of an attached box removed it"
    );
}

/// The attachment gate on the three-argument form (10620), reached through
/// the lane's own request: an attached host refuses with -7 before the flags
/// or the presence are read, and nothing moves.
#[test]
fn the_three_argument_form_refuses_an_attached_host() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host_local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    dto_wear(&frame, DTO_HOST_PART, dto_target(), 1);

    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::TransferOwnership {
            host: Uuid::from_u128(DTO_HOST_PART),
            agent: DTO_TARGET_TEXT.as_bytes().to_vec(),
            flags: 2,
            options_nonempty: false,
            item: Uuid::from_u128(DTO_ITEM),
            reply: tx,
        })
        .expect("the frame is running");
    let answer = rx.recv_timeout(DTO_WAIT).expect("the frame did not answer");
    assert_eq!(
        answer, -7,
        "an attached host's transfer is not the pin's -7"
    );
    let facts = frame
        .objects
        .describe(host_local)
        .expect("the host described");
    assert_eq!(
        facts.owner_id,
        Uuid::from_u128(DTO_OWNER),
        "the refused transfer moved the owner"
    );
}

/// The three scene-call bodies' missing-argument refusals: the wire the C
/// bindings always fills, so a call without its id or its flag is a malformed
/// call and stops the script with the refusal's own text, as the row's other
/// bodies' do.
#[test]
fn a_call_that_arrives_without_its_arguments_is_refused() {
    let frame = dto_side_frame(None, core::slice::from_ref(&DTO_BOX_REZ));

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT,
            DTO_HOST_PART,
            DTO_ITEM,
            Vec::new(),
            Vec::new(),
        ),
    );
    assert_eq!(
        dto_failed(&answer, "void derez without its id"),
        "llDerezObject arrived without its id"
    );

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            Vec::new(),
            Vec::new(),
        ),
    );
    assert_eq!(
        dto_failed(&answer, "two-argument derez without its id"),
        "llDerezObject arrived without its id"
    );

    // The flag is read where the switch reads it, past the gates: this target
    // passes the owner and the rezzer tests, so the call reaches the read and
    // is refused for the missing integer.
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_REZ_BOX)],
            Vec::new(),
        ),
    );
    assert_eq!(
        dto_failed(&answer, "two-argument derez without its flag"),
        "llDerezObject arrived without its flag"
    );

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            Vec::new(),
            Vec::new(),
        ),
    );
    assert_eq!(
        dto_failed(&answer, "one-argument transfer without its destination"),
        "llTransferOwnership arrived without its destination"
    );
}

/// The nil key's asymmetry: the derez forms' zero tests (6579, 21625) refuse
/// it bare, and the one-argument form's parse (21676) — which has **no** zero
/// test — admits it, answers 1 and moves the owner to the nil key. The
/// recording's `absent-1arg` witnesses the form's answer for a real key; this
/// is the same form's answer for none.
#[test]
fn the_nil_key_is_refused_by_the_derez_forms_and_admitted_by_the_one_argument() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host_local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
        .expect("the scripted prim entered the scene");
    let nil = dto_key_bytes(0);

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![nil.clone()],
            Vec::new(),
        ),
    );
    dto_void(&answer, "void derez of the nil key");
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![nil.clone()],
            vec![0],
        ),
    );
    assert_eq!(dto_int(&answer, "two-argument derez of the nil key"), 0);
    assert!(
        frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
            .is_some(),
        "a refused derez of the nil key removed the host"
    );

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![nil],
            Vec::new(),
        ),
    );
    assert_eq!(dto_int(&answer, "one-argument transfer to the nil key"), 1);
    let (_part, root) = frame
        .objects
        .parts_of(host_local)
        .expect("the host's parts");
    assert_eq!(
        root.owner_id,
        Uuid::nil(),
        "the admitted nil transfer did not move the owner"
    );
}

/// The one-argument write's last-owner quirk (21693-21694, tb453): the pin's
/// loop writes each part's `OwnerID` before it reads the group's live root
/// owner for `LastOwnerID`, so every part's last owner names the destination
/// and not the true previous owner. The port carries the quirk into
/// `transfer_ownership_direct`; this is the witness for it. The items keep
/// their true previous owners — `ChangeInventoryOwner` reads before it writes
/// — and a box carries no items here, so the part's word is the whole
/// evidence.
#[test]
fn the_one_argument_write_carries_the_last_owner_quirk() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host_local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(DTO_HOST_PART))
        .expect("the scripted prim entered the scene");

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![DTO_TARGET_TEXT.as_bytes().to_vec()],
            Vec::new(),
        ),
    );
    assert_eq!(dto_int(&answer, "one-argument transfer"), 1);
    let (_part, root) = frame
        .objects
        .parts_of(host_local)
        .expect("the host's parts");
    assert_eq!(root.owner_id, Uuid::from_u128(DTO_TARGET));
    assert_eq!(
        root.last_owner_id,
        Uuid::from_u128(DTO_TARGET),
        "the write did not carry the pin's last-owner quirk: the last owner names {}, not the true previous owner {}",
        root.last_owner_id,
        Uuid::from_u128(DTO_OWNER)
    );
}
