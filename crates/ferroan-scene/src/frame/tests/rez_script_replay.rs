// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q897's (P5.103a) new-script replay: the four `rez_script_cases`
//! `fixtures/xfer/observations.json` recorded from the pin's own
//! `Scene.RezScript` (`Scene.Inventory.cs` 2575-2585) into `RezNewScript`
//! (2667-2742), over `PermissionsModule.CanCreateObjectInventory`
//! (2445-2470), `SceneObjectPartInventory.AddInventoryItem` (1072-1108) and
//! `LLClientView.HandleRezScript` (10652-10686), at the revision Pin10 names.
//!
//! The four cases drive [`Scene::apply_rez_new_script`] through the frame's own
//! `Request::RezNewScript` arm — the post the region's new-script worker makes
//! before it fetches the script's text — and compare the seed it answers, the
//! row the stored scene holds and the part's serial and scripted flag against
//! what the pin left behind. Two of the four store an item and two refuse, and
//! the refusals are of two different kinds: one reaches the gate and is
//! stopped by it, and one names a folder the world does not have and never
//! reaches the gate, which the recording carries as `gate.calls` 0 against the
//! storing cases' 1.
//!
//! Three figures the recording holds are inputs and are read as inputs.
//! `prim_before.inventory_serial` is the serial before the act and `state.serial`
//! the same field after, and the two are compared so a write that stepped the
//! serial twice, or none, would show. The gate's readings are recorded beside
//! them, and they are the region's own `DefaultPermissionsModule` and not a
//! stand-in: the oracle installs one over an ini that sets nothing, so
//! `Initialise` (142-176) leaves `m_bypassPermissions` false at 158 and
//! `m_allowedScriptCreators` at its declared `UserSet.All` at 96, and
//! `AddRegion`'s 300 is the subscription `RezNewScript` reaches at 2680. What the
//! oracle adds is a handler on either side of the module's that decides nothing —
//! one in front counts the entries and reads the scene, one behind is reached
//! only when the façade's loop (`Scene.Permissions.cs` 1088-1097) did not return
//! false — so `gate.calls` and `gate.allowed` are the module's answer and not a
//! second opinion about it, and `gate.perms` and `gate.administrator` are the
//! module's own `GetObjectPermissions` (933-985) and `IsAdministrator`
//! (617-632), which are `protected` and reach an outside reader only through a
//! subclass that answers nothing. An earlier revision of the oracle carried a
//! copy of all three instead; the copy is gone and the figures below are the
//! module's, which agreed with it on every one of the four scenes. Ferroan's own
//! gate is a real check — `can_create_object_inventory`, over
//! `ActionPermissions::can_create_object_inventory` — so the cases below reach
//! the same two verdicts through it rather than through the recorded pair: the
//! stored scene's bypass starts on, so every case turns it off first, and the
//! refusing case owns its part to another agent whose masks the recording gives.
//! The recorded `gate.perms` of 8192 is `PermissionMask.Transfer` alone
//! (`Util.cs` 78-80, `Transfer = 1 << 13`), which carries no Modify, and
//! Ferroan's everyone arm reads the part's zero `everyone_mask` to the same
//! refusal.
//!
//! Two figures the recording cannot carry, and what each leaves open. The item's
//! id is `UUID.Random()` at 2707, unseeded, so the oracle substitutes the nil
//! uuid and reports `item_id_random`; the replay checks the shape instead of the
//! value, a version 4 uuid that is the stored row's own id, the way Q856's file
//! checks the download name it cannot name. And `prim_before` for
//! `rez_script_name_taken` carries the serial 1 and no row, so the item the prim
//! already held is read back from the state's first entry — an after figure used
//! as a before input, which is harmless here because the figure the case turns
//! on is that entry's *name* and the new entry's suffixed one, neither of which
//! depends on the id the oracle substituted.
//!
//! The wire is not here. The 207 bytes OpenMetaverse's `RezScriptPacket`
//! serialised, the agent-and-session test `HandleRezScript` runs at 10659-10660
//! and the fork's own read of `InventoryBlock.ItemID` are the circuit's, and
//! `crates/ferroan-client/src/circuit_tests.rs` compares the decode against the
//! recording. The run is not here either: `CreateScriptInstance`
//! (`SceneObjectPartInventory.cs` 454-564) needs an engine in the scene and the
//! pin's test scene loaded none, so all four cases record `script_engines` 0 and
//! `running_script_count` 0, and the run in which a script put in with
//! `RezScript` speaks is proved on the region's side, where an engine exists.
//!
//! What the recording does carry now is the callback the run reaches before an
//! engine is wanted. `PrepareRezScript` stores the pin's default script asset the
//! way the pin's own `LuaDefaultScriptTests.cs` 85-89 does — whose comment says a
//! test region has none until something stores it — so 533 answers instead of
//! returning false at 542, the trigger at 557-558 fires, 561 counts the script
//! and `default_script_asset` reads true on all four while `active_scripts` reads
//! 1 on the two that store. `start` holds the arguments the trigger passed, and
//! its `engine` is null and that is the pin's figure and not a missing one:
//! `m_defaultScriptEngine` is a `readonly` field with no initializer (`Scene.cs`
//! 432) assigned only at 1077, inside `if (m_config.Configs["Startup"] is not
//! null)` at 970, and `SceneHelpers.SetupScene` builds its scene over a bare
//! `IniConfigSource` (`SceneHelpers.cs` 119) that holds no `Startup` section, so
//! every `TestScene` hands `CreateScriptInstance` a null engine name;
//! `ResolveScriptEngine` answers null with no engine loaded and 556's `?? engine`
//! leaves it there. A production region reads `YEngine` from 1077 and this
//! recording does not, which is why the start's own test below compares against
//! the arrival this crate builds and not against an engine name.
//!
//! Two cases at the foot of the file are not fixture expectations and each says
//! so at its own head, because the recording's four all carry a nil item id and
//! a present presence: the fork's other arm and the gate's missing-presence
//! refusal are reached by changing the one figure the recording holds fixed.

use super::*;

use crate::rez_script::{DEFAULT_SCRIPT_ASSET, RezScriptJob};

/// The revision the recording was made at, and the only one
/// [REFERENCES.md](../../../../../REFERENCES.md) names for this row.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The prim's local id in the recording, which is the trigger's first argument at
/// 557. `Scene` seeds `m_lastAllocatedLocalId` from `Random.Shared` (`Scene.cs`
/// 870) and `AllocateLocalId` (`SceneBase.cs` 290-292) counts up from it, so the
/// oracle puts the field back at its own declared default (`SceneBase.cs` 104,
/// the oracle's `TiLocalIdBase` 720000) before a case stores its prim and the prim
/// is the first id counted.
const PRIM_LOCAL_ID: u32 = 720_001;

/// `Constants.DefaultScriptText`'s length in characters (`Constants.cs` 74, whose
/// escapes decode to 77) and the length of `Constants.DefaultScriptData` (75),
/// which 533 fetches and 553 turns back into the string the trigger carries.
const DEFAULT_SCRIPT_LEN: i32 = 77;

/// `PrimFlags.Scripted` (`SceneObjectPart.cs` 47-65's flags word): the bit
/// `CreateScriptInstance` sets at `SceneObjectPartInventory.cs` 492 and
/// `StoredScene::add_script_item` sets for an `InvType` of LSL, which is the
/// pin's own test at 1088-1092 for the part's script map.
const PRIM_SCRIPTED: u32 = 0x40;

