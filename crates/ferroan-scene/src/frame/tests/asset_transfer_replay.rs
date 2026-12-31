// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q939's (P5.117) asset-transfer replay: the fifteen `transfer_cases`
//! `fixtures/xfer/observations.json` carries, driven through the region's own
//! door and read off the viewer's feed.
//!
//! The recording was made from the pin's own `LLClientView`.
//! `HandleTransferRequest` (10192-10221) takes the (153), the branch at 10198
//! decides whether the permission gate runs at all, `MakeAssetRequest`
//! (13292-13309) reads the id its source names and asks the asset service,
//! `InventoryAccessModule.CanGetAgentInventoryItem` (1343-1389) answers the read
//! the viewer's own inventory's road makes, `AssetReceived` (13317-13379) decides
//! what comes back, and `SendAsset` (3726-3808), `SendAssetNotFound`
//! (3810-3821) and `HandleTransferAbort` (11586-11588) are the three answers.
//! What this file owns is the scene's decisions on that road: which gate runs and
//! in which order, which of the five inline checks at 10272-10312 fires, which id
//! the source names, what parameters come back, how the bytes are cut, and what a
//! refusal leaves on the feed.
//!
//! It does not own the wire. The (153) datagram's inbound coding, the (154) and
//! (17) datagrams' headers, the zero coding the template marks at 3494, the
//! reliable-not-zero-coded choice (17) makes and the (135) alert's framing are
//! proved in `crates/ferroan-client/src/circuit_tests.rs`, which encodes and
//! decodes the same packets over the same template. So the fixture types below
//! declare no `step.request`, no `prim.local_id`, no `sent.datagram`, no
//! `sent.body_len` and no `sent.plain_len`: those describe the wire and the
//! oracle's own bookkeeping of it, `serde_json` skips what a struct does not
//! declare, and every comparison below reads the **decoded** fields the feed
//! carries — each `TransferInfo`'s channel, target, status, size, parameters and
//! transfer id, each `TransferPacket`'s number, status and bytes, and the alert's
//! text. A case whose `sent` array is empty asserts the feed got nothing of any
//! kind, which is the whole of a refusal's observable shape: 10241-10247,
//! 10260-10261, 10265-10266 and 10272-10312's five returns are all silence.
//!
//! The pin has no queue. `MakeAssetRequest` calls `m_assetService.Get` from the
//! packet thread (13306-13307) and the inventory read at 1345 runs on the thread
//! 10203 spawned, both blocking service calls off the frame only because the
//! pin's frame is not a thread; Ferroan's frame owns the scene state and answers
//! every scene call on its own loop (D6, D39), so both reads go to the region's
//! worker and come back through [`Scene::transfer_fetched`] the way Q375's
//! notecard fetch does. A scene built by hand has no worker behind it
//! (`frame.rs` 43873-43877 says why), so [`Rig::seated`] takes the receiver out
//! and wraps it in the same [`TransferInbox`] the region's
//! `asset_transfer_drive.rs` holds. [`Rig::answer_queued`] then stands in for the
//! worker's loop: it takes each admitted job, answers it with what the recorded
//! world holds and posts the answer back, so a road that admits two reads — the
//! viewer's own inventory's, which posts the asset read once its item has
//! passed the view gate at 1362-1377 — is answered twice, in order.
//!
//! Every asset body the rig answers with is the pattern the recording's own
//! `pattern` line names: "byte i of the file is (i % modulus) as a byte". The
//! modulus is 251, `XferPlainModulus` at `tools/xfer-oracle/Program.cs` 164, and
//! [`pattern`] below fills a body with it. The comparison is against the
//! recorded `data` hex rather than against a figure derived here, so a wrong
//! modulus, a wrong chunk length or a wrong order reddens.
//!
//! What the recording cannot carry, and the hand-built cases after the separator
//! below carry instead:
//!
//! - The order of the prim road's checks. Every one of the seven returns is
//!   silence and the pin writes a different `log::warn` beside each, but no test
//!   in this repository can read a log line — there is no log-capture helper
//!   anywhere in the crates — so the order is witnessed by construction: one link
//!   broken at a time with every other link sound, beside a control that is
//!   answered. [`the_prim_road_checks_the_part_then_the_item_then_the_type_then_the_five`]
//!   says plainly at its head what that does and does not prove.
//! - The asymmetry at 10268. It is an `else`, so a notecard item in a prim skips
//!   all five inline checks including `tii.AssetID != requestID` (10306) and a
//!   resident who may edit one notecard can name any asset id on that road. The
//!   recording's one notecard case names the item's own asset, so it cannot show
//!   the mismatch going unanswered; [`a_notecard_item_never_has_its_asset_id_compared_and_a_texture_item_does`]
//!   builds the world that does.
//! - The gate at 10198-10211 under both modes in one world.
//!   [`the_gate_at_10200_is_the_only_thing_between_a_viewer_and_an_asset_id`]
//!   holds the recorded case 13's request — a task whose item does not exist and
//!   an asset id the prim holds no item for — and answers it under `Bypass` and
//!   under `Enforce`, which is what shows the gate is the only thing between a
//!   viewer and an arbitrary asset id on that road.
//! - The three bounds Ferroan adds where the pin has none: `transfer.inflight`
//!   (8, per viewer), `region.transfer-jobs` (64, shared) and `transfer.bytes`
//!   (1 MiB, outstanding on the feed). All three refuse with silence, reporting
//!   `ferroan_diag`, so each test takes [`crate::parcels::limits_lock`] and reads
//!   the counter's delta beside the feed's emptiness.
//! - [`Scene::apply_transfer_abort`]'s empty handler against a read that is still
//!   queued, which the recording's single-world single-viewer setup cannot stage.
//! - A departure a re-arrival answers, which the recording's one viewer and one
//!   session cannot stage either:
//!   [`an_abandoned_answer_lands_on_a_returned_viewer_and_spends_nothing`] drives
//!   `Request::Remove` and `Request::Attach` and holds the two figures a stale
//!   answer must not spend against the session that replaced it.
//!
//! Three of the fifteen recorded gate readings are the oracle's stub rather than
//! a fact a real permissions module would answer, and the walk below leaves all
//! three to a test of their own. Case 4 (`transfer_prim_notecard_denied`) and
//! case 6 (`transfer_prim_script_denied`) record `can_edit_notecard`/`can_edit_script`
//! false against a prim owned by the recorded viewer with `ownerMask` 647168 and
//! an item that is the recorded viewer's own with `currentPermissions` 2147483647:
//! Ferroan's [`Scene::transfer_edit_gate`] reads the world and not a subscribed
//! handler, and both of its gates answer **true** for that world, so those two
//! cases seat a stranger instead and keep every other recorded column. Case 11
//! (`transfer_agent_item_script_denied`) records `can_view_script` false against
//! an item that is the viewer's own with full permissions, and
//! [`Scene::transfer_agent_item_gate`]'s `can_view_in_inventory` has no owner
//! branch under `Enforce` — the mask is the only lever — so that case strips
//! `PERM_COPY` off the fetched item, which is the reading `CanViewScript`'s
//! user-inventory branch (2092-2126) refuses on. Each names its deviation at its
//! head. `PermissionMode::Bypass` cannot force a denial to stand in for any of
//! them: [`Scene::bypass_value`] is hardcoded `true`.
//!
//! One figure in the recording does not agree with itself and this file reads
//! neither side of it: case 11's alert entry carries `plain_len` 69, which is its
//! own `datagram_len`, while case 0's `TransferInfo` carries `body_len` 64 against
//! a 39-byte `datagram_len`. Both are the oracle's bookkeeping of the wire and
//! neither is a field the feed carries, so no declaration below claims one.

use super::*;

use crate::asset_transfer::{
    MAX_TRANSFER_BYTES_PER_PACKET, PARAMS_ITEM, PARAMS_REQUEST, PARAMS_TASK, SOURCE_ASSET,
    SOURCE_SIM_ESTATE, SOURCE_SIM_INVENTORY_ITEM, TRANSFER_BYTES, TRANSFER_INFLIGHT, TRANSFER_JOBS,
    TransferAsset, TransferFetch, TransferInbox, TransferItem, TransferJob, uuid_at,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ferroan_protocol::msgs;

/// The revision the recording was made at, and the only one
/// [REFERENCES.md](../../../../../REFERENCES.md) names for this row.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The viewer the recorded cases seat, taken from the recording's own `agent`
/// line rather than invented. The recorded prim's `owner_id` and the recorded
/// item's `owner_id` are the same UUID, and a hand-built viewer would refuse at
/// 10272-10278 and 10288-10294 in every case that means to grant. It collides
/// with nothing the other frame replays use.
const AGENT: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0735);

/// The stranger the three stub cases and the broken-link cases seat: not the
/// owner of anything the world holds, not an administrator and in no group any
/// part names, so every mask the fold produces refuses it and `item_mask` answers
/// zero for its items.
const STRANGER: Uuid = Uuid::from_u128(0x939e_0000_0000_0000_0000_0000_0000_0001);

/// The prim the hand-built cases put on the region.
const PART: Uuid = Uuid::from_u128(0x939c_0000_0000_0000_0000_0000_0000_0001);

/// A texture item in it, and the notecard item beside it.
const TEXTURE_ITEM: Uuid = Uuid::from_u128(0x939c_0000_0000_0000_0000_0000_0000_0002);
const NOTECARD_ITEM: Uuid = Uuid::from_u128(0x939c_0000_0000_0000_0000_0000_0000_0003);

/// The asset a texture item holds, and the one the asymmetry case's two items
/// both hold while the viewer names a third.
const TEXTURE_ASSET: Uuid = Uuid::from_u128(0x939b_0000_0000_0000_0000_0000_0000_0001);
const PRIM_ASSET: Uuid = Uuid::from_u128(0x939b_0000_0000_0000_0000_0000_0000_0002);
const ASKED_ASSET: Uuid = Uuid::from_u128(0x939b_0000_0000_0000_0000_0000_0000_0003);

/// Ids no part and no inventory item holds, for the two refusals at 10241-10247
/// and 10250-10256.
const MISSING_PRIM: Uuid = Uuid::from_u128(0x939c_0000_0000_0000_0000_0000_0000_00fd);
const MISSING_ITEM: Uuid = Uuid::from_u128(0x939c_0000_0000_0000_0000_0000_0000_00fe);

/// The owner a **library** row carries: `Constants.cs` 84-85's `m_MrOpenSimID`,
/// which `LibraryService.cs` 50 holds as `libOwner` and 199-200 stamps on every
/// row it reads, and which `fixtures/library/tree.json` records as `owner` and
/// `creator_id` on all 123 of the pin's default library's items. A library row is
/// owned by the grid's library and not by the viewer reading it, which is why the
/// gate admits one on the flag (`PermissionsModule.cs` 2187-2193) and not on an
/// owner branch.
const LIBRARY_OWNER: Uuid = Uuid::from_u128(0x1111_1111_1111_0000_0000_0001_00bb_a000);

/// The first of the five notecards [`a_notecard_owned_by_someone_else_is_read_on_the_group_branch`]
/// seats, the other four running on from it.
const GROUP_ITEM_BASE: u128 = 0x939c_0000_0000_0000_0000_0000_0000_0010;

/// The four groups the notecard group branch (1491-1510) turns on, each with the
/// membership the viewer's service copy holds. Every prim item the fifteen
/// recorded cases carry has a nil `GroupID`, so 1493's `ti.GroupID.IsZero()`
/// answers true in all of them and the branch below is reached by none; these are
/// hand-built for it. `GROUP` is one the viewer belongs to and which owns nothing,
/// `DEEDED_MANIPULATE` and `DEEDED_IDLE` are the two groups an item can be deeded
/// to at once — one whose member carries `ObjectManipulate` and one whose does
/// not — and `UNKNOWN_GROUP` is the one `GroupMemberPowers` (546-560) holds no
/// membership row for.
const GROUP: Uuid = Uuid::from_u128(0x939f_0000_0000_0000_0000_0000_0000_0001);
const DEEDED_MANIPULATE: Uuid = Uuid::from_u128(0x939f_0000_0000_0000_0000_0000_0000_0002);
const DEEDED_IDLE: Uuid = Uuid::from_u128(0x939f_0000_0000_0000_0000_0000_0000_0003);
const UNKNOWN_GROUP: Uuid = Uuid::from_u128(0x939f_0000_0000_0000_0000_0000_0000_0004);

/// A transfer id the hand-built cases name. It collides with nothing the fixture
/// carries, whose own is `...d1`.
const HAND_TRANSFER_ID: Uuid = Uuid::from_u128(0x939a_0000_0000_0000_0000_0000_0000_0001);

/// The channel the recorded requests carry, and the only one the answers use:
/// `SendAsset` (3741), `SendAssetNotFound` (3813) and `transfer_packet` (3763,
/// 3782) each hardcode 2, and the request's own `channel_type` reaches nothing on
/// this road but [`crate::asset_transfer::send_transfer_abort`], which has no
/// caller in the pin's transfer path.
const RECORDED_CHANNEL: i32 = 2;

/// The pattern the recording's own `pattern` line names, and the modulus
/// `tools/xfer-oracle/Program.cs` 164's `XferPlainModulus` fills every body with.
const XFER_PLAIN_MODULUS: usize = 251;

/// 1366's sentence, which the notecard arm at 1374 repeats with "notecard" in it.
const VIEW_SCRIPT: &str = "Insufficient permissions to view script";

/// 1374's own sentence: 1366's with "notecard" for "script", which is what the
/// recording's case 11 `why` says the notecard arm sends. The two are forty-one
/// bytes and thirty-nine, and the wire body the recording carries for the script
/// arm is fifty-nine — sixteen of agent, a two-byte length, the slash, the
/// sentence and its terminator — so the notecard's would be sixty-one.
const VIEW_NOTECARD: &str = "Insufficient permissions to view notecard";

/// The full item permissions mask the recorded items carry: 2147483647, which is
/// `xml_read.rs` 67's own `ITEM_PERM` and what the pin's inventory helpers default
/// `CurrentPermissions` to.
const FULL_ITEM_PERMS: u32 = 0x7fff_ffff;

/// A cull setting with the viewer cache off, as the attach scene's is: the cases
/// below read the feed and the scene's own state and not a terse update.
fn interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// The asset body the recording's pattern fills: byte `i` is `i % 251`.
fn pattern(bytes: usize) -> Vec<u8> {
    (0..bytes)
        .map(|index| (index % XFER_PLAIN_MODULUS) as u8)
        .collect()
}

/// A viewer the queue case seats beside the recorded one. They are not in the
/// fixture and collide with nothing it carries.
fn viewer(n: u128) -> Uuid {
    Uuid::from_u128(0x939d_0000_0000_0000_0000_0000_0000_0000 | n)
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|err| panic!("the fixture's uuid {text} parses: {err}"))
}

fn hex_to_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the fixture's hex {text} is whole bytes"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap_or_else(|err| {
                panic!("the fixture's hex {} parses: {err}", &text[index * 2..])
            })
        })
        .collect()
}

/// One column of one recorded `sent` entry, named when it is absent. The three
/// kinds carry different columns — a `transfer_packet` has no `size`, an alert has
/// no `channel_type` — so the comparison below asks for what its kind holds and
/// this says plainly which column a kind did not carry rather than comparing
/// against a zero the recording never wrote.
fn want<T>(at: &str, column: &str, value: Option<T>) -> T {
    value.unwrap_or_else(|| {
        panic!("{at}: the recording's `{column}` column is absent and this comparison needs it")
    })
}

