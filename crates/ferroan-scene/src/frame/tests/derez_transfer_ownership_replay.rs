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
//!   line of its own. Both legs park on the copy: the pin's `CopyToInventory`
//!   (10642) is synchronous, so Ferroan's removal and its 0 both wait for the
//!   region's copy worker's verdict, which the rig's [`DtoCopier`] posts in the
//!   worker's place. The side tests below are the ones that turn it down. The
//!   two permission gates refuse with -6 (the transfer bit cleared from both
//!   masks for `noperms`, the copy bit for `nocopy` — the two bits are tested
//!   apart, each block keeping the other, and `copy` keeping both). The three argument tests refuse with -1 before anything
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
//! at `DtoAtTarget`. Every frame also hands its take inbox to a [`DtoCopier`],
//! the stand-in for the region's copy worker whose verdict the two copy legs'
//! answers wait on, which [`dto_await`] posts on every pass of its poll. The
//! script starts through `start_region_script`, the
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
//! The side tests beside the recorded blocks each carry a gate or a quirk no
//! recorded line witnesses: the one-argument form's raw-mask refusal with
//! the very agent the present blocks transfer to seated (the recording's
//! `absent-1arg` proves the form has no presence test, so a seated agent
//! refusing can only be the mask); the attachment gate on both derez forms
//! and on the three-argument form; the missing-argument refusals of all
//! three scene-call bodies; the nil key — refused by the derez forms' zero
//! tests and admitted by the one-argument form's missing one (21676);
//! the one-argument write's last-owner quirk (21693-21694, tb453), where
//! every part's `LastOwnerID` names the destination and not the true
//! previous owner; the copy verdict's own three — a TAKE whose copy ran
//! removes the object and answers 0 only after it, a copy that failed keeps
//! it and answers -6 with 10647's line, and a region with no copy worker at
//! all, the closed channel the pin's null inventory access module is, keeps
//! it and answers -6 with 10638's; the four owner tests reading the **live**
//! root (`SceneObjectGroup.cs` 2062), so an object its owner transferred
//! still answers that owner's own derez and transfer calls (6585, 21629,
//! 21688, 10628); MAKE_TEMP starting the object's 60-second lifetime on the
//! first transition to the bit alone and the sweep the clock reached deleting
//! an expired unoccupied box (`SceneObjectPart.cs` 2158-2169, `Scene.cs`
//! 6024); the frame loop's own frame running that sweep on its 180th frame and
//! on no other (`Scene.cs` 1857, 391), the expired unoccupied box leaving
//! there, a box whose clock has not run out and one a sitter sits on staying;
//! the box a region's own open marks expired because the restore carried the
//! temporary bit and no expiry with it, beside the box a script marks temporary
//! after that open and keeps its 60 seconds (`SceneObjectPart.cs` 562,
//! `Scene.cs` 2466-2487, 6024); two parked calls on one root answering their
//! own verdicts, so a COPY's success leaves the host for a TAKE's failure
//! (10642-10650); the flags-0 leg deeding the object to the recipient's own active
//! group, an NPC's rather than nil (3981 over 3928); a successful TAKE holding
//! its 0 while the deleted object's script end still waits for the thread's
//! command queue, so the continuation cannot run the statement after its own
//! deletion (`Scene.cs` 2938-2939); and the same TAKE's retry answered through
//! that thread's own command loop, behind the end its delete recorded and
//! refused with it while the queue is full.

use super::*;
use ferroan_scripting::{
    DEBUG_CHANNEL, RegionNote, RunState, SceneArgs, ScriptUnload, StartRouting, StatsError,
};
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
/// The NPC the flags-0 leg deeds to in the side tests below: the one agent the
/// frame holds an active group for, a viewer's answered on the client side.
const DTO_NPC: u128 = 0x4525;
/// The box a restart restores with the bit already on its stored row, and the
/// box a script marks temporary after the open — the two halves of
/// `a_restored_temporary_root_leaves_on_the_first_sweep_a_marked_one_does_not`.
const DTO_RESTORED_BOX: u128 = 0x4526;
const DTO_MARKED_BOX: u128 = 0x4527;

/// The scripted prim's LSL item — this replay's own key, over the pinned
/// ones: the recording never prints an item id.
const DTO_ITEM: u128 = 0x451_0000_0000_0000_0100;

/// A second script's own item, for the two parked calls on one root (Q451).
/// The pin's body reads `m_itemID` off the per-script `LSLSystemAPI`, so two
/// calls on one host are two scripts' calls and not one script twice.
const DTO_ITEM_TWO: u128 = 0x451_0000_0000_0000_0101;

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

/// The three-argument form's two answers the copy legs carry (10615-10652 at
/// Pin10 `7dbaf74dd6`): 0 for a leg that ran and -6 for the permissions and the
/// failed copy. The row's own constants are private to its module, so these
/// tests name the codes the way the pin's body returns them.
const DTO_ANSWER_OK: i32 = 0;
const DTO_ANSWER_NO_PERMS: i32 = -6;
/// The three-argument form's two derez flags (10622-10623 at Pin10
/// `7dbaf74dd6`), as the wire carries them. The row's own constants are private
/// to its module, so these tests name the codes the way the pin's body reads
/// them.
const DTO_FLAG_TAKE: i32 = 2;
const DTO_FLAG_COPY: i32 = 4;
/// The wiki flag's MAKE_TEMP value (21636's `DEREZ_MAKE_TEMP`), as the wire
/// carries it.
const DTO_DEREF_MAKE_TEMP: i32 = 1;

/// The three-argument form's two refusal lines, verbatim from the pin's two
/// `ShoutError` sites — 10638 for a region with no inventory access module and
/// 10647 for an object that could not be put in the agent's inventory
/// (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
///
/// They are the only thing that keeps the frame's two `DerezRefusal` arms apart
/// on the wire: both doors answer `DTO_ANSWER_NO_PERMS`, so a swap between them
/// leaves every answer-code test green and posts the wrong line, and these two
/// are what make the swap fail. The pin's own prefix is not repeated here —
/// [`crate::notecard::script_error_shout`] is the one construction that adds it,
/// and the comparison below is against that function applied to the literal.
const DTO_SHOUT_NO_MODULE: &str =
    "llTransferOwnership: this region cannot deliver an object to an inventory";
const DTO_SHOUT_REFUSED: &str =
    "llTransferOwnership: the object could not be put in the agent's inventory";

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

/// A script whose handler says nothing, and deliberately **not** one of the
/// seventeen above: it is no block's recording, it names no fixture file, and
/// [`dto_rigs`] does not grow with it. A session is here for the script thread
/// to hold and carry a shout to, not for its output, which is why the handler is
/// empty: the session then contributes nothing to the log, so the one
/// debug-channel line [`dto_shout`] reads is the refusal's and not the script's
/// own.
///
/// The same text as the local `QUIET` of
/// `a_successful_take_holds_its_answer_while_the_queues_own_post_is_refused`,
/// hoisted here so the two do not drift: that test holds the session to retire
/// it, these two to hear a refusal through it.
const DTO_SRC_SILENT: &str = "default {\n    state_entry()\n    {\n    }\n}\n";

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