/// `PermissionMask.Move` (`Util.cs` 82, `Move = 1 << 19`): the bit 942's
/// `denyOnLocked` test reads. Its presence in `gate.root_owner_mask` is what says
/// the prim is unlocked, so 953-954's strip left `lockmask` at `AllEffective`
/// (`Util.cs` 89, `0x9e000` = 647168) and 984's figure is `EffectiveEveryOnePerms`
/// itself rather than that word with two bits taken out of it.
const PERM_MOVE: u32 = 1 << 19;

/// A cull setting with the viewer cache off, as Q856's replay uses: the cases
/// below read the scene's own state and not a terse update.
fn interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

// The fixture types. Only the fields these runs read are declared; the rig's
// `tool`, `sources`, `agent`, `session`, `pattern`, `cases`, `inventory_cases`,
// each case's `why` and `step.wire` describe the oracle's own world, its
// reasoning beside the numbers and the inbound datagram, and `serde_json` skips
// what a struct does not declare. `gate` is declared with the two fields all four
// cases carry and the eleven the three deciding cases carry beside them, and every
// one of the thirteen is asserted somewhere below: a field nothing reads is a
// `dead_code` warning, and `cargo xtask check` runs clippy with `-D warnings`.
// The case that stops before the gate carries the two counters alone, so it reads
// as the absence it is. `start` is declared the same way and for the same reason —
// its `calls` is the witness on the two cases that store nothing, and the seven
// arguments beside it are the callback the two that store do fire.

#[derive(serde::Deserialize)]
struct Fixture {
    revision: String,
    rez_script_cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    prim_before: Prim,
    state: State,
    gate: Gate,
    start: Start,
    steps: Vec<Step>,
}

#[derive(serde::Deserialize)]
struct Prim {
    uuid: String,
    name: String,
    owner_id: String,
    base_mask: u32,
    owner_mask: u32,
    group_mask: u32,
    everyone_mask: u32,
    next_owner_mask: u32,
    group_id: String,
    scripted_flag: bool,
    inventory_serial: u32,
}

#[derive(serde::Deserialize)]
struct State {
    serial: u32,
    item_count: usize,
    scripted_flag: bool,
    item_ids_distinct: bool,
    /// Whether the asset service held `Constants.DefaultScriptID` when the act
    /// ran, which `PrepareRezScript` now fills the way the pin's own
    /// `LuaDefaultScriptTests.cs` 85-89 does. True on all four, including the two
    /// that store nothing: the store happens before the act, so it is a figure
    /// about the scene and not about the outcome.
    default_script_asset: bool,
    /// `SceneObjectGroup.ActiveScriptCount`, which `CreateScriptInstance` raises
    /// at 561 only after the trigger at 557-558 returned. One on the two cases
    /// that stored, zero on the two that did not, and zero on all four before the
    /// asset was stored — which is what makes the pair a witness of the fetch at
    /// 533 rather than of the count itself.
    active_scripts: u32,
    items: Vec<Item>,
}

#[derive(serde::Deserialize)]
struct Item {
    item_id: String,
    asset_id: String,
    name: String,
    description: String,
    /// The `type` line's source, `TaskInventoryItem.Type` — the asset type, not
    /// the inventory type, and the two are separate columns here.
    #[serde(rename = "type")]
    asset_type: i32,
    inv_type: i32,
    flags: u32,
    base_permissions: u32,
    current_permissions: u32,
    group_permissions: u32,
    everyone_permissions: u32,
    next_permissions: u32,
    creator_id: String,
    last_owner_id: String,
    group_id: String,
    owner_id: String,
    creation_date: u32,
    item_id_random: bool,
    parent_id: String,
    parent_part_id: String,
}

#[derive(serde::Deserialize)]
struct Gate {
    /// How many times the façade was entered. Zero is the witness for the case
    /// whose part resolves to nothing: 2670-2678 answers before 2680.
    calls: u32,
    /// The module's own answer, read by the handler the façade reaches only when
    /// every handler ahead of it — the module's among them — answered true.
    allowed: bool,
    /// 2463's type test: the clause opens on LSL and on nothing else, and this is
    /// the figure it is handed.
    inv_type: Option<i32>,
    /// 2455's lookup argument, which is the part the case stored.
    object_id: Option<String>,
    /// 2455's answer: the group the lookup resolved to, whose uuid is the stored
    /// prim's own because the prim is that group's root part.
    group: Option<String>,
    /// 2450's lookup argument, the asker.
    user_id: Option<String>,
    /// 2450-2453's question, answered by the scene and not by the handler that
    /// asks it.
    presence: Option<bool>,
    /// 2455's answer's owner, whom 958 compares with `user_id`.
    group_owner_id: Option<String>,
    /// 942's `denyOnLocked` input: the root part's own owner mask.
    root_owner_mask: Option<u32>,
    /// 956's first conjunct, and 959's answer for an owner.
    effective_owner_perms: Option<u32>,
    /// 984's second operand, and the arm a non-owner falls to.
    effective_everyone_perms: Option<u32>,
    /// 2459's answer and 2460's test: the figure the module's
    /// `GetObjectPermissions` (933-985) returned.
    perms: Option<u32>,
    /// 944's predicate, the arm ahead of 958.
    administrator: Option<bool>,
}

/// The `EventManager.OnRezScript` callback `CreateScriptInstance` raises at
/// 557-558, recorded by a handler the oracle subscribes beside the pin's own
/// subscribers. The delegate is `EventManager.cs` 304's seven arguments; the
/// trigger's eighth is the task item, which carries no figure the case does not
/// already state.
#[derive(serde::Deserialize)]
struct Start {
    /// How many times the callback fired. Zero on the two cases that store
    /// nothing: neither reaches 557, one at 2686 and the other at 2672-2678.
    calls: u32,
    /// `m_part.LocalId`, the figure the trigger passes first (557).
    local_id: Option<u32>,
    /// `startParam`, which `RezNewScript` hands 2732 as the literal 0.
    start_param: Option<i32>,
    /// `postOnRez`, which 2732 hands false — the one boolean that tells this
    /// door's start apart from an agent-inventory rez's, at
    /// `InventoryAccessModule.cs` 1114.
    post_on_rez: Option<bool>,
    /// `stateSource`, which 2732 hands 1: `StateSource.NewRez`
    /// (`IScriptInstance.cs` 41).
    state_source: Option<i32>,
    /// `engine`, the name the trigger passes. Null on every case, for the reason
    /// the module doc gives: `Scene.DefaultScriptEngine` is null on a scene built
    /// over an ini with no `Startup` section.
    engine: Option<String>,
    /// `script.Length` in characters, which is `Constants.DefaultScriptText`'s
    /// own 77 (`Constants.cs` 74) and the length of the asset 533 fetched.
    script_len: Option<i32>,
    /// Whether the text the trigger passed is `Constants.DefaultScriptText`, the
    /// pair of 77 and true that says the fetch at 533 returned the default asset
    /// and not something else of the same length.
    script_is_default: Option<bool>,
}