/// The counter `ferroan_diag` keeps for one limit id, read from the same metrics
/// text the region's status serves. Every case below that drives a refusal takes
/// [`crate::parcels::limits_lock`] first, because the counter is process-global and
/// another crate's test binary drives the same id.
fn refuse_count(snapshot: &str, limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    snapshot
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

// The fixture types. Only the fields these runs read are declared; the rig's
// `tool`, `sources`, `agent`, `session`, `cases`, `inventory_cases`, each case's
// `why`, `setup`'s `region` and `session`, `prim.local_id`, `step.request` and
// `step.zerocoded`, and every `sent` entry's `datagram`, `datagram_len`,
// `body_len`, `plain_len`, `category`, `flags`, `slot`, `sequence`, `id`,
// `wire_flags` and `extra` describe the oracle's own world, the reasoning beside
// the numbers and the inbound or outbound wire, and `serde_json` skips what a
// struct does not declare.

#[derive(serde::Deserialize)]
struct Fixture {
    revision: String,
    /// The pattern line, which names what the modulus below fills.
    pattern: String,
    transfer_types: TransferTypes,
    transfer_cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct TransferTypes {
    source_asset: i32,
    source_sim_inventory_item: i32,
    source_sim_estate: i32,
    asset_texture: i32,
    asset_notecard: i32,
    asset_lsl_text: i32,
}

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    setup: Setup,
    steps: Vec<Step>,
}

#[derive(serde::Deserialize)]
struct Setup {
    agent: String,
    params_len: usize,
    channel_type: i32,
    transfer_id: String,
    gate: Gate,
    /// The asset the region's asset service answers for, `None` on the two cases
    /// that name an id nothing holds.
    asset: Option<Asset>,
    prim: Option<Prim>,
    item: Option<PrimItem>,
    agent_item: Option<AgentItem>,
    /// Ids the recorded world holds nothing for, each named by the case that asks
    /// for it. They are asserted rather than used to build the world, because the
    /// world is built from `prim` and `item` and `agent_item` and a missing id is
    /// missing by not being in them.
    missing_asset: Option<String>,
    missing_item: Option<String>,
    missing_prim: Option<String>,
    /// The asset id case 8's viewer names while the item it named holds another.
    requested_asset: Option<String>,
    covenant: Option<String>,
}

#[derive(serde::Deserialize)]
struct Gate {
    bypass_permissions: bool,
    can_edit_script: bool,
    can_edit_notecard: bool,
    can_view_script: bool,
    /// The recording carries this one and `can_view_script` beside it, and the
    /// notecard arm reads it at 1372 and the script arm the other at 1364. It
    /// is true on all fifteen cases, so no case turns it; the notecard refusal
    /// below turns it by taking the Copy bit off the item, which is the only
    /// lever `can_view_in_inventory` has under `Enforce`.
    can_view_notecard: bool,
}

#[derive(serde::Deserialize)]
struct Asset {
    asset_id: String,
    #[serde(rename = "type")]
    asset_type: i32,
    bytes: usize,
}

#[derive(serde::Deserialize)]
struct Prim {
    uuid: String,
    owner_id: String,
    owner_mask: u32,
}

#[derive(serde::Deserialize)]
struct PrimItem {
    item_id: String,
    asset_id: String,
    name: String,
    /// The asset type, which is what 10258 and 10263 switch on and what
    /// `with_task_inventory_source` hands the gate.
    #[serde(rename = "type")]
    asset_type: i32,
    inv_type: i32,
    owner_id: String,
    current_permissions: u32,
    group_id: String,
}

#[derive(serde::Deserialize)]
struct AgentItem {
    item_id: String,
    asset_id: String,
    /// The agent road's own read spells the asset type `asset_type` and the prim
    /// road's item spells it `type`; the two are the same column of the pin's
    /// `TaskItem`/`InventoryItem` and this file reads both.
    asset_type: i32,
    owner: String,
    current_permissions: u32,
    group_id: String,
}

#[derive(serde::Deserialize)]
struct Step {
    op: String,
    source_type: Option<i32>,
    task_id: Option<String>,
    item_id: Option<String>,
    request_id: Option<String>,
    params: Option<String>,
    /// Only the abort step carries these; a request's transfer id and channel are
    /// the case's own.
    transfer_id: Option<String>,
    channel_type: Option<i32>,
    sent: Vec<Sent>,
}

#[derive(serde::Deserialize)]
struct Sent {
    kind: String,
    message: i32,
    transfer_id: Option<String>,
    channel_type: Option<i32>,
    target_type: Option<i32>,
    status: Option<i32>,
    size: Option<i32>,
    params: Option<String>,
    packet: Option<i32>,
    data: Option<String>,
    body: Option<String>,
}

/// The recording, and the pin it was made at.
fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../fixtures/xfer/observations.json"
    ))
    .expect("the xfer fixture parses");
    assert_eq!(
        fixture.revision, PIN10,
        "the recording is from the pin docs/REFERENCES.md names"
    );
    assert!(
        fixture.pattern.contains("i % modulus"),
        "the recording's own pattern line names the modulus the asset bodies are filled with"
    );
    assert_eq!(
        (
            fixture.transfer_types.source_asset,
            fixture.transfer_types.source_sim_inventory_item,
            fixture.transfer_types.source_sim_estate,
        ),
        (SOURCE_ASSET, SOURCE_SIM_INVENTORY_ITEM, SOURCE_SIM_ESTATE),
        "the recording's three source figures are the constants 10198-10217's branch reads"
    );
    assert_eq!(
        (
            fixture.transfer_types.asset_texture,
            fixture.transfer_types.asset_notecard,
            fixture.transfer_types.asset_lsl_text,
        ),
        (0, 7, 10),
        "the recording's three asset-type figures are the two 10258 and 10263 switch on and \
         the one 13365 refuses on"
    );
    assert_eq!(
        fixture.transfer_cases.len(),
        15,
        "the recording carries fifteen transfer cases, and a sixteenth is a change to the \
         fixture rather than to this file"
    );
    fixture
}

/// The recorded case `name` picks, panicking with a named message when the
/// recording does not carry it. Every test below reads one case except the two
/// the fixture's own shape witnesses, which walk `transfer_cases`.
fn transfer_case<'a>(fixture: &'a Fixture, name: &str) -> &'a Case {
    fixture
        .transfer_cases
        .iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the recording carries {name}"))
}

/// The three recorded gate readings that are the oracle's stub rather than a fact
/// a real permissions module answers, and the three tests below that carry each
/// with its deviation named at its head. Picked by name rather than by reading
/// the `can_edit_*` columns, because the columns alone do not say which are stubs:
/// case 4 and case 6 record a veto against a world Ferroan's gate grants, and so
/// does case 9, whose `can_view_notecard` true is the reading the walk reproduces
/// from the item's own mask.
const STUBBED: [&str; 3] = [
    "transfer_prim_notecard_denied",
    "transfer_prim_script_denied",
    "transfer_agent_item_script_denied",
];

// ---------------------------------------------------------------------------
// The rig: one recorded world, one seated viewer and the transfer queue taken
// out of it. Every case below drives it the way the circuit's arm reaches the
// region — `Inbound::TransferRequest` and `Inbound::TransferAbort` posted through
// `apply_inbound` — and reads what the pin's `remoteClient.Send*` would have put
// on the wire, which here is `AvatarPacket` on the viewer's feed.
// ---------------------------------------------------------------------------

struct Rig {
    scene: Scene,
    feed: Arc<ViewerFeed>,
    /// The region's worker's inbox, taken out of the scene. A value of its own,
    /// so it can sit beside `&mut scene` while an answer is posted back.
    inbox: TransferInbox,
    agent: Uuid,
    transfer_id: Uuid,
    channel_type: i32,
    /// The assets the region's asset service answers for, keyed by id. The fetch
    /// answers `None` — the service's null, which 13337-13350 collapses a
    /// transport failure into — for an id not in the table, and that is what
    /// `SendAssetNotFound` (3810-3821) answers.
    assets: Vec<(Uuid, i8, Vec<u8>)>,
    /// The item the region's inventory service answers for the viewer's own road,
    /// keyed by the item id the request named. `None` is `GetItem`'s null
    /// (1347-1356), which the pin answers with no packet at all.
    agent_item: Option<(Uuid, TransferItem)>,
}

impl Rig {
    /// A scene built by hand with one viewer seated and the transfer queue taken
    /// out of it, which is the whole of what every case below drives. The seat's
    /// own packets come off before anything is posted, so everything a test reads
    /// afterwards belongs to the request it posted.
    fn seated(groups: Vec<crate::ObjectGroup>, agent: Uuid, bypass: bool) -> Self {
        let mut scene = object_scene(groups, interest());
        if bypass {
            scene.permission_mode = PermissionMode::Bypass;
        }
        let feed = open_stored_viewer(&mut scene, agent);
        let inbox = worker(&mut scene);
        feed.take_avatar_packets(usize::MAX);
        Self {
            scene,
            feed,
            inbox,
            agent,
            transfer_id: HAND_TRANSFER_ID,
            channel_type: RECORDED_CHANNEL,
            assets: Vec::new(),
            agent_item: None,
        }
    }

    /// A scene built by hand with **no** viewer seated and the transfer queue taken
    /// out of it: the state a (153) arrives in when the frame holds no seat for the
    /// agent the circuit posted it under. [`Rig::seated`] cannot stage that, because
    /// attaching a viewer is the whole of what it does, and staging it by removing a
    /// seat afterwards would leave the rig's feed attached to a seat the scene no
    /// longer holds. The feed is built the way [`open_stored_viewer`] builds it at
    /// `frame.rs` 44144-44147 and is left unattached, so a test can still read what
    /// the frame would have put on a seat that is not there.
    fn unseated(agent: Uuid, bypass: bool) -> Self {
        let mut scene = object_scene(Vec::new(), interest());
        if bypass {
            scene.permission_mode = PermissionMode::Bypass;
        }
        let feed = Arc::new(ViewerFeed::with_objects(
            scene.board.clone(),
            Arc::clone(&scene.objects),
        ));
        let inbox = worker(&mut scene);
        Self {
            scene,
            feed,
            inbox,
            agent,
            transfer_id: HAND_TRANSFER_ID,
            channel_type: RECORDED_CHANNEL,
            assets: Vec::new(),
            agent_item: None,
        }
    }

    /// The recorded case's own world: its prim, its item, its viewer, its
    /// covenant, its bypass reading and the asset and inventory rows the service
    /// answers for.
    fn recorded(case: &Case, agent: Uuid) -> Self {
        let setup = &case.setup;
        let mut rig = Self::seated(
            setup
                .prim
                .iter()
                .map(|prim| recorded_group(case, prim))
                .collect(),
            agent,
            setup.gate.bypass_permissions,
        );
        rig.transfer_id = uuid(&setup.transfer_id);
        rig.channel_type = setup.channel_type;
        if let Some(covenant) = &setup.covenant {
            rig.scene.region_info.settings.covenant = uuid(covenant);
        }
        if let Some(asset) = &setup.asset {
            rig.assets.push((
                uuid(&asset.asset_id),
                i8::try_from(asset.asset_type).expect("the recording's asset type fits an i8"),
                pattern(asset.bytes),
            ));
        }
        if let Some(row) = &setup.agent_item {
            rig.agent_item = Some((
                uuid(&row.item_id),
                TransferItem {
                    asset_type: row.asset_type,
                    asset_id: uuid(&row.asset_id),
                    owner_id: uuid(&row.owner),
                    current_permissions: row.current_permissions,
                    group_id: uuid(&row.group_id),
                    // The recording names no group column on the viewer's own item
                    // and the item's group is nil, so no branch reads this mask:
                    // 1491's group turn is on `OwnerID` and the group id is what
                    // selects it. Zero is the honest reading of a column the
                    // recording does not carry.
                    group_permissions: 0,
                    // Every recorded row is a row of the viewer's own inventory:
                    // the oracle's scene serves the item through its inventory
                    // service, so 1345 answered and the library fallback at
                    // 1349-1352 never ran. No recorded case stages a library row,
                    // which is why none of the fifteen witnesses the gate's
                    // library arm and the arm has its own case below.
                    library: false,
                },
            ));
        }
        rig
    }

    /// Post one (153) at the region's own door, the way `inbound.rs`'s arm does,
    /// and hand back nothing: the answer comes off the queue when
    /// [`Self::answer_queued`] runs, which is what lets a test post several
    /// requests before any of them is answered.
    fn post_request(&mut self, source_type: i32, params: Vec<u8>) {
        // How many reads this one arrival admitted, measured at the door. The
        // count belongs here rather than in the drain because the bounds tests
        // post eight arrivals before any of them is answered, and the drain then
        // serves all sixteen.
        let before = self.waiting();
        apply_inbound(
            Inbound::TransferRequest {
                agent: self.agent,
                transfer_id: self.transfer_id,
                channel_type: self.channel_type,
                source_type,
                params,
            },
            &mut self.scene,
            None,
        );
        let admitted = self.waiting().saturating_sub(before);
        assert!(
            admitted <= 2,
            "one request admits at most two reads -- the viewer's own inventory's item at \
             1345, and then the asset the gate let through at 13307 -- and this one admitted \
             {admitted}"
        );
    }

    /// Post one (155). The pin's handler at 11586-11588 is registered `false` at
    /// 8530 so it dispatches synchronously, and its body is empty.
    fn post_abort(&mut self, transfer_id: Uuid, channel_type: i32) {
        apply_inbound(
            Inbound::TransferAbort {
                agent: self.agent,
                transfer_id,
                channel_type,
            },
            &mut self.scene,
            None,
        );
    }

    /// Post one recorded step, whichever of the two operations it is.
    fn post(&mut self, step: &Step) {
        match step.op.as_str() {
            "transfer_request" => {
                let params = step
                    .params
                    .as_deref()
                    .unwrap_or_else(|| panic!("a transfer_request step carries its parameters"));
                self.post_request(
                    step.source_type
                        .unwrap_or_else(|| panic!("a transfer_request step names its source")),
                    hex_to_bytes(params),
                );
            }
            "transfer_abort" => self.post_abort(
                uuid(want(&step.op, "transfer_id", step.transfer_id.as_deref())),
                want(&step.op, "channel_type", step.channel_type),
            ),
            other => panic!(
                "the recording's step carries an operation this file does not drive, {other}"
            ),
        }
    }

    /// Take every job the queue holds and answer it, in order, until the queue is
    /// empty, then hand back what landed on the viewer's feed.
    ///
    /// The drain serves whichever arrivals are still outstanding, so it is bounded
    /// by the shared queue rather than by one request's two reads. That per-request
    /// bound is witnessed in [`Self::post_request`], where it can be measured
    /// against the arrival that caused it.
    fn answer_queued(&mut self) -> Vec<AvatarPacket> {
        self.answer_queue();
        self.seen()
    }

    /// Take every job the queue holds and answer it, in order, until the queue is
    /// empty, and leave the viewer's feed alone.
    ///
    /// [`Self::answer_queued`] drains the feed as its last act, which is what a
    /// test reading the answers wants and what a test reading a **figure** the
    /// feed holds cannot have: `transfer.bytes` is bytes outstanding, so the
    /// moment the circuit takes the chunks the figure comes down and the
    /// measurement of the answer that put them there is gone. This is the other
    /// half, and [`Self::seen`] is then the test's to call.
    fn answer_queue(&mut self) {
        let mut answered = 0usize;
        loop {
            let taken = self.inbox.try_recv();
            let Ok(job) = taken else { break };
            answered += 1;
            assert!(
                answered <= TRANSFER_JOBS,
                "the queue holds at most `region.transfer-jobs` reads and this drain answered \
                 {answered}"
            );
            let fetch = self.fetch(&job);
            self.scene.transfer_fetched(job, fetch);
        }
    }

    /// Take **one** job — the oldest in the queue — answer it, and hand back what
    /// landed on the viewer's feed, or `None` when the queue is empty.
    ///
    /// [`Self::answer_queued`] drains everything, which cannot stage an answer
    /// that lands out of order: the stale read of a session that has left has to
    /// be answered *before* the read of the session that replaced it, or the two
    /// collapse into one figure. This is the only place the order is under the
    /// test's control.
    fn answer_one(&mut self) -> Option<Vec<AvatarPacket>> {
        let job = self.inbox.try_recv().ok()?;
        let fetch = self.fetch(&job);
        self.scene.transfer_fetched(job, fetch);
        Some(self.seen())
    }