/// The region ini the frame opens on, as the damage replay's frame carries,
/// plus the one key the shared test default carries and this door does not
/// get from it: `[InWorldz.Phlox] ChatThrottle = false`.
///
/// A throttled `llSay` parks the script that said it, as the pin's `ChatSleep`
/// parks it (`LSLSystemAPI.cs` 257-261 at Pin10 `7dbaf74dd6`) and as its
/// scheduler takes a `Sleeping` script off the run queue
/// (`PhloxExecutionScheduler.cs` 1458, 1492-1495 at Pin10), and the pin's own
/// default for the switch is true (`PhloxEngine.cs` 185, 304). The recordings
/// this file compares against were taken by `RunDtoSection` under `DtoHarness`
/// in `tools/script-oracle/Sets/DerezTransferOwnership.cs`, which leaves the
/// switch at the pin's default and pumps past the pause until every line a
/// block owes has been said and the run has reached `Waiting`, holds one fixed
/// window, and then requires `Waiting` again: a recording is of a run that
/// completed, with the pause cleared. The replays here drive the frame's
/// region-start entry with no frame loop behind it, so nothing clears the
/// pause and the park is the end of the drive. With the switch left at the
/// pin's default every block that says leaves the 15 ms and the start answers
/// not finished, so the say count, the block's kind and the drive's own
/// readout all disagree, and the disagreement is about the pause and not about
/// the answer. That is why `TerrainFrame`'s default config carries the key
/// off, in one place rather than in every replay; this door builds its own ini
/// and takes it here. The runs that are about the pause build their own config
/// and set the key themselves, on and off.
fn dto_config() -> Config {
    Config::parse("[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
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
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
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

/// Arm a session for `DTO_ITEM` on a side frame, so the frame's own shouts have
/// somewhere to land. The log the caller hands in is what the sink fills.
///
/// A refusal's chat half is observable only through a started script. The frame
/// posts the line to the script thread (`Scene::shout_transfer_refusal`), the
/// thread's `Command::PostShout` arm delivers it to the held session's sink on
/// `DEBUG_CHANNEL`, and an item the thread holds no session for loses the line
/// with its event — which is the pin's own behaviour for a script the region let
/// go, and the reason a side test that raises the transfer straight on the frame
/// hears nothing. Arming one here is what lets the two copy-leg tests below read
/// the line their door is supposed to post.
///
/// The source is [`DTO_SRC_SILENT`], so the session says nothing of its own and
/// the log holds the shout alone.
fn dto_arm_session(frame: &TerrainFrame, log: &DtoSays, what: &str) {
    let sink = dto_sink_on(log, what);
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(DTO_ITEM),
                part_id: Uuid::from_u128(DTO_HOST_PART),
                asset_id: Uuid::nil(),
            },
            DTO_SRC_SILENT.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "{what}: the silent script did not start, so no session holds the shout the refusal posts: {outcome:?}"
    );
    let thread = dto_thread(frame);
    assert!(
        thread
            .session_state(Uuid::from_u128(DTO_ITEM))
            .expect("the thread answered")
            .is_some(),
        "{what}: the start held no session for the item the refusal shouts on, so the line has nowhere to land"
    );
}