#[derive(serde::Deserialize)]
struct Step {
    folder: String,
    name: String,
    owner: String,
    creator: String,
    item_id: String,
    group_id: String,
    base_mask: u32,
    owner_mask: u32,
    group_mask: u32,
    everyone_mask: u32,
    next_owner_mask: u32,
    inv_type: i32,
    asset_type: i32,
    flags: u32,
    creation_date: u32,
    part_returned: bool,
    entity_props_before: u32,
    entity_props_after: u32,
}

/// The recording, and the pin it was made at.
fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../fixtures/xfer/observations.json"
    ))
    .expect("the xfer recording parses");
    assert_eq!(
        fixture.revision, PIN10,
        "the recording is at the pin this row's references name"
    );
    fixture
}

/// One recorded case by name, and the assertion that it is one of the four.
fn rez_script_case<'a>(fixture: &'a Fixture, name: &str) -> &'a Case {
    fixture
        .rez_script_cases
        .iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the recording holds a case named {name}"))
}

fn uuid(text: &str) -> Uuid {
    text.parse()
        .unwrap_or_else(|err| panic!("the recorded uuid {text} parses: {err}"))
}

/// The step's eighteen words as the job the circuit posts. `description` is the
/// one field the step does not name: the packet's `Description` is an empty
/// variable-length string on all four, so the job carries the empty string the
/// wire carries and not a figure the recording would have to invent.
fn job_of(step: &Step, agent: Uuid) -> RezScriptJob {
    RezScriptJob {
        agent,
        item_id: uuid(&step.item_id),
        part: uuid(&step.folder),
        name: step.name.clone(),
        description: String::new(),
        inv_type: step.inv_type,
        asset_type: step.asset_type,
        owner: uuid(&step.owner),
        creator: uuid(&step.creator),
        group: uuid(&step.group_id),
        base_permissions: step.base_mask,
        current_permissions: step.owner_mask,
        everyone_permissions: step.everyone_mask,
        next_permissions: step.next_owner_mask,
        flags: step.flags,
        creation_date: step.creation_date,
    }
}

/// The recorded prim as a stored group: its uuid, name, owner, group, five masks
/// and serial, and — for the one case that starts with an item — that item read
/// back from the state's first entry, for the reason the module doc gives.
fn recorded_group(case: &Case, held: bool) -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = uuid(&case.prim_before.uuid);
    root.name = case.prim_before.name.clone();
    root.owner_id = uuid(&case.prim_before.owner_id);
    root.group_id = uuid(&case.prim_before.group_id);
    root.base_mask = case.prim_before.base_mask;
    root.owner_mask = case.prim_before.owner_mask;
    root.group_mask = case.prim_before.group_mask;
    root.everyone_mask = case.prim_before.everyone_mask;
    root.next_owner_mask = case.prim_before.next_owner_mask;
    root.inventory_serial = Some(case.prim_before.inventory_serial);
    // The scripted flag the prim carried before the act, so the assertion below
    // reads a change and not an absence: all four cases start clear.
    if case.prim_before.scripted_flag {
        root.flags |= PRIM_SCRIPTED;
    }
    if held {
        root.items = vec![recorded_item(&case.state.items[0])];
    }
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root],
    }
}

fn recorded_item(item: &Item) -> crate::InventoryItem {
    let mut out = crate::xml::blank_item(0);
    out.item_id = uuid(&item.item_id);
    out.asset_id = uuid(&item.asset_id);
    out.name = item.name.clone();
    out.description = item.description.clone();
    out.asset_type = item.asset_type;
    out.inv_type = item.inv_type;
    out.flags = item.flags;
    out.base_permissions = item.base_permissions;
    out.current_permissions = item.current_permissions;
    out.group_permissions = item.group_permissions;
    out.everyone_permissions = item.everyone_permissions;
    out.next_permissions = item.next_permissions;
    out.creator_id = item.creator_id.clone();
    out.last_owner_id = uuid(&item.last_owner_id);
    out.group_id = uuid(&item.group_id);
    out.owner_id = uuid(&item.owner_id);
    out.creation_date = item.creation_date;
    out
}

/// Seat the agent's presence, the half [`open_stored_viewer`] does not write.
/// A seated viewer is not a presence: that helper posts `Request::Attach`, which
/// writes [`Scene::viewers`] and not [`Scene::presences`], and
/// `CanCreateObjectInventory` reads the presence at 2450 and answers false with
/// nothing there. Q856's file holds the same seat beside its own door cases; it
/// is private to that module, and promoting another row's test helper to
/// `pub(super)` would churn that row's file for this one call site, so the seat
/// is local and the two are read as the same arrangement.
fn seat_agent(scene: &mut Scene, agent: Uuid) {
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
}

/// A second agent on the same scene: open as a viewer, seated, and named by no
/// packet. The pin's 2584 writes the connection the packet arrived on and nothing
/// else — `RezNewScript` carries no `ScheduleGroupForFullUpdate` — so this viewer's
/// property queue is the witness that the reply is addressed and not broadcast.
/// Its uuid is drawn from the same `0x897a…` run as the fork test's item id and is
/// distinct from every uuid the recording carries.
const BYSTANDER: u128 = 0x897a_0000_0000_0000_0000_0000_0000_0003;

/// The two viewer feeds one act is read from.
struct Feeds {
    /// The agent the packet names, and the only connection 2584 writes.
    requester: Arc<ViewerFeed>,
    /// The agent the packet does not name.
    bystander: Arc<ViewerFeed>,
}

/// One viewer's waiting property requests, drained the way
/// `ProcessEntityPropertyRequests` (`LLClientView.cs` 6222-6395) drains them: the
/// `ObjectProperties` blocks and the `ObjectPropertiesFamily` payloads the queue
/// holds. The pair of counts is the reply type, because `enqueue_object` and
/// `enqueue_family` choose between those two lists
/// (`object_properties.rs` 1121-1153, the flags at 84-86), and a queue with nothing
/// in it answers `(0, 0)` — which is what the two cases whose part came back null
/// record.
fn props_of(feed: &ViewerFeed) -> (usize, usize) {
    let drain = feed.drain_properties(i32::MAX);
    (drain.objects.len(), drain.families.len())
}

/// The act, on a hand-built scene: the recorded prim admitted with its recorded
/// masks and serial, a viewer seated and a presence seated beside it, a bystander
/// viewer open beside them, the stored scene's bypass turned off so the gate
/// decides, and [`Request::RezNewScript`] posted the way the region's worker posts
/// it. What comes back is the answer's seed, the part the store holds and the two
/// feeds.
fn door(case: &Case, held: bool) -> (Scene, u32, crate::rez_script::RezScriptAnswer, Feeds) {
    door_with(case, held, false, false)
}