    /// [`Self::answer_one`], and the byte figure the answer left on the feed
    /// **before** the drain.
    ///
    /// The figure is bytes outstanding and [`Self::seen`] is what takes the
    /// chunks, so the charge is observable at exactly one moment: after the
    /// answer is queued and before the feed is read. A test that wants both the
    /// charge and the packets needs them in that order.
    fn answer_one_figured(&mut self) -> Option<(usize, Vec<AvatarPacket>)> {
        let job = self.inbox.try_recv().ok()?;
        let fetch = self.fetch(&job);
        self.scene.transfer_fetched(job, fetch);
        let charged = self.bytes();
        Some((charged, self.seen()))
    }

    /// Post one request and answer every read it admitted.
    fn request(&mut self, source_type: i32, params: Vec<u8>) -> Vec<AvatarPacket> {
        self.post_request(source_type, params);
        self.answer_queued()
    }

    /// An asset the service answers for, as a table rather than one row, because
    /// the asymmetry and the bound cases each name two ids.
    fn with_asset(mut self, id: Uuid, type_code: i8, bytes: usize) -> Self {
        self.assets.push((id, type_code, pattern(bytes)));
        self
    }

    /// What the worker fetched, derived from the rig's own table: an id the table
    /// does not hold is the service's null, which is the whole of what
    /// `SendAssetNotFound` and the inventory's silent return answer.
    fn fetch(&self, job: &TransferJob) -> TransferFetch {
        match job {
            TransferJob::Item { item, .. } => match &self.agent_item {
                Some((id, row)) if id == item => TransferFetch::Item(Some(row.clone())),
                _ => TransferFetch::Item(None),
            },
            TransferJob::Asset { claim } => self
                .assets
                .iter()
                .find(|(id, _, _)| id == &claim.fetch_asset)
                .map(|(_, type_code, data)| {
                    TransferFetch::Asset(Some(TransferAsset {
                        type_code: *type_code,
                        data: Some(data.clone()),
                    }))
                })
                .unwrap_or(TransferFetch::Asset(None)),
        }
    }

    /// Everything on the viewer's feed since the last drain.
    fn seen(&self) -> Vec<AvatarPacket> {
        self.feed.take_avatar_packets(usize::MAX)
    }

    /// The generation the seated viewer carries, which is what a queued read's
    /// `seat` ties it to: `Request::Attach` writes the seat and this id with it
    /// (`frame.rs` 14102) and `Request::Remove` takes the two together (15806),
    /// and `LocalIds::allocate` is a monotonic counter that never answers the same
    /// id twice (18468-18475), so a viewer who leaves and comes back carries a
    /// different one.
    fn seat(&self) -> Option<u32> {
        self.scene
            .viewers
            .get(&self.agent)
            .map(|viewer| viewer.local_id)
    }

    /// The viewer's in-flight count, which `transfer.inflight` bounds at
    /// [`TRANSFER_INFLIGHT`] per viewer.
    fn inflight(&self) -> usize {
        self.scene
            .transfers
            .get(&self.agent)
            .map_or(0, |tally| tally.inflight)
    }

    /// The bytes of transfer answer the viewer's feed still carries, which
    /// `transfer.bytes` bounds at [`TRANSFER_BYTES`] **outstanding**: charged as
    /// a chunk is queued and given back as [`Rig::seen`] takes it.
    fn bytes(&self) -> usize {
        self.feed.transfer_outstanding()
    }

    /// Stage `bytes` of transfer answer already on the viewer's feed, the state
    /// a region that had served this viewer runs the circuit has not taken yet,
    /// and hand back how many entries it pushed.
    ///
    /// The figure is bytes and not entries, so the staging uses the production
    /// chunk size for the bulk and one short chunk for the remainder rather than
    /// a single packet of the whole figure: what it stages is the figure the
    /// circuit has not taken, and a run of real chunk sizes is the shape that
    /// figure comes from. Nothing here is a recorded expectation — the pin bounds
    /// nothing — and the entries are `TransferPacket`s the circuit would take, so
    /// a later [`Rig::seen`] carries them beside the answer under test.
    fn stage_transfer_bytes(&mut self, bytes: usize) -> usize {
        let mut staged = 0usize;
        let mut pushed = 0usize;
        while staged < bytes {
            let take = MAX_TRANSFER_BYTES_PER_PACKET.min(bytes - staged);
            let mut packet = msgs::TransferPacket::default();
            packet.transfer_data.transfer_id = HAND_TRANSFER_ID;
            packet.transfer_data.channel_type = RECORDED_CHANNEL;
            packet.transfer_data.data = vec![0xa5; take];
            self.feed
                .send_avatar_packet(AvatarPacket::TransferPacket(Box::new(packet)));
            staged += take;
            pushed += 1;
        }
        assert_eq!(
            self.bytes(),
            staged,
            "the staging put every byte it claimed on the feed"
        );
        pushed
    }

    /// How many queue slots the region holds, which `region.transfer-jobs` bounds
    /// at [`TRANSFER_JOBS`] shared across every viewer.
    fn waiting(&self) -> usize {
        self.scene.transfer_waiting.load(Ordering::Acquire)
    }

    /// Stage `entries` **non-transfer** packets on the viewer's feed and hand back
    /// how many the feed took, which is the state a viewer the circuit has stopped
    /// draining runs in.
    ///
    /// The filler is [`AvatarPacket::Health`] because its content is irrelevant
    /// and only two facts about it matter: each entry takes one slot of
    /// [`MAX_AVATAR_PACKETS`], and none of them is a transfer chunk, so
    /// [`transfer.bytes`](../../../docs/limits/transfer.bytes.md) stays at zero
    /// and [`Rig::bytes`] cannot be mistaken for the answer under test. A
    /// `Kill` would take the same slot and drop entity updates beside it, which
    /// is noise this case does not want, and a `TransferPacket` would spend the
    /// byte figure the bound tests above measure.
    ///
    /// The count handed back is the feed's own and not the argument, so a caller
    /// staging to one slot below the bound can prove the staging arrived whole:
    /// a run left short would leave the room the answer was meant not to have,
    /// and the case would then pass for the wrong reason.
    fn stage_filler(&mut self, entries: usize) -> usize {
        for _ in 0..entries {
            self.feed.send_avatar_packet(AvatarPacket::Health(f32::MAX));
        }
        self.feed.packet_count()
    }
}

/// Take the transfer queue out of a scene built by hand. A hand-built scene has no
/// region worker behind it, so the receiver the scene holds is taken out and
/// wrapped in the same [`TransferInbox`] the region's `asset_transfer_drive.rs`
/// holds: `try_recv` frees the `region.transfer-jobs` slot exactly as the worker's
/// own loop does.
fn worker(scene: &mut Scene) -> TransferInbox {
    let rx = scene
        ._transfer_hold
        .take()
        .expect("a hand-built scene holds the transfer receiver until a worker takes it");
    TransferInbox::new(rx, Arc::clone(&scene.transfer_waiting))
}