/// The one debug-channel shout the log holds, waited for as the frame's own
/// answers are waited for.
///
/// The post queues on the script thread's command loop while the frame answers
/// the refusal on its own, so the line lands after the answer and a test that
/// read the log the instant `rx` delivered would sometimes read it empty. The
/// poll is [`DTO_POLL`] long as the other waits here are; a second shout is a
/// failure by name rather than a first-one-wins, because the pin's door posts
/// one line and one only.
fn dto_shout(log: &DtoSays, what: &str) -> Vec<u8> {
    let deadline = Instant::now() + DTO_POLL;
    loop {
        let shouts: Vec<Vec<u8>> = dto_takes(log, 0)
            .iter()
            .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
            .map(|(_, message)| message.clone())
            .collect();
        if let Some(first) = shouts.first() {
            assert_eq!(
                shouts.len(),
                1,
                "{what}: the refusal posted {} debug-channel shouts and the pin's door posts one; the first was {:?}",
                shouts.len(),
                String::from_utf8_lossy(first)
            );
            return first.clone();
        }
        if Instant::now() >= deadline {
            panic!(
                "{what}: the frame posted no debug-channel shout for the refusal in ten seconds"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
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

/// The region's copy worker, as a test stands in for one (Q451). The TAKE and
/// COPY legs of the three-argument form park the call on that worker's verdict,
/// and the frame a block runs on has no worker behind it, so the test takes the
/// frame's own inbox — the receiver the region's startup hands its worker — and
/// answers every job with the verdict a copy that ran earns. Dropping the inbox
/// instead is the pin's missing inventory access module: the channel closes,
/// the leg answers 10636's refusal and the object stays.
struct DtoCopier<'a> {
    frame: &'a TerrainFrame,
    inbox: crate::take::TakeInbox,
}

impl<'a> DtoCopier<'a> {
    /// Take the frame's inbox, the way the region's copy worker takes it.
    fn install(frame: &'a TerrainFrame) -> Self {
        Self {
            frame,
            inbox: frame.take_inbox().expect("the frame holds one take inbox"),
        }
    }

    /// Answer every job the queue holds with `copied`, the verdict the worker
    /// posts for a copy whose bundles all copied or for one that failed. A job
    /// no parked call waits for is the viewer's own derez door's, and the frame
    /// drops its verdict; none rides a block here, because no block derez's
    /// through the queue.
    fn answer(&mut self, copied: bool) {
        while let Ok(job) = self.inbox.try_recv() {
            self.verdict(&job, copied);
        }
    }

    /// Post one job's verdict on the frame's request channel. A job with no
    /// identifier is the viewer's own derez door's, which asks for none, and
    /// the frame drops its verdict; only a parked transfer's is answered.
    fn verdict(&self, job: &crate::take::TakeJob, copied: bool) {
        let Some(call) = job.call else {
            return;
        };
        self.frame
            .take_verdict(call, copied)
            .unwrap_or_else(|error| panic!("the frame refused the copy verdict: {error}"));
    }

    /// Wait for the one job the queue holds and hand it back for a verdict of
    /// the caller's own, bounded as [`dto_await`] is: the frame thread sends it
    /// after the call parks, and a verdict posted before then answers nobody.
    fn job(&mut self, what: &str) -> crate::take::TakeJob {
        let deadline = Instant::now() + DTO_POLL;
        loop {
            if let Ok(job) = self.inbox.try_recv() {
                return job;
            }
            if Instant::now() >= deadline {
                panic!("{what}: the frame put no derez job on the queue in ten seconds");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Wait for the block to settle: the log holding at least the pin's say count
/// and the session reading the state the block's kind promises — gone for the
/// two `recordsState` blocks, whose scripts end with their calls, `Waiting`
/// for the fifteen the pin reads its queue off. The poll is the pin's
/// `PumpUntil`, bounded as `damage_health_replay.rs`'s run-state waits are.
/// Every pass answers the copy queue first, so the two blocks whose legs ride
/// the region's copy worker settle on a verdict instead of on the ten-second
/// bound.
fn dto_await(
    thread: &ScriptThread,
    log: &DtoSays,
    rig: &DtoRig,
    what: &str,
    copier: &mut DtoCopier,
) {
    let deadline = Instant::now() + DTO_POLL;
    loop {
        copier.answer(true);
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
    // The copy worker's stand-in, taken before the script starts: the two copy
    // legs park on its verdict, and the queue is the frame's to answer.
    let mut copier = DtoCopier::install(&frame);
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

    dto_await(&thread, &log, rig, what, &mut copier);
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

/// The three-argument form's own request, as the lane worker sends it, and the
/// channel the frame answers the pin's code on. A leg whose copy ran on the
/// region's worker answers nothing until its verdict arrives, so the receiver is
/// the witness of whether the call was answered inside the request or parked.
fn dto_transfer(frame: &TerrainFrame, agent: &str, flags: i32) -> mpsc::Receiver<i32> {
    dto_transfer_from(frame, agent, flags, Uuid::from_u128(DTO_ITEM))
}

/// The same request from a named script's own item (Q451): two parked calls on
/// one root are two scripts' calls, and the frame tells them apart by the
/// identifier it gives each, not by the root they park on.
fn dto_transfer_from(
    frame: &TerrainFrame,
    agent: &str,
    flags: i32,
    item: Uuid,
) -> mpsc::Receiver<i32> {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::TransferOwnership {
            host: Uuid::from_u128(DTO_HOST_PART),
            agent: agent.as_bytes().to_vec(),
            flags,
            options_nonempty: false,
            item,
            reply: tx,
        })
        .expect("the frame is running");
    rx
}

/// Two parked calls on one root (Q451's first review point): a COPY and then a
/// TAKE, each from its own script's item, both held on the region's queue. The
/// pin checks each call's own returned items at 10642 and deletes only for that
/// call's successful TAKE at 10650, so the COPY's success answers 0 and leaves
/// the object under its own owner, and the TAKE's failure answers -6 and leaves
/// it there too.
///
/// Keying the parked call by its root instead lets the second replace the
/// first: the COPY's reply disconnects, the TAKE answers on the COPY's verdict,
/// and the delete 10650 owes the TAKE runs for a call whose copy never landed —
/// the object goes while the script that asked for it is told the copy worked.
#[test]
fn two_calls_on_one_root_answer_their_own_verdicts() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    let mut copier = DtoCopier::install(&frame);

    // The COPY first and the TAKE after it. Neither is answered: the object is
    // with both calls until their own verdicts land.
    let copy_rx = dto_transfer_from(
        &frame,
        DTO_TARGET_TEXT,
        DTO_FLAG_COPY,
        Uuid::from_u128(DTO_ITEM),
    );
    let take_rx = dto_transfer_from(
        &frame,
        DTO_TARGET_TEXT,
        DTO_FLAG_TAKE,
        Uuid::from_u128(DTO_ITEM_TWO),
    );
    assert!(
        copy_rx.recv_timeout(DTO_SETTLE).is_err(),
        "the parked COPY answered before any verdict arrived"
    );
    assert!(
        take_rx.recv_timeout(DTO_SETTLE).is_err(),
        "the parked TAKE answered before any verdict arrived"
    );

    // Two jobs, two legs, and two identifiers: the witness that the frame did
    // not fold the second call into the first's.
    let first = copier.job("a parked transfer");
    let second = copier.job("the other parked transfer");
    let (copy_job, take_job) = if first.action == crate::take::DerezAction::TakeCopy {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(
        copy_job.action,
        crate::take::DerezAction::TakeCopy,
        "the COPY leg did not put a copy job on the queue"
    );
    assert_eq!(
        take_job.action,
        crate::take::DerezAction::Take,
        "the TAKE leg did not put a take job on the queue"
    );
    assert_ne!(
        copy_job.call, take_job.call,
        "the frame gave two parked calls on one root the same identifier, so the second replaced the first's reply"
    );

    // The COPY's copy ran and the TAKE's did not (10642, per call).
    copier.verdict(&copy_job, true);
    copier.verdict(&take_job, false);

    assert_eq!(
        copy_rx
            .recv_timeout(DTO_WAIT)
            .expect("the COPY's verdict did not answer the parked COPY"),
        DTO_ANSWER_OK,
        "10650's `if (take)` leaves a successful COPY at 0"
    );
    assert_eq!(
        take_rx
            .recv_timeout(DTO_WAIT)
            .expect("the TAKE's verdict did not answer the parked TAKE"),
        DTO_ANSWER_NO_PERMS,
        "10647 refuses the TAKE whose copy did not land, and the COPY's success is not the TAKE's answer"
    );
    assert!(
        frame.objects.local_id_of_uuid(host).is_some(),
        "the object left the region while a call parked on it was still unanswered (10642 before 10650)"
    );
    assert!(
        frame.objects.describe(host_local).is_some(),
        "the object stopped being described while both calls were still parked on it"
    );
    let (_part, root) = frame
        .objects
        .parts_of(host_local)
        .expect("the kept host's parts");
    assert_eq!(
        root.owner_id,
        Uuid::from_u128(DTO_OWNER),
        "the COPY's success moved the object's owner, which 10650's `if (take)` does not"
    );
}

/// A TAKE whose copy ran (Q451's first review point): the pin's body waits for
/// `CopyToInventory` (10642 at Pin10 `7dbaf74dd6`) and deletes only once it
/// returned (10650), so the object is in the region and the call unanswered
/// while the copy runs, and both follow the verdict. Ferroan's copy runs on the
/// region's worker, and this is the leg that asked for its answer.
#[test]
fn the_take_leg_removes_the_object_only_once_the_copy_verdict_arrives() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    let mut copier = DtoCopier::install(&frame);

    let rx = dto_transfer(&frame, DTO_TARGET_TEXT, 2);
    // The call is parked, and the object is with it: a removal ahead of the copy
    // would take the object the agent's inventory copy is made of.
    assert!(
        rx.recv_timeout(DTO_SETTLE).is_err(),
        "the parked TAKE answered before the copy ran"
    );
    assert!(
        frame.objects.local_id_of_uuid(host).is_some(),
        "the TAKE removed the object before its copy ran (10642 before 10650)"
    );
    assert!(
        frame.objects.describe(host_local).is_some(),
        "the TAKE stopped describing the object before its copy ran"
    );

    copier.answer(true);
    assert_eq!(
        rx.recv_timeout(DTO_WAIT)
            .expect("the verdict did not answer the parked TAKE"),
        DTO_ANSWER_OK,
        "the pin's 10650 answers 0 for a TAKE whose copy ran"
    );
    assert!(
        frame.objects.local_id_of_uuid(host).is_none(),
        "a TAKE whose copy ran did not remove the object (10650)"
    );
    assert!(
        frame.objects.describe(host_local).is_none(),
        "a TAKE whose copy ran left the object described"
    );
}

/// A copy that failed (10645-10649): the object stays under its own owner and
/// the call is refused with the pin's -6 and its own shout line, which is the
/// one the missing module does not carry.
///
/// The line is read off a started session's sink, not only answered for: both
/// refusal doors return `DTO_ANSWER_NO_PERMS`, so the code alone cannot tell
/// 10647's line from 10638's, and the shout below is what makes a swap between
/// the two fail rather than pass.
#[test]
fn a_failed_copy_keeps_the_object_and_answers_the_pins_no_perms() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    let mut copier = DtoCopier::install(&frame);
    let log: DtoSays = Arc::new(Mutex::new(Vec::new()));
    dto_arm_session(&frame, &log, "a failed copy");

    let rx = dto_transfer(&frame, DTO_TARGET_TEXT, 2);
    let job = copier.job("a failed copy");
    assert!(
        job.call.is_some(),
        "a parked transfer's job did not carry the identifier the call answers on"
    );
    copier.verdict(&job, false);
    assert_eq!(
        rx.recv_timeout(DTO_WAIT)
            .expect("the verdict did not answer the parked TAKE"),
        DTO_ANSWER_NO_PERMS,
        "10647's refusal is the pin's answer for a copy that did not land"
    );
    assert!(
        frame.objects.local_id_of_uuid(host).is_some(),
        "a failed copy removed the object the pin keeps (10645-10649)"
    );
    assert!(
        frame.objects.describe(host_local).is_some(),
        "a failed copy left the object undescribed"
    );
    let (_part, root) = frame
        .objects
        .parts_of(host_local)
        .expect("the kept host's parts");
    assert_eq!(
        root.owner_id,
        Uuid::from_u128(DTO_OWNER),
        "a failed copy moved the object's owner"
    );
    // The chat half, which is the only thing that separates this door from the
    // missing module's: 10647's line and not 10638's. The expectation is the
    // production construction applied to the pin's literal, so the prefix is
    // witnessed where it is built and the body is the literal's alone.
    let shout = dto_shout(&log, "a failed copy");
    assert_eq!(
        shout,
        crate::notecard::script_error_shout(DTO_SHOUT_REFUSED).as_bytes(),
        "a failed copy posts 10647's line and not the missing module's 10638: {:?}",
        String::from_utf8_lossy(&shout)
    );
}

/// A region with no copy worker at all (10636-10640): the inventory or the
/// asset service URI is missing, the pin's `IInventoryAccessModule` is null, and
/// the call is refused inside itself with -6 and 10638's own line. Ferroan's
/// counterpart is a closed take channel, which is also what dropping the
/// frame's inbox does — the receiver the region's worker would hold.
///
/// As in the failed-copy test beside it, the line is read off a started
/// session's sink and not only answered for: -6 is both doors' answer, so the
/// shout below is what separates 10638's from 10647's.
#[test]
fn a_region_with_no_copy_worker_keeps_the_object_and_answers_the_pins_refusal() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);
    // The session the refusal shouts through, armed before the worker's receiver
    // goes: the two are unrelated, and arming it first keeps the drop the last
    // thing standing between the call and the pin's null module.
    let log: DtoSays = Arc::new(Mutex::new(Vec::new()));
    dto_arm_session(&frame, &log, "a region with no copy worker");
    // The worker's receiver, dropped: the pin's null module.
    drop(frame.take_inbox());

    let rx = dto_transfer(&frame, DTO_TARGET_TEXT, 2);
    assert_eq!(
        rx.recv_timeout(DTO_WAIT).expect("the refused leg answered"),
        DTO_ANSWER_NO_PERMS,
        "10636's refusal is the pin's answer with no inventory access module"
    );
    assert!(
        frame.objects.local_id_of_uuid(host).is_some(),
        "a refused copy leg removed the object"
    );
    assert!(
        frame.objects.describe(host_local).is_some(),
        "a refused copy leg left the object undescribed"
    );
    // The chat half: 10638's line and not 10647's. This is the door the
    // failed-copy test's assertion is the other half of, and between the two a
    // swap of the two `DerezRefusal` arms' texts fails twice over.
    let shout = dto_shout(&log, "a region with no copy worker");
    assert_eq!(
        shout,
        crate::notecard::script_error_shout(DTO_SHOUT_NO_MODULE).as_bytes(),
        "a region with no copy worker posts 10638's line and not the failed copy's 10647: {:?}",
        String::from_utf8_lossy(&shout)
    );
}

/// The four owner tests read the group's **live** root owner
/// (`SceneObjectGroup.cs` 2062-2067's `m_rootPart.OwnerID`, read at
/// `LSLSystemAPI.cs` 6585, 21629, 21688 and 10628 at Pin10), not the startup
/// row `describe` answers: a transfer writes the new owner to the runtime layer
/// the store's snapshot never consults, so an object its owner transferred away
/// still has to answer that owner's own calls.
///
/// The legs run in one order, because only one of them folds. Every transfer
/// below moves the live root and the part's own owner together and leaves the
/// snapshot on the script's owner, so the comparison the pin's body makes is
/// the one that decides; and the flags-0 leg's `GiveToTempWearer` folds every
/// part's masks under the next-owner word (`ApplyNextOwnerPermissions`,
/// `SceneObjectPart.cs` 5645-5653), the rig's part carrying no next-owner word
/// of its own, so the fold takes the transfer bit at 21679 with it. The
/// one-argument leg reads that bit and runs ahead of the fold; the void derez
/// reads no mask and runs behind it.
#[test]
fn the_owner_tests_read_the_live_root_after_a_transfer() {
    let frame = dto_side_frame(Some(DTO_MASKS_ALL), &[]);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let _feed = dto_rooted(&frame, dto_target(), DTO_AT_TARGET);

    // 21688: the host moves to the seated agent, and answers 1 on the seeded
    // owner it reads before the write.
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_TARGET)],
            Vec::new(),
        ),
    );
    assert_eq!(dto_int(&answer, "the first one-argument transfer"), 1);

    // 21688 again, a second owner over the live one: the write answers 1 for
    // the owner the live root names and 0 for the one the startup row names.
    // The form has no presence test, so the agent it deeds to need not be in
    // the region — the recording's own absent-1arg section says as much.
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_ABSENT)],
            Vec::new(),
        ),
    );
    assert_eq!(
        dto_int(&answer, "the second one-argument transfer"),
        1,
        "21688's owner test read the previous owner of a stored object"
    );

    // 10628: the same object, now the absent agent's, transfers to the seated
    // agent by the three-argument form — which the startup row's owner would
    // refuse. This is the leg that folds, so nothing reading a mask follows it.
    let rx = dto_transfer(&frame, DTO_TARGET_TEXT, 0);
    assert_eq!(
        rx.recv_timeout(DTO_WAIT)
            .expect("the frame answered the flags-0 transfer"),
        DTO_ANSWER_OK,
        "10628's owner test read the previous owner of a stored object and refused the seated agent's own transfer"
    );

    // 6585: the void form deletes by the same live read, so the host leaves.
    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_HOST_PART)],
            Vec::new(),
        ),
    );
    dto_void(&answer, "the void derez of the transferred host");
    assert!(
        frame.objects.local_id_of_uuid(host).is_none(),
        "6585's owner test read the previous owner of a stored object and refused the new owner's own derez"
    );
    assert!(
        frame.objects.describe(host_local).is_none(),
        "the derez left the transferred host described"
    );
}

