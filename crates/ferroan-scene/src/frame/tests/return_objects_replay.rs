// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q456's (P4.G7.4) return-object recording against the pin:
//! `fixtures/script-oracle/return-objects.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39: the frame owns
//! the scene state, and the calls the script makes are answered there, in frame
//! order). The two functions are `llReturnObjectsByOwner(key, integer)` and
//! `llReturnObjectsByID(list)`, whose pin bodies are `LSLSystemAPI.cs`
//! 14737-14816 and 14818-14874 at Pin10 `7dbaf74dd6`.
//!
//! The recording holds eleven harness blocks under five section names — `scope`
//! four times, `grant` three, `exempt` once, `mix` twice and `attach` once —
//! because a return call consumes the objects it names: two scopes, a grant and
//! a foreign grant, and a list and a self-return cannot share one scene. Every
//! block carries its own `engine`, `script`, `said`, `box` and `queue` lines, so
//! a block is self-delimiting, and the eleven `.lsl` files this replay includes
//! are tied to their blocks by the `script` line's hash the way `map_replay.rs`
//! ties the map sections to theirs.
//!
//! The land is the pin's own three vertical strips, as the set's
//! `ReturnStripLand` has them and as [`crate::parcels::test_parcel_bands`]
//! builds them here: local id 1 over x < 86 and local id 2 over 86 <= x < 172
//! owned by the script's owner, local id 3 over x >= 172 owned by another agent.
//! Every pinned key the C# set names is this replay's too — the six agents, the
//! scripted prim, the boxes and the three parcel global ids — and each block's
//! script text is checked against that table, so a uuid the scene and the script
//! disagree about fails here rather than answering a different number somewhere
//! else. `return-objects-cases.txt` is checked the other way: the recording's
//! said lines, concatenated in block order, are the case list's names in order,
//! and every one decodes to `case-name=integer`.
//!
//! Every `said` line is compared byte for byte against the recording's hex, on
//! channel 0 and in the script's own order, each one named by its case: so an
//! answer one case off, a scope taken as 3 instead of 4, an exemption dropped, a
//! linkset counted twice, a parcel refusal turned into a count all fail. The
//! pin's own error shouts ride DEBUG_CHANNEL (2147483647) and are not the
//! script's, so they are filtered out of the compare and accounted for instead —
//! every one must end with one of the four texts `ReturnObjectsError`
//! (14725-14735) names, a line on any other channel fails the run, and each
//! block's count is the count the pin's own shout discipline leaves: the three
//! bare returns (14741, 14751, 14861) and the nil key's 0 (14742) shout nothing,
//! and the codes reported through `ReturnObjectsError` shout one line each.
//!
//! "Gone" is read through the frame the way `scale_replay.rs` reads a part back:
//! a uuid `frame.objects.local_id_of_uuid` no longer resolves *and* a local id
//! `frame.objects.describe` no longer answers is the assertion, and both halves
//! still answering is "here". The pin reads `IsDeleted ||
//! GetSceneObjectGroup(uuid) == null` once after the run; Ferroan's return door
//! removes the group on the calling thread (`enqueue_derez_copies`' deletion
//! loop, `frame.rs` 25595-25632), so the state is decided before the script's
//! last `llSay` lands and is never polled. All ten `gone` and all twenty-two
//! `here` lines are compared.
//!
//! The grant is seeded on the stored task-inventory row rather than asked for,
//! because the replay runs the same `.lsl` with no viewer to answer a permission
//! question — the set's `SeedGrant` writes `TaskInventoryItem.PermsGranter` and
//! `.PermsMask` (0x10000, `SlConst.cs` 216) on the item `RezScriptInto` returned,
//! and this does the same on the row the frame admits, with both type columns at
//! 10 so `GetInventorySelf`'s asset-type test passes.
//!
//! The rules the recording cannot carry are tested beside it: the gone part's
//! null-item answer, the three calls that arrive without their argument, the
//! rezzed drive's missing item id, the by-owner walk's attachment filter (the
//! recording's own attach block answers 0 *with or without* it, because the
//! return door refuses an attachment anyway, so the filter is proven by a scene
//! where the attachment sits beside a returnable box and the count is the only
//! witness), the per-object parcel refusal's bare `ERR_PARCEL_PERMISSIONS` (the
//! recording's `mix` block always has something else returnable, so 14861 never
//! fires there), the grant's group-owned leg at 14622 (every part the rigs store
//! is agent-owned, so no block reaches it), the by-owner parcel scope's two
//! refusals at 14762-14770 and 14771-14776 (the scripted prim stands on the
//! strip its owner owns and its owner owns two parcels, so neither refused side
//! is recorded), the land channel's two empties — a region with no parcel map
//! at all, and a position no band answers (14756-14759 on the by-owner side,
//! 14849-14850 on the by-ID one), which every rig's gap-free bands over
//! [0, `RETURN_EDGE`) make unreachable — and the region's hourly return charge. `ReturnThrottle` is not
//! reachable from the recording — the harness's `ObjectCapacity` is 15000
//! (`RegionInfo.cs` 83) and no section comes near it — so the charge is witnessed
//! at the two levels each can reach and neither can stand in for the other.
//! `charge` and `expire` on synthetic `Instant`s carry the window's own
//! arithmetic: a charge that fits, one that does not, an entry that expires at
//! exactly one hour (14691's `>=`), and the total coming back down after expiry.
//! Four beside-tests through the frame carry the answers a refusal gives
//! the call, which the struct cannot show: `ERR_THROTTLED` when the first charge
//! is refused and nothing moves, the truncated count when a later one is and the
//! groups before it stay charged and returned, `ERR_GENERIC` when the derez
//! queue refuses the job — with the call's charge rolled back, so a second call
//! in the same hour is answered by the queue and not by the window — and, on the
//! reservation-full cause with sixteen real rides and a drained inbox, the
//! second call returning the object the first refused. The capacity is the
//! region's own field, installed through `set_parcel_region` — the door the
//! region itself uses after its settings load — and the calls go on the frame's
//! scene-call channel, so each is the production path and not a copy of it. The
//! deeded scripted prim is the fourth: it deeds the part to its own owner's key,
//! 14619's test, and refuses the call with the pin's no-module code, the granter
//! being the owner's own because an agent's granter answers the same code under
//! both readings of that test and so witnesses nothing. Two more cover the land
//! channel's empties: a frame built with no parcel map at all, where both bodies
//! answer before either walks, and a frame whose host and whose box stand past
//! every band, where the by-owner body's `at_metres` over the call's own
//! position is the pin's null parcel and the by-ID walk skips a box its
//! neighbour on the middle strip does not — the same rig and the same call
//! shape on both sides of that contrast, so the 0 is the parcel's.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneArgs, SessionId};
use std::sync::atomic::Ordering;
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const RETURN_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's notes.
const RETURN_WAIT: Duration = Duration::from_secs(60);
const RETURN_SETTLE: Duration = Duration::from_millis(500);

/// The item the recording's scripts run as, and the part id the gone-part rule
/// names, distinct from every pinned key the recording carries.
const RETURN_ITEM: u128 = 0x456_0100;
const RETURN_GONE_PART: u128 = 0x456_0099;

/// `SlConst.PERMISSION_RETURN_OBJECTS` (`SlConst.cs` 216 at Pin10), the bit the
/// grant gates both returns on (`LSLSystemAPI.cs` 14614).
const PERM_RETURN_OBJECTS: i32 = 0x10_000;

/// The three strips' bounds in integer metres, as the set's `ReturnStripLand`
/// has them, and the region edge the east strip runs to.
const RETURN_WEST_BOUND: i32 = 86;
const RETURN_MIDDLE_BOUND: i32 = 172;
const RETURN_EDGE: i32 = 256;

/// The positions the blocks place things at, as the set's constants have them:
/// the scripted prim, the west box, the middle box and the east box, and the
/// four west-strip positions the `exempt` block's boxes stand at.
const RETURN_AT_HOST: [f32; 3] = [40.0, 128.0, 25.0];
const RETURN_AT_WEST: [f32; 3] = [42.0, 128.0, 25.0];
const RETURN_AT_MIDDLE: [f32; 3] = [128.0, 128.0, 25.0];
const RETURN_AT_EAST: [f32; 3] = [210.0, 128.0, 25.0];
const RETURN_AT_EXEMPT_1: [f32; 3] = [42.0, 128.0, 25.0];
const RETURN_AT_EXEMPT_2: [f32; 3] = [44.0, 128.0, 25.0];
const RETURN_AT_EXEMPT_3: [f32; 3] = [46.0, 128.0, 25.0];
const RETURN_AT_EXEMPT_4: [f32; 3] = [48.0, 128.0, 25.0];
/// Past every band's `max_x`, so `ParcelMap::at_metres` answers nothing for a
/// position here: the pin's null parcel from the other side, a part the region
/// holds and whose land the channel does not describe.
const RETURN_AT_OUT_OF_BAND: [f32; 3] = [300.0, 128.0, 25.0];

/// `Parcel::estate_land`'s default `LandData.Flags`, the word a pin
/// `LandObject` carries. The strips carry it unchanged: nothing in the return
/// path reads a flag, and [`crate::parcels::ParcelBand`] replaces the default
/// rather than adding to it.
const RETURN_PARCEL_FLAGS: u32 = 1 | 2 | 8 | 64 | (1 << 13) | (1 << 27) | (1 << 29);

/// The pinned agents, the group and the keys, every one of them the set's own
/// constant and none any other recording set uses: the 456x through 458x tails
/// are this row's. `Uuid::from_u128` renders each as the hyphenated literal the
/// scripts spell, so the table and the script text are the same value.
const KEY_SCRIPT_OWNER: u128 = 0x4560;
const KEY_TARGET: u128 = 0x4561;
const KEY_OTHER: u128 = 0x4562;
const KEY_ESTATE: u128 = 0x4563;
const KEY_MANAGER: u128 = 0x4564;
const KEY_GROUP: u128 = 0x4565;
/// A key nothing in any scene resolves, as the `mix` list's last element.
const KEY_UNKNOWN: u128 = 0x4566;
/// The three strips' global ids. No script names one; they are here so the table
/// every script's uuid is checked against is the set's whole key list.
const KEY_WEST_PARCEL: u128 = 0x4567;
const KEY_MIDDLE_PARCEL: u128 = 0x4568;
const KEY_EAST_PARCEL: u128 = 0x4569;
/// The boxes. Each is one key of its own, pinned before it enters the scene.
const KEY_W_BOX: u128 = 0x4570;
const KEY_M_BOX: u128 = 0x4571;
const KEY_E_BOX: u128 = 0x4572;
const KEY_OWNER_BOX: u128 = 0x4573;
const KEY_MANAGER_BOX: u128 = 0x4574;
const KEY_ESTATE_BOX: u128 = 0x4575;
const KEY_GROUP_BOX: u128 = 0x4576;
const KEY_WORN_BOX: u128 = 0x4577;
const KEY_LINK_ROOT: u128 = 0x4578;
const KEY_LINK_CHILD: u128 = 0x4579;
const KEY_LINK_CHILD_TWO: u128 = 0x457a;
/// The box that stands past every band, in the one rig whose position the land
/// channel does not describe.
const KEY_EDGE_BOX: u128 = 0x457b;
/// The scripted prim, whose own key the `mix` self-return block returns. The set
/// spells it as this literal and not as `llGetKey()`, which the pin answers with
/// the host part's own uuid (`LSLSystemAPI.cs` 1792) but Ferroan's host does not
/// bind, so a replay of a script calling it faults (`docs/found/Q496.md`).
const KEY_HOST_PART: u128 = 0x4580;