/// The recorded case's prim, with the recorded item in it.
fn recorded_group(case: &Case, prim: &Prim) -> crate::ObjectGroup {
    let mut part = crate::blank_part();
    part.uuid = uuid(&prim.uuid);
    part.name = format!("{} prim", case.name.trim_start_matches("transfer_"));
    part.owner_id = uuid(&prim.owner_id);
    part.owner_mask = prim.owner_mask;
    // The recorded prim carries no `baseMask` column, and `LinksetPermissions::fold`
    // (`client_flags.rs` 151-189) narrows the owner by `(root.base_mask &
    // PERM_ALL_EFFECTIVE) | PERM_MOVE` at 170, so a zero `base_mask` would leave
    // the part with no Modify bit and every granting case below would refuse at
    // 10280-10286 instead of reaching the gate it means to test.
    // `task_inventory_replay.rs`'s `worn_gate` at 1408-1409 sets the same pair.
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    if let Some(item) = &case.setup.item {
        part.items = vec![recorded_item(item)];
    }
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// The recorded case's prim-road item, column for column.
fn recorded_item(item: &PrimItem) -> crate::InventoryItem {
    let mut out = crate::blank_item(0);
    out.item_id = uuid(&item.item_id);
    out.asset_id = uuid(&item.asset_id);
    out.name = item.name.clone();
    out.asset_type = item.asset_type;
    out.inv_type = item.inv_type;
    out.owner_id = uuid(&item.owner_id);
    out.current_permissions = item.current_permissions;
    out.group_id = uuid(&item.group_id);
    out
}

/// A prim on the ground for the hand-built cases: one part owned by `owner`,
/// carrying `owner_mask` and holding the one item `item` describes.
fn ground(owner: Uuid, owner_mask: u32, items: Vec<crate::InventoryItem>) -> crate::ObjectGroup {
    let mut part = crate::blank_part();
    part.uuid = PART;
    part.name = "transfer box".to_owned();
    part.owner_id = owner;
    part.owner_mask = owner_mask;
    part.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    part.items = items;
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// One inventory item for a hand-built prim.
fn inventory_item(
    item_id: Uuid,
    asset_id: Uuid,
    asset_type: i32,
    inv_type: i32,
    owner: Uuid,
    current: u32,
) -> crate::InventoryItem {
    let mut out = crate::blank_item(0);
    out.item_id = item_id;
    out.asset_id = asset_id;
    out.name = format!("item {item_id:x}");
    out.asset_type = asset_type;
    out.inv_type = inv_type;
    out.owner_id = owner;
    out.current_permissions = current;
    out
}

/// The recorded source-2 parameter block: the asset id at offset 0, which is the
/// only place 13297 reads for that source, the same id again at 80 exactly as the
/// recording's own source-2 blocks carry it, and zeros between.
fn asset_request_params(asset: Uuid) -> Vec<u8> {
    item_request_params(asset, Uuid::nil(), Uuid::nil())
}

/// The recorded source-3 parameter block: the id the viewer asked for at 80, the
/// task at 48 and the item at 64, with the asked id again at 0 as every recorded
/// block carries it. Ninety-six bytes, as every recorded block is.
fn item_request_params(request: Uuid, task: Uuid, item: Uuid) -> Vec<u8> {
    let mut params = vec![0u8; 96];
    params[0..16].copy_from_slice(request.as_bytes());
    params[PARAMS_TASK..PARAMS_TASK + 16].copy_from_slice(task.as_bytes());
    params[PARAMS_ITEM..PARAMS_ITEM + 16].copy_from_slice(item.as_bytes());
    params[PARAMS_REQUEST..PARAMS_REQUEST + 16].copy_from_slice(request.as_bytes());
    params
}

/// The kinds the feed carries, named the way the recording's `sent` array names
/// them: `transfer_info` for the (154), `transfer_packet` for each (17) and
/// `other` for the (135) alert, which is the name the oracle gives every packet
/// outside the three it decodes fields of.
fn kinds(seen: &[AvatarPacket]) -> Vec<&'static str> {
    seen.iter()
        .map(|packet| match packet {
            AvatarPacket::TransferInfo(_) => "transfer_info",
            AvatarPacket::TransferPacket(_) => "transfer_packet",
            AvatarPacket::AgentAlert(_) => "other",
            other => panic!(
                "the feed carries {:?}, which is not one of the three the recording's `sent` array names",
                other
            ),
        })
        .collect()
}

/// One recorded `sent` entry against the feed packet in the same place. The
/// lockstep is the whole of the order witness: the count is asserted first, so a
/// packet the pin would not have sent reddens here rather than being skipped, and
/// each entry's kind must match the packet beside it or the match arm below
/// panics rather than comparing across kinds.
fn compare_feed(at: &str, sent: &[Sent], seen: &[AvatarPacket]) {
    assert_eq!(
        sent.len(),
        seen.len(),
        "{at}: the recording sent {} and the viewer's feed carries {}",
        sent.len(),
        seen.len()
    );
    for (entry, carried) in sent.iter().zip(seen) {
        let expected = match entry.kind.as_str() {
            "transfer_info" => 154,
            "transfer_packet" => 17,
            "other" => 135,
            other => panic!(
                "{at}: the recording's `sent` carries a kind this file does not read, {other}"
            ),
        };
        assert_eq!(
            entry.message, expected,
            "{at}: the recording's own kind names packet {expected}, and the two agree"
        );
        match (entry.kind.as_str(), carried) {
            ("transfer_info", AvatarPacket::TransferInfo(info)) => {
                assert_eq!(
                    info.transfer_info.channel_type,
                    want(at, "channel_type", entry.channel_type),
                    "{at}: 3741's ChannelType, 2 on the send arm and on the 3813 not-found arm alike"
                );
                assert_eq!(
                    info.transfer_info.target_type,
                    want(at, "target_type", entry.target_type),
                    "{at}: 3742 and 3813 both set TargetType 0, the transfer's own kind"
                );
                assert_eq!(
                    info.transfer_info.status,
                    want(at, "status", entry.status),
                    "{at}: 3743's Status, 0 on the send arm and -2 only on 3810-3821's not-found arm"
                );
                assert_eq!(
                    info.transfer_info.size,
                    want(at, "size", entry.size),
                    "{at}: 3755's Size is the asset's own length, and 3814 zeroes it"
                );
                assert_eq!(
                    info.transfer_info.params,
                    hex_to_bytes(want(at, "params", entry.params.as_deref())),
                    "{at}: 3744-3754's parameters, twenty bytes when the request's source is the asset \
                     and the request's own ninety-six when it is the item; 3815's not-found arm carries \
                     the request's own too"
                );
                assert_eq!(
                    info.transfer_info.transfer_id,
                    uuid(want(at, "transfer_id", entry.transfer_id.as_deref())),
                    "{at}: 3756 and 3818 both carry the request's own transfer id"
                );
            }
            ("transfer_packet", AvatarPacket::TransferPacket(chunk)) => {
                assert_eq!(
                    chunk.transfer_data.channel_type,
                    want(at, "channel_type", entry.channel_type),
                    "{at}: 3763 and 3782 both set channel 2"
                );
                assert_eq!(
                    chunk.transfer_data.packet,
                    want(at, "packet", entry.packet),
                    "{at}: 3764 and 3783 number the chunks from zero in the order they go out"
                );
                assert_eq!(
                    chunk.transfer_data.status,
                    want(at, "status", entry.status),
                    "{at}: 3793-3799, 0 while more chunks follow and 1 on the last"
                );
                assert_eq!(
                    chunk.transfer_data.data,
                    hex_to_bytes(want(at, "data", entry.data.as_deref())),
                    "{at}: the chunk's own bytes, which are the pattern's slice at the offset the cut leaves"
                );
                assert_eq!(
                    chunk.transfer_data.transfer_id,
                    uuid(want(at, "transfer_id", entry.transfer_id.as_deref())),
                    "{at}: 3762 and 3781 carry the request's own transfer id"
                );
            }
            ("other", AvatarPacket::AgentAlert(text)) => {
                // Ferroan's `AgentAlert` carries the bare sentence: the slash is
                // the circuit's rule, which `entity_feed.rs` 689-712 adds when it
                // encodes, and 3238's own prepend is what the recorded body holds.
                assert_eq!(
                    text, VIEW_SCRIPT,
                    "{at}: 1366's sentence, which the notecard arm at 1374 repeats with \"notecard\" in it"
                );
                let body = hex_to_bytes(want(at, "body", entry.body.as_deref()));
                assert_eq!(
                    body.len(),
                    59,
                    "{at}: sixteen bytes of agent, a two-byte length, the slash, the sentence and its terminator"
                );
                assert_eq!(
                    &body[..16],
                    AGENT.as_bytes(),
                    "{at}: the alert goes to the agent who asked, 3240's recipient"
                );
                assert_eq!(
                    body[16..18],
                    [0x00, 0x29],
                    "{at}: 41, the slash and the sentence and the terminator, as a big-endian u16"
                );
                assert_eq!(
                    &body[18..],
                    b"/Insufficient permissions to view script\0",
                    "{at}: 3238's slash in front of 1366's sentence, and the terminator `SendAgentAlertMessage` leaves"
                );
            }
            (kind, other) => panic!(
                "{at}: the recording sent {kind} and the viewer's feed carries {:?} beside it",
                other
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// The fixture's own shape, and the fifteen cases.
// ---------------------------------------------------------------------------

/// The recording carries fifteen cases at the pin, every one of them named
/// `transfer_*`, and the three whose gate reading is a stub are among them.
/// A case added, renamed or dropped reddens here rather than silently leaving a
/// test below driving nothing.
#[test]
fn the_recording_carries_fifteen_transfer_cases_at_the_pinned_revision() {
    let fixture = fixture();
    for case in &fixture.transfer_cases {
        assert!(
            case.name.starts_with("transfer_"),
            "{}: every case the recording carries is a transfer case",
            case.name
        );
        assert!(
            !case.steps.is_empty(),
            "{}: a case with no step records nothing",
            case.name
        );
        for step in &case.steps {
            assert!(
                matches!(step.op.as_str(), "transfer_request" | "transfer_abort"),
                "{}: the recording drives two operations and this is a third",
                case.name
            );
        }
    }
    for name in STUBBED {
        assert!(
            fixture.transfer_cases.iter().any(|case| case.name == name),
            "the recording carries {name}, whose stub gate reading the tests below each carry"
        );
    }
    assert_eq!(
        fixture
            .transfer_cases
            .iter()
            .filter(|case| !STUBBED.contains(&case.name.as_str()))
            .count(),
        12,
        "twelve of the fifteen are driven by the walk below and the other three by a test of their own"
    );
}

/// Every recorded step's ninety-six parameter bytes carry the three ids at the
/// offsets the gate reads them from: the task at 48 (10225), the item at 64
/// (10226) and the id the viewer named at 80 (13298), with the same id
/// again at 0 (13297) and thirty-two untouched bytes between. This is a fixture
/// figure rather than a scene figure, and it is here because the rig's inputs are
/// the step's recorded ids and not its `task_id`/`item_id`/`request_id` columns:
/// if the two ever disagreed the walk below would drive a request the recording
/// never sent and still pass.
#[test]
fn the_recorded_parameters_carry_the_three_ids_at_the_offsets_the_gate_reads() {
    let fixture = fixture();
    let mut read = 0usize;
    for case in &fixture.transfer_cases {
        for (index, step) in case.steps.iter().enumerate() {
            let Some(text) = step.params.as_deref() else {
                assert_eq!(
                    step.op, "transfer_abort",
                    "{} step {index}: only the abort step carries no parameters",
                    case.name
                );
                continue;
            };
            read += 1;
            let at = format!("{} step {index}", case.name);
            let params = hex_to_bytes(text);
            assert_eq!(
                params.len(),
                case.setup.params_len,
                "{at}: the recording's own length line and the block it recorded agree"
            );
            let asked = step.request_id.as_deref().map(uuid).unwrap_or_default();
            assert_eq!(
                uuid_at(&params, 0),
                asked,
                "{at}: 13297 reads the asset id at 0, and the recording puts the id the viewer named there"
            );
            assert_eq!(
                &params[16..48],
                &[0u8; 32],
                "{at}: the two words between 0 and the task carry nothing the pin reads"
            );
            assert_eq!(
                uuid_at(&params, PARAMS_TASK),
                step.task_id.as_deref().map(uuid).unwrap_or_default(),
                "{at}: 10225 reads the task id at 48, the offset `PARAMS_TASK` names"
            );
            assert_eq!(
                uuid_at(&params, PARAMS_ITEM),
                step.item_id.as_deref().map(uuid).unwrap_or_default(),
                "{at}: 10226 reads the item id at 64, the offset `PARAMS_ITEM` names"
            );
            assert_eq!(
                uuid_at(&params, PARAMS_REQUEST),
                asked,
                "{at}: 13297 and 13300 read the id the viewer named at 80, the offset `PARAMS_REQUEST` names"
            );
        }
    }
    assert_eq!(
        read, 15,
        "fifteen of the recording's sixteen steps carry parameters; the abort's does not"
    );
}

/// The twelve cases whose recorded columns Ferroan's own gate reproduces, driven
/// end to end: the recorded world built from the recorded `setup`, the recorded
/// step posted at the region's own door, every read the gate admitted answered
/// with what the recorded world holds, and the feed compared against the recorded
/// `sent` entry by entry. The three the recording's stub gate readings stand in
/// for are left to the tests below.
#[test]
fn the_twelve_cases_whose_columns_ferroans_gate_reproduces_are_answered_as_recorded() {
    let fixture = fixture();
    let mut driven = 0usize;
    for case in &fixture.transfer_cases {
        if STUBBED.contains(&case.name.as_str()) {
            continue;
        }
        driven += 1;
        // One world per case and every step posted into it, which is what the
        // recording itself did: case 7's two steps are one viewer asking twice
        // against one prim.
        let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
        assert_eq!(
            rig.agent, AGENT,
            "{}: the recorded viewer is the one every case's prim and item name as owner",
            case.name
        );
        // The four id columns the setup carries and the rig does not build a world
        // from. A missing id is missing by not being in `asset`, `prim`, `item` or
        // `agent_item`, so there is nothing to look up; what can be looked up is
        // whether the two halves of the recording still agree about which id it is.
        // A setup column naming an id no step asks for, or a step asking for an id
        // the setup does not declare, would leave the case's expectation attached to
        // a world neither half describes.
        let asked: Vec<&str> = case
            .steps
            .iter()
            .flat_map(|step| {
                [
                    step.task_id.as_deref(),
                    step.item_id.as_deref(),
                    step.request_id.as_deref(),
                ]
            })
            .flatten()
            .collect();
        for (column, named) in [
            ("missing_asset", case.setup.missing_asset.as_deref()),
            ("missing_item", case.setup.missing_item.as_deref()),
            ("missing_prim", case.setup.missing_prim.as_deref()),
            ("requested_asset", case.setup.requested_asset.as_deref()),
        ] {
            if let Some(id) = named {
                assert!(
                    asked.contains(&id),
                    "{}: the setup names {column} {id} and no step asks for it, so the case is \
                     expecting an answer about an id the world does not lack",
                    case.name
                );
            }
        }
        for (index, step) in case.steps.iter().enumerate() {
            let at = format!("{} step {index}", case.name);
            rig.post(step);
            let seen = rig.answer_queued();
            compare_feed(&at, &step.sent, &seen);
            if step.sent.is_empty() {
                assert!(
                    seen.is_empty(),
                    "{at}: the recording sent nothing and the feed carries {}, so the refusal is the \
                     silence 10241-10247, 10260-10261, 10265-10266 and 10272-10312's five returns all are",
                    seen.len()
                );
            }
            // The chunks the recording carries concatenate to the asset's own
            // bytes under its own pattern, so the modulus, the 600-byte cut and
            // the order are one figure rather than three, and the figure is the
            // recording's rather than one derived here. `compare_feed` above has
            // already put the feed beside those chunks entry by entry, so this
            // one closes the loop from the recording's side. A case that recorded
            // no chunks — the four refusals and the abort — concatenates to
            // nothing even where its `setup` names an asset, because 13364-13366
            // and the gates never reach `SendAsset`, and that is the figure worth
            // pinning: the bytes were never sent.
            if let Some(asset) = &case.setup.asset {
                let sent_any_packet = step
                    .sent
                    .iter()
                    .any(|entry| entry.kind == "transfer_packet");
                let chunks: Vec<u8> = step
                    .sent
                    .iter()
                    .filter(|entry| entry.kind == "transfer_packet")
                    .flat_map(|entry| hex_to_bytes(want(&at, "data", entry.data.as_deref())))
                    .collect();
                assert_eq!(
                    chunks,
                    if sent_any_packet {
                        pattern(asset.bytes)
                    } else {
                        Vec::new()
                    },
                    "{at}: the recorded chunks are the whole {}-byte asset under the pattern when the case \
                     sent any, and nothing at all when it refused",
                    asset.bytes
                );
            }
        }
    }
    assert_eq!(
        driven, 12,
        "twelve cases are driven here and the three `STUBBED` ones each carry a test of their own"
    );
}

/// Case 4, `transfer_prim_notecard_denied`, driven.
///
/// **Not a fixture expectation as recorded.** The recording's own columns are a
/// prim owned by the recorded viewer with `ownerMask` 647168 and an item that is
/// the recorded viewer's own with `currentPermissions` 2147483647, against which
/// it records `can_edit_notecard: false`. That is the oracle's stub: Ferroan's
/// [`Scene::transfer_edit_gate`] asks `can_edit_notecard`, which under `Enforce`
/// reads `object_mask` and then the item's own mask, and both grant for that
/// world, so the recorded request would be **answered** here rather than refused.
/// The case's own `why` describes the reading as "`PermissionsModule.CanEditNotecard`
/// (1443-1518) for an agent who may not edit the object", so this seats a stranger
/// and keeps every other recorded column — the prim, the item, the request's
/// parameters, the transfer id and the channel — exactly as the recording carries
/// them. What is witnessed is 10265-10266's return: silence, no packet, and the
/// read never reaching the queue.
#[test]
fn a_notecard_the_viewer_may_not_edit_is_answered_with_silence() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_prim_notecard_denied");
    assert!(
        !case.setup.gate.can_edit_notecard,
        "the recording's own reading, which this case reproduces through a stranger and not through a \
         subscribed handler"
    );
    let mut rig = Rig::recorded(case, STRANGER);
    let step = &case.steps[0];
    rig.post(step);
    let seen = rig.answer_queued();
    assert!(
        seen.is_empty(),
        "10265-10266 returns with no log line and no packet, so the feed holds nothing and the queue \
         holds nothing either"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "the read never reached the queue, which is what tells 10265-10266's silence apart from the \
         missing item's at 10250-10256 — the recording's own `why` says the gate reading is the only \
         thing that distinguishes them"
    );
    assert_eq!(
        rig.inflight(),
        0,
        "and no slot was reserved, because 10198-10211's gate runs before `MakeAssetRequest` at 10220"
    );
}

/// Case 6, `transfer_prim_script_denied`, driven.
///
/// **Not a fixture expectation as recorded**, and for the same reason as case 4
/// above: the recording's prim and item are the recorded viewer's own with full
/// permissions, so Ferroan's `can_edit_script_perms` answers **true** and the
/// recorded request would be answered here. The stranger stands in for the
/// subscribed veto, every other column is the recording's, and what is witnessed
/// is 10260-10261's return. The two arms differ in one argument — `script` is true
/// here and false for the notecard — and the two gates differ in one more:
/// `can_edit_script_perms` passes `privileged` as a hardcoded `false`
/// (`object_permissions.rs` 371-392) where `can_edit_notecard` passes the caller's
/// administrator flag, so the script arm refuses a stranger even where an
/// administrator would be granted.
#[test]
fn a_script_the_viewer_may_not_edit_is_answered_with_silence() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_prim_script_denied");
    assert!(
        !case.setup.gate.can_edit_script,
        "the recording's own reading, which this case reproduces through a stranger and not through a \
         subscribed handler"
    );
    let mut rig = Rig::recorded(case, STRANGER);
    rig.post(&case.steps[0]);
    let seen = rig.answer_queued();
    assert!(
        seen.is_empty(),
        "10260-10261 returns, silently, as the notecard arm does"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the script never reached the queue, so the asset service was never asked"
    );
}

/// Case 11, `transfer_agent_item_script_denied`, driven. This is the one refusal
/// in the whole path that is **not** silent.
///
/// **Not a fixture expectation as recorded.** The recording's item is the viewer's
/// own with `currentPermissions` 2147483647 and it records `can_view_script:
/// false`, but [`Scene::transfer_agent_item_gate`]'s `can_view_in_inventory` has
/// no owner branch and no group branch under `Enforce`
/// (`object_permissions.rs` 488-499): the mask is the only lever, and this item's
/// mask grants. So this strips `PERM_COPY` off the fetched row after the rig is
/// built — the reading `CanViewScript`'s user-inventory branch (2092-2126) refuses
/// on, since `can_view_script_in_inventory` asks for Modify **and** Copy at 473 —
/// and keeps every other recorded column. What is witnessed is 1366's alert and
/// 1367's `return false`, and the (135) it puts on the task category instead of a
/// transfer.
#[test]
fn a_script_in_the_viewers_own_inventory_that_cannot_be_viewed_alerts_and_sends_nothing() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_agent_item_script_denied");
    assert!(
        !case.setup.gate.can_view_script,
        "the recording's own reading, which this case reproduces by taking the Copy bit off the item's \
         mask, the only lever `can_view_in_inventory` has under `Enforce`"
    );
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    let row = rig
        .agent_item
        .as_mut()
        .expect("the recorded case carries the viewer's own item");
    row.1.current_permissions &= !ferroan_types::PERM_COPY;
    rig.post(&case.steps[0]);
    let seen = rig.answer_queued();
    compare_feed(&case.name, &case.steps[0].sent, &seen);
    assert_eq!(
        kinds(&seen),
        ["other"],
        "the alert and nothing else: 1366's `SendAgentAlertMessage` runs before 1367's `return false`, \
         so the viewer is told and the transfer never starts"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the asset read at 13307 was never posted, because the script gate at 1364-1367 \
         refused first"
    );
}

/// The notecard arm of the same gate, which no recorded case ever refuses. Case 9,
/// `transfer_agent_item`, is the agent road's notecard and its item carries every
/// bit, so the twelve-case test above drives it answered and 1374's sentence was
/// reached by nothing in the repository: a wrong word there, or a mask beside it,
/// would have stayed green while the script arm above stayed covered.
///
/// **Not a fixture expectation as recorded.** The recording's item grants and the
/// recording answers it with a (154) and two (17)s. This strips `PERM_COPY` off
/// the fetched row after the rig is built — the reading `CanViewNotecard`'s
/// user-inventory branch (2183-2201) refuses on — and keeps every other recorded
/// column. What is witnessed is 1374's sentence in place of 1366's, the
/// `return false` at 1375 behind it, and the (135) it puts on the task
/// category instead of a transfer.
#[test]
fn a_notecard_in_the_viewers_own_inventory_that_cannot_be_viewed_alerts_and_sends_nothing() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_agent_item");
    assert!(
        case.setup.gate.can_view_notecard,
        "the recording's own reading, which this case reproduces by taking the Copy bit off the \
         item's mask, the only lever `can_view_in_inventory` has under `Enforce`"
    );
    assert_eq!(
        case.setup
            .agent_item
            .as_ref()
            .expect("case 9 carries the viewer's own item")
            .asset_type,
        crate::notecard::ASSET_TYPE_NOTECARD,
        "the arm under test is the notecard's, and case 9 is the one recorded case that carries it \
         on the agent road"
    );
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    let row = rig
        .agent_item
        .as_mut()
        .expect("the recorded case carries the viewer's own item");
    row.1.current_permissions &= !ferroan_types::PERM_COPY;
    rig.post(&case.steps[0]);
    let seen = rig.answer_queued();
    assert_eq!(
        kinds(&seen),
        ["other"],
        "the alert and nothing else: 1374's `SendAgentAlertMessage` runs before 1375's `return \
         false`, so the viewer is told and the transfer never starts"
    );
    let text = match &seen[0] {
        AvatarPacket::AgentAlert(text) => text,
        other => panic!(
            "`kinds` named an alert and the feed's first packet is not one: {other:?} \
             carries no sentence to read"
        ),
    };
    assert_eq!(
        text, VIEW_NOTECARD,
        "1374's sentence, which is 1366's with \"notecard\" for \"script\", as the recording's own \
         case 11 `why` says the notecard arm sends"
    );
    assert_eq!(
        text.len(),
        41,
        "the sentence's own length in bytes against the script arm's thirty-nine: the recorded \
         case 11 body is fifty-nine bytes, sixteen of agent, a two-byte length, the slash, the \
         sentence and its terminator, so the notecard arm's is sixty-one and a copy of the script's \
         would measure thirty-nine"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the asset read at 13307 was never posted, because the notecard gate at 1372-1375 \
         refused first"
    );
}

/// The column that tells the two view arms apart. `CanViewScript`'s
/// user-inventory branch (2092-2126) asks Modify **and** Copy
/// (`object_permissions.rs` 473, the pin's 2123-2124); `CanViewNotecard`'s
/// (2183-2201) asks Copy alone (476, the pin's 2197-2199 and the comment at
/// 2195, "Notecards are always readable unless no copy"). So a notecard the
/// viewer may copy but not modify is read, and the same mask on a script would
/// be refused.
///
/// Nothing reached that before: every recorded item carries 2147483647, so both
/// arms answer under it and the two masks are indistinguishable from the
/// recording alone. **Not a fixture expectation as recorded** — this is case 9
/// with `PERM_MODIFY` taken off its item and nothing else changed, and the
/// recording's answer is therefore the expectation in full, (154) and two (17)s
/// carrying the whole 900-byte asset. A notecard mask widened to the script's
/// reddens here and only here.
#[test]
fn a_notecard_the_viewer_may_copy_but_not_modify_is_read_on_the_copy_alone_mask() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_agent_item");
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    let row = rig
        .agent_item
        .as_mut()
        .expect("the recorded case carries the viewer's own item");
    row.1.current_permissions &= !ferroan_types::PERM_MODIFY;
    assert_ne!(
        row.1.current_permissions & ferroan_types::PERM_COPY,
        0,
        "the Copy bit stays on, so what this removes is Modify and not both"
    );
    rig.post(&case.steps[0]);
    let seen = rig.answer_queued();
    compare_feed(&case.name, &case.steps[0].sent, &seen);
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet", "transfer_packet"],
        "the recorded answer and nothing else, so the gate admitted on Copy alone"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the asset read the gate admitted was served, which is the difference between a refusal \
         and an answer that happens to send nothing"
    );
}