/// [`door`] with the agent's presence left out, for the case at the foot of the
/// file that reads the pin's 2450-2453 refusal, and with the region's
/// `allowed_script_creators` key read as `Administrators`, for the case beside it
/// that reads 2463-2467 through the act.
fn door_with(
    case: &Case,
    held: bool,
    no_presence: bool,
    creators_admins_only: bool,
) -> (Scene, u32, crate::rez_script::RezScriptAnswer, Feeds) {
    let step = &case.steps[0];
    let agent = uuid(&step.owner);
    let bystander = Uuid::from_u128(BYSTANDER);
    assert_ne!(
        bystander, agent,
        "the bystander is a second agent and not the one the packet names"
    );
    let mut scene = object_scene(vec![recorded_group(case, held)], interest());
    scene.objects.set_bypass_permissions(false);
    scene
        .objects
        .set_script_creators_admins_only(creators_admins_only);
    let local_id = scene
        .objects
        .root_of_uuid(uuid(&case.prim_before.uuid))
        .expect("the recorded prim is admitted");
    let feed = open_stored_viewer(&mut scene, agent);
    let other = open_stored_viewer(&mut scene, bystander);
    seat_agent(&mut scene, bystander);
    if !no_presence {
        seat_agent(&mut scene, agent);
    }

    let job = job_of(step, agent);
    let (reply, seed) = pending();
    assert!(
        answer(
            Request::RezNewScript {
                agent,
                job: Box::new(job),
                reply,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the frame carries the arm the region's worker posts to"
    );
    (
        scene,
        local_id,
        seed.blocking_wait().expect("the frame answers"),
        Feeds {
            requester: feed,
            bystander: other,
        },
    )
}

/// The part the store holds after the act: its rows, its serial and whether the
/// scripted flag is set.
fn after(scene: &Scene, local_id: u32) -> (Vec<crate::InventoryItem>, u32, bool) {
    let (part, _) = scene.objects.parts_of(local_id).expect("the prim reads");
    (
        part.items.clone(),
        part.inventory_serial.unwrap_or(0),
        part.flags & PRIM_SCRIPTED != 0,
    )
}

/// A version 4 uuid, the shape `UUID.Random()` at 2707 draws and
/// `item_id_random` says the pin's was.
fn assert_random_item_id(item_id: Uuid, what: &str) {
    assert_eq!(
        item_id.get_version_num(),
        4,
        "{what}: the item's id is a random one, as the pin's was"
    );
}

/// The allowed case: the agent owns the prim, the gate answers, and the row the
/// pin stored is the row the region stores, field for field — including the two
/// of the three fields `AddInventoryItem` overwrites, which the recording
/// witnesses by reading the prim's own words and not the packet's.
#[test]
fn the_new_script_lands_the_row_the_recording_carries() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_new_lsl");
    let step = &case.steps[0];

    let (scene, local_id, answer, _feeds) = door(case, false);
    let (items, serial, scripted) = after(&scene, local_id);

    assert!(
        case.gate.allowed,
        "the recording: the region's own module let the call through"
    );
    assert_eq!(case.gate.calls, 1, "the recording: the gate was asked once");
    assert_eq!(
        case.gate.inv_type,
        Some(crate::INV_TYPE_LSL),
        "the recording: 2463's type test is handed the LSL figure, so the clause \
         at 2465 is the one that could have refused and did not"
    );
    assert_eq!(
        case.gate.object_id.as_deref(),
        Some(case.prim_before.uuid.as_str()),
        "the recording: 2455's lookup names the part the case stored"
    );
    assert_eq!(
        case.gate.group.as_deref(),
        Some(case.prim_before.uuid.as_str()),
        "the recording: 2455 resolved that part to its own group, so the masks \
         below are the stored prim's and not a neighbour's"
    );
    assert_eq!(
        case.gate.user_id.as_deref(),
        Some(case.prim_before.owner_id.as_str()),
        "the recording: 2450's asker is the prim's owner"
    );
    assert_eq!(
        case.gate.presence,
        Some(true),
        "the recording: the presence 2450 looks for is there"
    );
    assert_eq!(
        case.gate.perms, case.gate.effective_owner_perms,
        "the recording: the asker owns the prim, so 958's arm answered and the \
         figure is the owner's effective mask and not the 8192 the refusing case \
         carries"
    );
    let seed = answer.seed.expect("an allowed act answers a seed");
    assert_random_item_id(seed.item_id, "the allowed case");
    assert_eq!(
        seed.part_id,
        uuid(&step.folder),
        "the seed names the part the add landed the row on"
    );
    assert_eq!(
        seed.asset_id, DEFAULT_SCRIPT_ASSET,
        "2692 into GetDefaultScriptAsset (211-231): the packet's flags carry no \
         Lua subtype, so the row carries Constants.DefaultScriptID"
    );

    assert_eq!(
        items.len(),
        case.state.item_count,
        "the recording: one row landed on an empty prim"
    );
    assert_eq!(serial, case.state.serial, "1093 stepped the serial once");
    assert_eq!(
        serial,
        case.prim_before.inventory_serial + 1,
        "the serial the recording read before and after differ by the one step"
    );
    assert_eq!(
        scripted, case.state.scripted_flag,
        "492 and 1088-1092: an LSL item sets the prim's scripted flag"
    );

    let row = &items[0];
    let want = &case.state.items[0];
    assert_eq!(row.item_id, seed.item_id, "the seed names the stored row");
    assert_eq!(row.asset_id, uuid(&want.asset_id));
    assert_eq!(row.name, want.name, "the name the packet asked for, free");
    assert_eq!(row.description, want.description);
    assert_eq!(row.asset_type, want.asset_type);
    assert_eq!(row.inv_type, want.inv_type);
    assert_eq!(row.flags, want.flags);
    assert_eq!(row.base_permissions, want.base_permissions);
    assert_eq!(
        row.current_permissions, want.current_permissions,
        "HandleRezScript (10669) reads the packet's OwnerMask onto \
         CurrentPermissions, and 2717 carries it; the row reads 512 and not the \
         256 the packet's BaseMask gave"
    );
    assert_eq!(row.everyone_permissions, want.everyone_permissions);
    assert_eq!(row.next_permissions, want.next_permissions);
    assert_eq!(row.creator_id, want.creator_id);
    assert_eq!(row.last_owner_id, uuid(&want.last_owner_id));
    assert_eq!(row.owner_id, uuid(&want.owner_id));
    assert_eq!(row.creation_date, want.creation_date);
    assert_eq!(row.parent_id, uuid(&want.parent_id));
    assert_eq!(row.parent_part_id, uuid(&want.parent_part_id));
    assert_eq!(
        row.parent_id, seed.part_id,
        "1078-1079 overwrite both parents with the addressed part's own uuid"
    );

    // The two overwrites, each against the figure the packet carried.
    assert_eq!(
        row.group_permissions, 0,
        "2721-2722: the line that would have carried the packet's group mask is \
         commented out and GroupPermissions is written as zero"
    );
    assert_ne!(
        step.group_mask, 0,
        "the recording: the packet did carry a group mask, so the zero above is \
         the write's and not the packet's"
    );
    assert_eq!(
        row.group_id,
        uuid(&want.group_id),
        "1081 overwrites GroupID with the part's own"
    );
    assert_ne!(
        row.group_id,
        uuid(&step.group_id),
        "the part's nil group and not the packet's, which is what 1081 reads"
    );
}

/// The start callback the pin's own scene raised, read on all four cases and
/// compared against the arrival this crate posts for the same door.
///
/// `RezNewScript` hands `CreateScriptInstance` the four literals `0, false,
/// DefaultScriptEngine, 1` at 2732, and 557-558 passes three of them on to
/// `EventManager.OnRezScript` (`EventManager.cs` 304's delegate, whose eighth
/// argument is the task item and carries no figure a case does not already state).
/// The recording says the callback fired once on the two cases that stored a row,
/// with start parameter 0, `postOnRez` false and state source 1, and never fired
/// on the two that returned null at 2672-2678 and 2686 — so `start.calls` is the
/// witness on those two and the seven arguments are the witness on the other two.
/// The text it carried is `Constants.DefaultScriptText`'s, at 77 characters
/// (`Constants.cs` 74), which is what says the fetch at 533 returned the default
/// asset the oracle stored and not an empty string of the same shape.
///
/// The comparison against [`NEW_SCRIPT_ARRIVAL`] is the half that fails a
/// mutation. Reversing `post_on_rez` at `region_start.rs` 263 — which the review
/// did in its own checkout, and both new-script region tests still passed, because
/// the region's test asset then implemented only `state_entry` and a source with
/// no `on_rez` handler says the same words either way — leaves the region's side
/// silent and this side loud: the arrival this crate posts no longer matches the
/// callback the pin's scene posted. The sibling agent-inventory rez's arrival is
/// the contrast that makes the figure worth holding, since it differs from this
/// one on `post_on_rez` and on nothing else (`InventoryAccessModule.cs` 1114
/// passes the same parameter 0).
#[test]
fn the_recorded_start_callback_is_the_one_this_crate_posts() {
    let fixture = fixture();
    let mut storing = 0usize;

    for case in &fixture.rez_script_cases {
        let name = case.name.as_str();
        assert!(
            case.state.default_script_asset,
            "{name}: the oracle stored the default asset before the act, as the \
             pin's own LuaDefaultScriptTests 85-89 does, so 533 answers and not \
             the null at 534"
        );

        if case.start.calls == 0 {
            assert_eq!(
                case.state.active_scripts, 0,
                "{name}: the callback never fired, so 561 never counted one"
            );
            assert_eq!(
                case.state.item_count, 0,
                "{name}: nothing was stored, which is why 533 was never reached"
            );
            continue;
        }

        storing += 1;
        assert_eq!(
            case.state.active_scripts, 1,
            "{name}: 561 raised the group's active-script count once the trigger \
             at 557-558 returned"
        );
        assert_eq!(
            case.start.local_id,
            Some(PRIM_LOCAL_ID),
            "{name}: the trigger named the prim it started, and the oracle fixes \
             that figure through SceneBase.cs 104's own default rather than the \
             Random.Shared seed Scene.cs 870 puts in"
        );
        assert_eq!(
            case.start.start_param,
            Some(0),
            "{name}: 2732 passes the literal 0 as the start parameter"
        );
        assert_eq!(
            case.start.post_on_rez,
            Some(false),
            "{name}: 2732 passes PostOnRez false, so this door's start does not \
             post an on_rez the way an agent-inventory rez's does"
        );
        assert_eq!(
            case.start.state_source,
            Some(1),
            "{name}: 2732 passes 1, StateSource.NewRez (IScriptInstance.cs 41)"
        );
        assert_eq!(
            case.start.script_len,
            Some(DEFAULT_SCRIPT_LEN),
            "{name}: the text the trigger carried is Constants.DefaultScriptText, \
             which is 77 characters (Constants.cs 74)"
        );
        assert_eq!(
            case.start.script_is_default,
            Some(true),
            "{name}: and it is that string and not another of the same length"
        );
        assert_eq!(
            case.start.engine, None,
            "{name}: Scene.DefaultScriptEngine is null on a scene built over an \
             ini with no Startup section (Scene.cs 432, 970, 1077 over \
             SceneHelpers.cs 119), so 556 leaves the trigger's engine null; a \
             production region reads YEngine from 1077 and this recording does not"
        );
    }

    assert_eq!(
        storing, 2,
        "the recording's four cases split two and two on the callback, and a \
         split that moves is a change in what the gate or the folder resolved"
    );

    let allowed = rez_script_case(&fixture, "rez_script_new_lsl");
    let (recorded_post, recorded_param) =
        match (allowed.start.post_on_rez, allowed.start.start_param) {
            (Some(post), Some(param)) => (post, param),
            _ => panic!("the allowed case fired the callback and recorded both figures"),
        };
    let posted = crate::region_start::NEW_SCRIPT_ARRIVAL;
    assert_eq!(
        posted.post_on_rez, recorded_post,
        "the arrival this crate posts carries the PostOnRez the pin's scene \
         recorded, so reversing region_start.rs 263 fails here and not only in \
         the region's own suite"
    );
    assert_eq!(
        posted.start_parameter, recorded_param,
        "and the parameter it carries is the one 2732 passed"
    );
    assert_eq!(
        posted.change, 0,
        "no arrival change: ArrivalChange has no NewRez arm and answers its \
         default 0 (PhloxExecutionScheduler.cs 619-638)"
    );

    let inventory_rez = crate::region_start::rez_arrival(posted.start_parameter);
    assert_ne!(
        inventory_rez.post_on_rez, posted.post_on_rez,
        "the agent-inventory rez's arrival differs on the post and on nothing \
         else, which is the whole of what tells the two doors apart"
    );
    assert_eq!(
        (inventory_rez.change, inventory_rez.start_parameter),
        (posted.change, posted.start_parameter),
        "same state source, same parameter, same absence of a changed"
    );
}

/// The recording's properties figure, read on all four cases. 2584's
/// `partWhereRezzed?.SendPropertiesToClient(remoteClient)` runs on every path that
/// resolved a part and on none that returned null, and it writes the connection the
/// packet arrived on and nobody else's (`SceneObjectPart.cs` 2094 into
/// `LLClientView.cs` 6204, which enqueues on that client's `m_entityProps`). The
/// two cases that stored a row record `entity_props_before` 0 and
/// `entity_props_after` 1 — one waiting request for the addressed part — and the
/// two that returned null record 0 and 0. The reply is the `ObjectProperties` kind
/// and not the family one, and the bystander's queue stays empty on every case,
/// which is what tells an addressed send from a broadcast.
#[test]
fn the_properties_reply_reaches_the_requester_alone() {
    let fixture = fixture();
    for name in [
        "rez_script_new_lsl",
        "rez_script_name_taken",
        "rez_script_no_modify",
        "rez_script_unknown_object",
    ] {
        let case = rez_script_case(&fixture, name);
        let held = name == "rez_script_name_taken";
        let (_scene, _local_id, _answer, feeds) = door(case, held);
        let step = &case.steps[0];

        assert_eq!(
            step.entity_props_before, 0,
            "{name}: the recording reads the requesting client's queue empty before \
             the act, so the figure after it is the act's own and not a leftover"
        );
        let want = step
            .entity_props_after
            .saturating_sub(step.entity_props_before) as usize;
        let (objects, families) = props_of(&feeds.requester);
        assert_eq!(
            (objects, families),
            (want, 0),
            "{name}: 2584 leaves the requesting client's property queue holding {want} \
             waiting request(s) of the ObjectProperties kind and none of the family \
             kind; the drain read {objects} and {families}"
        );

        let (bystander_objects, bystander_families) = props_of(&feeds.bystander);
        assert_eq!(
            (bystander_objects, bystander_families),
            (0, 0),
            "{name}: the agent the packet does not name is offered nothing, which is \
             the difference between 2584's addressed send and an edit broadcast"
        );
    }
}

/// The recorded prim admitted on a scene that holds `parcels`, with the part
/// standing at `position` and belonging to `part_group`.
///
/// [`door`] applies the act, and the parcel rule is read against the scene's own
/// map where the frame handles the start — Q897's review FIX 1 moved the read out
/// of the region's worker and into the handler — so this fixture needs the store
/// and no packet. `recorded_group` leaves the loader's own default position and the
/// recording's nil group, and both are figures this read turns on, so both are
/// set here and nowhere else.
fn parcelled(
    case: &Case,
    parcels: Option<crate::parcels::ParcelMap>,
    position: [f32; 3],
    part_group: Uuid,
) -> Scene {
    let mut admitted = recorded_group(case, false);
    admitted.parts[0].group_position = position;
    admitted.parts[0].group_id = part_group;
    let mut scene = object_scene(vec![admitted], interest());
    scene.objects.set_bypass_permissions(false);
    scene.parcels = parcels.map(Arc::new);
    scene
}

/// `PhloxEngine.ScriptMayRunHere`'s arms against a live parcel map (Q897,
/// P5.103a). The frame's start handler reads this where it handles the start,
/// after it re-reads the item and before it drives the session — Q897's review
/// FIX 1 — and the pin's scheduler reads it of every start
/// (`PhloxExecutionScheduler.cs` 594) and of every owner change (404), answering
/// a pause and never a refusal (2758-2771, 2778-2800). This test calls the rule
/// directly and so holds its arms and not the door that reads them; the door is
/// held by `a_new_script_on_restricted_land_lands_paused_and_never_spoken` in
/// ferroan-region's binary, which is the test a constant in place of the frame's
/// read reddens.
///
/// Every figure below is the engine's own, at `PhloxEngine.cs` 1487-1526, and
/// the two parcel bits are `ParcelFlags`' real values — 2 and 33554432
/// (`parcels/edit.rs` 79, 113) — which is the pair the `llScriptDanger` literals
/// at `frame.rs` 1262-1277 get wrong (TB349). Case 5 is the witness that this
/// door does not repeat that mistake: the same stranger's land answers true with
/// bit 2 and false with bit 8, so a door reading the `llScriptDanger` pair would
/// answer the two the other way round.
///
/// The engine's third arm is not here and cannot be: `ScriptHoldsControls`
/// (1522-1526, 1531-1536) lets a script holding an avatar's taken controls run on
/// restricted land, and Ferroan records no script holding controls, so the
/// omission is `docs/found/Q897.md`'s and not this test's.
#[test]
fn the_parcel_under_the_group_decides_the_start() {
    use crate::parcels::edit::flags;
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_new_lsl");
    let owner = uuid(&case.prim_before.owner_id);
    let part = uuid(&case.prim_before.uuid);
    let stranger = Uuid::from_u128(BYSTANDER);
    let parcel_group = Uuid::from_u128(BYSTANDER - 1);
    let other_group = Uuid::from_u128(BYSTANDER - 2);
    // x = 10 m, inside the 256 m region every fixture below covers.
    let here = [10.0, 10.0, 25.0];

    // 1. No land module. The engine's null `ILandChannel` answers true and its
    //    own doc says a region with no land module has no parcel rules (1516).
    let scene = parcelled(case, None, here, Uuid::nil());
    assert!(
        scene.script_may_run_here(part),
        "a region with no parcel map has no parcel rule, as 1516-1517 answers"
    );

    // 2. The part's owner owns the land (1489), whatever the bits say.
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(owner, 0)),
        here,
        Uuid::nil(),
    );
    assert!(
        scene.script_may_run_here(part),
        "the owner's own land allows it, as 1489 answers"
    );

    // 3. A stranger's land with no script bits: the review's case, a visitor who
    //    owns a prim on another resident's no-scripts parcel (1487-1494).
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(stranger, 0)),
        here,
        Uuid::nil(),
    );
    assert!(
        !scene.script_may_run_here(part),
        "the stranger's no-scripts parcel does not allow it, and the item lands \
         paused rather than refused"
    );

    // 4. `AllowOtherScripts` at its real value, 2 (1490).
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(
            stranger,
            flags::ALLOW_OTHER_SCRIPTS,
        )),
        here,
        Uuid::nil(),
    );
    assert!(
        scene.script_may_run_here(part),
        "the parcel allows other scripts, as 1490 answers"
    );

    // 5. The `llScriptDanger` literal for the same bit, 8, is not it.
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(stranger, 8)),
        here,
        Uuid::nil(),
    );
    assert!(
        !scene.script_may_run_here(part),
        "bit 8 is not AllowOtherScripts, and a door reading the llScriptDanger pair \
         would have answered this one true"
    );

    // 6. `AllowGroupScripts` alone, with the parcel's group nil, is not enough:
    //    the engine's own guard, "as core's CanRunScript does (Halcyon compared
    //    zero with zero)" (1492-1493).
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(
            stranger,
            flags::ALLOW_GROUP_SCRIPTS,
        )),
        here,
        Uuid::nil(),
    );
    assert!(
        !scene.script_may_run_here(part),
        "a nil parcel group holds no group, as 1493's IsNotZero answers"
    );

    // 7. The group arm, all three of its terms: the bit at 33554432, a non-nil
    //    parcel group and the part's own group equal to it (1492-1493).
    let mut map = crate::parcels::ParcelMap::test_cover(stranger, flags::ALLOW_GROUP_SCRIPTS);
    map.set_group(parcel_group);
    let scene = parcelled(case, Some(map), here, parcel_group);
    assert!(
        scene.script_may_run_here(part),
        "the parcel is the part's group's, as 1492-1493 answer"
    );

    // 8. The same land under a part of another group refuses, which is the term
    //    a door that read the bit alone would drop.
    let mut map = crate::parcels::ParcelMap::test_cover(stranger, flags::ALLOW_GROUP_SCRIPTS);
    map.set_group(parcel_group);
    let scene = parcelled(case, Some(map), here, other_group);
    assert!(
        !scene.script_may_run_here(part),
        "the part's group is not the parcel's group, so the bit answers nothing"
    );

    // 9. A point the map refuses is the pin's null `LandData` and answers
    //    **false** (1487-1488). That is the opposite of `llScriptDanger`'s
    //    null-parcel 0 and not a contradiction: the engine refuses to run the
    //    script while the LSL function reports no danger for it. `test_west_only`
    //    leaves the east half unmarked, so x = 200 m is a gap.
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_west_only(stranger)),
        [200.0, 10.0, 25.0],
        Uuid::nil(),
    );
    assert!(
        !scene.script_may_run_here(part),
        "no parcel under the group is not allowed, as 1487-1488 answer"
    );

    // 10. The lookup is the clipped one, `GetLandObjectClippedXY` (1519), and not
    //     the truncating `GetLandObject` `llScriptDanger` reads
    //     (`scene_region_identity.rs` 143). A part past the region's east edge is
    //     the arm the clipped form exists for: the truncating lookup refuses it
    //     and this one clamps it into the region, onto land the part's owner owns.
    let scene = parcelled(
        case,
        Some(crate::parcels::ParcelMap::test_cover(owner, 0)),
        [300.0, 10.0, 25.0],
        Uuid::nil(),
    );
    assert!(
        scene.script_may_run_here(part),
        "the clipped lookup clamps the point into the region instead of refusing it"
    );

    // 11. The round of the same lookup, against the truncation it replaces. Two
    //     bands meet at x = 128 and carry different owners, so a part at
    //     x = 127.6 reads the stranger's west band when the metre is truncated
    //     and the owner's east band when it is rounded — and only the rounded
    //     reading is the pin's, `GetLandObjectClippedXY` rounding and clamping
    //     where `GetLandObject` truncates and refuses.
    let bands = vec![
        crate::parcels::ParcelMediaBand {
            min_x: 0,
            max_x: 128,
            owner: stranger,
            flags: 0,
            ..Default::default()
        },
        crate::parcels::ParcelMediaBand {
            min_x: 128,
            max_x: 256,
            owner,
            flags: 0,
            ..Default::default()
        },
    ];
    let map = crate::parcels::test_parcel_media_bands(&bands);
    assert_eq!(
        (
            map.at_metres(127.6, 10.0).map(|parcel| parcel.local_id),
            map.at_metres_clipped(127.6, 10.0)
                .map(|parcel| parcel.local_id)
        ),
        (Some(1), Some(2)),
        "the fixture's two lookups must land in different bands or this case \
         witnesses nothing"
    );
    let scene = parcelled(case, Some(map), [127.6, 10.0, 25.0], Uuid::nil());
    assert!(
        scene.script_may_run_here(part),
        "x = 127.6 rounds into the owner's band, so the owner arm answers; \
         truncated it would read the stranger's band and refuse"
    );
}

