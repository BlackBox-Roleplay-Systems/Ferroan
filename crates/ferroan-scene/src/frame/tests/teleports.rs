// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q511's (P4.G14.1) six `os` teleport bodies: the gate, the target, the
//! allowed rule, the three destinations and the sleeps, read off the scene call
//! the binding names and the spec the door is asked for.
//!
//! The pin's bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 4515-4590
//! (`osTeleportAgent`'s three forms) and 13147-13168 (`osTeleportOwner`'s
//! three) at Pin10 `7dbaf74dd6`, and every one of the six ends at
//! `World.RequestTeleportLocation`, which Q482c's door stands in for. So what a
//! body owes the script is the gate's answer, the pause it leaves and the spec
//! it hands the door — those three are what these tests read. The landing rule,
//! the `Godlike` and `IsFlying` flags, the packets and the far hop are the
//! circuit's and the frame's, one copy each (D250), and `ferroan-client`'s own
//! tests carry them.
//!
//! The recording's own match is `teleports_replay.rs` against
//! `fixtures/script-oracle/teleports.txt`, driven through a real region start;
//! the rules a recording cannot carry are here — the gone part, the child
//! agent, the unparseable id, the estate and the group legs of the land rule,
//! the grant leg, the master switch against the one ungated body, and the
//! handle arithmetic at its edges.
//!
//! Every expectation is spelled independently of the implementation: the flag
//! is the number 16 and not [`TELEPORT_VIA_LOCATION`], the handles are written
//! out as `X << 40 | Y << 8` and read back through
//! `RegionHandleToWorldLoc`'s own unpacking, the cell arithmetic is the pin's
//! four lines worked by hand, and the gate's refusal is the pin's words and not
//! the gate's own formatting.

use super::*;
use ferroan_scripting::SceneArgs;
use ferroan_scripting::scene_ids::{
    SCENE_TELEPORT_AGENT_GRID, SCENE_TELEPORT_AGENT_POS, SCENE_TELEPORT_AGENT_REGION,
    SCENE_TELEPORT_OWNER_GRID, SCENE_TELEPORT_OWNER_POS, SCENE_TELEPORT_OWNER_REGION,
};
use std::sync::Mutex;

/// The door's sink as every test on this row holds it: the recorder's own
/// type, named once because the rig helpers pass it four ways.
type TpSeen = Arc<Mutex<Vec<(Uuid, ServerTeleport)>>>;

/// The row's fixed ids, a block no other test on this row uses.
const TP_PART: u128 = 0x511_0001;
const TP_OWNER: u128 = 0x511_0002;
const TP_AGENT: u128 = 0x511_0003;
const TP_VISITOR: u128 = 0x511_0004;
const TP_ITEM: u128 = 0x511_0005;
const TP_GRANTER: u128 = 0x511_0006;
const TP_GROUP: u128 = 0x511_0007;
/// The group the script's own part wears.
const TP_PART_GROUP: u128 = 0x511_0008;
const TP_SCOPE: u128 = 0x511_000a;

/// The region the frame holds: its name, its corner in world metres and its
/// scope. The corner is grid cell (1024, 2048), so a position of (300, 40)
/// reads as cell (1025, 2048) with a 44 m remainder — the arithmetic
/// `the_position_form_reads_the_corner_and_the_cell` works by hand.
const TP_REGION: &str = "Q511 Test Region";
const TP_WORLD: (u32, u32) = (1024 * 256, 2048 * 256);

/// The call's own position and look, the two trailing vectors every one of the
/// six markers ends in.
const TP_POS: [f32; 3] = [30.0, 40.0, 25.0];
const TP_LOOK: [f32; 3] = [1.0, 0.0, 0.0];

/// A foreign region name, so the admitted cases ask the door for the far leg
/// and the refusal cases ask for nothing: the two outcomes then differ in both
/// the pause and the spec, and a test that read only one of them fails.
const TP_FOREIGN: &str = "NoSuchRegion";

/// `TeleportFlags.ViaLocation` (`Constants.cs` 122 at Pin10), spelled here as
/// the number and not as the crate's own constant, so a change to the constant
/// fails these tests instead of moving with them.
const TP_VIA_LOCATION: u32 = 16;

/// The shipped ceiling: no `[OSSL]` key at all, so `OSFunctionThreatLevel`
/// reads its own default VeryLow (`OsslGate.cs` 93-107 at Pin10) and the two
/// Severe bodies are refused while the `TlNone` ones are not.
const TP_SHIPPED_INI: &str =
    "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