/// The name the recording prints for the linked three-prim box's root, the one
/// box a `linkset` rig seeds outside its `boxes` table. `return_linkset` builds
/// the part under this name and the recording's `box` line carries it, so the
/// two are one constant and not two literals that can drift.
const LINKSET_BOX_NAME: &str = "link-box";

/// Every pinned key a script may name, as the set's constants have them. A
/// quoted uuid outside this table is a value neither the scene nor the pin ever
/// saw, and the run would answer a number about a key nothing seeded.
const RETURN_KEYS: [(u128, &str); 22] = [
    (KEY_SCRIPT_OWNER, "the script's owner"),
    (KEY_TARGET, "the target"),
    (KEY_OTHER, "the other agent"),
    (KEY_ESTATE, "the estate owner"),
    (KEY_MANAGER, "the estate manager"),
    (KEY_GROUP, "the group"),
    (KEY_UNKNOWN, "a key nothing resolves"),
    (KEY_WEST_PARCEL, "the west strip"),
    (KEY_MIDDLE_PARCEL, "the middle strip"),
    (KEY_EAST_PARCEL, "the east strip"),
    (KEY_W_BOX, "w-box"),
    (KEY_M_BOX, "m-box"),
    (KEY_E_BOX, "e-box"),
    (KEY_OWNER_BOX, "owner-box"),
    (KEY_MANAGER_BOX, "manager-box"),
    (KEY_ESTATE_BOX, "estate-box"),
    (KEY_GROUP_BOX, "group-box"),
    (KEY_WORN_BOX, "worn-box"),
    (KEY_LINK_ROOT, "the linkset's root"),
    (KEY_LINK_CHILD, "the linkset's child"),
    (KEY_LINK_CHILD_TWO, "the linkset's second child"),
    (KEY_HOST_PART, "the scripted prim"),
];

/// The four whole lines `ReturnObjectsError` (`LSLSystemAPI.cs` 14725-14735 at
/// Pin10) shouts, one per `ERR_*` code it reports, each as the pin composes it:
/// `LSLError` is `ScriptShoutError("LSL Runtime Error: " + msg)` (277) and
/// `ShoutError` prefixes `Script error: ` (658-663), so the delivered line is
/// `Script error: LSL Runtime Error: <reason>` and nothing else — these are far
/// inside `CapChatBytes`'s 1024, so the cut takes nothing off the end.
///
/// The whole line is matched and not the bare reason. Matching the reason alone
/// is what a shout with neither leg would pass, and both legs are the pin's:
/// the set's `ReturnErrorShouts` matches the reason alone because the recording
/// carries channel 0 only and cannot show the line, which is not a reason for
/// the run to match less than it has.
const RETURN_ERROR_SHOUTS: [&str; 4] = [
    "Script error: LSL Runtime Error: No parcel found for permissions to return objects",
    "Script error: LSL Runtime Error: No parcel/region permission to return objects",
    "Script error: LSL Runtime Error: No permissions to return objects",
    "Script error: LSL Runtime Error: Bad parameters on scripted call to return objects",
];

/// One box a block seeds: the name the recording prints, its owner, its pinned
/// key, the position it stands at and whether the block wears it.
struct ReturnBox {
    name: &'static str,
    owner: u128,
    key: u128,
    at: [f32; 3],
    attachment: bool,
}

/// One block's scene, as the set's rig table describes it: the grant the run
/// seeds on the rezzed item (`None` for a block that asks for none), the estate
/// owner, the estate managers, the west parcel's group, the boxes, the
/// three-prim linkset, and whether the scripted prim is recorded as a box.
struct ReturnRig {
    /// The block's `.lsl`, `None` for a rig only the beside-tests build.
    source: Option<&'static str>,
    granter: Option<u128>,
    estate_owner: Option<u128>,
    managers: &'static [u128],
    west_group: Option<u128>,
    boxes: &'static [ReturnBox],
    linkset: bool,
    record_host: bool,
}

/// The three TARGET boxes every `scope` and `grant` block is seeded with.
const RETURN_TARGET_BOXES: [ReturnBox; 3] = [
    ReturnBox {
        name: "w-box",
        owner: KEY_TARGET,
        key: KEY_W_BOX,
        at: RETURN_AT_WEST,
        attachment: false,
    },
    ReturnBox {
        name: "m-box",
        owner: KEY_TARGET,
        key: KEY_M_BOX,
        at: RETURN_AT_MIDDLE,
        attachment: false,
    },
    ReturnBox {
        name: "e-box",
        owner: KEY_TARGET,
        key: KEY_E_BOX,
        at: RETURN_AT_EAST,
        attachment: false,
    },
];

const RETURN_SOURCE_SCOPE_PARCEL: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-scope-parcel.lsl");
const RETURN_SOURCE_SCOPE_PARCEL_OWNER: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-scope-parcel-owner.lsl");
const RETURN_SOURCE_SCOPE_REGION_DENIED: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-scope-region-denied.lsl");
const RETURN_SOURCE_SCOPE_REGION_MANAGER: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-scope-region-manager.lsl");
const RETURN_SOURCE_GRANT_NONE: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-grant-none.lsl");
const RETURN_SOURCE_GRANT_FOREIGN: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-grant-foreign.lsl");
const RETURN_SOURCE_GRANT_GRANTED: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-grant-granted.lsl");
const RETURN_SOURCE_EXEMPT: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-exempt.lsl");
const RETURN_SOURCE_MIX: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-mix.lsl");
const RETURN_SOURCE_MIX_SELF: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-mix-self.lsl");
const RETURN_SOURCE_ATTACH: &str =
    include_str!("../../../../../fixtures/script-oracle/return-objects-attach.lsl");