/// The name the prim already holds: `AddInventoryItem` renames through
/// `FindAvailableInventoryName` (1074, 1011-1025) and adds both rows, so the
/// new one lands suffixed and the held one keeps its name and its id.
#[test]
fn a_taken_name_lands_suffixed_and_both_rows_survive() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_name_taken");

    let (scene, local_id, answer, _feeds) = door(case, true);
    let (items, serial, scripted) = after(&scene, local_id);

    assert!(
        case.gate.allowed,
        "the recording: the region's own module let the call through"
    );
    assert_eq!(
        case.gate.perms, case.gate.effective_owner_perms,
        "the recording: the owner arm answered here too, so the rename is the \
         add's and not a second reading of the gate"
    );
    assert_eq!(
        case.prim_before.inventory_serial, 1,
        "the recording: the prim already held one row"
    );
    assert!(
        answer.seed.is_some(),
        "2741 returns the part whatever the add did, and the add landed"
    );

    assert_eq!(items.len(), case.state.item_count, "both rows are held");
    assert_eq!(serial, case.state.serial, "the serial stepped from 1 to 2");
    assert_eq!(scripted, case.state.scripted_flag);

    let held = &items[0];
    let fresh = &items[1];
    assert_eq!(
        held.name, case.state.items[0].name,
        "the held row is untouched"
    );
    assert_eq!(
        held.item_id,
        uuid(&case.state.items[0].item_id),
        "the held row keeps the id it came in with"
    );
    assert!(
        !case.state.items[0].item_id_random,
        "the held row is not random"
    );
    assert_eq!(
        fresh.name, "plain 1",
        "1011-1025: the suffix loop's first free name"
    );
    assert_eq!(fresh.name, format!("{} 1", case.state.items[0].name));
    assert_eq!(
        fresh.item_id,
        answer.seed.as_ref().expect("the seed").item_id,
        "the seed names the suffixed row and not the held one"
    );
    assert_eq!(
        fresh.asset_id,
        uuid(&case.state.items[1].asset_id),
        "the suffixed row carries the default asset"
    );
    assert_ne!(held.item_id, fresh.item_id, "the recording's own witness");
    assert!(
        case.state.item_ids_distinct,
        "the recording: the two ids are distinct, which is the figure that \
         survives the oracle's substitution of the random one"
    );
}