/// A row the **library** answered (Q939), on the notecard arm. This is case 9's
/// request with the fetched row turned into a library row and `PERM_COPY` taken
/// off it — the mask `CanViewNotecard`'s user-inventory branch refuses on at
/// 2197-2199 — so the only thing that can admit it is the flag. The library arm at
/// 2187-2193 answers "Implicitly readable" before it reads any mask, and the row
/// opens: the feed carries the recording's answer in full, (154) and two (17)s
/// with the whole 900-byte asset.
///
/// **Not a fixture expectation as recorded** in its setup: no recorded case stages
/// a library row, because the oracle's scene serves the item through its inventory
/// service and 1345 answered in all fifteen. The **expectation** is the recording's
/// all the same, and that is what makes the case worth writing. The gate's library
/// arm is a short-circuit ahead of the mask, so removing it turns the feed into
/// `VIEW_NOTECARD` and `compare_feed` fails here — and the same bit stripped off
/// the viewer's own row instead of the library's is
/// [`a_notecard_in_the_viewers_own_inventory_that_cannot_be_viewed_alerts_and_sends_nothing`],
/// which is that comparison failing.
#[test]
fn a_library_notecard_is_read_on_the_flag_alone_and_answered_as_recorded() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_agent_item");
    assert_eq!(
        case.setup
            .agent_item
            .as_ref()
            .expect("case 9 carries the viewer's own item")
            .asset_type,
        crate::notecard::ASSET_TYPE_NOTECARD,
        "the arm under test is the notecard's, and case 9 is the one recorded case that carries it \
         on the agent road"
    );
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    let row = rig
        .agent_item
        .as_mut()
        .expect("the recorded case carries the viewer's own item");
    // The three columns a library row carries and the viewer's own row does not:
    // the grid's library owns it (`LibraryService.cs` 199), its group is nil and
    // its group mask is the zero `LibraryService.cs` 76 defaults to, and the flag
    // says which store answered. `asset_id` stays the recorded one, which is what
    // lets 1379-1386 pass below.
    row.1.owner_id = LIBRARY_OWNER;
    row.1.group_id = Uuid::nil();
    row.1.group_permissions = 0;
    row.1.current_permissions &= !ferroan_types::PERM_COPY;
    row.1.library = true;
    assert_eq!(
        row.1.current_permissions & ferroan_types::PERM_COPY,
        0,
        "the Copy bit is off, so what admits this row is the flag and not a permission: the same \
         bit on the viewer's own row alerts instead, in the case named at this test's head"
    );
    rig.post(&case.steps[0]);
    let seen = rig.answer_queued();
    compare_feed(&case.name, &case.steps[0].sent, &seen);
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet", "transfer_packet"],
        "the recording's own answer and nothing else: a library row is readable by anyone who can \
         name it, and no alert runs beside it"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the asset read the gate admitted at 13307 was served"
    );
}

/// 1379-1386 is **not** waived by the library arm, and this is the case that says
/// so. The row above with `PERM_COPY` taken off it **and** its asset id turned into
/// one the packet did not name. Both halves are needed: with the flag the gate
/// admits the row without reading the mask, and the comparison then finds the row's
/// asset is not the one the request asked for, so the frame returns — nothing on
/// the feed and no asset read posted.
///
/// The refusing mask is what makes this a witness of the order rather than of
/// either check alone. Without the flag the same row is refused by the notecard
/// gate at 2197-2199, and that refusal **alerts**: the feed carries `VIEW_NOTECARD`
/// and this test's first assertion fails. So the empty feed says the library arm
/// ran, and the unposted read says 1379 refused after it.
///
/// **Not a fixture expectation as recorded**, and no recorded case witnesses this
/// refusal at all: all fifteen name the asset their own item holds. The pin writes
/// a log line beside 1379-1386 (1380-1385) and no test in this repository reads a
/// log, so the witness is the silence and the unposted read — which is also what
/// makes it distinct from a refusal that happened to send nothing: the item read
/// **was** answered, and the second read never entered the queue.
#[test]
fn a_library_row_whose_asset_is_not_the_one_asked_for_is_still_refused() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_agent_item");
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    let row = rig
        .agent_item
        .as_mut()
        .expect("the recorded case carries the viewer's own item");
    row.1.owner_id = LIBRARY_OWNER;
    row.1.group_id = Uuid::nil();
    row.1.group_permissions = 0;
    row.1.current_permissions &= !ferroan_types::PERM_COPY;
    row.1.library = true;
    assert_ne!(
        row.1.asset_id, ASKED_ASSET,
        "the case's own asset id is not the one this turns the row into, so the comparison below \
         has something to find"
    );
    row.1.asset_id = ASKED_ASSET;

    rig.post(&case.steps[0]);
    let first = rig
        .answer_one()
        .expect("the item read was posted and answered");
    assert!(
        first.is_empty(),
        "nothing on the feed, and in particular no alert: an empty feed is what the library arm \
         buys, since the same refusing mask on a row without the flag sends 1374's sentence"
    );
    assert_eq!(
        rig.answer_one(),
        None,
        "1379-1386 refused: the row's asset is not the one the packet named, so the frame \
         returned before 13307 and no asset read was ever posted"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the queue is empty behind it, so the refusal is not a read still waiting"
    );
}

// ---------------------------------------------------------------------------
// The order and shape cases. None of them is a fixture expectation: each says at
// its own head what the recording cannot carry and what it builds instead.
// ---------------------------------------------------------------------------

/// The one link of the prim road this arrangement breaks. Every variant breaks
/// exactly one column of the world and leaves the rest sound, which is the only
/// way the feed can witness an order at all: a refusal is silence on all eight,
/// and the pin writes a different `log::warn` beside each, but no test in this
/// repository can read a log line.
#[derive(Clone, Copy)]
enum Break {
    /// Nothing, which is the control and the one arrangement the pin answers.
    None,
    /// 10241-10247: `local_of_uuid` answers `None` for a task id no part holds.
    Prim,
    /// 10250-10256: the prim is there and the item named at 64 is not in its
    /// inventory.
    Item,
    /// 10272-10278: the part's owner is not the agent.
    PartOwner,
    /// 10280-10286: the part's folded owner mask carries no Modify.
    PartModify,
    /// 10288-10294: the item's owner is not the agent.
    ItemOwner,
    /// 10296-10304: the item's mask does not carry Modify, Copy and Transfer
    /// together.
    ItemPerms,
    /// 10306-10312: the item's asset is not the id the viewer named. This is the
    /// recording's own case 8, rebuilt here so the other six have a control.
    AssetId,
}

/// The world and the request the prim-road order cases drive, for one broken
/// link. The world is the recording's own shape — a prim the viewer owns with
/// `ownerMask` 647168, one texture item in it, both the viewer's own with full
/// permissions — and each variant breaks exactly one column of it.
fn prim_road(break_which: Break) -> (Rig, Vec<u8>) {
    let part_owner = if matches!(break_which, Break::PartOwner) {
        STRANGER
    } else {
        AGENT
    };
    let owner_mask = if matches!(break_which, Break::PartModify) {
        ferroan_types::PERM_ALL_EFFECTIVE & !ferroan_types::PERM_MODIFY
    } else {
        ferroan_types::PERM_ALL_EFFECTIVE
    };
    let item_owner = if matches!(break_which, Break::ItemOwner) {
        STRANGER
    } else {
        AGENT
    };
    let item_perms = if matches!(break_which, Break::ItemPerms) {
        FULL_ITEM_PERMS & !ferroan_types::PERM_COPY
    } else {
        FULL_ITEM_PERMS
    };
    let task = if matches!(break_which, Break::Prim) {
        MISSING_PRIM
    } else {
        PART
    };
    let item = if matches!(break_which, Break::Item) {
        MISSING_ITEM
    } else {
        TEXTURE_ITEM
    };
    let request = if matches!(break_which, Break::AssetId) {
        PRIM_ASSET
    } else {
        TEXTURE_ASSET
    };
    let group = ground(
        part_owner,
        owner_mask,
        vec![inventory_item(
            TEXTURE_ITEM,
            TEXTURE_ASSET,
            0,
            0,
            item_owner,
            item_perms,
        )],
    );
    let rig = Rig::seated(vec![group], AGENT, false).with_asset(TEXTURE_ASSET, 0, 700);
    (rig, item_request_params(request, task, item))
}

/// The prim road's checks, in the pin's order, each one alone sufficient to
/// refuse.
///
/// **Not a fixture expectation.** The recording carries one prim-road refusal
/// shape — case 8's asset-id mismatch — and case 7's two missing ids, so it names
/// three of the eight arrangements and cannot show that the other five refuse on
/// their own, nor that the type switch at 10258/10263 runs **before** the five
/// inline checks. This builds the world that does.
///
/// What the feed can and cannot witness is worth saying plainly. The pin writes a
/// different `log::warn` for each of the seven returns (10243, 10252, 10274,
/// 10282, 10290, 10300, 10308), and those lines are the only thing that names the
/// order from outside; there is no log-capture helper anywhere in the crates, so
/// no test here can read one. What this drives instead is the half of the order
/// the feed can carry: **one link broken at a time with every other link sound**,
/// beside a control that is answered. Seven refusals out of eight arrangements
/// that differ only in the broken column witness that each check alone refuses,
/// and the control witnesses that the world is otherwise sound — which together
/// rule out a refusal caused by some eighth thing rather than by the check named.
/// They do not witness that the part is checked before the item, because a world
/// with both broken is refused by whichever runs first and looks identical. The
/// one order the feed *can* see is the type switch, and
/// [`a_notecard_item_never_has_its_asset_id_compared_and_a_texture_item_does`]
/// carries it.
#[test]
fn the_prim_road_checks_the_part_then_the_item_then_the_type_then_the_five() {
    let (mut rig, params) = prim_road(Break::None);
    let seen = rig.request(SOURCE_SIM_INVENTORY_ITEM, params);
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet", "transfer_packet"],
        "the control: every link sound, so the last check at 10306 falls through to `MakeAssetRequest` at 10220 and \
         the 700-byte texture goes out as two chunks under 3771-3807"
    );
    let chunks: Vec<usize> = seen
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::TransferPacket(chunk) => Some(chunk.transfer_data.data.len()),
            _ => None,
        })
        .collect();
    assert_eq!(
        chunks,
        vec![
            MAX_TRANSFER_BYTES_PER_PACKET,
            700 - MAX_TRANSFER_BYTES_PER_PACKET
        ],
        "the 600-byte cut 3786-3790 makes, and the remainder the last chunk carries"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and both reads came off the queue, the item's and then the asset's"
    );

    for (broken, at) in [
        (Break::Prim, "10241-10247"),
        (Break::Item, "10250-10256"),
        (Break::PartOwner, "10272-10278"),
        (Break::PartModify, "10280-10286"),
        (Break::ItemOwner, "10288-10294"),
        (Break::ItemPerms, "10296-10304"),
        (Break::AssetId, "10306-10312"),
    ] {
        let (mut rig, params) = prim_road(broken);
        let seen = rig.request(SOURCE_SIM_INVENTORY_ITEM, params);
        assert!(
            seen.is_empty(),
            "{at}: this arrangement breaks one link and the whole road refuses, silently, so the check \
             named is sufficient on its own"
        );
        assert_eq!(
            rig.waiting(),
            0,
            "{at}: and nothing was queued, which is what tells a gate refusal apart from a service \
             null — 13337-13350's null would still have answered `SendAssetNotFound` at 3810-3821"
        );
        assert_eq!(
            rig.inflight(),
            0,
            "{at}: and no slot was reserved, because the gate at 10198-10211 runs before `MakeAssetRequest`"
        );
    }
}

/// The asymmetry at 10268, from both sides in one world.
///
/// **Not a fixture expectation.** `HandleSimInventoryTransferRequestWithPermsCheck`'s
/// type switch is an `else`: 10258-10262 takes the script arm, 10263-10267 the
/// notecard arm, and only the `else` at 10268 runs the five inline checks. So a
/// notecard item in a prim never has its `AssetID` compared against the request's
/// at 10306, and a resident who may edit one notecard can name **any** asset id on
/// that road and have it sent back. The recording's one notecard case
/// (`transfer_prim_notecard`) names the item's own asset, so it cannot show the
/// mismatch going unanswered; this builds the world that does.
///
/// The two requests below differ in one column — the item's asset type — and share
/// the prim, the owner, both masks, the item's owner, the item's permissions and,
/// above all, the mismatch: both items hold `PRIM_ASSET` and both requests name
/// `ASKED_ASSET`. The notecard is answered with `ASKED_ASSET`'s bytes and the
/// texture is refused for the same mismatch, which is the asymmetry and nothing
/// else.
#[test]
fn a_notecard_item_never_has_its_asset_id_compared_and_a_texture_item_does() {
    let group = ground(
        AGENT,
        ferroan_types::PERM_ALL_EFFECTIVE,
        vec![
            inventory_item(NOTECARD_ITEM, PRIM_ASSET, 7, 7, AGENT, FULL_ITEM_PERMS),
            inventory_item(TEXTURE_ITEM, PRIM_ASSET, 0, 0, AGENT, FULL_ITEM_PERMS),
        ],
    );
    let mut rig = Rig::seated(vec![group], AGENT, false).with_asset(ASKED_ASSET, 0, 700);

    let texture = rig.request(
        SOURCE_SIM_INVENTORY_ITEM,
        item_request_params(ASKED_ASSET, PART, TEXTURE_ITEM),
    );
    assert!(
        texture.is_empty(),
        "10306-10312: a texture item's asset is not the id the viewer named, so the road refuses \
         silently and the item's own asset is not what the viewer gets"
    );

    let notecard = rig.request(
        SOURCE_SIM_INVENTORY_ITEM,
        item_request_params(ASKED_ASSET, PART, NOTECARD_ITEM),
    );
    assert_eq!(
        kinds(&notecard),
        ["transfer_info", "transfer_packet", "transfer_packet"],
        "10263-10267 returns before the five inline checks, so the same mismatch is not a mismatch and \
         the asset the viewer **named** is what comes back"
    );
    let AvatarPacket::TransferInfo(info) = &notecard[0] else {
        panic!("the first packet is the TransferInfo")
    };
    assert_eq!(
        info.transfer_info.size, 700,
        "3755's Size is `ASKED_ASSET`'s length, not `PRIM_ASSET`'s — the item holds a different asset \
         and the viewer is told nothing about it"
    );
    assert_eq!(
        info.transfer_info.params,
        item_request_params(ASKED_ASSET, PART, NOTECARD_ITEM),
        "3751-3754's item arm: the request's own ninety-six bytes, carrying the id the viewer named at \
         80 and the item's own id at 64, and the two disagreeing is exactly what 10306 would have refused"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the queue drained: the notecard's read came off it, while the texture's refusal never \
         put one on"
    );
}