/// The Severe ceiling the two Severe bodies need.
const TP_SEVERE_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = Severe\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
/// The master switch off: every gated body dies on the switch's own text and
/// the one ungated body answers.
const TP_DISABLED_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\nAllowOSFunctions = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// One admitted group: the script's part, its owner, its group tag, and — when
/// `grant` names one — the script item row the grant leg reads, carrying that
/// granter and that mask.
fn tp_group(owner: u128, grant: Option<(u128, i32)>) -> crate::ObjectGroup {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(TP_PART);
    part.owner_id = Uuid::from_u128(owner);
    part.group_id = Uuid::from_u128(TP_PART_GROUP);
    if let Some((granter, mask)) = grant {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(TP_ITEM);
        row.inv_type = INV_TYPE_LSL;
        // `script_item_grant` reads the row only when its asset type is
        // `AssetType.LSLText` (10), the pin's own `GetInventorySelf` test.
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.running = true;
        row.perms_granter = Uuid::from_u128(granter);
        row.perms_mask = mask;
        part.items.push(row);
    }
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// A hand-driven scene carrying the row's region geometry and the gate the ini
/// reads. `parcels` stays `None` here: the pin's `LandChannel` over no land
/// answers a null `LandData` and `OsslLandOwnerAllows` admits on that leg
/// (12610-12611), so a test that wants the land rule installs a map itself.
fn tp_scene(ini: &str, groups: Vec<crate::ObjectGroup>) -> Scene {
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.ossl = Arc::new(
        OsslGate::new(&Config::parse(ini).expect("the ini reads"))
            .expect("an OSSL gate reads its config"),
    );
    scene.region_info.sim_name = TP_REGION.to_owned();
    scene.sim_geo.world_loc = TP_WORLD;
    scene.sim_geo.size = (256, 256);
    scene.sim_geo.scope_id = Uuid::from_u128(TP_SCOPE);
    scene
}

fn tp_seat(scene: &mut Scene, agent: u128, at: [f32; 3], child: bool) {
    let id = Uuid::from_u128(agent);
    let mut avatar = Avatar::new(id, pose_at(at), false, serials());
    avatar.body.set_child(child);
    scene.presences.insert(id, avatar);
}

/// A scene with the script's part aboard and the three avatars the tests name
/// seated at the middle of the region.
fn tp_rigged(ini: &str) -> Scene {
    let mut scene = tp_scene(ini, vec![tp_group(TP_OWNER, None)]);
    for agent in [TP_OWNER, TP_AGENT, TP_VISITOR] {
        tp_seat(&mut scene, agent, [128.0, 128.0, 25.0], false);
    }
    scene
}

/// The door's sink, recording every `(agent, spec)` it is asked for.
fn tp_recorder() -> TpSeen {
    Arc::new(Mutex::new(Vec::new()))
}

fn tp_install(scene: &mut Scene, seen: TpSeen) {
    scene.server_teleport_out = Some(Arc::new(move |agent, spec| {
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, spec));
        true
    }));
}

fn tp_reset(seen: &TpSeen) {
    seen.lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
}

fn tp_seen(seen: &TpSeen) -> Vec<(Uuid, ServerTeleport)> {
    seen.lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

/// One scene call on the row's part, with the item the drive's context carries.
fn tp_call(
    func: i32,
    texts: &[&str],
    ints: &[i32],
    vectors: &[[f32; 3]],
    item: Option<u128>,
) -> SceneCall {
    SceneCall {
        func,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(TP_PART)),
        item: item.map(Uuid::from_u128),
        args: SceneArgs {
            texts: texts.iter().map(|text| text.as_bytes().to_vec()).collect(),
            ints: ints.to_vec(),
            vectors: vectors.to_vec(),
            ..SceneArgs::default()
        },
    }
}

/// One call on the rig, and what the door was asked for beside it.
fn tp_drive(
    scene: &mut Scene,
    seen: &TpSeen,
    func: i32,
    texts: &[&str],
    ints: &[i32],
    vectors: &[[f32; 3]],
    item: Option<u128>,
) -> (SceneAnswer, Vec<(Uuid, ServerTeleport)>) {
    tp_reset(seen);
    let answer = scene.scene_call(&tp_call(func, texts, ints, vectors, item), None, None);
    (answer, tp_seen(seen))
}

/// The agent's own text, as the pin's `OsslTeleportTarget` parses it.
fn tp_key(agent: u128) -> String {
    Uuid::from_u128(agent).to_string()
}

/// The pin's answer for a body that runs nothing: no value and no pause.
fn tp_gone() -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Void)
}

/// The pin's answer for a body that asked the door and slept.
fn tp_slept(sleep_ms: u32) -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms,
        shout: None,
    }
}