/// The refusing case at the gate: the prim belongs to another agent and no mask
/// the recording gives the requester carries Modify, so 2680's gate answers and
/// 2685 returns null. Nothing is stored, the serial does not step and the scripted
/// flag stays clear.
#[test]
fn a_prim_the_agent_cannot_modify_stores_nothing() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_no_modify");

    let (scene, local_id, answer, _feeds) = door(case, false);
    let (items, serial, scripted) = after(&scene, local_id);

    assert!(
        !case.gate.allowed,
        "the recording: the region's own module refused"
    );
    assert_eq!(case.gate.calls, 1, "the gate was asked, and said no");
    assert_eq!(
        case.gate.perms,
        Some(8192),
        "the recording: the effective mask is PermissionMask.Transfer alone \
         (Util.cs 78), which carries no Modify, and 2460-2461 tests exactly that"
    );
    assert_eq!(
        case.gate.effective_everyone_perms, case.gate.perms,
        "the recording: 984's figure is the everyone mask itself, because \
         `root_owner_mask` carries Move and so the strip at 953-954 left \
         `lockmask` at AllEffective"
    );
    assert_ne!(
        case.gate.root_owner_mask.unwrap_or(0) & PERM_MOVE,
        0,
        "the recording: the prim is unlocked, which is the premise of the figure \
         above and of `denyOnLocked` at 942"
    );
    assert_eq!(
        case.gate.group_owner_id.as_deref(),
        Some(case.prim_before.owner_id.as_str()),
        "the recording: the prim belongs to the stranger, not to the asker"
    );
    assert_ne!(
        case.gate.user_id.as_deref(),
        case.gate.group_owner_id.as_deref(),
        "2459 puts the asker to 958, and the two are different figures"
    );
    assert_eq!(
        case.gate.administrator,
        Some(false),
        "the recording: 944's predicate answered false, so the arm ahead of 958 \
         is not the one that refused"
    );
    assert!(
        answer.seed.is_none(),
        "2685 returns null and the worker starts nothing"
    );

    assert!(items.is_empty(), "the recording: nothing was stored");
    assert_eq!(serial, case.state.serial);
    assert_eq!(
        serial, case.prim_before.inventory_serial,
        "1093 steps the serial only on a stored add"
    );
    assert_eq!(scripted, case.state.scripted_flag);
    assert!(!scripted, "CreateScriptInstance was never reached");
    assert_eq!(
        case.steps[0].entity_props_after, case.steps[0].entity_props_before,
        "the recording: 2584 had no part to send properties for"
    );
    assert!(
        !case.steps[0].part_returned,
        "the recording: null came back"
    );
}