/// The eleven blocks, in the order the recording writes them. This table is the
/// only place a block's scene is described, so the parse and the run cannot
/// drift apart.
const RETURN_BLOCKS: [ReturnRig; 11] = [
    // ── scope: the three scopes over one three-box seeding ──
    ReturnRig {
        source: Some(RETURN_SOURCE_SCOPE_PARCEL),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    ReturnRig {
        source: Some(RETURN_SOURCE_SCOPE_PARCEL_OWNER),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    ReturnRig {
        source: Some(RETURN_SOURCE_SCOPE_REGION_DENIED),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    // The same call with the script's owner made an estate manager, which is
    // what 14780 reads and what lets the region scope walk every parcel.
    ReturnRig {
        source: Some(RETURN_SOURCE_SCOPE_REGION_MANAGER),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[KEY_SCRIPT_OWNER],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    // ── grant: the order of the checks. The first asks for no grant at all. ──
    ReturnRig {
        source: Some(RETURN_SOURCE_GRANT_NONE),
        granter: None,
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    // A grant from an agent who is not the script's owner (14620-14621).
    ReturnRig {
        source: Some(RETURN_SOURCE_GRANT_FOREIGN),
        granter: Some(KEY_OTHER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    // A grant from the script's own owner, so the permission passes and the
    // scope check at 14750-14751 is what answers.
    ReturnRig {
        source: Some(RETURN_SOURCE_GRANT_GRANTED),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &RETURN_TARGET_BOXES,
        linkset: false,
        record_host: false,
    },
    // ── exempt: the four owners SL will not return ──
    ReturnRig {
        source: Some(RETURN_SOURCE_EXEMPT),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: Some(KEY_ESTATE),
        managers: &[KEY_MANAGER],
        west_group: Some(KEY_GROUP),
        boxes: &[
            ReturnBox {
                name: "owner-box",
                owner: KEY_SCRIPT_OWNER,
                key: KEY_OWNER_BOX,
                at: RETURN_AT_EXEMPT_1,
                attachment: false,
            },
            ReturnBox {
                name: "estate-box",
                owner: KEY_ESTATE,
                key: KEY_ESTATE_BOX,
                at: RETURN_AT_EXEMPT_2,
                attachment: false,
            },
            ReturnBox {
                name: "manager-box",
                owner: KEY_MANAGER,
                key: KEY_MANAGER_BOX,
                at: RETURN_AT_EXEMPT_3,
                attachment: false,
            },
            ReturnBox {
                name: "group-box",
                owner: KEY_GROUP,
                key: KEY_GROUP_BOX,
                at: RETURN_AT_EXEMPT_4,
                attachment: false,
            },
        ],
        linkset: false,
        record_host: false,
    },
    // ── mix: one list over every kind of object the scene holds ──
    ReturnRig {
        source: Some(RETURN_SOURCE_MIX),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[KEY_MANAGER],
        west_group: None,
        boxes: &[
            ReturnBox {
                name: "w-box",
                owner: KEY_TARGET,
                key: KEY_W_BOX,
                at: RETURN_AT_WEST,
                attachment: false,
            },
            ReturnBox {
                name: "owner-box",
                owner: KEY_SCRIPT_OWNER,
                key: KEY_OWNER_BOX,
                at: RETURN_AT_EXEMPT_2,
                attachment: false,
            },
            ReturnBox {
                name: "manager-box",
                owner: KEY_MANAGER,
                key: KEY_MANAGER_BOX,
                at: RETURN_AT_EXEMPT_3,
                attachment: false,
            },
            ReturnBox {
                name: "e-box",
                owner: KEY_TARGET,
                key: KEY_E_BOX,
                at: RETURN_AT_EAST,
                attachment: false,
            },
        ],
        linkset: true,
        record_host: false,
    },
    // The self-return in its own harness: the scripted prim is the only box, and
    // the one the call returns.
    ReturnRig {
        source: Some(RETURN_SOURCE_MIX_SELF),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &[],
        linkset: false,
        record_host: true,
    },
    // ── attach: an attachment is never returned ──
    ReturnRig {
        source: Some(RETURN_SOURCE_ATTACH),
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: &[ReturnBox {
            name: "worn-box",
            owner: KEY_TARGET,
            key: KEY_WORN_BOX,
            at: RETURN_AT_WEST,
            attachment: true,
        }],
        linkset: false,
        record_host: false,
    },
];

/// The beside-test rig: a plain TARGET box on the west strip with a TARGET
/// attachment worn beside it, granted by the script's owner. The recording's own
/// attach block cannot witness the by-owner walk's attachment filter — the door
/// refuses an attachment, so that block answers 0 with or without it — and this
/// is the scene where the count is the only witness: the pin's walk skips
/// `sog.IsAttachment` at 14790 and so answers 1 for the plain box alone, while a
/// walk that admits the attachment answers 2, because `ReturnGroupsToOwners`
/// counts what it charged (14697-14709) and not what the door admitted.
const RETURN_ATTACHMENT_RIG: ReturnRig = ReturnRig {
    source: None,
    granter: Some(KEY_SCRIPT_OWNER),
    estate_owner: None,
    managers: &[],
    west_group: None,
    boxes: &[
        ReturnBox {
            name: "plain-box",
            owner: KEY_TARGET,
            key: KEY_W_BOX,
            at: RETURN_AT_WEST,
            attachment: false,
        },
        ReturnBox {
            name: "worn-box",
            owner: KEY_TARGET,
            key: KEY_WORN_BOX,
            at: RETURN_AT_EXEMPT_2,
            attachment: true,
        },
    ],
    linkset: false,
    record_host: false,
};

/// The beside-test rig for the region's hourly return charge: two plain TARGET
/// boxes, one on each of the two parcels the script's owner owns, west first and
/// middle second. The order is the point — a call naming both in that order
/// charges the west box and then the middle one, because the pin's walk
/// (14838-14857) and the charge that follows it (14694-14702) run over the same
/// list in the same order, so a capacity that admits the first and refuses the
/// second stops the walk exactly where the pin's `break` does. No script runs in
/// it, so it carries no `.lsl`.
const RETURN_THROTTLE_RIG: ReturnRig = ReturnRig {
    source: None,
    granter: Some(KEY_SCRIPT_OWNER),
    estate_owner: None,
    managers: &[],
    west_group: None,
    boxes: &[
        ReturnBox {
            name: "west-box",
            owner: KEY_TARGET,
            key: KEY_W_BOX,
            at: RETURN_AT_WEST,
            attachment: false,
        },
        ReturnBox {
            name: "middle-box",
            owner: KEY_TARGET,
            key: KEY_M_BOX,
            at: RETURN_AT_MIDDLE,
            attachment: false,
        },
    ],
    linkset: false,
    record_host: false,
};

/// The land channel's other empty side: the same two boxes and the same owner as
/// `RETURN_THROTTLE_RIG` with the first moved past every band, so a by-ID call
/// over the two differs only in the position the land channel answers. No script
/// runs in it, so it carries no `.lsl`.
const RETURN_BAND_RIG: ReturnRig = ReturnRig {
    source: None,
    granter: Some(KEY_SCRIPT_OWNER),
    estate_owner: None,
    managers: &[],
    west_group: None,
    boxes: &[
        ReturnBox {
            name: "edge-box",
            owner: KEY_TARGET,
            key: KEY_EDGE_BOX,
            at: RETURN_AT_OUT_OF_BAND,
            attachment: false,
        },
        ReturnBox {
            name: "middle-box",
            owner: KEY_TARGET,
            key: KEY_M_BOX,
            at: RETURN_AT_MIDDLE,
            attachment: false,
        },
    ],
    linkset: false,
    record_host: false,
};

/// The section names the recording holds, in the order the eleven blocks run
/// them: the five rigs the row asks for, `scope` four times, `grant` three,
/// `exempt` once, `mix` twice and `attach` once.
const RETURN_SECTIONS: [&str; 11] = [
    "scope", "scope", "scope", "scope", "grant", "grant", "grant", "exempt", "mix", "mix", "attach",
];

/// How many of the engine's own error shouts each block's run carries. The
/// pin's discipline: the three bare returns (14741 the key parse, 14751 the
/// scope, 14861 the parcel refusal) and the nil key's 0 (14742) return their
/// codes without shouting, and every code reported through
/// `ReturnObjectsError` shouts one line. `scope-region-denied` hears 14780's,
/// `grant-none` two of 14748's and `grant-foreign` two of them; `grant-granted`
/// hears none, because all three of its codes are bare.
const RETURN_SHOUTS: [usize; 11] = [0, 0, 1, 0, 2, 2, 0, 0, 0, 0, 0];

/// One recorded block: its rig name, its script hash, its said bytes in case
/// order, its box lines, the queue it left and the offset of its first case in
/// `return-objects-cases.txt`.
struct ReturnBlock {
    section: String,
    script: String,
    says: Vec<Vec<u8>>,
    boxes: Vec<(String, bool)>,
    queue: Option<usize>,
    case_offset: usize,
}

impl ReturnBlock {
    fn new(section: &str) -> Self {
        Self {
            section: section.to_owned(),
            script: String::new(),
            says: Vec::new(),
            boxes: Vec::new(),
            queue: None,
            case_offset: 0,
        }
    }
}

/// The recording and the case list beside it.
struct ReturnRecording {
    cases: Vec<(String, String)>,
    blocks: Vec<ReturnBlock>,
}

impl ReturnRecording {
    fn block(&self, index: usize) -> &ReturnBlock {
        &self.blocks[index]
    }

    /// This block's run of the case list, in the recording's own order.
    fn cases_for(&self, index: usize) -> &[(String, String)] {
        let block = self.block(index);
        &self.cases[block.case_offset..block.case_offset + block.says.len()]
    }
}

/// The section the parse is filling: every line but `pin` belongs to the block
/// above it, and a line before any block fails the test.
fn current_return_block(blocks: &mut [ReturnBlock]) -> &mut ReturnBlock {
    blocks
        .last_mut()
        .expect("a return-objects.txt line before any section")
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// engine, the section order, each block's script hash against the file it
/// names, the case list against the said lines, and the box lines against the
/// scene the rig seeds.
fn return_recording() -> ReturnRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/return-objects.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/return-objects.sha256");
    assert_eq!(
        return_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let cases_text = include_str!("../../../../../fixtures/script-oracle/return-objects-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");
    // The two quoted literals a block's script carries that are not a key: the
    // case name the script says ahead of its own answer, and the malformed owner
    // key `grant-none` and `grant-granted` name.
    let mut literals: Vec<String> = vec!["not a key".to_owned()];
    literals.extend(cases.iter().map(|(name, _)| format!("{name}=")));

    let mut blocks: Vec<ReturnBlock> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(RETURN_PIN),
                    "return-objects.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words.next().expect("a section line names its section");
                assert!(words.next().is_none(), "a section line has extra words");
                blocks.push(ReturnBlock::new(name));
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "return-objects.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                let block = current_return_block(&mut blocks);
                assert!(
                    block.script.is_empty(),
                    "a block records two script lines: {line}"
                );
                block.script = hash.to_owned();
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = return_unhex(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(
                    channel, 0,
                    "the recording holds a say on channel {channel}; the pin's own error \
                     shouts are not among this row's vocabulary"
                );
                current_return_block(&mut blocks).says.push(bytes);
            }
            Some("box") => {
                let name = words.next().expect("a box line names its box");
                let state = words
                    .next()
                    .expect("a box line carries neither gone nor here");
                assert!(words.next().is_none(), "a box line has extra words");
                let gone = match state {
                    "gone" => true,
                    "here" => false,
                    other => panic!("a box line says {other}, neither gone nor here"),
                };
                current_return_block(&mut blocks)
                    .boxes
                    .push((name.to_owned(), gone));
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                let block = current_return_block(&mut blocks);
                assert!(
                    block.queue.is_none(),
                    "a block records two queue lines: {line}"
                );
                block.queue = Some(count);
            }
            other => panic!("the recording holds a line this replay does not read: {other:?}"),
        }
    }

    assert_eq!(
        blocks.len(),
        RETURN_BLOCKS.len(),
        "the recording holds {} blocks, the rig table describes {}",
        blocks.len(),
        RETURN_BLOCKS.len()
    );
    let names: Vec<&str> = blocks.iter().map(|block| block.section.as_str()).collect();
    assert_eq!(
        names, RETURN_SECTIONS,
        "the recording's sections are not the five rigs in the row's order"
    );

    let mut offset = 0usize;
    for (index, (block, rig)) in blocks.iter_mut().zip(RETURN_BLOCKS.iter()).enumerate() {
        let rig_name = RETURN_SECTIONS[index];
        let where_ = format!("{rig_name} block {index}");
        let source = rig
            .source
            .unwrap_or_else(|| panic!("the rig table describes no script for {where_}"));
        assert!(!block.script.is_empty(), "{where_} records no script hash");
        assert_eq!(
            block.script,
            return_sha256(source.as_bytes()),
            "{where_} is not the recording of its own .lsl"
        );
        // Every quoted string the block's script carries: a pinned key, or one
        // of the two literals that are not a key — the case name the script says
        // ahead of its own answer, and the malformed owner key. An unquoted uuid
        // is not a key to Phlox but a chain of integer subtractions, which is why
        // the set spells every one through `Q`.
        for quoted in source.split('"').skip(1).step_by(2) {
            if literals.iter().any(|literal| literal == quoted) {
                continue;
            }
            let key = Uuid::parse_str(quoted).unwrap_or_else(|error| {
                panic!(
                    "{where_} quotes {quoted:?}, which is neither a pinned key nor the \
                        malformed literal: {error}"
                )
            });
            assert!(
                RETURN_KEYS
                    .iter()
                    .any(|(pinned, _)| *pinned == key.as_u128()),
                "{where_} names the key {key}, which the pinned table does not hold"
            );
        }
        assert_eq!(block.queue, Some(0), "{where_} left events in the queue");
        assert!(!block.boxes.is_empty(), "{where_} recorded no box line");
        let mut sorted = block.boxes.clone();
        sorted.sort_by(|left, right| left.0.cmp(&right.0));
        assert_eq!(
            block.boxes, sorted,
            "{where_}'s box lines are not sorted by name"
        );
        // The boxes the block seeded, by the name the recording prints: the
        // rig's own, plus the linkset's root when the rig links one and the
        // scripted prim when the block records it.
        let mut seeded: Vec<&str> = rig.boxes.iter().map(|box_| box_.name).collect();
        if rig.linkset {
            seeded.push(LINKSET_BOX_NAME);
        }
        if rig.record_host {
            seeded.push("self-box");
        }
        seeded.sort_unstable();
        let recorded: Vec<&str> = block.boxes.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            recorded, seeded,
            "{where_} recorded boxes the rig does not seed"
        );
        // Every said line is `case-name=answer`, and the names are the case
        // list's own, in order.
        block.case_offset = offset;
        for (position, say) in block.says.iter().enumerate() {
            let (name, expr) = &cases[offset + position];
            let message = String::from_utf8(say.clone()).unwrap_or_else(|error| {
                panic!("the case {name} said bytes that are not text: {error}")
            });
            let (said, answer) = message.split_once('=').unwrap_or_else(|| {
                panic!("the case {name} said {message:?}, which is not name=answer")
            });
            assert_eq!(
                said,
                name,
                "the case at offset {} is {name} ({expr}), and the block said {message:?}",
                offset + position
            );
            assert!(
                answer.parse::<i32>().is_ok(),
                "the case {name} answered {answer:?}, which is not an integer"
            );
        }
        offset += block.says.len();
    }
    assert_eq!(
        offset,
        cases.len(),
        "the recording's {} said lines do not cover the case list's {} cases",
        offset,
        cases.len()
    );
    ReturnRecording { cases, blocks }
}

fn return_unhex(value: &str) -> Vec<u8> {
    assert!(value.len().is_multiple_of(2), "{value} carries a half byte");
    (0..value.len() / 2)
        .map(|index| {
            u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("{value} is not hex: {error}"))
        })
        .collect()
}

fn return_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The scene ────────────────────────────────────────────────────────────────

/// The pin's three vertical strips over a 256 m region: local id 1 over
/// x < 86 and local id 2 over 86 <= x < 172 owned by the script's owner, local
/// id 3 over x >= 172 owned by another agent. [`crate::parcels::test_parcel_bands`]
/// numbers them in the order given, so the local ids are 1, 2 and 3 as the pin's
/// `StripLand` has them, `AllParcels()` answers all three — which is what
/// `OBJECT_RETURN_PARCEL_OWNER` walks at 14773-14774 — and no position in the
/// region answers null, which is what keeps 14759's null-parcel branch out of
/// these blocks.
fn return_parcels(rig: &ReturnRig) -> crate::parcels::ParcelMap {
    let bands = [
        crate::parcels::ParcelBand {
            min_x: 0,
            max_x: RETURN_WEST_BOUND,
            owner: Uuid::from_u128(KEY_SCRIPT_OWNER),
            group: rig
                .west_group
                .map(Uuid::from_u128)
                .unwrap_or_else(Uuid::nil),
            flags: RETURN_PARCEL_FLAGS,
            name: "return-west".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: RETURN_WEST_BOUND,
            max_x: RETURN_MIDDLE_BOUND,
            owner: Uuid::from_u128(KEY_SCRIPT_OWNER),
            group: Uuid::nil(),
            flags: RETURN_PARCEL_FLAGS,
            name: "return-middle".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: RETURN_MIDDLE_BOUND,
            max_x: RETURN_EDGE,
            owner: Uuid::from_u128(KEY_OTHER),
            group: Uuid::nil(),
            flags: RETURN_PARCEL_FLAGS,
            name: "return-east".to_owned(),
        },
    ];
    crate::parcels::test_parcel_bands(&bands)
}

/// One stored part of the replay: a blank part under the given uuid, owner,
/// name and position, a primitive at unit scale.
fn return_part(uuid: u128, owner: u128, name: &str, at: [f32; 3]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = Uuid::from_u128(owner);
    part.group_id = Uuid::nil();
    part.name = name.to_owned();
    part.group_position = at;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part
}

/// The scripted prim: the part every block's script runs in, owned by the
/// script's owner and standing on the west strip, so the parcel the engine reads
/// under it when the script rez's is one its own owner owns. It holds the one
/// running LSL item the run starts, carrying the block's grant on the two fields
/// `CheckReturnPermission` reads (`LSLSystemAPI.cs` 14614) — seeded, not asked
/// for, because the replay has no viewer to answer a permission question.
fn return_host_part(rig: &ReturnRig) -> ObjectPart {
    let mut part = return_part(
        KEY_HOST_PART,
        KEY_SCRIPT_OWNER,
        "return-host",
        RETURN_AT_HOST,
    );
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(RETURN_ITEM);
    // A stored script row carries both type columns at 10, as the pin's own rigs
    // write them; `GetInventorySelf` (3196-3199, 527-545) requires the
    // asset-type one, and `script_item_grant` reads it.
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.running = true;
    if let Some(granter) = rig.granter {
        row.perms_granter = Uuid::from_u128(granter);
        row.perms_mask = PERM_RETURN_OBJECTS;
    }
    part.items.push(row);
    part
}

/// The scripted prim deeded to its own owner's key, the pin's deeded test at
/// 14619 — `m_host.OwnerID == m_host.GroupID` with both non-nil — and the one
/// route to `CheckReturnPermission`'s group-owned leg at 14622. Every part the
/// rigs store is agent-owned, so nothing else here reaches that leg.
///
/// The granter is a parameter and not the rig's, because the state that
/// separates the two readings of 14619 is a granter **equal to the owner's**:
/// with an agent's granter both readings answer `ERR_RUNTIME_PERMISSIONS`, and
/// only a grant the owner itself made answers 0 on an agent-owned part — the
/// recording's `exempt_by_owner_script_owner` — and -4 on a deeded one.
fn return_deeded_host_part(rig: &ReturnRig, granter: u128) -> ObjectPart {
    let mut part = return_host_part(rig);
    part.group_id = part.owner_id;
    let row = part
        .items
        .last_mut()
        .expect("the rig's scripted prim carries its one running item");
    assert!(
        row.perms_mask & PERM_RETURN_OBJECTS != 0,
        "the rig's scripted prim carries no return grant, so this test would \
         reach 14614's refusal and not the deeded leg at 14622"
    );
    row.perms_granter = Uuid::from_u128(granter);
    part
}

/// The three-prim linkset the `mix` block names twice, by its child's key and
/// by its root's: the parts in link order, root first, as the set links them
/// before the group enters the scene, and at the middle strip's position.
fn return_linkset() -> ObjectGroup {
    let mut root = return_part(
        KEY_LINK_ROOT,
        KEY_TARGET,
        LINKSET_BOX_NAME,
        RETURN_AT_MIDDLE,
    );
    root.link_num = 1;
    let mut child = return_part(KEY_LINK_CHILD, KEY_TARGET, "link-boxPart2", [0.0; 3]);
    child.link_num = 2;
    child.offset = [0.5, 0.0, 0.0];
    let mut child_two = return_part(KEY_LINK_CHILD_TWO, KEY_TARGET, "link-boxPart3", [0.0; 3]);
    child_two.link_num = 3;
    child_two.offset = [-0.5, 0.0, 0.0];
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child, child_two],
    }
}

/// A frame holding one block's scene on the pin's strips, with the estate row
/// and the managers the rig names installed and every attachment the rig wears
/// marked on the group side.
fn return_frame(rig: &ReturnRig) -> TerrainFrame {
    return_frame_with_host(rig, return_host_part(rig))
}

/// `return_frame` with the scripted prim swapped for the part a caller names.
/// The deeded beside-test below wants that one part different and nothing else
/// in the rig, and a `deeded` field would be a thirteenth literal every rig
/// here writes to say `false`.
fn return_frame_with_host(rig: &ReturnRig, host: ObjectPart) -> TerrainFrame {
    return_frame_with_land(rig, host, Some(return_parcels(rig)))
}

/// `return_frame_with_host` over the land channel a test names, `None` for the
/// parcel-less region the pin's null parcel gives. Every rig's bands are
/// gap-free over [0, `RETURN_EDGE`) and every rig passes a map, so neither the
/// missing channel nor a position no band answers is reachable from
/// `return_frame` alone, and both are exits the row's two bodies take.
fn return_frame_with_land(
    rig: &ReturnRig,
    host: ObjectPart,
    parcels: Option<crate::parcels::ParcelMap>,
) -> TerrainFrame {
    let mut groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![host],
    }];
    for box_ in rig.boxes {
        groups.push(ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![return_part(box_.key, box_.owner, box_.name, box_.at)],
        });
    }
    if rig.linkset {
        groups.push(return_linkset());
    }
    let frame = TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();

    if let Some(owner) = rig.estate_owner {
        // `set_estate` replaces the manager list, so the owner goes first and
        // the delta second, as the pin's `EstateOwner =` then
        // `AddEstateManager` run.
        frame.parcels().expect("the rig's land").set_estate(
            Some(Uuid::from_u128(owner)),
            Vec::new(),
            false,
        );
        assert!(
            frame
                .parcels()
                .expect("the rig's land")
                .is_estate_staff(Uuid::from_u128(owner)),
            "the estate owner was not set"
        );
    }
    if !rig.managers.is_empty() {
        frame
            .parcels()
            .expect("the rig's land")
            .set_managers(rig.managers.iter().map(|id| Uuid::from_u128(*id)).collect());
        for manager in rig.managers {
            assert!(
                frame
                    .parcels()
                    .expect("the rig's land")
                    .is_estate_staff(Uuid::from_u128(*manager)),
                "the estate manager {manager:#x} was not added"
            );
        }
    }
    for box_ in rig.boxes.iter().filter(|box_| box_.attachment) {
        let local = frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(box_.key))
            .unwrap_or_else(|| panic!("the rig's {} did not enter the scene", box_.name));
        // The group-side mark is the half every return read takes —
        // `describe`'s `attachment` and the candidate registry — written as
        // `map_replay.rs`'s attachment section writes it. No presence-side list
        // is involved: the pin's wearer lookup is not one the return body makes.
        frame.objects.set_attachment(local, 4);
        assert!(
            frame.objects.describe(local).expect("facts").attachment,
            "the attachment mark did not land on {}",
            box_.name
        );
    }
    frame
}