/// 21629's owner test, the one the rig's host cannot reach: the two-argument
/// form's rezzer test (21630) compares the target root's rezzer against the host
/// part's uuid and the host root's uuid, and the scripted prim enters with the
/// constructor's rezzer — the script owner's — so this frame gives the prim its
/// own uuid as its rezzer, the one shape that gets past it.
#[test]
fn the_two_argument_derez_reads_the_live_root_after_a_transfer() {
    let host = dto_blank_part(
        DTO_HOST_PART,
        DTO_OWNER,
        "own-box",
        DTO_AT_HOST,
        DTO_HOST_PART,
        DTO_MASKS_ALL,
    );
    let frame = dto_frame(vec![dto_group(vec![host])]);
    let host_uuid = Uuid::from_u128(DTO_HOST_PART);
    let host_local = frame
        .objects
        .local_id_of_uuid(host_uuid)
        .expect("the scripted prim entered the scene");

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_TRANSFER_OWNERSHIP_DEST,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_TARGET)],
            Vec::new(),
        ),
    );
    assert_eq!(dto_int(&answer, "the one-argument transfer"), 1);

    let answer = dto_call(
        &frame,
        dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_HOST_PART)],
            vec![0],
        ),
    );
    assert_eq!(
        dto_int(&answer, "the two-argument derez of the transferred host"),
        1,
        "21629's owner test read the previous owner of a stored object and refused the new owner's own derez"
    );
    assert!(
        frame.objects.local_id_of_uuid(host_uuid).is_none(),
        "21629's derez answered 1 and left the object"
    );
    assert!(
        frame.objects.describe(host_local).is_none(),
        "21629's derez left the object described"
    );
}