/// The case that stops before the gate: the folder names no part, so 2670's
/// lookup answers null and 2672-2678 returns before 2680 asks anything. The
/// witness is `gate.calls` 0 against the storing cases' 1, and the scene is not
/// empty — it holds the prim the other three resolve — so the null is the
/// lookup's and not the region's.
#[test]
fn a_folder_naming_no_part_stores_nothing_and_never_asks_the_gate() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_unknown_object");
    let step = &case.steps[0];

    assert_ne!(
        uuid(&step.folder),
        uuid(&case.prim_before.uuid),
        "the recording: the folder is not the part the scene holds, so the scene \
         is not the reason the lookup answers null"
    );

    let (scene, local_id, answer, _feeds) = door(case, false);
    let (items, serial, scripted) = after(&scene, local_id);

    assert_eq!(
        case.gate.calls, 0,
        "the recording: the gate was never called, which is the witness that the \
         lookup at 2670 comes before it"
    );
    assert!(
        case.gate.presence.is_none() && case.gate.perms.is_none(),
        "and so the recording carries no reading of the scene for it: the two \
         counters are all the façade produced"
    );
    assert!(answer.seed.is_none(), "2677 returns null");

    assert!(items.is_empty(), "the recording: nothing was stored");
    assert_eq!(serial, case.prim_before.inventory_serial);
    assert!(!scripted, "the recording: the scripted flag stayed clear");
    assert_eq!(case.state.item_count, 0);
    assert!(!step.part_returned, "the recording: null came back");
}