/// The spec the foreign-name leg asks the door for, for one agent.
fn tp_far(agent: u128) -> (Uuid, ServerTeleport) {
    (
        Uuid::from_u128(agent),
        ServerTeleport::RegionName {
            name: Box::<str>::from(TP_FOREIGN),
            scope: Uuid::from_u128(TP_SCOPE),
            position: TP_POS,
            look_at: TP_LOOK,
            flags: TP_VIA_LOCATION,
        },
    )
}

/// A parcel map whose one parcel belongs to `owner` and is not group-owned.
fn tp_land(owner: u128) -> Arc<crate::parcels::ParcelMap> {
    Arc::new(crate::parcels::test_parcel_cover(Uuid::from_u128(owner), 0))
}

/// The same parcel, group-owned by `group`.
fn tp_group_land(owner: u128, group: u128) -> Arc<crate::parcels::ParcelMap> {
    let map = crate::parcels::test_parcel_cover(Uuid::from_u128(owner), 0);
    let mut parcel = map.parcels()[0].clone();
    parcel.group = Uuid::from_u128(group);
    parcel.group_owned = true;
    Arc::new(
        map.replaced(parcel.local_id, parcel)
            .expect("the parcel is the map's own"),
    )
}

/// `osTeleportAgent(agent, region, pos, lookAt)` under the Severe ceiling: this
/// region's own name, the empty name and a differently cased one are all here
/// and ask the door for a within-region teleport with the 500 ms pause, while a
/// foreign name leaves with the name and the region's scope on it and the
/// 5000 ms pause (4522-4542).
#[test]
fn the_region_name_form_asks_for_here_or_for_the_name() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let agent = tp_key(TP_AGENT);

    for name in ["", TP_REGION, "q511 test region", "Q511 TEST REGION"] {
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[&agent, name],
            &[],
            &[TP_POS, TP_LOOK],
            None,
        );
        assert_eq!(
            answer,
            tp_slept(500),
            "the name {name:?} is this region's own or empty and must sleep 500"
        );
        assert_eq!(
            queued,
            vec![(
                Uuid::from_u128(TP_AGENT),
                ServerTeleport::WithinRegion {
                    position: TP_POS,
                    look_at: TP_LOOK,
                    flags: TP_VIA_LOCATION,
                }
            )],
            "the name {name:?} did not ask the door for a within-region teleport"
        );
    }

    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&agent, TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(5000),
        "a foreign name fires and sleeps 5000 (4531-4535)"
    );
    assert_eq!(
        queued,
        vec![tp_far(TP_AGENT)],
        "a foreign name must leave with the name and the region's scope, not a handle the frame cannot read"
    );
}