// ── The run ──────────────────────────────────────────────────────────────────

/// One block's run through the region-start path, as the production start runs
/// it: the recorded script **verbatim**, the outcome and the sink's notes.
/// Nothing between the fixture and the engine substitutes a byte.
///
/// The `mix` self-return used to need one. Its recorded script named the calling
/// object with `llGetKey()`, which the pin answers with the host part's own uuid
/// (`LSLSystemAPI.cs` 1792) and Ferroan's host does not bind — the engine declares
/// the name and carries no body for it (`docs/found/Q496.md`) — so the block
/// compiled here and then faulted with `attempt to call a nil value`, and a
/// stand-in ran in its place with that one call swapped for the literal key. The
/// set now spells the key itself, which it already pins as `ReturnHostPart`, so
/// the block whose recording proves 14853's lifted exemption runs the bytes the
/// recording holds, and the stand-in and the guard that watched the gap are both
/// retired.
fn return_start(frame: &TerrainFrame, rig: &ReturnRig) -> (RegionScriptOutcome, Vec<HostSay>) {
    let source = rig
        .source
        .expect("a block the rig table describes no script for");
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(RETURN_ITEM),
                part_id: Uuid::from_u128(KEY_HOST_PART),
                asset_id: Uuid::nil(),
            },
            source.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let notes = return_drain(&rx);
    (outcome, notes)
}

/// The sink's notes: every say they carry, in order. A fault or a kill is a
/// failure of the run and is reported as one, not swallowed.
fn return_drain(rx: &mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    let mut wait = RETURN_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        match note {
            RegionNote::Says(mut batch) => says.append(&mut batch),
            RegionNote::Ran(_) => {}
            RegionNote::Fault(message) => panic!("the run faulted: {message}"),
            RegionNote::Killed { message } => panic!("the run was killed: {message}"),
        }
        wait = RETURN_SETTLE;
    }
    says
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn return_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(RETURN_WAIT)
        .expect("the frame did not answer")
}

/// A `llReturnObjectsByID` call from the part the rig's script runs in, naming
/// these keys in this order.
fn return_by_id_call(keys: &[u128]) -> SceneCall {
    SceneCall {
        func: SCENE_RETURN_OBJECTS_BY_ID,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
        item: Some(Uuid::from_u128(RETURN_ITEM)),
        args: SceneArgs {
            lists: vec![
                keys.iter()
                    .map(|key| ListValue::Key(key_text(*key)))
                    .collect(),
            ],
            ..SceneArgs::default()
        },
    }
}

/// A `llReturnObjectsByOwner` call from the part the rig's script runs in.
fn return_by_owner_call(owner: u128, scope: i32) -> SceneCall {
    SceneCall {
        func: SCENE_RETURN_OBJECTS_BY_OWNER,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
        item: Some(Uuid::from_u128(RETURN_ITEM)),
        args: SceneArgs {
            texts: vec![key_text(owner)],
            ints: vec![scope],
            ..SceneArgs::default()
        },
    }
}