/// The fork's other arm, which the recording cannot carry: all four of its cases
/// send a zero `InventoryBlock.ItemID`, so none reaches
/// `RezScriptFromAgentInventory` (2594-2647), the arm that reads the agent's own
/// inventory through `InventoryService.GetItem` and is the row's open half. The
/// fork stays in the scene rather than in the decoder so that arm is witnessed
/// here and not dropped at the wire: a job naming an item answers no seed and
/// stores nothing, however the prim is owned.
#[test]
fn a_packet_naming_an_item_takes_the_arm_this_row_does_not_carry() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_new_lsl");
    let step = &case.steps[0];
    assert!(
        uuid(&step.item_id).is_nil(),
        "the recording: the new-script case sends a zero item id"
    );

    let agent = uuid(&step.owner);
    let mut scene = object_scene(vec![recorded_group(case, false)], interest());
    scene.objects.set_bypass_permissions(false);
    let local_id = scene
        .objects
        .root_of_uuid(uuid(&case.prim_before.uuid))
        .expect("the recorded prim is admitted");
    let _feed = open_stored_viewer(&mut scene, agent);
    seat_agent(&mut scene, agent);

    let mut job = job_of(step, agent);
    job.item_id = Uuid::from_u128(0x897a_0000_0000_0000_0000_0000_0000_0002);
    let (reply, seed) = pending();
    assert!(answer(
        Request::RezNewScript {
            agent,
            job: Box::new(job),
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let answer = seed.blocking_wait().expect("the frame answers");

    assert!(
        answer.seed.is_none(),
        "2579-2580 sends a non-zero id to the arm this row does not carry"
    );
    let (items, serial, scripted) = after(&scene, local_id);
    assert!(items.is_empty(), "and nothing is put into the object");
    assert_eq!(serial, case.prim_before.inventory_serial);
    assert!(!scripted);
}

/// The gate's first refusal, which the recording cannot carry either: all four of
/// its cases seat the presence, and `CanCreateObjectInventory` reads
/// `GetScenePresence` at 2450 and answers false with nothing there — ahead of the
/// object, so an agent with no presence is refused whatever it named. This is the
/// one arm every `by_id` action inside `ActionPermissions::allows` skips, and why
/// the gate is a method and not an `ObjectAction` variant.
#[test]
fn an_agent_with_no_presence_is_refused_whatever_it_names() {
    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_new_lsl");

    let (scene, local_id, answer, _feeds) = door_with(case, false, true, false);

    assert!(
        answer.seed.is_none(),
        "2450-2453: no presence, no answer, before the mask is read"
    );
    let (items, serial, scripted) = after(&scene, local_id);
    assert!(
        items.is_empty(),
        "the agent owns the prim and every mask would have allowed it, so the \
         refusal is the presence's and not the mask's"
    );
    assert_eq!(serial, case.prim_before.inventory_serial);
    assert!(!scripted);
}

/// The Q897 clause witnessed through the act and not only through the gate: the
/// recording's admitted case, driven once with the region's `allowed_script_creators`
/// key left at the pin's default and once with it read as the text the permissions
/// recording refuses on.
///
/// The two expectations come from two recordings and neither from this file. The
/// first half is `fixtures/xfer/observations.json`: `rez_script_new_lsl` lands its
/// row on this prim, which witnesses that 2459-2461 admits the agent on it and that
/// the prim's own masks are not what decides the second half. The second is
/// `fixtures/permissions/script-creators.json`, whose `gods` row answers
/// `lsl_owner: false` for the owner of a modifiable prim. Since the first half has
/// just shown this prim to be that prim as far as the mask arm is concerned, the
/// refusal the second half records can only be 2463-2467's, and the row it puts in
/// the region is the row the pin's module would have refused.
///
/// What this test witnesses is the stored scene's leg of the wiring and not the
/// clause's whole path. `door_with` sets the flag on the stored scene itself, so
/// what is driven here is `apply_rez_new_script`'s read of it and the gate's
/// answer under it, with the packet's own item type: a mutation that dropped the
/// flag between the stored scene and the gate leaves the act landing its row.
/// The two legs ahead of that are witnessed elsewhere and neither is visible from
/// here -- `config.rs` reads the key, compared against the pin's recording by
/// `the_script_creators_key_matches_the_recorded_module`, and `main.rs`'s
/// `load_terrain` hands the reading to the frame, pinned structurally by
/// `load_terrain_installs_the_script_creators_key` in the region's own tests.
/// Deleting either of those leaves this test green. The two tests that read the
/// recording directly -- `the_new_script_gate_answers_the_recorded_module_case_by_case`
/// and `the_script_creators_key_matches_the_recorded_module` -- cannot see the
/// act either, because each drives the gate or the conversion and not the scene.
#[test]
fn the_region_creators_setting_refuses_the_new_script_the_recording_admits() {
    #[derive(serde::Deserialize)]
    struct Recording {
        cases: Vec<Case>,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        input: Input,
        expected: Expected,
    }
    #[derive(serde::Deserialize)]
    struct Input {
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Expected {
        lsl_owner: bool,
    }
    let recording: Recording = serde_json::from_str(include_str!(
        "../../../../../fixtures/permissions/script-creators.json"
    ))
    .expect("the permissions recording is committed");
    let refused = recording
        .cases
        .iter()
        .find(|case| case.input.name == "gods")
        .expect("the recording carries the text the alias names");
    assert!(
        !refused.expected.lsl_owner,
        "the recording has to refuse `gods` at the object's door, or the second half \
         below witnesses nothing of the clause"
    );

    let fixture = fixture();
    let case = rez_script_case(&fixture, "rez_script_new_lsl");

    // The pin's default is `UserSet.All` (96), the xfer recording's verdict is the
    // act landing, and the item the packet names is an LSL one.
    let (scene, local_id, answer, _feeds) = door_with(case, false, false, false);
    assert!(
        answer.seed.is_some(),
        "the recorded act lands: 2459-2461 admits the agent on this prim"
    );
    let (items, serial, scripted) = after(&scene, local_id);
    assert_eq!(items.len(), 1, "one row into the object's inventory");
    assert_ne!(
        serial, case.prim_before.inventory_serial,
        "and the inventory moved, which is what 2731's add does"
    );
    assert!(scripted, "the part is scripted once the script lands");

    // The same act on the same prim with the key read as `Administrators`.
    let (scene, local_id, answer, _feeds) = door_with(case, false, false, true);
    assert!(
        answer.seed.is_none(),
        "2463-2467 refuses, and 2685's null answer is the refusal"
    );
    let (items, serial, scripted) = after(&scene, local_id);
    assert!(
        items.is_empty(),
        "the agent owns the prim and every mask would have allowed it, so the refusal \
         is the creators key's and not the mask's"
    );
    assert_eq!(serial, case.prim_before.inventory_serial);
    assert!(!scripted);
}