/// MAKE_TEMP starts the object's lifetime on the **first** transition to the
/// bit only (`SceneObjectPart.cs` 2158-2169's `AddFlag` calls `ResetExpire`
/// when `(m_flags & flag) == 0`, 2153-2156 and 2165 stamping 60 seconds), and
/// `Scene.CleanTempObjects` (`Scene.cs` 6010-6030 at Pin10) deletes what the
/// clock reached once nothing sits on it (6024). A second call therefore leaves
/// a running clock alone: the box dies 60 seconds after the first, not the last.
///
/// The clock and the sweep are Q849's, and the sweep has its own cases in
/// `tests/temp_objects.rs`: the deadline lives in `StoredScene::temp_expiry`, in
/// the ticks `ResetExpire`'s minute is added to, and this row's leg writes it
/// through the stored scene's own flag-transition rule rather than through a
/// stamp of its own. What no other case reaches is the leg's half of that
/// hand-over — that a script's MAKE_TEMP arms the table at all, and arms it
/// once.
#[test]
fn make_temp_starts_the_lifetime_once_and_the_sweep_deletes_what_expired() {
    let interest = crate::culling::settings(true, false, 5000.0, 32.0);
    let mut scene = object_scene(
        vec![
            dto_group(vec![dto_blank_part(
                DTO_HOST_PART,
                DTO_OWNER,
                "own-box",
                DTO_AT_HOST,
                DTO_OWNER,
                DTO_MASKS_ALL,
            )]),
            dto_group(vec![dto_blank_part(
                DTO_TEMP_BOX,
                DTO_OWNER,
                "temp-box",
                DTO_AT_STRIDE_0,
                DTO_HOST_PART,
                DTO_MASKS_ALL,
            )]),
        ],
        interest,
    );
    let temp = Uuid::from_u128(DTO_TEMP_BOX);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let temp_local = scene
        .objects
        .local_id_of_uuid(temp)
        .expect("the temporary box entered the scene");
    let make_temp = |scene: &mut Scene| {
        scene.scene_derez_object_flags(&dto_text_call(
            SCENE_DEREF_OBJECT_FLAGS,
            DTO_HOST_PART,
            DTO_ITEM,
            vec![dto_key_bytes(DTO_TEMP_BOX)],
            vec![DTO_DEREF_MAKE_TEMP],
        ))
    };

    // Q849's table holds the deadline in the ticks `ResetExpire`'s minute is
    // added to, and the leg writes it through the stored scene's own
    // flag-transition rule and not through a stamp of its own.
    let second = crate::persist::TICKS_PER_SECOND;
    let before = crate::viewer_cache::utc_ticks();
    assert_eq!(dto_int(&make_temp(&mut scene), "the first MAKE_TEMP"), 1);
    let after = crate::viewer_cache::utc_ticks();
    let stamped = scene
        .objects
        .temp_expiry_ticks(temp_local)
        .unwrap_or_else(|| panic!("the first MAKE_TEMP did not start the object's lifetime"));
    assert!(
        stamped >= before + crate::persist::TICKS_PER_MINUTE - second
            && stamped <= after + crate::persist::TICKS_PER_MINUTE + second,
        "the lifetime the pin stamps is 60 seconds from the call, and the table holds {stamped} against {before} and {after}"
    );

    // A repeated call: the bit is already on, so `AddFlag` does not reset the
    // expiry and the object dies 60 seconds after the first call.
    std::thread::sleep(Duration::from_millis(2));
    assert_eq!(dto_int(&make_temp(&mut scene), "the repeated MAKE_TEMP"), 1);
    assert_eq!(
        scene.objects.temp_expiry_ticks(temp_local),
        Some(stamped),
        "a repeated MAKE_TEMP restarted the object's lifetime"
    );

    // The sweep the table reached, with nothing sitting on the box: Q849's own
    // walk over the deadline this leg wrote, aged past it the way the pin's
    // `RootPart.Expires <= now` (6024) reads a minute that has run.
    scene
        .objects
        .set_temp_expiry_for_test(temp_local, crate::viewer_cache::utc_ticks() - 1);
    scene.clean_temp_objects();
    assert!(
        scene.objects.local_id_of_uuid(temp).is_none(),
        "an expired unoccupied temporary object did not leave the region (Scene.cs 6024)"
    );
    assert!(
        scene.objects.describe(temp_local).is_none(),
        "the expired temporary object is still described"
    );
    assert!(
        scene.objects.temp_expiry_ticks(temp_local).is_none(),
        "the expired entry stayed in the table"
    );
    assert!(
        scene.objects.local_id_of_uuid(host).is_some(),
        "the sweep took the host with it: only the temporary box's deadline ran"
    );
}