/// The notecard group branch (1491-1510), each of its five outcomes in one world.
///
/// **Not a fixture expectation, and the recording cannot carry one.** Every prim
/// item the fifteen cases hold carries a nil `GroupID`, so 1493's
/// `ti.GroupID.IsZero()` answers true in all of them and the branch under it is
/// reached by none: the recorded prim-road refusals take 1493-1494 or the item's
/// own mask at 1512-1515. This builds the world that does — a prim the viewer owns
/// and may modify, holding five notecards **none of which is the viewer's own**, so
/// all five enter 1491's `ti.OwnerID.NotEqual(user)` and each differs from the
/// others in exactly one column.
///
/// The five expectations are read off the pin's own structure rather than
/// recorded, because `CanEditNotecard` 1491-1510 is the whole of the branch: a nil
/// group refuses (1493-1494, which the recorded cases do carry), a membership
/// `GroupMemberPowers` (546-560) holds no row for refuses (1496-1498), an item
/// deeded to a group whose member carries `ObjectManipulate` answers on the item's
/// own mask and returns there without reading the group's (1500-1505), and
/// everyone else answers on `ti.GroupPermissions` (1506-1509). Each arrangement
/// turns one of those terms against the world, and the admitting pair and the
/// refusing pair differ only in the column named, so the feed's answer and its
/// silence are what tell them apart. What no arrangement here witnesses is the
/// *order* of the terms: a refusal is silence on all four, as it is on the prim
/// road's eight, and there is no log-capture helper to read the pin's
/// `DebugPermissionInformation` against.
#[test]
fn a_notecard_owned_by_someone_else_is_read_on_the_group_branch() {
    use ferroan_types::{PERM_COPY, PERM_MODIFY};

    // (the item's owner, its group, its own mask, the group's mask, what the pin
    // answers, and the pin's line for it).
    let arrangements: [(Uuid, Uuid, u32, u32, bool, &str); 5] = [
        (
            STRANGER,
            UNKNOWN_GROUP,
            FULL_ITEM_PERMS,
            PERM_MODIFY | PERM_COPY,
            false,
            "1496-1498: the group's own mask carries both bits and is never read, because \
             `GroupMemberPowers` (546-560) answers false for a membership the group service holds \
             no row for",
        ),
        (
            STRANGER,
            GROUP,
            FULL_ITEM_PERMS & !(PERM_MODIFY | PERM_COPY),
            PERM_MODIFY | PERM_COPY,
            true,
            "1506-1508: a member who owns nothing in the item's group answers on the group's mask, \
             and the item's own mask is not read on this road at all — which is why it carries \
             neither bit here",
        ),
        (
            STRANGER,
            GROUP,
            FULL_ITEM_PERMS & !(PERM_MODIFY | PERM_COPY),
            PERM_MODIFY,
            false,
            "1506-1509: the same world with Copy taken off the group's mask, which is the second \
             half of the turn 1506-1508 asks for",
        ),
        (
            DEEDED_MANIPULATE,
            DEEDED_MANIPULATE,
            PERM_MODIFY | PERM_COPY,
            0,
            true,
            "1500-1505: an item deeded to a group whose member carries `ObjectManipulate` answers \
             on the item's own mask and returns there, so the group's mask is never read and carries \
             nothing here",
        ),
        (
            DEEDED_IDLE,
            DEEDED_IDLE,
            PERM_MODIFY | PERM_COPY,
            0,
            false,
            "1500-1509: the same deeded item with `ObjectManipulate` taken off the membership, so \
             the first turn fails and the fall-through to the group's mask refuses too",
        ),
    ];

    let items: Vec<crate::InventoryItem> = arrangements
        .iter()
        .enumerate()
        .map(|(index, (owner, group, current, group_mask, _, _))| {
            let mut item = inventory_item(
                Uuid::from_u128(GROUP_ITEM_BASE + index as u128),
                PRIM_ASSET,
                crate::notecard::ASSET_TYPE_NOTECARD,
                crate::notecard::ASSET_TYPE_NOTECARD,
                *owner,
                *current,
            );
            item.group_id = *group;
            item.group_permissions = *group_mask;
            item
        })
        .collect();
    let prim = ground(AGENT, ferroan_types::PERM_ALL_EFFECTIVE, items);
    let mut rig = Rig::seated(vec![prim], AGENT, false).with_asset(ASKED_ASSET, 0, 130);
    // The service copy `member_powers(group, true)` reads, which is the pin's
    // `GroupsModule.GetMembershipData` (552) and not the viewer's client cache:
    // `CanEditNotecard` reaches the by-UUID form at 546-560, and the client-cache
    // form (562-574) belongs to the `ScenePresence` overload this branch never
    // calls. `UNKNOWN_GROUP` is deliberately absent from it.
    rig.scene.note_group_powers(
        rig.agent,
        &HashMap::from([
            (GROUP, 0),
            (DEEDED_MANIPULATE, crate::client_flags::OBJECT_MANIPULATE),
            (DEEDED_IDLE, 0),
        ]),
    );

    for (index, (_, _, _, _, admitted, at)) in arrangements.iter().enumerate() {
        let item_id = Uuid::from_u128(GROUP_ITEM_BASE + index as u128);
        let params = item_request_params(ASKED_ASSET, PART, item_id);
        let seen = rig.request(SOURCE_SIM_INVENTORY_ITEM, params.clone());
        assert_eq!(
            rig.waiting(),
            0,
            "{at}: the queue drained either way, a refusal never posting the read at 10330 and an \
             admission's read coming off it"
        );
        assert_eq!(
            rig.inflight(),
            0,
            "{at}: and no slot is left held, because 10198-10211's gate runs before \
             `MakeAssetRequest` at 10220"
        );
        if *admitted {
            assert_eq!(
                kinds(&seen),
                ["transfer_info", "transfer_packet"],
                "{at}: the gate at 10265-10267 let the request through, so 10220 fetched the id the \
                 parameter block named at offset 80 and 130 bytes take `SendAsset`'s one-chunk arm \
                 at 3760-3769"
            );
            let AvatarPacket::TransferInfo(info) = &seen[0] else {
                panic!("{at}: the first packet is the TransferInfo")
            };
            assert_eq!(
                info.transfer_info.size, 130,
                "{at}: 3755's Size is `ASKED_ASSET`'s length, not `PRIM_ASSET`'s — the notecard road \
                 never compares the two, which is 10306's asymmetry"
            );
            assert_eq!(
                info.transfer_info.params, params,
                "{at}: 3751-3754's item arm, the request's own ninety-six bytes carried back whole"
            );
        } else {
            assert!(
                seen.is_empty(),
                "{at}: 10265-10266 returns with no packet, so the feed holds nothing"
            );
        }
    }
}

/// The gate at 10198-10211 under both modes, in one request.
///
/// **Not a fixture expectation.** The recording carries case 13
/// (`transfer_bypass_inventory_item`) under bypass and case 8 under a real gate,
/// but not the same request under both, so it cannot show that the gate is the
/// only thing standing between a viewer and an arbitrary asset id on the prim road.
/// This drives case 13's own request — a task whose prim exists, an item id the
/// prim holds nothing for, and an asset id the prim holds no item for — under
/// `Enforce` twice and under `Bypass` once.
///
/// The bypass half is the recorded one and is asserted against the recording's own
/// `sent`; the two enforce halves are not, and are what the case is for. Note that
/// `PermissionMode::Bypass` can never force a **denial**: `bypass_value` is
/// hardcoded `true` (`scene_permission_facts.rs` 594), so a bypassed gate always
/// grants. The asymmetry runs one way.
#[test]
fn the_gate_at_10200_is_the_only_thing_between_a_viewer_and_an_asset_id() {
    let fixture = fixture();
    let recorded = transfer_case(&fixture, "transfer_bypass_inventory_item");
    assert!(
        recorded.setup.gate.bypass_permissions,
        "the recorded case 13 is the bypass half, and its `why` says the gate is skipped because \
         `Scene.Permissions.BypassPermissions()` (222-234) answers true when the module is absent"
    );
    let step = &recorded.steps[0];
    let params = hex_to_bytes(step.params.as_deref().expect("case 13 carries parameters"));

    // The recorded half: bypass, so 10198's branch is not taken, `HandleSimInventory
    // TransferRequestWithPermsCheck` never runs and 10220's `MakeAssetRequest` reads
    // `Params[80..96]` — the id the **viewer** named — and delivers it. Nothing
    // checked that the item exists, that it is the one named, or that the viewer may
    // read it.
    let mut bypassed = Rig::recorded(recorded, uuid(&recorded.setup.agent));
    let seen = bypassed.request(SOURCE_SIM_INVENTORY_ITEM, params.clone());
    compare_feed(&recorded.name, &step.sent, &seen);
    assert_eq!(
        seen.len(),
        4,
        "the whole 1500-byte texture comes back, cut into three chunks, for an asset id the prim holds \
         no item for"
    );
    let AvatarPacket::TransferInfo(info) = &seen[0] else {
        panic!("the first packet is the TransferInfo")
    };
    assert_eq!(
        info.transfer_info.params.len(),
        96,
        "3751-3754's item arm, and the ninety-six bytes are the request's own: the viewer is handed \
         back the id it asked for and nothing that would have refused it"
    );

    // The same request under `Enforce`, with the item id missing: 10250-10256.
    let mut enforced = Rig::recorded(recorded, uuid(&recorded.setup.agent));
    enforced.scene.permission_mode = PermissionMode::Enforce;
    let seen = enforced.request(SOURCE_SIM_INVENTORY_ITEM, params.clone());
    assert!(
        seen.is_empty(),
        "10198-10211's gate runs, the prim exists and the item named at 64 does not, and 10241-10247 \
         returns with nothing"
    );
    assert_eq!(
        enforced.waiting(),
        0,
        "and the asset service was never asked"
    );

    // And under `Enforce` with the item present but holding another asset:
    // 10306-10312. The gate is the only difference between the two answers above.
    let mut held = Rig::seated(
        vec![ground(
            AGENT,
            ferroan_types::PERM_ALL_EFFECTIVE,
            vec![inventory_item(
                TEXTURE_ITEM,
                TEXTURE_ASSET,
                0,
                0,
                AGENT,
                FULL_ITEM_PERMS,
            )],
        )],
        AGENT,
        false,
    )
    .with_asset(TEXTURE_ASSET, 0, 1500);
    let seen = held.request(
        SOURCE_SIM_INVENTORY_ITEM,
        item_request_params(PRIM_ASSET, PART, MISSING_ITEM),
    );
    assert!(
        seen.is_empty(),
        "10250-10256 again: the item named at 64 is `MISSING_ITEM` and the prim holds `TEXTURE_ITEM`, \
         so the road refuses before 10306 is reached"
    );
    let seen = held.request(
        SOURCE_SIM_INVENTORY_ITEM,
        item_request_params(PRIM_ASSET, PART, TEXTURE_ITEM),
    );
    assert!(
        seen.is_empty(),
        "10306-10312: the item is there and the viewer may read it, but the asset it holds is not the \
         one named at 80, and the road refuses"
    );
    let seen = held.request(
        SOURCE_SIM_INVENTORY_ITEM,
        item_request_params(TEXTURE_ASSET, PART, TEXTURE_ITEM),
    );
    assert_eq!(
        kinds(&seen),
        [
            "transfer_info",
            "transfer_packet",
            "transfer_packet",
            "transfer_packet"
        ],
        "and when the id named at 80 is the one the item holds, the gate lets it through and the whole \
         1500-byte texture comes back — three chunks under 3771-3807"
    );
}

// ---------------------------------------------------------------------------
// The three bounds Ferroan adds where the pin has none. Each refuses with
// silence, so each reads the `ferroan_diag` counter's delta beside the feed's
// emptiness, and each takes [`crate::parcels::limits_lock`] because the counter is
// process-global.
// ---------------------------------------------------------------------------

/// `transfer.inflight`: eight reads outstanding per viewer, the ninth refused
/// with silence, and the slot released when the eight are answered.
///
/// **Not a fixture expectation.** The pin has no bound of any kind on this road:
/// `MakeAssetRequest` posts as many reads as the viewer asks for and
/// `Util.FireAndForget`'s callback answers each (13306-13307). The eight is
/// Ferroan's, and `docs/limits/transfer.inflight.md` holds it.
#[test]
fn the_inflight_bound_refuses_with_silence_and_releases_its_slot() {
    let _lock = crate::parcels::limits_lock();
    // Both counters are snapshotted, because both run in the same process as the
    // queue bound's test below and a delta measured off the wrong baseline would
    // read another test's refusals as this one's.
    let before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_INFLIGHT);
    let jobs_before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::REGION_TRANSFER_JOBS);

    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(TEXTURE_ASSET, 0, 130);
    for _ in 0..TRANSFER_INFLIGHT {
        rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    }
    assert_eq!(
        rig.inflight(),
        TRANSFER_INFLIGHT,
        "the eight reserved slots, `reserve_transfer`'s own count"
    );
    assert_eq!(
        rig.waiting(),
        TRANSFER_INFLIGHT,
        "and all eight took a queue slot, so the bound that fires next is the viewer's and not the \
         region's"
    );

    // The ninth, posted without draining: `reserve_transfer` sees eight against a
    // bound of eight, reports `transfer.inflight` with the observed figure nine,
    // and `admit_transfer` returns before `TransferSlot::take`.
    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    let seen = rig.seen();
    assert!(
        seen.is_empty(),
        "the ninth is refused with silence, as every bound here is: no packet, no alert, and the \
         viewer is told nothing at all"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_INFLIGHT) - before,
        1,
        "and it is reported once, on the id this module owns"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::REGION_TRANSFER_JOBS) - jobs_before,
        0,
        "while the region's own queue id reports nothing, because the refusal happened before a slot \
         was taken"
    );
    assert_eq!(
        rig.inflight(),
        TRANSFER_INFLIGHT,
        "and the tally holds at eight: the ninth was refused before it was counted, so the figure \
         `refuse` reports as observed is nine while the bound stays at eight"
    );

    rig.answer_queue();
    assert_eq!(
        rig.bytes(),
        TRANSFER_INFLIGHT * 130,
        "while the feed carries all eight runs: the figure is bytes **outstanding**, so eight \
         arrivals of 130 bytes are 1040 of them until the circuit takes the chunks"
    );
    let seen = rig.seen();
    assert_eq!(
        seen.len(),
        TRANSFER_INFLIGHT * 2,
        "each of the eight answers with a `TransferInfo` and one (17), 130 bytes being a single chunk"
    );
    assert_eq!(rig.inflight(), 0, "and every slot came back");
    assert_eq!(rig.waiting(), 0, "with the queue empty behind them");
    assert_eq!(
        rig.bytes(),
        0,
        "and taking the eight chunks gave every byte back, which is why the tally entry goes with \
         them: `release_transfer` removes the entry at zero reads open and the byte figure is the \
         feed's and not the entry's, so a session that reads and drains keeps reading"
    );
    assert!(
        !rig.scene.transfers.contains_key(&rig.agent),
        "and no entry is left behind for it"
    );

    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    let seen = rig.answer_queued();
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet"],
        "and a ninth read posted after the eight were answered is admitted, which is the witness that \
         the slot was released rather than merely unused"
    );
    assert_eq!(
        rig.inflight(),
        0,
        "and answered, leaving the tally at zero again"
    );
}