/// Install the region's object capacity through the region's own door —
/// [`TerrainFrame::set_parcel_region`], which `ferroan-region`'s
/// `install_region_values` calls after settings and the estate load — the value
/// `return_groups_to_owners` reads as `RegionInfo.ObjectCapacity` (14693) and
/// compares the window against (14696). The frame's own default is the pin's
/// fresh-region 15000, which no beside-test rig comes near.
fn install_return_capacity(frame: &TerrainFrame, capacity: i32) {
    frame
        .set_parcel_region(crate::parcels::ParcelRegion {
            object_capacity: capacity,
            ..Default::default()
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the capacity was not installed");
}

/// The says split the way the set's `WriteReturnSaid` splits them: the script's
/// own channel-0 lines, and the engine's error shouts on DEBUG_CHANNEL, each of
/// which must be one of the four whole lines the pin's switch composes. A line
/// on any other channel fails the run, and so does a shout missing either leg.
fn return_split_says(what: &str, says: &[HostSay]) -> (Vec<HostSay>, Vec<HostSay>) {
    let mut plain = Vec::new();
    let mut shouts = Vec::new();
    for say in says {
        match say.channel {
            0 => plain.push(say.clone()),
            DEBUG_CHANNEL => {
                let text = String::from_utf8_lossy(&say.message).into_owned();
                assert!(
                    RETURN_ERROR_SHOUTS.contains(&text.as_str()),
                    "{what}: the run said an unrecognised error line: {text:?}"
                );
                shouts.push(say.clone());
            }
            other => panic!(
                "{what}: the run said on channel {other}, which is neither 0 nor the error channel"
            ),
        }
    }
    (plain, shouts)
}

/// Every said line against the recording, byte for byte, each one named by its
/// case: the answer, the channel and the order are all the pin's.
fn return_assert_says(
    what: &str,
    cases: &[(String, String)],
    got: &[HostSay],
    recorded: &[Vec<u8>],
) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "{what}: Ferroan said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "{what}: the says do not line up with the case list"
    );
    for (((name, _expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(
            say.channel, 0,
            "{what}: the case {name} did not say on channel 0"
        );
        assert_eq!(
            &say.message,
            want,
            "{what}: case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// One box the block seeded, with the local id the frame gave it before the run,
/// so "gone" can be read both ways: the uuid the frame no longer resolves and
/// the local id it no longer describes.
struct SeededBox {
    name: &'static str,
    uuid: Uuid,
    local: u32,
}

/// Every box the block seeded, each one's local id resolved through the frame
/// before the run.
fn return_seeded(rig: &ReturnRig, frame: &TerrainFrame) -> Vec<SeededBox> {
    rig.boxes
        .iter()
        .map(|box_| (box_.key, box_.name))
        .chain(rig.linkset.then_some((KEY_LINK_ROOT, LINKSET_BOX_NAME)))
        .chain(rig.record_host.then_some((KEY_HOST_PART, "self-box")))
        .map(|(key, name)| {
            let uuid = Uuid::from_u128(key);
            SeededBox {
                name,
                uuid,
                local: frame
                    .objects
                    .local_id_of_uuid(uuid)
                    .unwrap_or_else(|| panic!("the rig's {name} did not enter the scene")),
            }
        })
        .collect()
}

/// The block's `box` lines against the frame's own read-back: `gone` is a uuid
/// the frame no longer resolves *and* a local id it no longer describes, `here`
/// is both halves still answering.
fn return_assert_boxes(
    what: &str,
    frame: &TerrainFrame,
    seeded: &[SeededBox],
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

// ── The blocks ───────────────────────────────────────────────────────────────

/// One block, end to end: the frame the rig describes, the run through the
/// region-start path, the said lines byte for byte against the recording, the
/// engine's own shouts accounted for, and every box's state read back through
/// the frame.
fn return_run_block(index: usize) {
    let recording = return_recording();
    let block = recording.block(index);
    let rig = &RETURN_BLOCKS[index];
    let what = RETURN_SECTIONS[index].to_owned() + " block " + &index.to_string();
    let cases = recording.cases_for(index);
    let frame = return_frame(rig);
    let seeded = return_seeded(rig, &frame);
    let (outcome, notes) = return_start(&frame, rig);
    let outcome_says = match &outcome {
        RegionScriptOutcome::Started {
            says,
            says_truncated,
            finished,
            ran_state_entry,
            ..
        } => {
            assert!(!says_truncated, "{what}: the start's says were truncated");
            assert!(
                *finished,
                "{what}: the start did not run to its end: {outcome:?}"
            );
            assert!(
                *ran_state_entry,
                "{what}: state_entry did not run: {outcome:?}"
            );
            says.clone()
        }
        other => panic!("{what}: the block did not start: {other:?}"),
    };
    let (start_says, start_shouts) = return_split_says(&what, &outcome_says);
    let (sink_says, sink_shouts) = return_split_says(&what, &notes);
    return_assert_says(&format!("{what} start"), cases, &start_says, &block.says);
    return_assert_says(&format!("{what} sink"), cases, &sink_says, &block.says);
    // The engine's own error shouts. The count is the pin's discipline and not
    // the harness's: `ShoutErrorFilter` can silence one, so this is a lower
    // bound on the pin's side and an exact count on Ferroan's, which cuts no
    // line and drops no shout on this path. The pause `ChatSleep` would add
    // after a shout is booked to P4.23's throttle and left at zero here, which
    // `return_null_item`'s own comment records with the contest behind it.
    assert_eq!(
        start_shouts.len(),
        RETURN_SHOUTS[index],
        "{what}: the start carried {} error shouts, the pin's shout discipline leaves {}",
        start_shouts.len(),
        RETURN_SHOUTS[index]
    );
    assert_eq!(
        sink_shouts.len(),
        RETURN_SHOUTS[index],
        "{what}: the sink carried {} error shouts, the pin's shout discipline leaves {}",
        sink_shouts.len(),
        RETURN_SHOUTS[index]
    );
    return_assert_boxes(&what, &frame, &seeded, &block.boxes);
    assert_eq!(
        block.queue,
        Some(0),
        "{what}: the recording's queue is not empty"
    );
}

/// The `scope` rig's four blocks: the three scopes over one three-box seeding,
/// each in its own harness because a return call consumes the boxes it names.
/// `scope_parcel` answers 1 and returns the west box only; `scope_parcel_owner`
/// answers 2 with the west and middle gone, because the body collects every
/// parcel the script's owner owns and the east strip is another agent's;
/// `scope_region_denied` answers -2 with all three here, the script's owner
/// being neither the estate owner nor an estate manager; and
/// `scope_region_manager` answers 3 with all three gone once the script's owner
/// is made an estate manager, the region scope walking every parcel.
#[test]
fn the_scope_blocks_match_the_phlox_recording() {
    for index in 0..4 {
        return_run_block(index);
    }
}

/// The `grant` rig's three blocks, which between them fix the order of the
/// body's checks. Nothing moves in any of them, and every box the recording
/// seeds is here afterwards.
#[test]
fn the_grant_blocks_match_the_phlox_recording() {
    for index in 4..7 {
        return_run_block(index);
    }
}

/// The `exempt` block: the four owners SL refuses to have their objects
/// returned, each by owner with the parcel scope, then all four by ID in one
/// list. The by-ID case is the rig's finding — `llReturnObjectsByID` has no
/// group-owned-parcel test of its own, so a deeded box on a group parcel the
/// script's owner owns is returnable by ID while `llReturnObjectsByOwner`
/// refuses it, and it is the one box of the four that leaves the scene.
#[test]
fn the_exempt_block_matches_the_phlox_recording() {
    return_run_block(7);
}

/// The first `mix` block: one list over every kind of object the scene holds,
/// the linkset named twice by its child's key and its root's, plus `NULL_KEY`
/// and a key nothing resolves. It answers 2.
#[test]
fn the_mix_block_matches_the_phlox_recording() {
    return_run_block(8);
}

/// The second `mix` block: the self-return in its own harness. The call returns
/// the calling object itself, which 14853 lifts the exemption for, and the
/// scripted prim — recorded as a box so the section proves the self-return
/// rather than assuming it — is gone afterwards.
#[test]
fn the_mix_self_block_matches_the_phlox_recording() {
    return_run_block(9);
}

/// The `attach` block: an attachment is not an object either function will
/// return, so both answer 0 and the worn box stays in the scene.
#[test]
fn the_attach_block_matches_the_phlox_recording() {
    return_run_block(10);
}

// ── The rules the recording cannot carry ─────────────────────────────────────

/// The pin's null item (14745, 14824) on both functions: a scene call whose part
/// is gone — the owner names no live part, in either owner shape — or which
/// arrives without the item id a rezzed drive's context carries, answers
/// `ERR_GENERIC` with the shout "No item found from which to run script", and
/// moves nothing. The recording cannot carry it: every block's script runs in a
/// part the frame holds, which is what makes the run possible at all.
#[test]
fn a_gone_part_answers_the_null_item() {
    let rig = &RETURN_BLOCKS[6];
    let frame = return_frame(rig);
    for owner in [
        SceneOwner::Part(Uuid::from_u128(RETURN_GONE_PART)),
        SceneOwner::Local(4242),
    ] {
        let answer = return_scene_call(
            &frame,
            SceneCall {
                func: SCENE_RETURN_OBJECTS_BY_OWNER,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: Some(Uuid::from_u128(RETURN_ITEM)),
                args: SceneArgs {
                    texts: vec![key_text(KEY_TARGET)],
                    ints: vec![1],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            return_null_item(),
            "the gone part's by-owner call is not the pin's null item"
        );
        let answer = return_scene_call(
            &frame,
            SceneCall {
                func: SCENE_RETURN_OBJECTS_BY_ID,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: Some(Uuid::from_u128(RETURN_ITEM)),
                args: SceneArgs {
                    lists: vec![vec![ListValue::Key(key_text(KEY_W_BOX))]],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            return_null_item(),
            "the gone part's by-ID call is not the pin's null item"
        );
    }
    // Nothing moved: every box the rig seeded is still here.
    let seeded = return_seeded(rig, &frame);
    for box_ in &seeded {
        assert!(
            frame.objects.local_id_of_uuid(box_.uuid).is_some(),
            "the gone part's calls returned {}",
            box_.name
        );
    }
}

/// The rezzed drive's missing item id: `SceneCall::item` is `None` for a script
/// the thread knows by its local id rather than by an item UUID, and both
/// bodies read the item before anything else (14744, 14823), so the call is the
/// pin's null item and not a refusal of the arguments.
#[test]
fn a_call_without_its_item_answers_the_null_item() {
    let rig = &RETURN_BLOCKS[6];
    let frame = return_frame(rig);
    for func in [SCENE_RETURN_OBJECTS_BY_OWNER, SCENE_RETURN_OBJECTS_BY_ID] {
        let answer = return_scene_call(
            &frame,
            SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
                item: None,
                args: SceneArgs {
                    texts: vec![key_text(KEY_TARGET)],
                    ints: vec![1],
                    lists: vec![vec![ListValue::Key(key_text(KEY_W_BOX))]],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            return_null_item(),
            "the {func} call without its item is not the pin's null item"
        );
    }
}

/// The three calls that arrive without their argument: the shape the generated
/// arm's counts check cannot produce, refused on the frame's own request channel
/// with the text the body carries. Each is reached in the body's own order — the
/// owner key first (14740), the scope after the grant (14750) and the object
/// list after the grant (14830) — so the granted rig is the one that reaches
/// them.
#[test]
fn a_call_without_its_argument_is_refused() {
    let rig = &RETURN_BLOCKS[6];
    let frame = return_frame(rig);
    let owner = SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART));
    let item = Some(Uuid::from_u128(RETURN_ITEM));
    assert_eq!(
        return_scene_call(
            &frame,
            SceneCall {
                func: SCENE_RETURN_OBJECTS_BY_OWNER,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item,
                args: SceneArgs::default(),
            },
        ),
        SceneAnswer::Failed("llReturnObjectsByOwner arrived without its owner".into()),
        "the by-owner call without its owner key was not refused"
    );
    assert_eq!(
        return_scene_call(
            &frame,
            SceneCall {
                func: SCENE_RETURN_OBJECTS_BY_OWNER,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item,
                args: SceneArgs {
                    texts: vec![key_text(KEY_TARGET)],
                    ..SceneArgs::default()
                },
            },
        ),
        SceneAnswer::Failed("llReturnObjectsByOwner arrived without its scope".into()),
        "the by-owner call without its scope was not refused"
    );
    assert_eq!(
        return_scene_call(
            &frame,
            SceneCall {
                func: SCENE_RETURN_OBJECTS_BY_ID,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item,
                args: SceneArgs::default(),
            },
        ),
        SceneAnswer::Failed("llReturnObjectsByID arrived without its object list".into()),
        "the by-ID call without its list was not refused"
    );
}

/// The by-owner walk's attachment filter (14790), which the recording's own
/// attach block cannot witness: the return door refuses an attachment anyway, so
/// that block answers 0 with or without the filter. Beside a returnable box the
/// count is the only witness, and the pin's is 1 — the walk skips
/// `sog.IsAttachment`, so the attachment is never charged and never counted
/// (14697-14709 count what was charged).
#[test]
fn the_by_owner_walk_never_counts_an_attachment() {
    let rig = &RETURN_ATTACHMENT_RIG;
    let frame = return_frame(rig);
    let seeded = return_seeded(rig, &frame);
    let answer = return_scene_call(
        &frame,
        SceneCall {
            func: SCENE_RETURN_OBJECTS_BY_OWNER,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
            item: Some(Uuid::from_u128(RETURN_ITEM)),
            args: SceneArgs {
                texts: vec![key_text(KEY_TARGET)],
                ints: vec![1],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the by-owner walk counted the attachment beside the plain box; the pin's \
         walk skips it at 14790 and answers the one returnable box"
    );
    let plain = seeded
        .iter()
        .find(|box_| box_.name == "plain-box")
        .expect("the rig seeded plain-box");
    let worn = seeded
        .iter()
        .find(|box_| box_.name == "worn-box")
        .expect("the rig seeded worn-box");
    assert!(
        frame.objects.local_id_of_uuid(plain.uuid).is_none(),
        "the plain box was not returned"
    );
    assert!(
        frame.objects.local_id_of_uuid(worn.uuid).is_some(),
        "the attachment was returned, which 14790 refuses"
    );
}

/// The by-ID walk's attachment leg — 14845's third, `sog.IsAttachment` — which
/// the recording cannot witness for the same reason the by-owner filter is a
/// beside-test: its `attach_by_id` answers 0 with or without the leg, because
/// the return door refuses an attachment whatever the walk hands it. The count
/// is the only witness here too, and the pin's is 1: the walk skips the
/// attachment before the once-per-linkset test and before the region's hourly
/// window is charged, and 14697-14709 count what was charged, so a walk that
/// selected it would answer 2 and have spent two prims of the window on an
/// object the pin never touches.
#[test]
fn the_by_id_walk_never_counts_an_attachment() {
    let rig = &RETURN_ATTACHMENT_RIG;
    let frame = return_frame(rig);
    let seeded = return_seeded(rig, &frame);
    let answer = return_scene_call(
        &frame,
        SceneCall {
            func: SCENE_RETURN_OBJECTS_BY_ID,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
            item: Some(Uuid::from_u128(RETURN_ITEM)),
            args: SceneArgs {
                lists: vec![vec![
                    ListValue::Key(key_text(KEY_W_BOX)),
                    ListValue::Key(key_text(KEY_WORN_BOX)),
                ]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the by-ID walk counted the attachment beside the plain box; the pin's \
         walk skips it at 14845 and answers the one returnable box"
    );
    let plain = seeded
        .iter()
        .find(|box_| box_.name == "plain-box")
        .expect("the rig seeded plain-box");
    let worn = seeded
        .iter()
        .find(|box_| box_.name == "worn-box")
        .expect("the rig seeded worn-box");
    assert!(
        frame.objects.local_id_of_uuid(plain.uuid).is_none(),
        "the plain box was not returned"
    );
    assert!(
        frame.objects.local_id_of_uuid(worn.uuid).is_some(),
        "the attachment was returned, which 14845 refuses"
    );
}

/// The per-object parcel refusal and its bare `ERR_PARCEL_PERMISSIONS` (14854
/// and 14861), which the recording's `mix` block cannot carry: that block always
/// has something else returnable, so `toReturn.Count == 0` never holds and the
/// code never answers. Two halves are proven here — the refusal alone answers
/// -2 with no shout, and the same list with a returnable box in it answers the
/// count instead, which is what 14861's `Count == 0` guard is for.
#[test]
fn a_refused_parcel_answers_the_code_only_when_nothing_else_is_returnable() {
    let rig = &RETURN_BLOCKS[6];
    let frame = return_frame(rig);
    let answer = return_scene_call(
        &frame,
        SceneCall {
            func: SCENE_RETURN_OBJECTS_BY_ID,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
            item: Some(Uuid::from_u128(RETURN_ITEM)),
            args: SceneArgs {
                lists: vec![vec![ListValue::Key(key_text(KEY_E_BOX))]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(-2)),
        "the east box alone is on a parcel nobody may return over, and the call did \
         not answer ERR_PARCEL_PERMISSIONS bare (14861)"
    );
    // The same list with the west box in it: something else is returnable, so
    // the refusal is a flag and not an answer.
    let answer = return_scene_call(
        &frame,
        SceneCall {
            func: SCENE_RETURN_OBJECTS_BY_ID,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(KEY_HOST_PART)),
            item: Some(Uuid::from_u128(RETURN_ITEM)),
            args: SceneArgs {
                lists: vec![vec![
                    ListValue::Key(key_text(KEY_E_BOX)),
                    ListValue::Key(key_text(KEY_W_BOX)),
                ]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the refused east box turned a returnable list into the parcel code"
    );
    assert!(
        frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(KEY_E_BOX))
            .is_some(),
        "the refused east box left the scene"
    );
    assert!(
        frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(KEY_W_BOX))
            .is_none(),
        "the returnable west box was not returned"
    );
}

/// The region's hourly return charge (`LSLSystemAPI.cs` 14662-14668,
/// 14691-14702), which the recording cannot reach: the harness's
/// `RegionInfo.ObjectCapacity` is 15000 (`RegionInfo.cs` 83) and the largest
/// list any block returns is four prims. The throttle's own clock is a parameter
/// and not a read, so the window is driven on synthetic instants: a charge that
/// fits, one that does not, an entry that expires at exactly one hour — 14691's
/// test is `>=`, so an entry an hour old has gone — and the total coming back
/// down after expiry.
#[test]
fn the_hourly_charge_fits_then_refuses_then_expires() {
    let base = Instant::now();
    let mut throttle = super::super::scene_return_objects::ReturnThrottle::new();
    // 14696's test is `Total + Prims > capacity`, so the total may reach the
    // capacity exactly and one prim past it is refused.
    assert!(
        throttle.charge(base, 10, 4),
        "a charge inside the capacity was refused"
    );
    assert!(
        throttle.charge(base, 10, 6),
        "a charge that brings the total to the capacity exactly was refused"
    );
    assert!(
        !throttle.charge(base, 10, 1),
        "a charge one prim past the capacity was admitted"
    );
    // The refused charge is not recorded (14697-14698 run only on admission), so
    // the window still holds the ten prims above.
    let hour = base + RETURN_THROTTLE_WINDOW_TEST;
    assert!(
        throttle.charge(hour, 10, 10),
        "an entry exactly an hour old had not expired, so the full capacity did not fit"
    );
    assert!(
        !throttle.charge(hour, 10, 1),
        "the new charge did not hold the window after the expiry"
    );
    // And a charge a second short of the hour still stands: the window is
    // `>=`, not `>`.
    let almost = base + RETURN_THROTTLE_WINDOW_TEST - Duration::from_secs(1);
    let mut tight = super::super::scene_return_objects::ReturnThrottle::new();
    assert!(tight.charge(base, 4, 4), "the first charge did not fit");
    assert!(
        !tight.charge(almost, 4, 1),
        "a charge one second inside the window expired early"
    );
}

/// The three exits `return_groups_to_owners` takes when the charge or the door
/// refuses, reached **through the frame** and not on the bare `ReturnThrottle`
/// above: the region's capacity installed through the region's own door, the
/// call made on the frame's scene-call channel, and the answer read back off the
/// scene. The struct test carries the window's arithmetic — expiry at exactly
/// one hour, the `>=` at 14691 — which no frame test can reach without waiting
/// an hour; these three carry what the struct cannot show, which is the answer
/// the call gives and what happens to the objects.
///
/// None of the three is reachable from the recording, and that is why they are
/// beside-tests and not a twelfth block: the harness's
/// `RegionInfo.ObjectCapacity` is 15000 (`RegionInfo.cs` 83) while the largest
/// list any block returns is four prims, so the pin's own window never closes
/// there, and the pin's delete queue never refuses inside a harness either.
///
/// - the first charge refused answers `ERR_THROTTLED` (-5) and moves nothing,
///   the pin's `break` leaving `ids` empty so 14708 answers the code;
/// - a charge refused after an earlier one was admitted answers the truncated
///   count and leaves the stopped group in the scene: 14696-14698 charge and
///   14701 count what was charged and not what was selected; and
/// - the derez queue refusing the job answers `ERR_GENERIC` (-1) with the
///   charge already spent, the counterpart of the pin's no-inventory-module
///   refusal at 14679-14683.
#[test]
fn the_first_charge_refused_answers_the_throttled_code() {
    let rig = &RETURN_THROTTLE_RIG;
    let frame = return_frame(rig);
    // No room at all: the window cannot hold one part of one group, so the
    // first charge is refused and the walk stops before it starts.
    install_return_capacity(&frame, 0);
    let seeded = return_seeded(rig, &frame);
    let answer = return_scene_call(&frame, return_by_id_call(&[KEY_W_BOX, KEY_M_BOX]));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(-5)),
        "the region's hourly window had no room for the call's first group and the \
         call did not answer ERR_THROTTLED (SlConst.cs 92, reached at 14708)"
    );
    // The other entry reaches the same charge: `llReturnObjectsByOwner` over the
    // script's owner's two parcels selects the same two groups (14771-14776) and
    // `ReturnGroupsToOwners` is the one function both bodies hand them to, so a
    // window with no room refuses it identically.
    let by_owner = return_scene_call(
        &frame,
        return_by_owner_call(KEY_TARGET, RETURN_SCOPE_PARCEL_OWNER),
    );
    assert_eq!(
        by_owner,
        SceneAnswer::Value(SceneValue::Int(-5)),
        "the by-owner call reached the same window and did not answer \
         ERR_THROTTLED"
    );
    for box_ in &seeded {
        assert!(
            frame.objects.local_id_of_uuid(box_.uuid).is_some(),
            "the throttled call returned {}",
            box_.name
        );
    }
}

/// The partial charge: the pin admits the groups it can, charges them, and stops
/// at the first that does not fit (`break`, 14699), so the groups before it are
/// charged and returned and the one it stopped at is neither. A walk that
/// refused the whole call would answer -5 here and a walk that charged everything
/// regardless would answer 2, so the count is the witness for the `break` and the
/// two state reads are the witness for what the break left behind.
#[test]
fn a_charge_refused_after_an_earlier_one_answers_the_truncated_count() {
    let rig = &RETURN_THROTTLE_RIG;
    let frame = return_frame(rig);
    // One prim of window: the west box's single part brings the total to the
    // capacity exactly, which 14696's `>` admits, and the middle box's part is
    // one prim past it.
    install_return_capacity(&frame, 1);
    let seeded = return_seeded(rig, &frame);
    let answer = return_scene_call(&frame, return_by_id_call(&[KEY_W_BOX, KEY_M_BOX]));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the charge stopped at the middle box and the call did not answer the one \
         group charged before it (14696-14698, counted at 14709)"
    );
    let west = seeded
        .iter()
        .find(|box_| box_.name == "west-box")
        .expect("the rig seeded west-box");
    let middle = seeded
        .iter()
        .find(|box_| box_.name == "middle-box")
        .expect("the rig seeded middle-box");
    assert!(
        frame.objects.local_id_of_uuid(west.uuid).is_none(),
        "the charged west box was not returned"
    );
    assert!(
        frame.objects.local_id_of_uuid(middle.uuid).is_some(),
        "the box the refused charge stopped at left the scene, which the pin's \
         break does not reach"
    );
}

/// The derez queue refusing the job: the pin's cannot-copy check (14679-14683)
/// answers `ERR_GENERIC` before any charge, and this row's counterpart — the
/// queue's refusal, whose arm rolls the call's charges back — answers the same
/// code with the object still in the scene and the window as it was. The
/// capacity is one prim so the rollback is the call's whole window: a second
/// call in the same hour on a window still carrying the phantom charge would be
/// answered `ERR_THROTTLED` (-5) for the box the refused call never returned,
/// and the -1 below is the witness that it is not.
///
/// The refusal is driven the way the region reaches it with no copy worker: the
/// inbox is handed out once and dropped, so `enqueue_derez_copies`'s send finds
/// the channel closed and answers false, which `return_objects` names
/// `ReturnOutcome::QueueRefused`. The other refusal cause — the reservation full
/// at `TAKE_JOBS` — is the same arm, and the test below drives it end to end:
/// sixteen real rides fill every slot, the inbox frees them, and a second call
/// in the same hour returns the object the refused call left.
///
/// The first half of the test is the contrast that makes the second mean what it
/// says: the same rig and the same call on a frame whose copy worker is present
/// rides, so the -1 is the queue's answer and not another exit on the path.
#[test]
fn the_derez_queue_refusing_answers_the_generic_code() {
    let rig = &RETURN_THROTTLE_RIG;
    let riding = return_frame(rig);
    assert_eq!(
        return_scene_call(&riding, return_by_id_call(&[KEY_W_BOX])),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the call did not ride the derez queue on a frame whose copy worker is \
         present, so the refusal below would prove nothing"
    );
    let frame = return_frame(rig);
    // One prim of window: the refused call's charge is its whole window, so a
    // window that kept it answers the second call -5 and the -1 below is the
    // rollback's witness.
    install_return_capacity(&frame, 1);
    let seeded = return_seeded(rig, &frame);
    let worker = frame.take_inbox();
    assert!(
        worker.is_some(),
        "a fresh frame's copy worker was not there to take away"
    );
    drop(worker);
    let answer = return_scene_call(&frame, return_by_id_call(&[KEY_W_BOX]));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the derez queue refused the job and the call did not answer ERR_GENERIC \
         (SlConst.cs 88), the counterpart of 14679-14683"
    );
    let west = seeded
        .iter()
        .find(|box_| box_.name == "west-box")
        .expect("the rig seeded west-box");
    assert!(
        frame.objects.local_id_of_uuid(west.uuid).is_some(),
        "the refused return took the west box out of the scene; a refused job \
         copies nothing and deletes nothing"
    );
    // The same call again in the same hour. The window holds one prim and the
    // west box is one, so a window still carrying the refused call's charge
    // refuses this one's charge and answers -5; the -1 says the refund put the
    // prim back and the queue, not the window, is what still refuses.
    let second = return_scene_call(&frame, return_by_id_call(&[KEY_W_BOX]));
    assert_eq!(
        second,
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the refused call's charge was not rolled back: the second call in the \
         same hour was answered ERR_THROTTLED for the box that never returned"
    );
}

/// The queue rig's keys, `RETURN_QUEUE_KEY_BASE` up: sixteen of them ride and
/// the seventeenth answers the refused call twice. The base is past every key
/// this file's rigs name (the highest is `KEY_HOST_PART` at 0x4580).
const RETURN_QUEUE_KEY_BASE: u128 = 0x4590;

/// The queue rig's box count: the sixteen `TAKE_JOBS` rides fill the
/// reservation, and the seventeenth is the call the refusal and the second
/// answer.
const RETURN_QUEUE_BOX_COUNT: usize = 17;

/// The seventeen plain TARGET boxes of the reservation-full rig, built at run
/// time and leaked: the rig type carries `&'static` slices and the test process
/// owns the memory for its life. Every box stands on the middle strip the
/// script's owner owns, four metres apart, so none overlaps another and every
/// one resolves to a parcel that returns it — 14849-14850's null-parcel skip
/// and the exemption never fire on this rig.
fn return_queue_boxes() -> &'static [ReturnBox] {
    let boxes: Vec<ReturnBox> = (0..RETURN_QUEUE_BOX_COUNT)
        .map(|index| ReturnBox {
            name: Box::leak(format!("q-box-{index:02}").into_boxed_str()),
            owner: KEY_TARGET,
            key: RETURN_QUEUE_KEY_BASE + index as u128,
            at: [
                90.0 + 4.0 * index as f32,
                RETURN_AT_MIDDLE[1],
                RETURN_AT_MIDDLE[2],
            ],
            attachment: false,
        })
        .collect();
    Box::leak(boxes.into_boxed_slice())
}

/// The reservation-full rig: seventeen boxes and nothing the two bodies read
/// differently — the same grant, owner and land channel as `RETURN_THROTTLE_RIG`.
fn return_queue_rig() -> ReturnRig {
    ReturnRig {
        source: None,
        granter: Some(KEY_SCRIPT_OWNER),
        estate_owner: None,
        managers: &[],
        west_group: None,
        boxes: return_queue_boxes(),
        linkset: false,
        record_host: false,
    }
}

/// The reservation-full refusal, end to end: sixteen real `llReturnObjectsByID`
/// calls ride sixteen boxes and hold every `region.take-jobs` slot — the jobs
/// buffer in the channel because the inbox the test holds is never read — and
/// the seventeenth box's call refuses at the full reservation with the window's
/// last prim of room charged, which the refusal rolls back. Draining the
/// sixteen jobs through the inbox, the worker's own door with each `try_recv`
/// freeing its slot, and calling again in the same hour then rides: the answer
/// 1 and the gone box are the rollback's witness, because a window still
/// carrying the phantom prim (capacity 17, total 17) would refuse the second
/// call's charge and answer -5.
#[test]
fn a_refused_call_rolls_back_the_charge_and_a_second_call_returns_the_object() {
    let rig = return_queue_rig();
    let frame = return_frame(&rig);
    // The seventeen prims of the queue's own arithmetic: the sixteen rides
    // charge one each and the refused call's seventeenth fits exactly.
    install_return_capacity(&frame, RETURN_QUEUE_BOX_COUNT as i32);
    let mut inbox = frame
        .take_inbox()
        .expect("a fresh frame's copy worker was not there to hold");
    let seeded = return_seeded(&rig, &frame);
    assert_eq!(
        seeded.len(),
        RETURN_QUEUE_BOX_COUNT,
        "the rig did not seed seventeen boxes"
    );
    // The sixteen rides, each through the real scene-call door, each answering
    // 1 and each holding its slot until the inbox takes the job.
    for box_ in &rig.boxes[..RETURN_QUEUE_BOX_COUNT - 1] {
        assert_eq!(
            return_scene_call(&frame, return_by_id_call(&[box_.key])),
            SceneAnswer::Value(SceneValue::Int(1)),
            "the ride of {} did not answer 1",
            box_.name
        );
    }
    assert_eq!(
        frame.take_waiting.load(Ordering::Acquire),
        16,
        "the sixteen rides did not fill all sixteen slots"
    );
    // The seventeenth call refuses at the full reservation: the pin's
    // no-module counterpart's other cause, the window's last prim charged and
    // the refusal's witness that the box stays and the slot count holds.
    let last = &rig.boxes[RETURN_QUEUE_BOX_COUNT - 1];
    let last_uuid = Uuid::from_u128(last.key);
    assert_eq!(
        return_scene_call(&frame, return_by_id_call(&[last.key])),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the reservation-full refusal did not answer ERR_GENERIC (SlConst.cs \
         88), the counterpart of 14679-14683"
    );
    assert!(
        frame.objects.local_id_of_uuid(last_uuid).is_some(),
        "the refused call took {} out of the scene; a refused job copies \
         nothing and deletes nothing",
        last.name
    );
    assert_eq!(
        frame.take_waiting.load(Ordering::Acquire),
        16,
        "the refusal did not leave the sixteen slots held"
    );
    // The worker takes the sixteen buffered jobs and each frees its slot, the
    // way the region's copy worker does.
    let mut taken = 0;
    while let Ok(job) = inbox.try_recv() {
        assert_eq!(
            job.action,
            crate::take::DerezAction::Return,
            "the inbox held a job that is not a return"
        );
        taken += 1;
    }
    assert_eq!(taken, 16, "the inbox did not hold the sixteen rides");
    assert_eq!(
        frame.take_waiting.load(Ordering::Acquire),
        0,
        "draining the inbox did not free the slots"
    );
    // The second call in the same hour rides and returns the object.
    assert_eq!(
        return_scene_call(&frame, return_by_id_call(&[last.key])),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the second call in the same hour did not return the object: the \
         refused call's charge was not rolled back"
    );
    assert!(
        frame.objects.local_id_of_uuid(last_uuid).is_none(),
        "the returned {} stayed in the scene",
        last.name
    );
}

/// The group-owned leg of `CheckReturnPermission` (14622), which no block of
/// the recording reaches: every part the rigs store is agent-owned with
/// `group_id` nil, so 14619's test fails everywhere and the leg the pin answers
/// through `IsInGroupOwnersRole` — no groups module registered, so `false`,
/// 14630 — had no witness at all. Two frames off one rig, differing only in who
/// granted the script.
///
/// The first is the state a deeded object is actually in, an agent's granter,
/// and it answers the pin's code with the pin's whole line and moves nothing.
/// It witnesses nothing on its own: a walk that stopped testing 14619 would
/// answer the same code, because an agent's granter is not the owner's. The
/// second frame's granter **is** the owner's key, which is the state the two
/// readings part company in — 0 on an agent-owned part, as
/// `exempt_by_owner_script_owner` records, and -4 on a deeded one — so a Ferroan
/// that dropped the leg answers `Int(1)` here, having returned the west box.
#[test]
fn a_deeded_script_s_grant_answers_the_no_module_code() {
    let rig = &RETURN_THROTTLE_RIG;
    let agent = return_frame_with_host(rig, return_deeded_host_part(rig, KEY_TARGET));
    let agent_seeded = return_seeded(rig, &agent);
    assert_eq!(
        return_scene_call(&agent, return_by_id_call(&[KEY_W_BOX])),
        return_runtime_permissions(),
        "a deeded script's grant was not refused with the pin's no-module code \
         (SlConst.cs 91, reached at 14622 through 14729-14732)"
    );
    let deeded = return_frame_with_host(rig, return_deeded_host_part(rig, KEY_SCRIPT_OWNER));
    let seeded = return_seeded(rig, &deeded);
    assert_eq!(
        return_scene_call(&deeded, return_by_id_call(&[KEY_W_BOX])),
        return_runtime_permissions(),
        "the grant the owner itself made was admitted on a deeded part, so 14619's \
         test is not being read and the group-owned leg at 14622 is not reached"
    );
    for (frame, boxes, which) in [
        (&agent, &agent_seeded, "the agent's granter"),
        (&deeded, &seeded, "the owner's own granter"),
    ] {
        for box_ in boxes {
            assert!(
                frame.objects.local_id_of_uuid(box_.uuid).is_some(),
                "a refused grant still returned {} under {which}",
                box_.name
            );
        }
    }
}

/// The pin's `ReturnObjectsError` for `ERR_RUNTIME_PERMISSIONS` (14729-14732),
/// the shape the grant's refusal rides at both entries (14747-14748 and
/// 14826-14827): a `ValueDelayed` carrying the code and the whole shouted line,
/// `sleep_ms` at zero under this rig's `ChatThrottle = false` as
/// [`return_null_item`] explains, and not at the 15 the pin's `ChatSleep` would
/// leave with the switch on.
fn return_runtime_permissions() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Int(-4),
        sleep_ms: 0,
        shout: Some(crate::notecard::script_error_shout(
            "LSL Runtime Error: No permissions to return objects",
        )),
    }
}

/// The parcel scope's refusal: `MayReturnOnParcel` (14762-14770) fails when the
/// script's owner neither owns the parcel under the call nor is estate staff,
/// and the pin answers `ERR_PARCEL_PERMISSIONS` through `ReturnObjectsError`.
/// No block of the recording reaches it — the scripted prim stands on the west
/// strip, which the rig's owner owns — so the exit had no witness.
///
/// The host part is moved to the east strip, whose parcel the rig's owner does
/// not own, and the scope is the recording's own `scope_parcel`. A
/// `may_return_on_parcel` that always admitted pushes that east parcel into
/// scope and selects nothing over it, because both of this rig's boxes stand on
/// the west and middle strips, and answers 0 here.
#[test]
fn a_parcel_the_script_s_owner_does_not_own_refuses_the_parcel_scope() {
    let rig = &RETURN_THROTTLE_RIG;
    let frame = return_frame_with_host(
        rig,
        return_scope_host_part(rig, KEY_SCRIPT_OWNER, RETURN_AT_EAST),
    );
    let seeded = return_seeded(rig, &frame);
    assert_eq!(
        return_scene_call(
            &frame,
            return_by_owner_call(KEY_TARGET, RETURN_SCOPE_PARCEL)
        ),
        return_parcel_permissions(),
        "the parcel scope admitted a call over a parcel the script's owner owns \
         neither itself nor as estate staff (SlConst.cs 89, reached at \
         14762-14770)"
    );
    for box_ in &seeded {
        assert!(
            frame.objects.local_id_of_uuid(box_.uuid).is_some(),
            "a refused parcel scope still returned {}",
            box_.name
        );
    }
}

/// The parcel-owner scope's refusal: the pin fills the scope with every parcel
/// the script's owner owns and answers `ERR_PARCEL_PERMISSIONS` when there is
/// none at all (14771-14776). The recording's `scope_parcel_owner` block answers
/// 2 from an owner who owns two, so the empty side of the same test had no
/// witness either.
///
/// The host part's owner is moved to a key the region holds no parcel for, and
/// the grant follows it, so the call reaches the scope at all. A walk that
/// dropped the refusal fills nothing, selects nothing over an empty scope and
/// answers 0 here.
#[test]
fn an_owner_with_no_parcel_refuses_the_parcel_owner_scope() {
    let rig = &RETURN_THROTTLE_RIG;
    let frame =
        return_frame_with_host(rig, return_scope_host_part(rig, KEY_TARGET, RETURN_AT_HOST));
    let seeded = return_seeded(rig, &frame);
    assert_eq!(
        return_scene_call(
            &frame,
            return_by_owner_call(KEY_OTHER, RETURN_SCOPE_PARCEL_OWNER)
        ),
        return_parcel_permissions(),
        "the parcel-owner scope admitted a call from an owner who owns no parcel \
         in the region (SlConst.cs 89, reached at 14771-14776)"
    );
    for box_ in &seeded {
        assert!(
            frame.objects.local_id_of_uuid(box_.uuid).is_some(),
            "a refused parcel-owner scope still returned {}",
            box_.name
        );
    }
}

/// The scripted prim with the owner and the parcel the scope's permission test
/// reads moved off the rig's defaults. The grant follows the owner, because a
/// granter that is not the owner's is refused at 14620 before any scope is read
/// and these two tests are about the scope and not about the grant.
fn return_scope_host_part(rig: &ReturnRig, owner: u128, at: [f32; 3]) -> ObjectPart {
    let mut part = return_host_part(rig);
    part.owner_id = Uuid::from_u128(owner);
    part.group_id = Uuid::nil();
    part.group_position = at;
    let row = part
        .items
        .last_mut()
        .expect("the rig's scripted prim carries its one running item");
    assert!(
        row.perms_mask & PERM_RETURN_OBJECTS != 0,
        "the rig's scripted prim carries no return grant, so these tests would \
         reach 14614's refusal and not the scope at 14762-14776"
    );
    row.perms_granter = Uuid::from_u128(owner);
    part
}

/// The pin's `ReturnObjectsError` for `ERR_PARCEL_PERMISSIONS` (14729-14732),
/// the shape both scope refusals ride (14762-14776): a `ValueDelayed` carrying
/// the code and the whole shouted line, `sleep_ms` at zero under this rig's
/// `ChatThrottle = false` as [`return_null_item`] explains.
fn return_parcel_permissions() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Int(-2),
        sleep_ms: 0,
        shout: Some(crate::notecard::script_error_shout(
            "LSL Runtime Error: No parcel/region permission to return objects",
        )),
    }
}

/// The parcel-less region: `Scene::parcels` is `None` when the region has no
/// land channel, and both bodies branch on it before either walks — the
/// by-owner one answering the pin's null parcel at 14756-14759, shouting
/// `ERR_GENERIC` for the region scope and answering it bare for the two parcel
/// scopes, and the by-ID one answering the count it found, 0, because with no
/// channel every object's parcel is null and the walk selects nothing
/// (14849-14850). Every rig passes a map, so neither branch had a witness.
#[test]
fn a_region_with_no_land_channel_answers_the_pin_s_four() {
    let rig = &RETURN_THROTTLE_RIG;
    let frame = return_frame_with_land(rig, return_host_part(rig), None);
    assert_eq!(
        return_scene_call(
            &frame,
            return_by_owner_call(KEY_TARGET, RETURN_SCOPE_REGION)
        ),
        return_generic_shouted(),
        "the region scope over a region with no land channel did not shout the \
         pin's ERR_GENERIC (SlConst.cs 88, reached at 14757)"
    );
    for scope in [RETURN_SCOPE_PARCEL, RETURN_SCOPE_PARCEL_OWNER] {
        assert_eq!(
            return_scene_call(&frame, return_by_owner_call(KEY_TARGET, scope)),
            SceneAnswer::Value(SceneValue::Int(-1)),
            "the parcel scope {scope} over a region with no land channel answered \
             something but the pin's bare ERR_GENERIC (14757-14759)"
        );
    }
    assert_eq!(
        return_scene_call(&frame, return_by_id_call(&[KEY_W_BOX])),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the by-ID call over a region with no land channel did not answer the \
         count it found (14849-14850)"
    );
}

/// The position no band answers, from both sides of the same handler. The host
/// standing past every band makes the by-owner body's `at_metres` over the call's
/// own position the pin's null parcel (14756-14759), which shouts for the region
/// scope and answers bare for the parcel scope; and a box standing past every
/// band is skipped by the by-ID walk (14849-14850) while its neighbour on the
/// middle strip is returned.
///
/// The second pair is the witness for the first reading of the box: the same
/// rig, the same owner and the same call shape, differing only in the position
/// the land channel answers, so the 0 over `edge-box` is the parcel's and not a
/// path that never returns anything.
#[test]
fn a_position_no_band_answers_is_the_pin_s_null_parcel() {
    let rig = &RETURN_BAND_RIG;
    let over = return_frame_with_host(
        rig,
        return_scope_host_part(rig, KEY_SCRIPT_OWNER, RETURN_AT_OUT_OF_BAND),
    );
    assert_eq!(
        return_scene_call(&over, return_by_owner_call(KEY_TARGET, RETURN_SCOPE_REGION)),
        return_generic_shouted(),
        "the region scope over a position no band answers did not shout the pin's \
         ERR_GENERIC (SlConst.cs 88, reached at 14757-14759)"
    );
    assert_eq!(
        return_scene_call(&over, return_by_owner_call(KEY_TARGET, RETURN_SCOPE_PARCEL)),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "the parcel scope over a position no band answers did not answer the pin's \
         bare ERR_GENERIC (14757-14759)"
    );
    let frame = return_frame_with_host(rig, return_host_part(rig));
    install_return_capacity(&frame, 10);
    let seeded = return_seeded(rig, &frame);
    assert_eq!(
        return_scene_call(&frame, return_by_id_call(&[KEY_EDGE_BOX])),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the by-ID walk selected a box whose position no band answers (14849-14850)"
    );
    assert_eq!(
        return_scene_call(&frame, return_by_id_call(&[KEY_M_BOX])),
        SceneAnswer::Value(SceneValue::Int(1)),
        "the contrast box on the middle strip was not returned, so the 0 above \
         proves nothing about the skipped one"
    );
    for box_ in &seeded {
        let here = frame.objects.local_id_of_uuid(box_.uuid).is_some();
        let want = box_.name == "edge-box";
        assert_eq!(
            here, want,
            "{} after a call over it: a box past every band is skipped, and the \
             middle box is returned",
            box_.name
        );
    }
}

/// The pin's `ReturnObjectsError` for `ERR_GENERIC` (14729-14730), the shape the
/// land channel's refusal rides on the region scope: a `ValueDelayed` carrying
/// the code and the whole shouted line, `sleep_ms` at zero under this rig's
/// `ChatThrottle = false` as [`return_null_item`] explains.
fn return_generic_shouted() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Int(-1),
        sleep_ms: 0,
        shout: Some(crate::notecard::script_error_shout(
            "LSL Runtime Error: No parcel found for permissions to return objects",
        )),
    }
}

/// `SlConst.OBJECT_RETURN_REGION` (`SlConst.cs` 170 at Pin10), the scope the
/// land channel's refusal answers loudly: every parcel of the region.
const RETURN_SCOPE_REGION: i32 = 4;

/// `SlConst.OBJECT_RETURN_PARCEL` (`SlConst.cs` 168 at Pin10), the scope the
/// parcel refusal below drives: the one parcel the call stands on.
const RETURN_SCOPE_PARCEL: i32 = 1;

/// `SlConst.OBJECT_RETURN_PARCEL_OWNER` (`SlConst.cs` 169 at Pin10), the scope
/// the by-owner charge test above names: every parcel the script's owner owns,
/// which for this rig is the two the two boxes stand on (14771-14776).
const RETURN_SCOPE_PARCEL_OWNER: i32 = 2;

/// `ReturnThrottleWindow` (14668), as the test above drives it.
const RETURN_THROTTLE_WINDOW_TEST: Duration = Duration::from_secs(3_600);

/// One pinned key as the text the pin's `UUID.TryParse` reads.
fn key_text(tail: u128) -> Vec<u8> {
    Uuid::from_u128(tail).to_string().into_bytes()
}

/// The pin's null item (14745, 14824): `ERR_GENERIC` with
/// `LSLError("No item found from which to run script")`, so the line carries the
/// `LSL Runtime Error: ` leg in front of `ShoutError`'s `Script error: ` (277,
/// 658-663).
///
/// The pause is zero and the prefix is not, and the zero is the rig's switch
/// and not a booking. `ScriptShoutError` runs `ShoutError` and then `ChatSleep`
/// (269-273), and `ChatSleep` tests `[InWorldz.Phlox] ChatThrottle` before it
/// sleeps (257-261), so the pause is the switch's and nothing else's; Q275
/// carries it through the deferred answer as `chat_sleep(self.chat_throttle)`
/// (`scene_return_objects.rs` 286-312 and 318-326). This rig's frame is built
/// over `default_jolt_config` (`frame.rs` 15999-16002), whose `[InWorldz.Phlox]`
/// section sets `ChatThrottle = false`, and `scene_open` reads the switch off
/// that config (`scene_open.rs` 213), so `chat_sleep` answers 0 here exactly as
/// the pin answers it with the switch off.
///
/// The figure is therefore the pin's source read against the rig's switch and
/// **not** the recording's: `return-objects.txt` carries no wake line, and the
/// oracle's own engine ran with the pin's default rather than with this rig's —
/// `PhloxEngine.cs` 185 and 304 default `ChatThrottle` to `true`, the pin's
/// harness sets only `Enabled` in the section (`Tests/InWorldz.Phlox.Tests/
/// SchedulerHarness.cs` 74-75) and `Sets/ReturnObjects.cs` 509-514 adds no key.
/// The switch-on half is driven where the recording cannot reach it, in
/// `sleeps_run.rs`'s Q275 runs; the one of them that reads a return-objects
/// refusal under the switch is
/// `the_return_objects_permission_refusal_parks_with_the_chat_throttle_on`,
/// and it reads `return_objects_error`'s `ERR_RUNTIME_PERMISSIONS` code
/// (307) and **not** this helper's null item (321), which the region-start
/// rig cannot reach at all — `return_host` resolves there, the drive
/// always carrying its own part and item row — so 321 stays witnessed
/// only at this rig's switch-off reading. `docs/found/Q456.md` records
/// the contest Q367 left open and how Q275 closed it.
fn return_null_item() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Int(-1),
        sleep_ms: 0,
        shout: Some(crate::notecard::script_error_shout(
            "LSL Runtime Error: No item found from which to run script",
        )),
    }
}