/// `osTeleportAgent(agent, pos, lookAt)`: a position inside the region teleports
/// here and sleeps 500 (4553-4558), and one outside is an offset from this
/// region's corner read in 256 m cells, fired and slept 5000 (4560-4568). The
/// cells below are the pin's four lines in its own order, worked by hand
/// against the corner (1024, 2048) the rig installs.
#[test]
fn the_position_form_reads_the_corner_and_the_cell() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let agent = tp_key(TP_AGENT);

    // Inside: X and Y both under the region's 256 m, Z free.
    for pos in [TP_POS, [0.0, 0.0, 0.0], [255.9, 255.9, 40.0]] {
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_POS,
            &[&agent],
            &[],
            &[pos, TP_LOOK],
            None,
        );
        assert_eq!(
            answer,
            tp_slept(500),
            "the position {pos:?} is inside the region and sleeps 500"
        );
        assert_eq!(
            queued,
            vec![(
                Uuid::from_u128(TP_AGENT),
                ServerTeleport::WithinRegion {
                    position: pos,
                    look_at: TP_LOOK,
                    flags: TP_VIA_LOCATION,
                }
            )],
            "the position {pos:?} inside the region must ask for here"
        );
    }

    // Outside on X alone: 300 + 262144 = 262444, cell 1025, remainder 44.
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_POS,
        &[&agent],
        &[],
        &[[300.0, 40.0, 25.0], TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(5000),
        "an outside position fires and sleeps 5000"
    );
    assert_eq!(
        queued,
        vec![(
            Uuid::from_u128(TP_AGENT),
            ServerTeleport::Region {
                // `Util.RegionGridLocToHandle(1025, 2048)`, written out and not
                // read through the implementation's own helper.
                handle: (1025u64 << 40) | (2048u64 << 8),
                position: [44.0, 40.0, 25.0],
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "the outside position must read as cell (1025, 2048) with a 44 m remainder"
    );

    // Outside on the negative side: -300 + 262144 = 261844, cell 1022,
    // remainder 212. The pin's `(int)` truncates toward zero and the remainder
    // is positive here, which is what makes the two agree.
    let (_, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_POS,
        &[&agent],
        &[],
        &[[-300.0, 40.0, 25.0], TP_LOOK],
        None,
    );
    assert_eq!(
        queued,
        vec![(
            Uuid::from_u128(TP_AGENT),
            ServerTeleport::Region {
                handle: (1022u64 << 40) | (2048u64 << 8),
                position: [212.0, 40.0, 25.0],
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "a negative offset must read as cell (1022, 2048) with a 212 m remainder"
    );

    // The boundary: 256 m exactly is outside, as the pin's strict `<` makes it.
    let (_, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_POS,
        &[&agent],
        &[],
        &[[256.0, 40.0, 25.0], TP_LOOK],
        None,
    );
    assert_eq!(
        queued,
        vec![(
            Uuid::from_u128(TP_AGENT),
            ServerTeleport::Region {
                handle: (1025u64 << 40) | (2048u64 << 8),
                position: [0.0, 40.0, 25.0],
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "256 m is the next cell's first metre, not this region's last"
    );
}

/// `osTeleportAgent(agent, gx, gy, pos, lookAt)`: the two integers are region
/// grid coordinates and not metres, the handle is
/// `Util.RegionGridLocToHandle((uint)gx, (uint)gy)`, and the position is the
/// call's own (4580-4590). The handle is read back through
/// `RegionHandleToWorldLoc`'s own unpacking, which is how the circuit's
/// `CompareRegionHandles` counterpart reads it, so a packing that agrees with
/// neither the formula nor the unpacking fails here.
#[test]
fn the_grid_form_packs_the_handle_the_pin_packs() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let agent = tp_key(TP_AGENT);

    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_GRID,
        &[&agent],
        &[1000, 1000],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(5000),
        "the grid form fires and sleeps 5000"
    );
    assert_eq!(
        queued,
        vec![(
            Uuid::from_u128(TP_AGENT),
            ServerTeleport::Region {
                handle: (1000u64 << 40) | (1000u64 << 8),
                position: TP_POS,
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "the grid form must pack the handle from the two integers and pass the position it was given"
    );
    // `RegionHandleToWorldLoc` (Util.cs 426-430): the world metres the two grid
    // coordinates stand for, 256 m to a cell.
    let handle = (1000u64 << 40) | (1000u64 << 8);
    assert_eq!(
        (handle >> 32, handle & 0xffff_ffff),
        (1000 * 256, 1000 * 256),
        "the packing must unpack as the pin's world metres"
    );

    // A negative coordinate wraps through the pin's `(uint)` cast and the shift
    // keeps the low 24 bits, exactly as the pin's unchecked `ulong` shift does:
    // `0xFFFFFFFF << 40` in 64 bits is `2^64 - 2^40`, and `1000 << 8` is 256000.
    let (_, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_GRID,
        &[&agent],
        &[-1, 1000],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        queued,
        vec![(
            Uuid::from_u128(TP_AGENT),
            ServerTeleport::Region {
                // `(uint)(-1) << 40` in 64 bits keeps the cast's low 24 bits at
                // bit 40, so the handle is `0xFFFFFF * 2^40 | (1000 << 8)` =
                // `(2^64 - 2^40) + 256000`. The decimal is written out because a
                // sixteen-digit hex literal is easy to mis-group, and mis-grouping
                // one would assert a handle the pin cannot produce.
                handle: 18_446_742_974_198_179_840,
                position: TP_POS,
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "a negative grid coordinate wraps through the pin's `(uint)` cast"
    );
}

/// The three `osTeleportOwner` forms: each is one of the three
/// `osTeleportAgent` bodies with `m_host.OwnerID` as the agent (13151, 13159,
/// 13167), so the spec names the owner and never the argument, and each carries
/// the same sleep its `osTeleportAgent` sibling does.
#[test]
fn the_owner_forms_use_the_part_owner() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SHIPPED_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let owner = Uuid::from_u128(TP_OWNER);

    // (Vector3 position, Vector3 lookAt) delegates to the position form, which
    // is inside the region: here, 500 ms (13166-13167).
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_OWNER_POS,
        &[],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(answer, tp_slept(500));
    assert_eq!(
        queued,
        vec![(
            owner,
            ServerTeleport::WithinRegion {
                position: TP_POS,
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "the two-argument owner form must teleport the part's owner"
    );

    // (string regionName, Vector3, Vector3) with a foreign name: 5000 ms and
    // the name on the spec (13150-13151). The owner form reads its name from the
    // *first* text, the only text it has.
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_OWNER_REGION,
        &[TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(answer, tp_slept(5000));
    assert_eq!(
        queued,
        vec![tp_far(TP_OWNER)],
        "the region-name owner form must carry the owner and the name"
    );

    // (int, int, Vector3, Vector3): the grid form's handle (13158-13159).
    let (_, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_OWNER_GRID,
        &[],
        &[7, 9],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        queued,
        vec![(
            owner,
            ServerTeleport::Region {
                handle: (7u64 << 40) | (9u64 << 8),
                position: TP_POS,
                look_at: TP_LOOK,
                flags: TP_VIA_LOCATION,
            }
        )],
        "the grid owner form must pack the handle from the two integers"
    );
}

/// The gate. Under the shipped VeryLow ceiling the two Severe
/// `osTeleportAgent` forms are refused and stop the script, the three `TlNone`
/// owner forms run, and the position form — which the pin leaves ungated,
/// "ungated upstream" at 4543 — runs too, and is the one body that answers with
/// the master switch off as well. A binding that read the wrong function's
/// line, gated the position form, or left the Severe forms running fails here by
/// name.
#[test]
fn the_gate_stops_the_severe_forms_and_not_the_ungated_one() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SHIPPED_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let agent = tp_key(TP_AGENT);

    // The shipped ceiling: VeryLow. Both Severe forms stop, with the pin's
    // sentence naming both levels, and neither asks the door.
    for (func, texts, ints) in [
        (
            SCENE_TELEPORT_AGENT_REGION,
            vec![agent.as_str(), ""],
            vec![],
        ),
        (
            SCENE_TELEPORT_AGENT_GRID,
            vec![agent.as_str()],
            vec![1000, 1000],
        ),
    ] {
        let vectors = [TP_POS, TP_LOOK];
        let (answer, queued) = tp_drive(&mut scene, &seen, func, &texts, &ints, &vectors, None);
        match answer {
            SceneAnswer::Failed(text) => {
                assert!(
                    text.contains("osTeleportAgent permission denied"),
                    "the refusal is not the pin's sentence: {text}"
                );
                assert!(
                    text.contains("VeryLow") && text.contains("Severe"),
                    "the refusal does not name both levels: {text}"
                );
            }
            other => panic!("the Severe form ran under the shipped ceiling: {other:?}"),
        }
        assert!(
            queued.is_empty(),
            "the refused call asked the door for a teleport"
        );
    }

    // The `TlNone` owner forms are at the ceiling and run.
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_OWNER_POS,
        &[],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(answer, tp_slept(500), "TlNone is at the shipped ceiling");
    assert_eq!(queued.len(), 1, "the owner form did not ask the door");

    // The ungated position form runs under the same ceiling, with no gate at
    // all: the pin's own comment at 4543.
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_POS,
        &[&agent],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(500),
        "the position form is ungated upstream and must run under VeryLow"
    );
    assert_eq!(queued.len(), 1);

    // The master switch off: every gated body dies on the switch's own text and
    // the ungated one still answers.
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_DISABLED_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    for (func, texts, ints) in [
        (
            SCENE_TELEPORT_AGENT_REGION,
            vec![agent.as_str(), ""],
            vec![],
        ),
        (
            SCENE_TELEPORT_AGENT_GRID,
            vec![agent.as_str()],
            vec![1000, 1000],
        ),
        (SCENE_TELEPORT_OWNER_POS, vec![], vec![]),
        (SCENE_TELEPORT_OWNER_REGION, vec![TP_FOREIGN], vec![]),
        (SCENE_TELEPORT_OWNER_GRID, vec![], vec![7, 9]),
    ] {
        let vectors = [TP_POS, TP_LOOK];
        let (answer, queued) = tp_drive(&mut scene, &seen, func, &texts, &ints, &vectors, None);
        match answer {
            SceneAnswer::Failed(text) => assert!(
                text.contains("All unsafe OSSL funtions disabled"),
                "the master switch must stop {func} with the pin's own text: {text}"
            ),
            other => panic!("the switch off did not stop {func}: {other:?}"),
        }
        assert!(
            queued.is_empty(),
            "a body the master switch stopped asked the door"
        );
    }
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_POS,
        &[&agent],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(500),
        "the ungated position form answers with the master switch off, as the pin's does"
    );
    assert_eq!(queued.len(), 1);
}

/// `OsslAgentTeleportAllowed`'s owner leg (4501): `m_host.OwnerID == agentId`
/// admits on its own, on land the owner rule would refuse and with no grant.
#[test]
fn the_owner_leg_admits_the_part_owner_and_nobody_else() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    // Land nobody in the chain owns, so the owner leg is the only thing that can
    // admit the part's owner and the visitor has nothing to stand on.
    scene.parcels = Some(tp_land(TP_VISITOR));
    tp_install(&mut scene, Arc::clone(&seen));

    let owner = tp_key(TP_OWNER);
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&owner, TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(5000),
        "the part's owner teleporting itself is admitted on the owner leg alone"
    );
    assert_eq!(queued, vec![tp_far(TP_OWNER)]);

    // The same land refuses the visitor: the refusal sleeps 500 and queues
    // nothing (4526-4527).
    let visitor = tp_key(TP_VISITOR);
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&visitor, TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(500),
        "the refusal sleeps 500 and runs nothing else"
    );
    assert!(queued.is_empty(), "the refused call asked the door");
}

/// `OsslLandOwnerAllows` (12607-12617), read leg by leg: the land under the
/// target's position, its owner, the estate owner or a manager, then the
/// group-owned parcel's group against the part's tag — and the two null legs
/// that admit. Every case here is the visitor's, so the owner leg is out and
/// each answer is the land rule's alone.
#[test]
fn the_land_rule_reads_the_owner_the_estate_and_the_group() {
    let visitor = tp_key(TP_VISITOR);
    let drive = |scene: &mut Scene, seen: &TpSeen| {
        tp_drive(
            scene,
            seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[&visitor, TP_FOREIGN],
            &[],
            &[TP_POS, TP_LOOK],
            None,
        )
    };

    // No land at all: the pin's `landdata == null` leg (12610-12611) admits.
    {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        assert_eq!(answer, tp_slept(5000), "no land channel admits");
        assert_eq!(queued, vec![tp_far(TP_VISITOR)]);
    }

    // Land the part's owner holds admits for any agent (12612).
    {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        scene.parcels = Some(tp_land(TP_OWNER));
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        assert_eq!(answer, tp_slept(5000), "land the part's owner holds admits");
        assert_eq!(queued.len(), 1);
    }

    // The estate owner, then a manager (12613-12615, `EstateSettings.cs`
    // 376-379). Land a stranger holds, so the owner leg refuses, and the estate
    // names the part's owner — which is the uuid the leg compares against, not
    // the agent's.
    for estate_owner in [true, false] {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        scene.parcels = Some(tp_land(TP_VISITOR));
        if estate_owner {
            scene.region_info.estate.owner = Uuid::from_u128(TP_OWNER);
        } else {
            scene.region_info.estate.managers = vec![Uuid::from_u128(TP_OWNER)];
        }
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        assert_eq!(
            answer,
            tp_slept(5000),
            "the estate {} leg admits",
            if estate_owner { "owner" } else { "manager" }
        );
        assert_eq!(queued.len(), 1);
    }

    // The estate leg reads the *part's* owner, so an estate naming the visitor
    // admits nothing: the same stranger's land with the visitor's own name on the
    // estate refuses where the part's owner's name on it admits.
    {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        scene.parcels = Some(tp_land(TP_VISITOR));
        scene.region_info.estate.owner = Uuid::from_u128(TP_VISITOR);
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        assert_eq!(
            answer,
            tp_slept(500),
            "an estate naming the agent is not the part's owner"
        );
        assert!(queued.is_empty());
    }

    // Group-owned land: the part's own group tag admits, another group's
    // refuses, and a zero group refuses as the pin's `GroupID == UUID.Zero` leg
    // makes it (12616-12617).
    for (group, admitted) in [(TP_PART_GROUP, true), (TP_GROUP, false), (0, false)] {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        scene.parcels = Some(tp_group_land(TP_VISITOR, group));
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        if admitted {
            assert_eq!(
                answer,
                tp_slept(5000),
                "the land wears the part's own group tag"
            );
            assert_eq!(queued.len(), 1);
        } else {
            assert_eq!(
                answer,
                tp_slept(500),
                "another group's land, or no group, refuses"
            );
            assert!(queued.is_empty());
        }
    }

    // The land is read at the *target's* position (4525, 4549, 4582), and a
    // position the land channel does not cover answers nothing there and so
    // admits, as the pin's null land does.
    {
        let seen = tp_recorder();
        let mut scene = tp_rigged(TP_SEVERE_INI);
        scene.parcels = Some(tp_land(TP_OWNER));
        tp_seat(&mut scene, TP_VISITOR, [2000.0, 2000.0, 25.0], false);
        tp_install(&mut scene, Arc::clone(&seen));
        let (answer, queued) = drive(&mut scene, &seen);
        assert_eq!(
            answer,
            tp_slept(5000),
            "the target stands off the map, so no land is read and the call admits"
        );
        assert_eq!(queued.len(), 1);
    }
}

/// `OsslAgentTeleportAllowed`'s grant leg (4502): the script's own item granted
/// `PERMISSION_TELEPORT` (4096, `SlConst.cs` 219) by the agent admits it on land
/// the owner rule would refuse. The leg reads the item the drive's context
/// carries, so the three controls below — no item on the call, an item the part
/// does not hold, and a grant carrying another bit — each refuse, and a binding
/// that read the grant off the part's owner or off the whole inventory fails
/// here.
#[test]
fn the_grant_leg_reads_the_script_item() {
    let granter = tp_key(TP_GRANTER);

    /// A rig whose part's script item carries `mask`, granted by `TP_GRANTER`,
    /// with that agent seated and the land a stranger's.
    fn tp_grant_rig(mask: i32) -> (Scene, TpSeen) {
        let seen = tp_recorder();
        let mut scene = tp_scene(
            TP_SEVERE_INI,
            vec![tp_group(TP_OWNER, Some((TP_GRANTER, mask)))],
        );
        for agent in [TP_OWNER, TP_GRANTER, TP_VISITOR] {
            tp_seat(&mut scene, agent, [128.0, 128.0, 25.0], false);
        }
        scene.parcels = Some(tp_land(TP_VISITOR));
        tp_install(&mut scene, Arc::clone(&seen));
        (scene, seen)
    }

    // The grant: 4096, the teleport bit, written as the number and not as a
    // shift, so a change to `PERM_TELEPORT` fails this test instead of moving
    // with it.
    {
        let (mut scene, seen) = tp_grant_rig(4096);
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[&granter, TP_FOREIGN],
            &[],
            &[TP_POS, TP_LOOK],
            Some(TP_ITEM),
        );
        assert_eq!(
            answer,
            tp_slept(5000),
            "the item's own teleport grant admits the agent on a stranger's land"
        );
        assert_eq!(queued, vec![tp_far(TP_GRANTER)]);
    }

    for (mask, item, note) in [
        (4096, None, "the call carries no item, the pin's null item"),
        (
            4096,
            Some(0x511_000b),
            "the item the call names is not the part's",
        ),
        (1, Some(TP_ITEM), "the grant carries another bit"),
    ] {
        let (mut scene, seen) = tp_grant_rig(mask);
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[&granter, TP_FOREIGN],
            &[],
            &[TP_POS, TP_LOOK],
            item,
        );
        assert_eq!(answer, tp_slept(500), "{note} must refuse the grant leg");
        assert!(queued.is_empty(), "{note} asked the door");
    }

    // A grant by another agent: the same row, asked for by the visitor.
    {
        let (mut scene, seen) = tp_grant_rig(4096);
        let visitor = tp_key(TP_VISITOR);
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[&visitor, TP_FOREIGN],
            &[],
            &[TP_POS, TP_LOOK],
            Some(TP_ITEM),
        );
        assert_eq!(
            answer,
            tp_slept(500),
            "a grant by another agent admits nobody"
        );
        assert!(queued.is_empty());
    }
}

/// `OsslTeleportTarget`'s four refusals (4508-4513) and the three
/// `osTeleportOwner` null-host returns (13149, 13157, 13165): each runs nothing
/// and sleeps nothing, so a script that asks for an avatar the region does not
/// hold, for a child agent's copy, for text that is not an id, or from a part the
/// region no longer holds gets no pause and no teleport.
#[test]
fn a_null_target_runs_nothing_and_sleeps_nothing() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    tp_install(&mut scene, Arc::clone(&seen));
    let agent = tp_key(TP_AGENT);

    // An unseated agent.
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&tp_key(0x511_000b), TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(answer, tp_gone(), "an unseated agent runs nothing");
    assert!(queued.is_empty());

    // A child agent: the avatar seen from a neighbour, and the copy is not the
    // one to move.
    tp_seat(&mut scene, TP_AGENT, [128.0, 128.0, 25.0], true);
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&agent, TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(answer, tp_gone(), "a child agent runs nothing");
    assert!(queued.is_empty());
    tp_seat(&mut scene, TP_AGENT, [128.0, 128.0, 25.0], false);

    // Text that is not an id: `UUID.TryParse` refuses and the body returns.
    // The three are a word, nothing, and the rig's own agent key with a segment
    // missing — 31 hex digits, which the pin's parse refuses as the 32 it wants
    // and a looser one would take.
    for text in ["not a key", "", "00000000-0000-0000-0000-00000511000"] {
        let (answer, queued) = tp_drive(
            &mut scene,
            &seen,
            SCENE_TELEPORT_AGENT_REGION,
            &[text, TP_FOREIGN],
            &[],
            &[TP_POS, TP_LOOK],
            None,
        );
        assert_eq!(
            answer,
            tp_gone(),
            "the id {text:?} is not one the pin parses"
        );
        assert!(queued.is_empty());
    }

    // A part the region no longer holds, in both owner shapes, on the gated and
    // the ungated body alike.
    for owner in [
        SceneOwner::Part(Uuid::from_u128(0x511_000c)),
        SceneOwner::Local(4242),
    ] {
        for func in [SCENE_TELEPORT_AGENT_REGION, SCENE_TELEPORT_OWNER_POS] {
            tp_reset(&seen);
            let mut call = tp_call(func, &[&agent, TP_FOREIGN], &[], &[TP_POS, TP_LOOK], None);
            call.owner = owner;
            let answer = scene.scene_call(&call, None, None);
            assert_eq!(answer, tp_gone(), "the gone part {owner:?} runs nothing");
            assert!(tp_seen(&seen).is_empty());
        }
    }
}

/// The door's refusal is the frame's own and the script does not read it: the
/// pin's body returns whatever `RequestTeleportLocation` answered and then
/// sleeps, so a seat the circuit did not take still leaves the pause.
#[test]
fn the_door_refusal_still_leaves_its_pause() {
    let seen = tp_recorder();
    let mut scene = tp_rigged(TP_SEVERE_INI);
    // A sink that records and then refuses, as a full seat's does.
    let recorder = Arc::clone(&seen);
    scene.server_teleport_out = Some(Arc::new(move |agent, spec| {
        recorder
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, spec));
        false
    }));
    let agent = tp_key(TP_AGENT);
    let (answer, queued) = tp_drive(
        &mut scene,
        &seen,
        SCENE_TELEPORT_AGENT_REGION,
        &[&agent, TP_FOREIGN],
        &[],
        &[TP_POS, TP_LOOK],
        None,
    );
    assert_eq!(
        answer,
        tp_slept(5000),
        "a seat that did not take the command still leaves the pin's pause"
    );
    assert_eq!(queued.len(), 1, "the frame still asked the door once");
}

/// The two helpers the destination legs are built on, each read against the
/// pin's own lines and not against the implementation: the handle's packing and
/// its unpacking, and the `(int)` cast of a double, which answers `i32::MIN` for
/// NaN, for either infinity and for every magnitude the destination cannot hold
/// where Rust's own `as` would saturate or answer zero.
#[test]
fn the_handle_and_cast_helpers_match_the_pin() {
    // `Util.RegionGridLocToHandle` (Util.cs 417-423).
    assert_eq!(region_grid_loc_to_handle(0, 0), 0);
    assert_eq!(region_grid_loc_to_handle(1, 0), 1u64 << 40);
    assert_eq!(region_grid_loc_to_handle(0, 1), 1u64 << 8);
    assert_eq!(
        region_grid_loc_to_handle(1025, 2048),
        (1025u64 << 40) | (2048u64 << 8)
    );
    // A coordinate past 2^24 loses its high bits, as the pin's unchecked shifts
    // do: both shifts leave nothing behind.
    assert_eq!(region_grid_loc_to_handle(1 << 24, 0), 0);
    assert_eq!(region_grid_loc_to_handle(0, 1 << 24), 0);

    // `RegionHandleToWorldLoc` (Util.cs 426-430) reads the pair back as world
    // metres, which is what makes 256 m a grid cell.
    let handle = region_grid_loc_to_handle(1025, 2048);
    assert_eq!(handle >> 32, 1025 * 256);
    assert_eq!(handle & 0xffff_ffff, 2048 * 256);

    // C#'s `(int)` of a double, unchecked.
    assert_eq!(csharp_double_to_int(f64::NAN), i32::MIN);
    assert_eq!(csharp_double_to_int(f64::INFINITY), i32::MIN);
    assert_eq!(csharp_double_to_int(f64::NEG_INFINITY), i32::MIN);
    assert_eq!(csharp_double_to_int(3_000_000_000.0), i32::MIN);
    assert_eq!(csharp_double_to_int(-3_000_000_000.0), i32::MIN);
    assert_eq!(csharp_double_to_int(2_147_483_647.0), i32::MAX);
    assert_eq!(csharp_double_to_int(-2_147_483_648.0), i32::MIN);
    assert_eq!(csharp_double_to_int(262_444.0), 262_444);
    assert_eq!(csharp_double_to_int(-0.5), 0);
    assert_eq!(csharp_double_to_int(25.7), 25);
    assert_eq!(csharp_double_to_int(-25.7), -25);
}