/// `region.transfer-jobs`: sixty-four slots shared across every viewer, the
/// sixty-fifth refused with silence, and the region's worker's inbox freeing one.
///
/// **Not a fixture expectation.** The pin's `MakeAssetRequest` calls
/// `m_assetService.Get` straight from the packet thread (13306-13307) and has no
/// queue to bound. The sixty-four is Ferroan's, `docs/limits/region.transfer-jobs.md`
/// holds it, and the bound is only reachable because the frame thread does no I/O
/// (D6, D39) and the reads therefore wait on a channel.
#[test]
fn the_queue_bound_refuses_with_silence_and_the_workers_inbox_frees_a_slot() {
    let _lock = crate::parcels::limits_lock();
    let jobs_before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::REGION_TRANSFER_JOBS);
    let inflight_before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_INFLIGHT);

    let mut scene = object_scene(Vec::new(), interest());
    let mut feeds = Vec::new();
    for n in 0..9 {
        feeds.push(open_stored_viewer(&mut scene, viewer(n)));
    }
    let mut inbox = worker(&mut scene);
    let params = asset_request_params(TEXTURE_ASSET);

    // Eight viewers at eight reads each fills the queue exactly, and the ninth
    // viewer's eight are refused: `TransferSlot::take` (`scene_state.rs` 1817) sees
    // sixty-four held, reports `region.transfer-jobs` with the observed figure
    // sixty-five and answers `None`, so `admit_transfer` releases the inflight slot
    // and returns.
    for n in 0..8 {
        for _ in 0..8 {
            apply_inbound(
                Inbound::TransferRequest {
                    agent: viewer(n),
                    transfer_id: HAND_TRANSFER_ID,
                    channel_type: RECORDED_CHANNEL,
                    source_type: SOURCE_ASSET,
                    params: params.clone(),
                },
                &mut scene,
                None,
            );
        }
    }
    assert_eq!(
        scene.transfer_waiting.load(Ordering::Acquire),
        TRANSFER_JOBS,
        "sixty-four reads queued and not one of them answered, which is the state a hand-built scene \
         is always in and the state the bound is measured in"
    );
    for (n, feed) in feeds.iter().enumerate().take(8) {
        assert!(
            feed.take_avatar_packets(usize::MAX).is_empty(),
            "viewer {n} is queued, not refused, and a queued read puts nothing on the feed until the \
             worker answers it"
        );
    }
    for _ in 0..8 {
        apply_inbound(
            Inbound::TransferRequest {
                agent: viewer(8),
                transfer_id: HAND_TRANSFER_ID,
                channel_type: RECORDED_CHANNEL,
                source_type: SOURCE_ASSET,
                params: params.clone(),
            },
            &mut scene,
            None,
        );
    }
    assert!(
        feeds[8].take_avatar_packets(usize::MAX).is_empty(),
        "the ninth viewer's eight are refused with silence, exactly as the per-viewer bound's are"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::REGION_TRANSFER_JOBS) - jobs_before,
        8,
        "and the region's queue id reports all eight, on the id this module owns"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_INFLIGHT) - inflight_before,
        0,
        "while no viewer's own bound fired: each viewer holds eight at most, which is the per-viewer \
         bound's own limit and not over it"
    );
    assert_eq!(
        scene.transfer_waiting.load(Ordering::Acquire),
        TRANSFER_JOBS,
        "and the queue is still full, because a refusal at `TransferSlot::take` frees nothing"
    );

    // One read off the queue frees one slot, which is what the region's worker's
    // inbox does at `asset_transfer_drive.rs` and what `try_recv`'s `free_slot`
    // mirrors.
    let taken = inbox.try_recv();
    let Ok(job) = taken else {
        panic!("the queue holds sixty-four reads and one was taken")
    };
    scene.transfer_fetched(job, TransferFetch::Asset(None));
    assert_eq!(
        scene.transfer_waiting.load(Ordering::Acquire),
        TRANSFER_JOBS - 1,
        "taking a read frees its slot, which is the whole of what the worker's loop contributes"
    );
    assert!(
        feeds[0]
            .take_avatar_packets(usize::MAX)
            .iter()
            .any(|packet| matches!(packet, AvatarPacket::TransferInfo(_))),
        "and the read that was answered is the one the first viewer posted, which came back as a \
         not-found because the rig holds no asset table here"
    );

    apply_inbound(
        Inbound::TransferRequest {
            agent: viewer(8),
            transfer_id: HAND_TRANSFER_ID,
            channel_type: RECORDED_CHANNEL,
            source_type: SOURCE_ASSET,
            params,
        },
        &mut scene,
        None,
    );
    assert_eq!(
        scene.transfer_waiting.load(Ordering::Acquire),
        TRANSFER_JOBS,
        "so the ninth viewer's next read is admitted into the freed slot, which is the witness that \
         the bound is a queue depth and not a permanent refusal"
    );
}

/// `transfer.bytes`: one MiB **outstanding** on the viewer's feed, measured at
/// the answer and **before** `send_asset` cuts the asset into chunks, so a
/// refusal charges nothing and no header lands ahead of chunks never queued.
///
/// **Not a fixture expectation.** The pin bounds nothing here either; the largest
/// recorded asset is 1500 bytes. The MiB is Ferroan's and `docs/limits/transfer.bytes.md`
/// holds it.
///
/// The bound is reachable only by staging a feed the circuit has not drained,
/// because a 1 MiB asset at 600 bytes a chunk is 1748 feed entries and no test
/// should carry that as an answer. [`Rig::stage_transfer_bytes`] pushes those
/// entries the way a run of answers would have left them, and the two phases
/// below then carry the whole witness: the first is staged **exactly** to the
/// bound and is answered, and the figure moves by the asset's own 1500 bytes
/// rather than by the three packets it was cut into, which is the figure that
/// says the measurement happens before the cut; the second is one byte over and
/// is refused, leaving the feed where it was.
#[test]
fn the_byte_bound_is_measured_at_the_answer_before_the_asset_is_cut() {
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_BYTES);

    let mut rig = Rig::seated(Vec::new(), AGENT, true)
        .with_asset(TEXTURE_ASSET, 0, 1500)
        .with_asset(ASKED_ASSET, 0, 1);
    // Two assets so the two phases ask for different ids: the figure is measured
    // per answer and the second arrival must be a different size from the first,
    // or the delta below proves nothing.
    let staged = rig.stage_transfer_bytes(TRANSFER_BYTES - 1500);

    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    rig.answer_queue();
    assert_eq!(
        rig.bytes(),
        TRANSFER_BYTES,
        "the answer is measured against what the feed carries and the run adds the asset's own \
         1500 bytes — not the three packets it was cut into, and not the {staged} entries already \
         waiting — which is the witness that `send_asset_answer` measures at 13369-13378 **before** \
         `send_asset` cuts it"
    );
    let seen = rig.seen();
    let carried = kinds(&seen);
    assert_eq!(
        &carried[staged..],
        [
            "transfer_info",
            "transfer_packet",
            "transfer_packet",
            "transfer_packet"
        ],
        "1500 bytes lands exactly on the bound, and the comparison is a strict `>`, so the arrival \
         is answered: three chunks under 3771-3807, behind the {staged} entries the staging put \
         there and in the order they were queued"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_BYTES) - before,
        0,
        "and nothing was reported, because an arrival that lands exactly on the bound is not over it"
    );

    let staged = rig.stage_transfer_bytes(TRANSFER_BYTES);
    rig.post_request(SOURCE_ASSET, asset_request_params(ASKED_ASSET));
    rig.answer_queue();
    assert_eq!(
        rig.bytes(),
        TRANSFER_BYTES,
        "one byte over the bound and the arrival is refused with silence, and the feed is unchanged \
         at exactly the bound, which is the witness that a refusal charges nothing — \
         `room_for_transfer` reports and answers false without writing"
    );
    let seen = rig.seen();
    assert_eq!(
        kinds(&seen).len(),
        staged,
        "and the viewer is told nothing: no `TransferInfo` among them and no chunk, which is also \
         the witness that no header landed ahead of chunks that were never queued"
    );
    assert_eq!(
        refuse_count(&ferroan_diag::metrics(), ferroan_diag::TRANSFER_BYTES) - before,
        1,
        "while the refusal is reported once, on the id this module owns, with the observed figure \
         one over the bound"
    );
    assert_eq!(
        rig.inflight(),
        0,
        "and the in-flight tally is back at zero, because `transfer_fetched` releases the slot \
         before the answer is measured — the two bounds are independent"
    );
    assert!(
        !rig.scene.transfers.contains_key(&rig.agent),
        "and no tally is left behind: `release_transfer` removes the entry at zero reads open, \
         where the byte figure used to keep one alive on its own. The byte figure is the feed's \
         now and a departure takes it with the seat"
    );
}

/// One MiB spent over a session is not one MiB outstanding: a viewer who opens a
/// notecard, reads it and opens another keeps opening notecards.
///
/// **Not a fixture expectation.** The pin bounds nothing here at all — `SendAsset`
/// (3726-3808) takes the asset whole and writes `Size = Data.Length` at 3755 with
/// no counter in sight — and the largest recorded asset is 1500 bytes. The MiB is
/// Ferroan's and [`TRANSFER_BYTES`] holds it; what the figures below witness is
/// Ferroan's own bound behaving as a bound on what is *out* rather than on what has
/// *been*, which is the difference the review's reproduction turns on.
///
/// 128 reads of 8 KiB are exactly the MiB, so a session total answers 128 and
/// refuses the 129th with silence — the viewer waits forever and no refusal reaches
/// them, because every refusal in this family is the pin's own bare `return`. The
/// drain between each read is what the circuit does with the feed in production, so
/// the room the first 128 took is gone by the time the 129th asks.
#[test]
fn a_session_that_drains_the_feed_keeps_opening_items_past_the_byte_bound() {
    let _lock = crate::parcels::limits_lock();
    const READ: usize = 8 * 1024;
    const READS: usize = 129;

    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(TEXTURE_ASSET, 0, READ);
    let mut headers = 0usize;
    let mut refused_at = None;
    for read in 1..=READS {
        let seen = rig.request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
        let carried = kinds(&seen);
        assert!(
            carried
                .iter()
                .filter(|kind| **kind == "transfer_info")
                .count()
                <= 1,
            "read {read} of {READS}: one arrival answers with at most one `TransferInfo`"
        );
        if carried.is_empty() {
            refused_at = Some(read);
            break;
        }
        headers += 1;
        assert_eq!(
            rig.bytes(),
            0,
            "read {read} of {READS}: the drain gave the whole run back, so the figure the next \
             answer is measured against is zero and not the {headers} reads' worth the session has \
             spent so far"
        );
    }
    assert!(
        refused_at.is_none(),
        "read {} of {READS} was refused with silence, and {headers} `TransferInfo` packets arrived \
         before it: 128 reads of {READ} bytes are exactly the MiB [`TRANSFER_BYTES`] holds, so this \
         is a figure that accumulates over a session rather than one that measures what the viewer's \
         feed still carries. The feed was drained after every read, which in production is the \
         circuit taking the chunks, and the room they took never came back.",
        refused_at
            .map(|read| read.to_string())
            .unwrap_or_else(|| "none".to_owned())
    );
    assert_eq!(
        headers, READS,
        "every one of the {READS} reads was answered, which is the ordinary session the bound has to \
         leave alone"
    );
}

/// `region.avatar-packets`: a transfer answer is reserved **whole**, so a header
/// never reaches the viewer without the data behind it.
///
/// **Not a fixture expectation.** The pin has no such bound to break: `SendAsset`
/// (3726-3808) writes the header at 3758 and each chunk at 3769 and 3802 straight
/// onto the viewer's task outbox, which carries no counter and refuses nothing, so
/// at the pin a header and its chunks are never separated. The 4,096 entries are
/// Ferroan's, [docs/limits/region.avatar-packets.md](../../../../docs/limits/region.avatar-packets.md)
/// holds them, and what this witnesses is Ferroan's own bound refusing the
/// **answer** rather than whichever part of it happened to fit.
///
/// The first arrangement is the one the review reports: one slot left free, and
/// 601 bytes to answer. 601 is one byte past a chunk, so `CalculateNumPackets`
/// (13386-13399) answers 2 and the reply is a header plus two `TransferPacket`s —
/// three entries into one slot. Queued one at a time the header takes the slot and
/// both chunks are refused at 4096, leaving the viewer a `TransferInfo` whose
/// `Size` is 601 with no data behind it: a notecard panel that waits for the rest
/// forever, because every refusal in this family is the pin's own bare `return`
/// and nothing on the wire says the read failed.
///
/// The second is the same reply into three slots, which lands **exactly** on the
/// bound and is served whole. Without it the reservation could be a `>=` and no
/// case here would notice: both phases would refuse, and the viewer of a region
/// whose feed is ever exactly full would be told nothing forever.
#[test]
fn a_transfer_answer_is_reserved_whole_and_never_arrives_half_queued() {
    let _lock = crate::parcels::limits_lock();
    const REPLY: usize = 601;
    const ENTRIES: usize = 3;
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::REGION_AVATAR_PACKETS,
    );

    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(ASKED_ASSET, 0, REPLY);
    let filled = rig.stage_filler(crate::MAX_AVATAR_PACKETS - 1);
    assert_eq!(
        filled,
        crate::MAX_AVATAR_PACKETS - 1,
        "the staging took every slot it claimed, so exactly one is left free for the answer"
    );

    rig.post_request(SOURCE_ASSET, asset_request_params(ASKED_ASSET));
    rig.answer_queue();

    assert_eq!(
        rig.bytes(),
        0,
        "`transfer.bytes` is untouched by a refusal, because a chunk that was never queued was never \
         charged: the two figures are measured at different doors and neither leaks into the other"
    );
    let seen = rig.seen();
    let headers = seen
        .iter()
        .filter(|packet| matches!(packet, AvatarPacket::TransferInfo(_)))
        .count();
    let chunks = seen
        .iter()
        .filter(|packet| matches!(packet, AvatarPacket::TransferPacket(_)))
        .count();
    assert_eq!(
        (headers, chunks, seen.len()),
        (0, 0, filled),
        "one slot free and a {REPLY}-byte asset needs {ENTRIES} entries, so the answer is refused
         whole: the viewer is told nothing and the feed is exactly where the staging left it, rather
         than holding a `TransferInfo` whose `Size` is {REPLY} with both chunks missing"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::REGION_AVATAR_PACKETS
        ) - before,
        1,
        "and the refusal is reported once, on the id this bound already owns, with the observed
         figure {ENTRIES} entries past it"
    );

    let filled = rig.stage_filler(crate::MAX_AVATAR_PACKETS - ENTRIES);
    assert_eq!(
        filled,
        crate::MAX_AVATAR_PACKETS - ENTRIES,
        "the second staging took every slot it claimed, leaving exactly the {ENTRIES} the reply
         needs"
    );

    rig.post_request(SOURCE_ASSET, asset_request_params(ASKED_ASSET));
    rig.answer_queue();

    assert_eq!(
        rig.bytes(),
        REPLY,
        "the served answer charges the bytes of its two chunks and not the header, which is the
         figure `transfer.bytes` has always measured"
    );
    let seen = rig.seen();
    // The staged filler is still on the feed — draining it would free the slots the
    // reply was measured against — so the carried entries are read out of it rather
    // than handed to `kinds`, which names the recording's three and panics on a fourth.
    let carried: Vec<&str> = seen
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::TransferInfo(_) => Some("transfer_info"),
            AvatarPacket::TransferPacket(_) => Some("transfer_packet"),
            _ => None,
        })
        .collect();
    assert_eq!(
        carried,
        ["transfer_info", "transfer_packet", "transfer_packet"],
        "three slots free and the reply is {ENTRIES} entries, so it lands exactly on the bound and
         is served whole: a header and both chunks, in the order the pin writes them at 3758, 3769
         and 3802. The comparison in `push_all` is a strict `>`, and that one character is the whole
         difference between this and a bound that refuses the 4,096th entry"
    );
    assert_eq!(
        seen.len(),
        filled + ENTRIES,
        "and the {filled} staged entries are beside it, untouched and in front of it"
    );
    let sizes: Vec<usize> = seen
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::TransferPacket(chunk) => Some(chunk.transfer_data.data.len()),
            _ => None,
        })
        .collect();
    assert_eq!(
        sizes,
        [
            MAX_TRANSFER_BYTES_PER_PACKET,
            REPLY - MAX_TRANSFER_BYTES_PER_PACKET
        ],
        "and the two chunks carry 600 bytes and one, which is `CalculateNumPackets` (13386-13399)
         cutting {REPLY} at the pin's own `MaxTransferBytesPerPacket` (347) — the cut the reservation
         has to be measured against, because it is what turns one answer into {ENTRIES} entries"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::REGION_AVATAR_PACKETS
        ) - before,
        1,
        "and the second phase reported nothing more: an arrival that lands exactly on the bound is
         not over it"
    );
}