/// A region restart restores the temporary bit with the row and no expiry with
/// it, so the restored root is already expired on the pin's clock and leaves at
/// the region's first sweep. `SceneObjectPart.m_expires` is a plain `DateTime`
/// field with no initialiser, so it defaults to `DateTime.MinValue`
/// (`SceneObjectPart.cs` 562 at Pin10 `7dbaf74dd6`), and the only two writers
/// of it in the whole tree are `ResetExpire` (2153-2156) and its two callers —
/// `AddFlag`, on the bit's 0→1 transition (2158-2169), and `FromXml`, on the
/// archive path (2588-2590). The database restore reaches neither:
/// `LoadPrimsFromStorage` (`Scene.cs` 2466-2487) hands every row it read to
/// `AddRestoredSceneObject` (2777-2788, which writes no flag and no expiry),
/// and the row builders set `ObjectFlags` and no expiry column
/// (`MySQLSimulationData.cs` `BuildPrim` 1060-1092, the same in the SQLite and
/// PGSQL providers). `CleanTempObjects` (6010-6030) then deletes a temporary,
/// unoccupied group whose `RootPart.Expires <= now` (6024), and `MinValue` is
/// behind every clock.
///
/// The seed therefore stands at admission and not inside the sweep, and the
/// second half below is why: a root that takes the bit **after** admission has
/// a transition for `AddFlag`'s rule to see and is given the 60 seconds it
/// stamps, so a sweep reading "a bit with no deadline means expired" would
/// delete that root at once and this case would pass for the wrong reason.
/// Both halves are asserted here — the restored box leaves on the first sweep
/// and the box a script marks temporary on that same sweep stays with its own
/// minute — and so is the third: a MAKE_TEMP on the restored box answers 1,
/// the shim's own answer at `LSLSystemAPI.cs` 21636-21640, without restarting
/// a deadline the pin's `AddFlag` left alone at 2166.
#[test]
fn a_restored_temporary_root_leaves_on_the_first_sweep_a_marked_one_does_not() {
    let interest = crate::culling::settings(true, false, 5000.0, 32.0);
    let mut restored = dto_blank_part(
        DTO_RESTORED_BOX,
        DTO_OWNER,
        "restored-box",
        DTO_AT_STRIDE_0,
        DTO_HOST_PART,
        DTO_MASKS_ALL,
    );
    // The bit the stored row carries, set before the scene opens and so with no
    // clock of its own to open with.
    restored.flags |= crate::prim_flags::TEMPORARY_ON_REZ;
    let mut scene = object_scene(
        vec![
            dto_group(vec![dto_blank_part(
                DTO_HOST_PART,
                DTO_OWNER,
                "own-box",
                DTO_AT_HOST,
                DTO_OWNER,
                DTO_MASKS_ALL,
            )]),
            dto_group(vec![restored]),
            dto_group(vec![dto_blank_part(
                DTO_MARKED_BOX,
                DTO_OWNER,
                "marked-box",
                DTO_AT_STRIDE_1,
                DTO_HOST_PART,
                DTO_MASKS_ALL,
            )]),
        ],
        interest,
    );
    let restored_uuid = Uuid::from_u128(DTO_RESTORED_BOX);
    let marked_uuid = Uuid::from_u128(DTO_MARKED_BOX);
    let restored_root = scene
        .objects
        .local_id_of_uuid(restored_uuid)
        .expect("the restored box entered the scene");
    let marked_root = scene
        .objects
        .local_id_of_uuid(marked_uuid)
        .expect("the box a script marks entered the scene");

    // The deadline admission stood over the admitted store. It is behind the
    // clock, which is what `RootPart.Expires <= now` (6024) reads of a
    // `DateTime.MinValue` the database never wrote.
    let seeded = scene
        .objects
        .temp_expiry_ticks(restored_root)
        .unwrap_or_else(|| {
            panic!(
                "a root restored with the temporary bit and no deadline of its own \
                 is not a candidate of the sweep, and nothing else will ever retire it"
            )
        });
    let now = crate::viewer_cache::utc_ticks();
    assert!(
        seeded <= now,
        "the restored box's deadline {seeded} is not behind the clock {now}, so the \
         first sweep cannot have reached it"
    );
    assert!(
        scene.objects.temp_expiry_ticks(marked_root).is_none(),
        "admission gave a box no stored row marked temporary a deadline of its own"
    );

    let make_temp = |scene: &mut Scene, key: u128, what: &str| {
        assert_eq!(
            dto_int(
                &scene.scene_derez_object_flags(&dto_text_call(
                    SCENE_DEREF_OBJECT_FLAGS,
                    DTO_HOST_PART,
                    DTO_ITEM,
                    vec![dto_key_bytes(key)],
                    vec![DTO_DEREF_MAKE_TEMP],
                )),
                what
            ),
            1,
            "the MAKE_TEMP flag did not mark {what} temporary"
        );
    };
    // The reviewer's own call on the restored box: the bit is already on, so
    // the pin's `AddFlag` stamps nothing (2166) and the deadline admission
    // stood is the one that runs.
    make_temp(&mut scene, DTO_RESTORED_BOX, "the restored box");
    assert_eq!(
        scene.objects.temp_expiry_ticks(restored_root),
        Some(seeded),
        "the MAKE_TEMP on an already-temporary box restarted its deadline"
    );
    // The box marked temporary after admission, on the call's own 60 seconds.
    let before = crate::viewer_cache::utc_ticks();
    make_temp(&mut scene, DTO_MARKED_BOX, "the box a script marks");
    let after = crate::viewer_cache::utc_ticks();
    let marked_until = scene
        .objects
        .temp_expiry_ticks(marked_root)
        .unwrap_or_else(|| panic!("the MAKE_TEMP did not start the marked box's lifetime"));
    let second = crate::persist::TICKS_PER_SECOND;
    assert!(
        marked_until >= before + crate::persist::TICKS_PER_MINUTE - second
            && marked_until <= after + crate::persist::TICKS_PER_MINUTE + second,
        "the marked box's deadline {marked_until} is not 60 seconds from the call, \
         between {before} and {after}"
    );

    // One sweep past the open, with nothing sitting on either box.
    scene.clean_temp_objects();
    assert!(
        scene.objects.local_id_of_uuid(restored_uuid).is_none(),
        "a temporary box the region restored lived past its first sweep (Scene.cs 6024)"
    );
    assert!(
        scene.objects.temp_expiry_ticks(restored_root).is_none(),
        "the restored box's expired entry stayed in the table"
    );
    assert!(
        scene.objects.local_id_of_uuid(marked_uuid).is_some(),
        "the sweep took the box a script marked temporary with the restored one: \
         its own 60 seconds had not run"
    );
    assert_eq!(
        scene.objects.temp_expiry_ticks(marked_root),
        Some(marked_until),
        "the refused box lost its deadline"
    );
}

/// The flags-0 leg's `SetOwner` (3981 at Pin10 `7dbaf74dd6`, over
/// `SceneObjectGroup.cs` 3918-3929) carries the **recipient's** active group
/// into every part's `GroupID`. The pin reads that off the wearer's controlling
/// client view, and Ferroan holds two carriers of it: an NPC's is its seat
/// record's, written from its create input, and a viewer's is the group the
/// region's circuit posted beside the 387 it sent (`frame/scene_active_group.rs`,
/// Q451's review FIX B). The deed to nil group is the divergence this witness
/// refuses for an NPC, and
/// `the_flags_zero_leg_deeds_a_viewer_to_its_posted_group` the one it refuses
/// for a viewer.
#[test]
fn the_flags_zero_leg_deeds_the_object_to_the_recipients_own_group() {
    let interest = crate::culling::settings(true, false, 5000.0, 32.0);
    let mut scene = object_scene(
        vec![dto_group(vec![dto_blank_part(
            DTO_HOST_PART,
            DTO_OWNER,
            "own-box",
            DTO_AT_HOST,
            DTO_OWNER,
            DTO_MASKS_ALL,
        )])],
        interest,
    );
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = scene
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    let npc = Uuid::from_u128(DTO_NPC);
    assert_eq!(
        create_npc(
            &mut scene,
            npc_input(Some(npc), "Probe", "Npc", DTO_AT_TARGET)
        ),
        Some(npc),
        "the NPC recipient did not seat"
    );
    let group = scene
        .npcs
        .get(&npc)
        .expect("the NPC's record")
        .active_group_id;
    assert_ne!(
        group,
        Uuid::nil(),
        "the fixture's NPC carries no group, so the deed cannot witness one"
    );

    let verdict = scene.ll_transfer_ownership(
        host,
        npc.to_string().into_bytes(),
        0,
        false,
        Uuid::from_u128(DTO_ITEM),
    );
    assert!(
        matches!(verdict, TransferVerdict::Value(DTO_ANSWER_OK)),
        "the flags-0 transfer to an NPC answered {verdict:?}, not the pin's 0"
    );
    let (_part, root) = scene
        .objects
        .parts_of(host_local)
        .expect("the host's parts");
    assert_eq!(
        root.owner_id, npc,
        "the deed did not move the object to the recipient"
    );
    assert_eq!(
        root.group_id, group,
        "3981 carries `wearer.ControllingClient.ActiveGroupId` into `SetOwner` (3928), and the deed dropped it to nil"
    );
}