/// `apply_transfer_abort`: the pin's empty handler at 11586-11588, against the
/// shape the recording cannot stage.
///
/// The recorded case 14 drives the abort on its own and the recording's `sent`
/// array is empty, which this drives first. What the recording's one-prim
/// one-viewer setup cannot carry is an abort against a read that is **still
/// queued**, and that is the half below: the pin's handler takes the request apart
/// and does nothing with it, `SendTransferAbort` (3318-3325) exists and has no
/// caller in the transfer path, so a viewer that abandons a transfer mid-walk gets
/// no answer and no abort, the queued read is still there, and the slot it holds
/// is still held.
#[test]
fn an_abort_sends_nothing_changes_nothing_and_leaves_a_pending_read_alone() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_abort");
    let step = &case.steps[0];
    assert_eq!(step.op, "transfer_abort", "the recording's abort case");
    assert!(
        step.sent.is_empty(),
        "the recording's own `sent` array is empty, and its `why` says 8530 registers the handler so \
         it dispatches synchronously and its body is empty"
    );
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    rig.post(step);
    let seen = rig.answer_queued();
    compare_feed(&case.name, &step.sent, &seen);
    assert!(
        seen.is_empty(),
        "the abort puts nothing on the feed, and `SendTransferAbort` at 3318-3325 writes a (155) on \
         the task category that nothing in the pin's transfer path calls"
    );

    // The shape the recording cannot carry: a read already on the queue when the
    // viewer abandons it.
    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(TEXTURE_ASSET, 0, 130);
    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    assert_eq!(rig.waiting(), 1, "the read is queued and not yet answered");
    assert_eq!(rig.inflight(), 1, "and it holds an in-flight slot");

    rig.post_abort(rig.transfer_id, rig.channel_type);
    assert!(
        rig.seen().is_empty(),
        "the abort answers nothing, so the viewer that closed its notecard panel gets no packet and no \
         alert"
    );
    assert_eq!(
        rig.waiting(),
        1,
        "and the read is still on the queue: 11586-11588's body is empty, so nothing takes it off and \
         nothing cancels it"
    );
    assert_eq!(
        rig.inflight(),
        1,
        "and its slot is still held, because `release_transfer` (679-686) has four callers and only \
         773 is `transfer_fetched`'s, which runs when the worker answers"
    );
    assert_eq!(
        rig.bytes(),
        0,
        "and no bytes are charged for a read that was never answered"
    );

    let seen = rig.answer_queued();
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet"],
        "and the abandoned read is still answerable afterwards, which is the whole of what an empty \
         handler leaves behind: the region finishes the transfer and the viewer that walked away is \
         the one that misses it"
    );
}

/// The estate covenant's road, driven on its own because it is the one source
/// whose parameters the viewer cannot influence and the one arm of 13348-13357
/// that leaves `requestID` at nil.
///
/// This is recorded case 12 and the walk drives it; it is here because the figure
/// the walk compares — a twenty-byte parameter block of all zeros — is the one
/// place the two arms of `answer_params` differ, and a reader of the walk alone
/// cannot tell which arm a case took.
#[test]
fn the_estate_covenant_answers_with_the_source_two_parameters_and_a_nil_request() {
    let fixture = fixture();
    let case = transfer_case(&fixture, "transfer_estate_covenant");
    let step = &case.steps[0];
    assert_eq!(
        step.source_type,
        Some(SOURCE_SIM_ESTATE),
        "the recorded source, which is the one 10212-10217 reads the covenant into `taskID` for"
    );
    let mut rig = Rig::recorded(case, uuid(&case.setup.agent));
    assert_eq!(
        rig.scene.region_info.settings.covenant,
        uuid(
            case.setup
                .covenant
                .as_deref()
                .expect("case 12 carries a covenant")
        ),
        "the covenant the region holds, which 10212 reads and 13299's arm then names"
    );
    rig.post(step);
    let seen = rig.answer_queued();
    compare_feed(&case.name, &step.sent, &seen);

    let AvatarPacket::TransferInfo(info) = &seen[0] else {
        panic!("the first packet is the TransferInfo")
    };
    assert_eq!(
        info.transfer_info.params,
        vec![0u8; 20],
        "13321 and 13348-13357 leave `requestID` at `UUID.Zero` unless the request's source is 2 or 3, \
         so a covenant answer takes `SendAsset`'s source-2 arm at 3744-3750 and its parameters are a \
         fresh twenty bytes: sixteen zeros where the requested asset id would go, then the type code"
    );
    assert_eq!(
        info.transfer_info.size, 130,
        "3755's Size, the asset's own length, and the viewer is told nothing about which asset it got \
         beyond the type"
    );
}

/// A departure while a read is in flight. The recording cannot stage this — its
/// one viewer is present for every answer — so the departure is staged here the
/// way `frame.rs` stages it: the seat at 15806 and the tally at 15833 go
/// together, and the queued read is **not** cancelled, which is what an abort
/// leaves behind too and what
/// [`an_abort_sends_nothing_changes_nothing_and_leaves_a_pending_read_alone`]
/// witnesses.
///
/// What the drop in `transfer_fetched` buys is the tally, and the feed
/// assertion is weaker than it looks: `Scene::send` reads the same seat, so an
/// answer for a departed agent reaches nobody either way. Without the drop,
/// `charge_transfer_bytes` would create an entry carrying the 130 bytes and
/// nothing would remove it again, which makes `docs/limits/transfer.bytes.md`'s
/// "the map therefore holds one entry per live viewer and no more" false and
/// charges a returning viewer against the figure the abandoned read left.
#[test]
fn a_departure_while_a_read_is_in_flight_leaves_no_tally_and_sends_nothing() {
    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(TEXTURE_ASSET, 0, 130);

    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    assert_eq!(rig.waiting(), 1, "the read is queued and not yet answered");
    assert_eq!(rig.inflight(), 1, "and it holds an in-flight slot");

    // The departure, as `frame.rs` 15806 and 15833 stage it.
    rig.scene.viewers.remove(&rig.agent);
    rig.scene.transfers.remove(&rig.agent);

    let seen = rig.answer_queued();
    assert!(
        seen.is_empty(),
        "and the answer reaches nobody, because `Scene::send` at `frame.rs` 21453 reads the \
         seat the departure took"
    );
    assert!(
        !rig.scene.transfers.contains_key(&rig.agent),
        "and no tally is left behind. This is the assertion the drop buys: `charge_transfer_bytes` \
         charges an entry it *creates*, so without the drop the 130-byte answer writes one, and \
         `release_transfer` has already run ahead of the match and cannot run a second time to take \
         it off"
    );
    assert_eq!(
        rig.bytes(),
        0,
        "so the figure a re-arrival is charged against starts at nothing, as \
         `docs/limits/transfer.bytes.md` promises"
    );
    assert_eq!(
        rig.inflight(),
        0,
        "and the in-flight count goes with it, though here by the departure's own removal rather \
         than by `release_transfer`"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the queue's slot is freed by the drain's own `try_recv`, which is the same slot the \
         worker's loop frees: a departure does not cancel the read and does not give the slot back"
    );
}

/// A departure a re-arrival answers, and the abandoned read's answer landing on
/// the seat that replaced the one it was admitted under.
///
/// The recording cannot stage this either — its one viewer is present for every
/// answer and never leaves — so both halves are driven here through the arms the
/// circuit drives. The departure is `Request::Remove` (`frame.rs` 15779), which
/// takes the seat at 15806 and the tally at 15833 together and cancels nothing the
/// queue holds; the re-arrival is `Request::Attach` (14102), which writes a fresh
/// seat and a fresh local id over the id the departure took.
///
/// Without the generation `transfer_fetched` compares, this fails three times over
/// and all three are the same finding: the abandoned answer's seat check passes,
/// because the agent *is* seated again, so `release_transfer` — which runs ahead
/// of the match — takes an in-flight slot off a read the new session never held,
/// which is how one stale answer lets a viewer hold one more read past
/// [`TRANSFER_INFLIGHT`]; `charge_transfer_bytes` then charges the new session's
/// 130 bytes against a figure the departure zeroed; and `Scene::send` at
/// `frame.rs` 21453 reads the seat the answer now finds, so the abandoned asset
/// goes out to a viewer who asked for it once, in a session that has ended. None of
/// the three is visible on the wire — the packet that goes out is a legitimate
/// `SendAsset` — so the two figures and the feed are the whole of the witness.
#[test]
fn an_abandoned_answer_lands_on_a_returned_viewer_and_spends_nothing() {
    let mut rig = Rig::seated(Vec::new(), AGENT, true).with_asset(TEXTURE_ASSET, 0, 130);

    // The first session's read, queued and unanswered.
    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    assert_eq!(
        rig.inflight(),
        1,
        "and it holds one of the viewer's in-flight slots"
    );
    let left = rig.seat().expect("the first session holds a seat");

    // The departure, through the arm the circuit's hop task drives.
    let (reply, _stored) = pending();
    assert!(answer(
        Request::Remove {
            agent: rig.agent,
            owner: None,
            reply,
        },
        &mut rig.scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    assert!(
        !rig.scene.transfers.contains_key(&rig.agent),
        "and it took the tally with the seat, as `frame.rs` 15833 does, so the figure a returning \
         viewer is charged against starts at nothing"
    );

    // The re-arrival, through the arm the circuit's attach drives. The seat's own
    // packets come off before anything is posted, for the reason
    // [`Rig::seated`] gives.
    rig.feed = open_stored_viewer(&mut rig.scene, rig.agent);
    rig.feed.take_avatar_packets(usize::MAX);
    let returned = rig.seat().expect("the re-arrival seats");
    assert_ne!(
        left, returned,
        "and it draws a fresh generation, which is what the guard compares: `LocalIds::allocate` \
         is monotonic (`frame.rs` 18468-18475), so a recycled id would make a stale answer \
         indistinguishable from a current one and no figure could tell them apart"
    );

    // The new session's own read, so the queue holds the stale one first and the
    // two answers land out of the order the requests went out in.
    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    assert_eq!(
        rig.inflight(),
        1,
        "and the new session's read holds a slot of its own"
    );
    assert_eq!(rig.waiting(), 2, "with both reads still queued");

    // The stale answer lands first, which is the only ordering
    // [`Rig::answer_one`] exists to stage.
    let seen = rig
        .answer_one()
        .expect("the abandoned read is still queued: nothing cancels it");
    assert!(
        seen.is_empty(),
        "and it sends nothing, because the viewer it was admitted under is gone and the one \
         seated now never asked for this answer"
    );
    assert_eq!(
        rig.inflight(),
        1,
        "and it releases no slot. This is the assertion the generation buys: without it \
         `release_transfer` runs and takes the new session's slot, and the bound it counts \
         against is one read looser than `docs/limits/transfer.inflight.md` states"
    );
    assert_eq!(
        rig.bytes(),
        0,
        "and it is charged nothing, so the new session's figure is not spent on an answer it \
         did not ask for"
    );

    // The new session's own answer lands after it, and the road still works end
    // to end: the guard drops a stale claim and no current one.
    let (charged, seen) = rig
        .answer_one_figured()
        .expect("the new session's read is queued");
    assert_eq!(
        kinds(&seen),
        ["transfer_info", "transfer_packet"],
        "and the answer the new session asked for goes out whole"
    );
    assert_eq!(
        charged, 130,
        "and it is charged to the feed of the session that asked for it, which is the figure \
         `docs/limits/transfer.bytes.md` bounds: 130 bytes **outstanding**, not 130 spent, so the \
         stale answer above left this session's figure at zero and the run starts from there"
    );
    assert_eq!(rig.inflight(), 0, "and its slot is given back");
    assert_eq!(rig.waiting(), 0, "with both queue slots freed");
}

/// A (153) from an agent the frame holds no seat for, and the two figures it must
/// leave alone.
///
/// The circuit posts a transfer request with the authenticated circuit's own agent
/// id (`crates/ferroan-client/src/circuit.rs` 8039-8061) and holds no rule that the
/// seat exists, so the door is reachable with no viewer behind it. Admitting the read
/// there spends a `transfer.inflight` slot in `reserve_transfer` — which **creates**
/// the `transfers` entry — and a `region.transfer-jobs` slot, and has the region's
/// worker fetch an asset whose answer [`Scene::transfer_fetched`] then drops: the
/// claim carries no generation, so `seat != seated` returns ahead of
/// `release_transfer`. The queue slot comes back, because the drain's `try_recv`
/// frees it, and the in-flight slot does not: nothing removes the entry until the
/// agent's own `Request::Remove` (`frame.rs` 15833), which for an agent that never
/// seated is its disconnect. Until then the agent's eight-read allowance is spent on
/// reads the frame never served, and `docs/limits/transfer.bytes.md`'s "the map
/// therefore holds one entry per live viewer and no more" is false of a viewer that
/// was never live.
///
/// Both bounds are hard and neither has a setting behind it, so the door refusing the
/// read is the whole of the repair: the wire answer is silence either way, because
/// `Scene::send` reads the same seat at `frame.rs` 21453, and what changes is that a
/// circuit with no seat can no longer put a fetch on the shared 64-deep queue or burn
/// one of its eight slots. The two figures are the only witness — there is no packet
/// to compare — which is why [`Rig::unseated`] exists and why the test reads the
/// scene's own map and not the feed alone.
#[test]
fn a_request_from_an_agent_the_frame_holds_no_seat_for_spends_no_slot() {
    let mut rig = Rig::unseated(AGENT, true).with_asset(TEXTURE_ASSET, 0, 130);
    assert!(
        rig.seat().is_none(),
        "the rig seats nobody, which is the state the circuit's post arrives in"
    );

    rig.post_request(SOURCE_ASSET, asset_request_params(TEXTURE_ASSET));
    assert_eq!(
        rig.inflight(),
        0,
        "and no in-flight slot is spent. This is the assertion the seat check buys, and \
         it is first because `reserve_transfer` spends it first: it **creates** the entry \
         it counts in, and the drop in `transfer_fetched` runs ahead of \
         `release_transfer`, so nothing gives the slot back"
    );
    assert!(
        !rig.scene.transfers.contains_key(&rig.agent),
        "and the map holds no entry for an agent the region does not seat, as \
         `docs/limits/transfer.bytes.md` promises. The only thing that removes one is the \
         agent's own `Request::Remove` (`frame.rs` 15833), and for an agent that never \
         seated that is its disconnect"
    );
    assert_eq!(
        rig.waiting(),
        0,
        "and the read is not put on the queue. Without the door's own seat check it is, \
         and the worker fetches a 130-byte asset nobody will receive"
    );

    let seen = rig.answer_queued();
    assert!(
        seen.is_empty(),
        "and nothing reaches the feed, which it never could: `Scene::send` at \
         `frame.rs` 21453 reads the seat this rig never attached"
    );
    assert_eq!(rig.bytes(), 0, "and no bytes are charged");
    assert_eq!(rig.inflight(), 0, "with the figure still at nothing");
    assert_eq!(rig.waiting(), 0, "and the queue still empty");
}