/// One scene holding the flags-0 fixture's box, with `agent` seated as a viewer
/// the region has admitted and no group named for it yet — a fresh client
/// view's `ActiveGroupId` is the zero id until the first 387 says otherwise
/// (`LLClientView.cs` 3165-3168 at Pin10 `7dbaf74dd6`).
fn dto_viewer_scene(agent: Uuid) -> (Scene, u32) {
    let mut scene = object_scene(
        vec![dto_group(vec![dto_blank_part(
            DTO_HOST_PART,
            DTO_OWNER,
            "own-box",
            DTO_AT_HOST,
            DTO_OWNER,
            DTO_MASKS_ALL,
        )])],
        crate::culling::settings(true, false, 5000.0, 32.0),
    );
    let host = Uuid::from_u128(DTO_HOST_PART);
    let host_local = scene
        .objects
        .local_id_of_uuid(host)
        .expect("the scripted prim entered the scene");
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at(DTO_AT_TARGET), false, serials()),
    );
    (scene, host_local)
}

/// The flags-0 leg for a **viewer**, the carrier Q451's review FIX B added: the
/// group the region's circuit posted beside the 387 it sent this agent, stored
/// on the presence by `Scene::active_group` and read back by
/// `Scene::recipient_active_group`. Both halves run through the leg itself,
/// because the field's one reader is the deed and a witness that read the field
/// would prove nothing about what the deed carries.
///
/// The nil half is the pin's own and not a gap. `GiveToTempWearer` passes
/// `wearer.ControllingClient.ActiveGroupId` (3981), and a client view its region
/// never told a group carries the zero id, so the deed to no group is what the
/// pin deeds for a wearer with no group. The posted half is the fix: before it
/// the frame held no viewer's group at all, so every flags-0 deed to a viewer
/// dropped it to nil whether or not the region knew better.
#[test]
fn the_flags_zero_leg_deeds_a_viewer_to_its_posted_group() {
    const GROUP: u128 = 0x451_0000_0000_0000_0B70;
    let viewer = Uuid::from_u128(DTO_TARGET);
    let host = Uuid::from_u128(DTO_HOST_PART);
    let item = Uuid::from_u128(DTO_ITEM);

    // A viewer whose circuit named no group: the pin's zero `ActiveGroupId`.
    let (mut scene, host_local) = dto_viewer_scene(viewer);
    assert_eq!(
        scene
            .presences
            .get(&viewer)
            .expect("the seated viewer")
            .active_group,
        Uuid::nil(),
        "a seated presence starts at the zero group, as a fresh client view's `ActiveGroupId` does (3165-3168)"
    );
    let verdict =
        scene.ll_transfer_ownership(host, viewer.to_string().into_bytes(), 0, false, item);
    assert!(
        matches!(verdict, TransferVerdict::Value(DTO_ANSWER_OK)),
        "the flags-0 transfer to a viewer with no group posted answered {verdict:?}, not the pin's 0"
    );
    let (_part, root) = scene
        .objects
        .parts_of(host_local)
        .expect("the host's parts");
    assert_eq!(
        root.group_id,
        Uuid::nil(),
        "a viewer its region never told a group is deed to no group, which is what 3981's zero `ActiveGroupId` carries into `SetOwner` (3928)"
    );

    // The same viewer with the group its circuit's 387 named. The post is the
    // region's own door, so the leg reads what the wire carried.
    let group = Uuid::from_u128(GROUP);
    let (mut scene, host_local) = dto_viewer_scene(viewer);
    scene.active_group(viewer, group);
    assert_eq!(
        scene
            .presences
            .get(&viewer)
            .expect("the seated viewer")
            .active_group,
        group,
        "the post the circuit's 387 made did not land on the presence"
    );
    let verdict =
        scene.ll_transfer_ownership(host, viewer.to_string().into_bytes(), 0, false, item);
    assert!(
        matches!(verdict, TransferVerdict::Value(DTO_ANSWER_OK)),
        "the flags-0 transfer to a viewer with a group posted answered {verdict:?}, not the pin's 0"
    );
    let (_part, root) = scene
        .objects
        .parts_of(host_local)
        .expect("the host's parts");
    assert_eq!(
        root.group_id, group,
        "3981 carries `wearer.ControllingClient.ActiveGroupId` into `SetOwner` (3928), and the deed dropped the group the circuit posted to nil"
    );

    // A post for an agent the region holds no presence for lands nowhere and
    // seats nothing: the pin's write is guarded by the agent id it is sending
    // for (3164) and `SendScenePresenceUpdate`'s null check
    // (`GroupsModule.cs` 1515-1516) is the shape the frame's store takes.
    let stranger = Uuid::from_u128(DTO_ABSENT);
    scene.active_group(stranger, group);
    assert!(
        !scene.presences.contains_key(&stranger),
        "a post for an agent with no presence seated one, so the frame's store does not take the null check's shape"
    );
}

/// The retry's gate is the delete and not the caller's end: a call still
/// parked on the region's copy worker is never answered by
/// [`Scene::publish_deferred_transfers`], because answering it would publish
/// the result before its copy ran.
///
/// This witness used to stand on a second state, the store still holding the
/// caller's script end after a refused post, and Q841's retirement debt removed
/// it: `drain_script_ends` takes the whole batch off the store and a refused
/// post goes as one debt the script thread reads at the top of its own next
/// pass ahead of any command, so nothing is put back for a later frame to find
/// (`crates/ferroan-scene/src/frame/script_ends.rs`). What is left of the
/// withhold is this gate and the queue's own refusal, which is the witness
/// below.
///
/// The refusal raised here is none at all: this scene holds no script thread,
/// so `Scene::answer_after_teardown` takes its no-thread branch and the answer
/// goes out as soon as the gate opens.
#[test]
fn the_retries_gate_is_the_delete_and_not_the_callers_end() {
    let mut scene = bare_scene();
    let item = Uuid::from_u128(DTO_ITEM);
    /// The identifier the parked TAKE is held under. A hand-built scene holds
    /// no object to name one after.
    const CALL: u64 = 7;
    /// The root that call's delete would take.
    const ROOT: u32 = 7;
    let (tx, rx) = mpsc::channel();
    scene.pending_transfers.insert(
        CALL,
        // The verdict has not arrived, so the delete has not run: this is the
        // entry `Request::TransferOwnership` parks and not one a refused post
        // left behind.
        PendingTransfer {
            root: ROOT,
            item,
            take: true,
            deleted: false,
            reply: tx,
        },
    );

    scene.publish_deferred_transfers();
    assert!(
        rx.try_recv().is_err(),
        "the retry answered a call whose copy verdict had not arrived, so the result went out before its copy ran"
    );
    assert!(
        scene.pending_transfers.contains_key(&CALL),
        "the parked call left the frame's register of parked transfers"
    );

    // The state `take_verdict` leaves when the delete has run and the answer's
    // own post was refused, which is the only entry the retry answers on.
    scene
        .pending_transfers
        .get_mut(&CALL)
        .expect("the parked call left the register above")
        .deleted = true;

    scene.publish_deferred_transfers();
    assert_eq!(
        rx.recv_timeout(DTO_WAIT)
            .expect("the retry did not answer the parked TAKE"),
        DTO_ANSWER_OK
    );
    assert!(
        scene.pending_transfers.is_empty(),
        "the answered transfer stayed parked"
    );
}

/// The item the queue's filler ends name: one the region never held, so the
/// thread retires nothing and a filler spends a command slot and no more.
const DTO_FILLER_ITEM: u128 = 0x451_0000_0000_0000_01FE;

/// Back the script thread's command queue up until a post of its own is
/// refused — the one full state the scene crates can reach, and the way the
/// frame reaches it, since the frame's own post to that queue is
/// `ScriptThread::end_scripts` and it never waits.
///
/// The bound is a producer's rather than the queue's depth: the thread drains
/// commands as they are posted, so the number of accepted fills varies with the
/// host and the loop posts until the queue itself says no.
fn dto_backlog_queue(script: &ScriptThread) {
    let filler = ScriptUnload::unmarked(Uuid::from_u128(DTO_FILLER_ITEM));
    for _ in 0..1024 {
        match script.end_scripts(&[filler]) {
            Ok(()) => {}
            Err(StatsError::Backlog) => return,
            Err(other) => panic!("the command queue refused the filler end as {other:?}"),
        }
    }
    panic!("the command queue never refused a post, so it is not the depth it reports");
}

/// A successful TAKE whose retry's own post the script thread's command queue
/// refuses (Q451's review FIX D). The answer rides that thread's channel behind
/// the end the delete recorded, so the thread retires the session before the
/// value reaches the lane, and the pin's recording of the block
/// (`derez-transfer-ownership.txt:69-74`, which carries no `said` line at all)
/// shows the statement after the call never running. A value
/// published from the frame thread instead reaches the lane's queue while the
/// teardown still waits its turn, and this thread's pass order — its lane step
/// runs ahead of its command drain — applies that return against a session it
/// has not retired yet, so the deleted script resumes into the statement after
/// its own call.
///
/// This is the queue retry's own half, and it runs a real thread with a real
/// held session: the frame's drain posts the end while the queue still has
/// room, the thread's own loop is then held inside one command so nothing
/// drains while the queue is backed up, and the retry's post is refused for
/// sure rather than by a timing. Without the hold the refusal was a race — the
/// loop freed a slot between the filler's refusal and the retry's post, the
/// post was accepted and the register lost its entry while the answer still sat
/// behind the queue, and the test failed on its second standalone run (Q451's
/// review). The witness above is the retry's other gate and holds no thread: a
/// call whose verdict has not run the delete is never answered, whatever the
/// queue does.
#[test]
fn a_successful_take_holds_its_answer_while_the_queues_own_post_is_refused() {
    let mut scene = bare_scene();
    let item = Uuid::from_u128(DTO_ITEM);
    /// The identifier the parked TAKE is held under.
    const CALL: u64 = 8;
    /// The root its delete took. The retry reads the register alone, so no
    /// stored group has to answer for it.
    const ROOT: u32 = 8;

    let script = Arc::new(ScriptThread::start().expect("the script thread started"));
    let start = script
        .region_start(
            item,
            Uuid::nil(),
            DTO_SRC_SILENT.as_bytes(),
            REGION_START_ARRIVAL.change,
            true,
            Box::new(|_: RegionNote| {}) as RegionSink,
            StartRouting {
                object: Uuid::from_u128(DTO_HOST_PART),
                flags: 0,
                layout: shipped_layout(),
            },
            None,
        )
        .expect("the region start was accepted");
    assert!(
        start.queued_state_entry,
        "the start queued no state_entry, so the session below is not the one the frame's request would hold"
    );
    scene.script_clock.thread = Some(Arc::clone(&script));
    assert!(
        script
            .session_state(item)
            .expect("the thread answered")
            .is_some(),
        "the start held no session for the deleting script"
    );

    // Hold the thread's own loop inside one command before either post runs, so
    // the queue the retry's post meets is full for sure. The loop receives
    // nothing while it is held, so the fill below cannot be undone by a
    // consumer still running - which is what made this test pass and then fail
    // between runs when nothing held it (Q451's review): the consumer freed a
    // slot between the filler's refusal and the retry's post, the retry's post
    // was then accepted and the register lost its entry, while the answer sat
    // behind the queue and `rx.try_recv()` still read empty.
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    script
        .hold_worker(entered_tx, release_rx)
        .expect("the worker was held inside one command");
    entered_rx
        .recv()
        .expect("the worker announced the hold before the test filled the queue");

    // The frame's drain posts the end while the queue still has room, so the
    // answer's post meets a queue that already carries it. This is the post
    // `drain_script_ends` makes; the scene holds no stored group to record one
    // from and no shared runtime beside the thread, so the end travels unmarked
    // exactly as that drain's no-runtime arm sends it, and the thread is what
    // retires the session either way.
    script
        .end_scripts(&[ScriptUnload::unmarked(item)])
        .expect("the command queue took the end");

    // Now back the queue up, which is the state the retry's own post meets.
    dto_backlog_queue(&script);

    let (tx, rx) = mpsc::channel();
    scene.pending_transfers.insert(
        CALL,
        PendingTransfer {
            root: ROOT,
            item,
            take: true,
            deleted: true,
            reply: tx,
        },
    );

    scene.publish_deferred_transfers();
    assert!(
        rx.try_recv().is_err(),
        "the retry published the parked TAKE's answer from the frame thread while the thread's command queue was full, so the value could reach the lane ahead of the end the delete recorded and the deleted script resume"
    );
    assert!(
        scene.pending_transfers.contains_key(&CALL),
        "the transfer whose answer the queue refused left the frame's register of parked transfers"
    );

    // Release the loop. The queue drains on the thread's own loop from here and
    // a later frame's retry then answers, behind the end already posted and
    // ahead of nothing the session still needs: the retirement below and the
    // delivery above are the two halves the hold was there to make certain.
    let _ = release_tx.send(());
    let until = Instant::now() + DTO_WAIT;
    let answered = loop {
        scene.publish_deferred_transfers();
        if let Ok(value) = rx.try_recv() {
            break value;
        }
        assert!(
            Instant::now() < until,
            "the retry never answered the parked TAKE once the queue had drained"
        );
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(answered, DTO_ANSWER_OK);
    assert!(
        scene.pending_transfers.is_empty(),
        "the answered transfer stayed parked"
    );
    assert!(
        script
            .session_state(item)
            .expect("the thread answered")
            .is_none(),
        "the answer reached the lane while the session its delete ended was still held, so the deleted script could resume into the statement after its own call"
    );
    // `ScriptThread`'s own `Drop` stops the thread when this scope ends and the
    // scene's handle and this one have both gone.
    drop(scene);
}
