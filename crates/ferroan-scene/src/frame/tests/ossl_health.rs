// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q532's (P4.G18.3) proof of the six `os*` health and damage calls: every
//! refusal the pin's bodies carry, and the bounds each of them crosses.
//!
//! The rig is the raw `Scene` [`super::health_damage`] builds, not a live
//! [`super::TerrainFrame`], because the six handlers are `Scene` methods and
//! the frame's dispatch adds nothing they read: `object_scene` stores the one
//! part the pin's `m_host` stands in for, the presence is the pin's
//! `ScenePresence`, and the gate is the `Arc<OsslGate>` a region installs from
//! its own config. No script thread is installed, so
//! [`Scene::raise_damage_worn`] takes its whole-door path and a batch lands
//! inside the call — which is what makes the health readable on the next line
//! of a test.
//!
//! The recording these mirror is `fixtures/script-oracle/ossl-health.txt`, made
//! at Pin10 from the pin's own bodies; the Rust compare is
//! `frame/tests/ossl_health_replay.rs`. What the two cannot share is the
//! deferred route: the pin's `RunAsync` puts these two calls' door wait on a pool
//! worker, and [`super::super::scene_ossl_health`] records the divergence that
//! leaves. Every value here is the pin's, read off `LSLSystemAPI.cs`
//! 11865-11871, 13277-13290, 13293-13300, 13306-13319, 13322-13328 and
//! 14109-14114 at `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and the bounds
//! are `ScenePresence.cs` 1029-1052 and 5799-5803.

use super::*;

use crate::health::HEALTH_DEFAULT;
use ferroan_scripting::SceneArgs;

/// The rate a fresh presence holds, `ScenePresence.cs` 1243's `HealRate = 0.5f`
/// stored through [`crate::health::AvatarHealth::new`] with the frame's own time
/// (1047–1048) — not the 1.0 the field default carries.
const RATE_FRESH: f32 = 0.5;

/// The ids this module names, in a block no other test in the crate uses.
const PART_ID: u128 = 0x532_0000_0000_0000_0010;
const OWNER_ID: u128 = 0x532_0000_0000_0000_0011;
const ITEM_ID: u128 = 0x532_0000_0000_0000_0100;

const AGENT: &str = "00000000-0000-0000-0000-000000005321";
const ABSENT: &str = "00000000-0000-0000-0000-000000005322";
const NIL: &str = "00000000-0000-0000-0000-000000000000";
const NOT_A_UUID: &str = "not-a-uuid";

/// The gate a region holds with no config: Ferroan's own defaults, which agree
/// with the shipped ini on the two keys that decide these six — the master
/// switch on (`AllowOSFunctions = true`, `config-include/osslDefaultEnable.ini`
/// 11) and `OSFunctionThreatLevel` at VeryLow (33), behind `OsslGate.cs`
/// 121-128's `Check`. The ini's stance on the four High calls is not a boolean
/// and not silence: it opens `Allow_osCauseDamage` and `Allow_osCauseHealing`
/// with an estate role list (152-153, `${OSSL|osslParcelO}ESTATE_MANAGER,
/// ESTATE_OWNER`) and carries no line at all for `osSetHealth` and
/// `osSetHealRate`, so a client holding no role is refused all four (D229). An
/// empty config refuses them the same way, which is what this constant is for.
const GATE_DEFAULT: &str = "";

/// The master switch off (`AllowOSFunctions = false`, the throw at
/// `OsslGate.cs` 117-118 and its twin inside `Check` at 123-124) at a threat
/// level High enough to admit every call on its own, so a refusal here is the
/// switch's and not the level's: 123-124 runs before 125's `Test`.
const GATE_SWITCH_OFF: &str = "[OSSL]\nOSFunctionThreatLevel = High\nAllowOSFunctions = false\n";

/// The four High-threat calls admitted at the default threat level, the form the
/// harness's own sections use: a boolean line opens a call at any level, where
/// the shipped role list closes it for a client holding no role (D229).
fn gate_allow(function: &str) -> String {
    format!("[OSSL]\nOSFunctionThreatLevel = VeryLow\nAllow_{function} = true\n")
}

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

/// The key the rig seats the one presence under: the same parse the pin's
/// bodies run on the text they are handed, so a test that passes [`AGENT`]
/// and the rig cannot disagree about which presence is which. [`NOT_A_UUID`]
/// is the case the parse refuses, and [`NIL`] the one it answers zero for.
fn agent() -> Uuid {
    try_parse_uuid(AGENT).expect("the rig's agent text parses")
}

/// A scene holding the pin's `m_host` — one part with one LSL script row aboard
/// — and one vulnerable presence, on the gate the section names.
fn ossl_health_scene(gate: &str, allow_damage: bool) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = id(PART_ID);
    part.owner_id = id(OWNER_ID);
    let mut row = crate::xml::blank_item(1);
    row.item_id = id(ITEM_ID);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    let group = ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(true, true, 5000.0, 32.0),
    );
    let config = ferroan_config::Config::parse(gate).expect("the section's config parses");
    scene.ossl = Arc::new(OsslGate::new(&config).expect("the section's gate reads"));
    scene.allow_damage = allow_damage;
    let mut avatar = Avatar::new(agent(), pose_at([0.0, 0.0, 22.0]), false, serials());
    // 598: a presence starts invulnerable and the guard at 5822 takes the batch.
    avatar.health.set_invulnerable(false);
    scene.presences.insert(agent(), avatar);
    scene
}

/// The health a presence holds, read the way the pin's `Health` field reads.
fn health_of(scene: &Scene) -> f32 {
    scene.presences[&agent()].health.health()
}

/// The stored heal rate, which is what `osGetHealRate` answers.
fn rate_of(scene: &Scene) -> f32 {
    scene.presences[&agent()].health.heal_rate()
}

/// One call: the avatar text in the key or string slot the marker names and the
/// float beside it.
fn call(func: i32, avatar: &str, value: f32) -> SceneCall {
    SceneCall {
        func,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(id(PART_ID)),
        item: Some(id(ITEM_ID)),
        args: SceneArgs {
            texts: vec![avatar.as_bytes().to_vec()],
            floats: vec![value],
            ..SceneArgs::default()
        },
    }
}

/// The call `frame.rs`'s arm raises for `func`, so a test that names all six ids
/// reaches the handler it names. Dispatching on the id and not on the caller is
/// what makes the name in a loop mean the call: both gate tests below iterate
/// the six, and either would prove `osGetHealth` alone if `func` went into
/// [`call`] and were never read back out. The arms are in the name order
/// `frame.rs` lists them.
fn os_call(scene: &mut Scene, func: i32, avatar: &str, value: f32) -> SceneAnswer {
    let request = call(func, avatar, value);
    match func {
        SCENE_OS_CAUSE_DAMAGE => scene.scene_os_cause_damage(&request),
        SCENE_OS_CAUSE_HEALING => scene.scene_os_cause_healing(&request),
        SCENE_OS_GET_HEALTH => scene.scene_os_get_health(&request),
        SCENE_OS_GET_HEAL_RATE => scene.scene_os_get_heal_rate(&request),
        SCENE_OS_SET_HEALTH => scene.scene_os_set_health(&request),
        SCENE_OS_SET_HEAL_RATE => scene.scene_os_set_heal_rate(&request),
        other => panic!("not one of the six os health and damage ids: {other}"),
    }
}

/// The refusal text `func`'s handler raises on `scene`. The master switch throws
/// it (`OsslGate.cs` 117-118 and 123-124), upstream's "funtions" spelling kept
/// as it is and not corrected here: the test below compares against the string
/// the gate really raises.
fn refusal(scene: &mut Scene, func: i32, avatar: &str, value: f32) -> String {
    match os_call(scene, func, avatar, value) {
        SceneAnswer::Failed(text) => text.into_owned(),
        other => panic!("the gate admitted a call it refuses: {other:?}"),
    }
    .to_string()
}

#[test]
fn os_get_health_answers_the_presence_and_the_pins_three_unresolveds() {
    let scene = ossl_health_scene(GATE_DEFAULT, false);
    // 11870: `presence == null ? -1f : presence.Health`.
    assert_eq!(
        scene.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, AGENT, 0.0)),
        SceneAnswer::Value(SceneValue::Float(HEALTH_DEFAULT)),
        "osGetHealth did not answer a present presence's health"
    );
    // 11870: an absent presence answers -1f.
    assert_eq!(
        scene.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, ABSENT, 0.0)),
        SceneAnswer::Value(SceneValue::Float(-1.0)),
        "osGetHealth did not answer -1 for an absent presence"
    );
    // 11868: `!UUID.TryParse(agent, out id)`.
    assert_eq!(
        scene.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, NOT_A_UUID, 0.0)),
        SceneAnswer::Value(SceneValue::Float(-1.0)),
        "osGetHealth did not answer -1 for an id the grammar refuses"
    );
    // 11868: `|| id.IsZero()`. This answers -1 and the absence above answers -1
    // too, so the assertion records the pin's answer and is not proof the test
    // does anything: nothing sits at the zero uuid, so the branch below it would
    // answer the same. `docs/found/Q532.md`'s tenth bullet.
    assert_eq!(
        scene.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, NIL, 0.0)),
        SceneAnswer::Value(SceneValue::Float(-1.0)),
        "osGetHealth did not answer -1 for the zero id"
    );
    // The body tests no `IsChildAgent`, unlike `llGetHealth` (20129-20130), so a
    // child agent still answers this region's own value for it.
    let mut child = ossl_health_scene(GATE_DEFAULT, false);
    child
        .presences
        .get_mut(&agent())
        .expect("the presence")
        .body
        .set_child(true);
    assert_eq!(
        child.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, AGENT, 0.0)),
        SceneAnswer::Value(SceneValue::Float(HEALTH_DEFAULT)),
        "osGetHealth took a child agent for an absent presence"
    );
}

#[test]
fn os_get_heal_rate_answers_zero_for_every_unresolved() {
    let scene = ossl_health_scene(GATE_DEFAULT, false);
    // 14113: `World?.GetScenePresence(id)?.HealRate ?? 0f` — the stored rate.
    assert_eq!(
        scene.scene_os_get_heal_rate(&call(SCENE_OS_GET_HEAL_RATE, AGENT, 0.0)),
        SceneAnswer::Value(SceneValue::Float(RATE_FRESH)),
        "osGetHealRate did not answer the presence's stored rate"
    );
    // The unresolved answer is 0 and not -1, where `osGetHealth` answers -1: a
    // heal rate of 0 is a legal stored value, so the pin's two readers cannot be
    // told apart from an avatar it does not hold.
    for text in [ABSENT, NOT_A_UUID, NIL] {
        assert_eq!(
            scene.scene_os_get_heal_rate(&call(SCENE_OS_GET_HEAL_RATE, text, 0.0)),
            SceneAnswer::Value(SceneValue::Float(0.0)),
            "osGetHealRate did not answer 0 for {text}"
        );
    }
}

#[test]
fn os_set_heal_rate_stores_through_the_setters_bounds() {
    // `ScenePresence.HealRate` (1040-1043): above 100 stores the cap, at or below
    // zero stores 0, otherwise the value.
    for (given, stored) in [
        (50.0, 50.0),
        (250.0, 100.0),
        (-5.0, 0.0),
        (0.0, 0.0),
        (f32::INFINITY, 100.0),
        (f32::NEG_INFINITY, 0.0),
    ] {
        let mut scene = ossl_health_scene(&gate_allow("osSetHealRate"), false);
        scene.scene_os_set_heal_rate(&call(SCENE_OS_SET_HEAL_RATE, AGENT, given));
        assert_eq!(
            rate_of(&scene),
            stored,
            "osSetHealRate({given}) did not store the setter's {stored}"
        );
        // The per-frame product the setter forms beside it (1048).
        let per_frame = scene.presences[&agent()].health.heal_rate_per_frame();
        if given.is_finite() {
            assert!(
                per_frame.is_finite(),
                "osSetHealRate({given}) left a non-finite per-frame rate"
            );
        }
    }
    // A NaN stores NaN and multiplies into a NaN per-frame rate: both of the
    // setter's comparisons are false for it, which Q572 records as the field's
    // own behaviour and not a bound this row adds.
    let mut scene = ossl_health_scene(&gate_allow("osSetHealRate"), false);
    scene.scene_os_set_heal_rate(&call(SCENE_OS_SET_HEAL_RATE, AGENT, f32::NAN));
    assert!(
        rate_of(&scene).is_nan(),
        "osSetHealRate(NaN) did not store the NaN the setter keeps"
    );
    // 13325: an id the grammar refuses returns before it touches the world.
    let mut scene = ossl_health_scene(&gate_allow("osSetHealRate"), false);
    assert_eq!(
        scene.scene_os_set_heal_rate(&call(SCENE_OS_SET_HEAL_RATE, NOT_A_UUID, 50.0)),
        SceneAnswer::Value(SceneValue::Void),
        "osSetHealRate did not answer the pin's nothing for a refused id"
    );
    assert_eq!(
        rate_of(&scene),
        RATE_FRESH,
        "osSetHealRate wrote a rate for an id it refused"
    );
    // 13327: an absent presence is not written either.
    scene.scene_os_set_heal_rate(&call(SCENE_OS_SET_HEAL_RATE, ABSENT, 50.0));
    assert_eq!(
        rate_of(&scene),
        RATE_FRESH,
        "osSetHealRate wrote a rate for an absence"
    );
}

#[test]
fn os_cause_healing_writes_outside_the_door_and_has_no_floor() {
    // 13299: `setHealthWithUpdate(Math.Min(100f, Health + healing))`, and the
    // region's damage flag is **not** read, so the call lands with damage off.
    let mut scene = ossl_health_scene(&gate_allow("osCauseHealing"), false);
    assert!(!scene.allow_damage, "the section enabled damage");
    scene.scene_os_cause_healing(&call(SCENE_OS_CAUSE_HEALING, AGENT, -50.0));
    assert_eq!(
        health_of(&scene),
        50.0,
        "osCauseHealing did not write the sum"
    );
    // The top is the only bound `Math.Min` holds.
    scene.scene_os_cause_healing(&call(SCENE_OS_CAUSE_HEALING, AGENT, 1000.0));
    assert_eq!(
        health_of(&scene),
        100.0,
        "osCauseHealing did not hold the cap"
    );
    // The negative infinity drives the health down without limit: the pin
    // compares with `<` and answers the second operand when it is false.
    scene.scene_os_cause_healing(&call(SCENE_OS_CAUSE_HEALING, AGENT, -1000.0));
    assert_eq!(
        health_of(&scene),
        -900.0,
        "osCauseHealing put a floor where the pin has none"
    );
    // A NaN heals to a NaN, which is .NET's `Math.Min(100f, NaN)` and not
    // `f32::min`, whose IEEE answer would be the cap.
    scene.scene_os_cause_healing(&call(SCENE_OS_CAUSE_HEALING, AGENT, f32::NAN));
    assert!(
        health_of(&scene).is_nan(),
        "osCauseHealing held a NaN health to the cap"
    );
    // 13296 and 13298: a refused id and an absent presence write nothing.
    for text in [NOT_A_UUID, ABSENT, NIL] {
        let mut scene = ossl_health_scene(&gate_allow("osCauseHealing"), false);
        assert_eq!(
            scene.scene_os_cause_healing(&call(SCENE_OS_CAUSE_HEALING, text, -50.0)),
            SceneAnswer::Value(SceneValue::Void),
            "osCauseHealing did not answer the pin's nothing for {text}"
        );
        assert_eq!(
            health_of(&scene),
            HEALTH_DEFAULT,
            "osCauseHealing wrote a health for {text}"
        );
    }
}

/// The pin's `ParcelFlags.AllowDamage` bit, read off the recording that carries
/// it instead of written here a second time. `ParcelFlags` is an OpenMetaverse
/// type the pin's `Source/` tree does not define, so the value is not readable
/// off the reference and `region-identity.txt` 3 records it from a parcel the
/// harness set the bit on — the same line [`super::super::scene_ossl_health`]'s
/// constant cites. Reading it is what makes the two disagreeable: a constant
/// that drifts from the recording, or a recording that changes under it, fails
/// here and not only in a comment.
fn allow_damage_bit() -> u32 {
    const PREFIX: &str = "constant parcel-flags-allow-damage ";
    let text = include_str!("../../../../../fixtures/script-oracle/region-identity.txt");
    let line = text
        .lines()
        .find(|line| line.starts_with(PREFIX))
        .unwrap_or_else(|| panic!("region-identity.txt carries no {PREFIX}line"));
    line[PREFIX.len()..]
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("the recording's bit is not a u32: {error}"))
}

#[test]
fn os_cause_damage_needs_the_parcel_bit_or_the_regions_flag() {
    // 13286-13287: `!parcelAllows && !RegionSettings.AllowDamage` returns, and
    // the two halves are read in that order. The first case carries no parcel
    // map at all, so `GetLandData` is the pin's null answer and the region's own
    // setting decides; the loop after it carries one, which is the half that
    // decides when the region refuses.
    let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), false);
    assert_eq!(
        scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, 10.0)),
        SceneAnswer::Value(SceneValue::Void),
        "osCauseDamage did not answer the pin's nothing"
    );
    assert_eq!(
        health_of(&scene),
        HEALTH_DEFAULT,
        "osCauseDamage landed a batch in a region that disables damage"
    );
    // The region's flag off throughout, and the parcel's bit doing the work: the
    // cover parcel sits under the rig's part, so `GetLandData` answers and the
    // bit at its world position is what decides. Without this pair, neither the
    // constant's value nor the parcel test above it is witnessed — every other
    // rig in the module carries no parcel map, and every case that lands does so
    // through the region's flag.
    for (flags, lands) in [(allow_damage_bit(), true), (0, false)] {
        let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), false);
        scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(
            id(OWNER_ID),
            flags,
        )));
        scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, 10.0));
        assert_eq!(
            health_of(&scene),
            if lands { 90.0 } else { HEALTH_DEFAULT },
            "the parcel's AllowDamage bit at {flags} did not decide osCauseDamage"
        );
    }
    // The region's flag on, and the same call through the door: 90.0 lands, and
    // the damage crosses unclamped because the clamp is the door's and on the
    // health, not on the amount.
    let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), true);
    scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, 10.0));
    assert_eq!(
        health_of(&scene),
        90.0,
        "osCauseDamage did not land the amount"
    );
    // A negative amount heals through the door, which is what "unclamped" costs.
    scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, -25.0));
    assert_eq!(
        health_of(&scene),
        100.0,
        "osCauseDamage let a negative amount past the door's health clamp"
    );
    // 13280 and 13282: an absent presence and a refused id reach no door.
    for text in [ABSENT, NOT_A_UUID] {
        let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), true);
        assert_eq!(
            scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, text, 10.0)),
            SceneAnswer::Value(SceneValue::Void),
            "osCauseDamage did not answer the pin's nothing for {text}"
        );
    }
    // A child agent is refused, which `osCauseHealing` is not.
    let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), true);
    scene
        .presences
        .get_mut(&agent())
        .expect("the presence")
        .body
        .set_child(true);
    scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, 10.0));
    assert_eq!(
        health_of(&scene),
        HEALTH_DEFAULT,
        "osCauseDamage damaged a child agent"
    );
}

#[test]
fn os_set_health_clamps_one_to_hundred_and_splits_at_the_current_health() {
    // 13312: `Math.Clamp(health, 1f, 100f)`, and the low bound is 1 — so setting
    // 0 is a rise to 1 and not the death `llSetHealth`'s 0f clamp lands (20167).
    let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
    assert!(!scene.allow_damage, "the section enabled damage");
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, 50.0));
    assert_eq!(
        health_of(&scene),
        50.0,
        "osSetHealth did not land the difference the fall names"
    );
    // 13318: the rise or the hold, `setHealthWithUpdate`, and no door.
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, 250.0));
    assert_eq!(
        health_of(&scene),
        100.0,
        "osSetHealth did not clamp the rise to the cap"
    );
    // The zero case, which is this call's difference from `llSetHealth`.
    let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, 0.0));
    assert_eq!(
        health_of(&scene),
        1.0,
        "osSetHealth(0) did not clamp to 1 and land the difference"
    );
    // A negative value clamps to the same bound, and a NaN passes both of
    // .NET's comparisons and reaches the split — `NaN < current` is false, so it
    // takes the rise half and the health is NaN.
    let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, -50.0));
    assert_eq!(
        health_of(&scene),
        1.0,
        "osSetHealth(-50) did not clamp to 1"
    );
    let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, f32::NAN));
    assert!(
        health_of(&scene).is_nan(),
        "osSetHealth(NaN) did not take the rise half the pin's comparison gives"
    );
    // 13309 and 13311: a refused id, an absent presence and a child agent
    // reach no door and no write.
    for text in [NOT_A_UUID, ABSENT] {
        let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
        assert_eq!(
            scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, text, 50.0)),
            SceneAnswer::Value(SceneValue::Void),
            "osSetHealth did not answer the pin's nothing for {text}"
        );
        assert_eq!(
            health_of(&scene),
            HEALTH_DEFAULT,
            "osSetHealth wrote {text}"
        );
    }
    let mut scene = ossl_health_scene(&gate_allow("osSetHealth"), false);
    scene
        .presences
        .get_mut(&agent())
        .expect("the presence")
        .body
        .set_child(true);
    scene.scene_os_set_health(&call(SCENE_OS_SET_HEALTH, AGENT, 50.0));
    assert_eq!(
        health_of(&scene),
        HEALTH_DEFAULT,
        "osSetHealth wrote a child agent"
    );
}

#[test]
fn the_gate_refuses_every_call_the_shipped_config_denies() {
    // The master switch off refuses all six here, and the text is the pin's:
    // `OsslGate.cs` 118's, which D181 hands to the script as the kill. The pin
    // stops the script for four of the six only — the two deferred shims
    // (`SyscallShim.cs` 8402-8408, 8415-8421) throw their gate on a pool worker,
    // where `RunAsync`'s `try/finally` (1099-1105) completes the syscall and
    // `DrainAsyncQueue`'s catch (`PhloxExecutionScheduler.cs` 3509-3512) drops
    // it — and that mismatch is recorded and not closed:
    // `docs/found/Q532.md`'s second bullet. What this test proves is Ferroan's
    // refusal and its text, for every one of the six.
    for (func, name) in [
        (SCENE_OS_CAUSE_DAMAGE, "osCauseDamage"),
        (SCENE_OS_CAUSE_HEALING, "osCauseHealing"),
        (SCENE_OS_GET_HEALTH, "osGetHealth"),
        (SCENE_OS_GET_HEAL_RATE, "osGetHealRate"),
        (SCENE_OS_SET_HEALTH, "osSetHealth"),
        (SCENE_OS_SET_HEAL_RATE, "osSetHealRate"),
    ] {
        let mut scene = ossl_health_scene(GATE_SWITCH_OFF, true);
        let text = refusal(&mut scene, func, AGENT, 10.0);
        assert!(
            text.contains("All unsafe OSSL funtions disabled"),
            "the switch-off refusal for {name} is not the pin's text: {text}"
        );
    }
    // At the default threat level the two readers ask for `TlNone` (11867,
    // 14111) and pass, and the four that ask for High are refused with no
    // `Allow_` line — the shipped config's own stance, and refused here for all
    // four where the pin stops the script for two of them (the comment above).
    let scene = ossl_health_scene(GATE_DEFAULT, true);
    assert!(
        matches!(
            scene.scene_os_get_health(&call(SCENE_OS_GET_HEALTH, AGENT, 0.0)),
            SceneAnswer::Value(_)
        ),
        "the gate refused a TlNone reader at the default level"
    );
    assert!(
        matches!(
            scene.scene_os_get_heal_rate(&call(SCENE_OS_GET_HEAL_RATE, AGENT, 0.0)),
            SceneAnswer::Value(_)
        ),
        "the gate refused a TlNone reader at the default level"
    );
    for (func, name, value) in [
        (SCENE_OS_CAUSE_DAMAGE, "osCauseDamage", 10.0),
        (SCENE_OS_CAUSE_HEALING, "osCauseHealing", 10.0),
        (SCENE_OS_SET_HEALTH, "osSetHealth", 50.0),
        (SCENE_OS_SET_HEAL_RATE, "osSetHealRate", 50.0),
    ] {
        let mut scene = ossl_health_scene(GATE_DEFAULT, true);
        match os_call(&mut scene, func, AGENT, value) {
            SceneAnswer::Failed(text) => assert!(
                text.contains(name),
                "the threat-level refusal for {name} does not name it: {text}"
            ),
            other => panic!("the gate admitted {name} at the default level: {other:?}"),
        }
    }
    // A boolean `Allow_` line opens a High-threat call at the default level, which
    // is the form every admitting section above uses.
    let mut scene = ossl_health_scene(&gate_allow("osCauseDamage"), true);
    assert!(
        matches!(
            scene.scene_os_cause_damage(&call(SCENE_OS_CAUSE_DAMAGE, AGENT, 10.0)),
            SceneAnswer::Value(_)
        ),
        "the gate refused a call the section's own Allow line admits"
    );
    assert_eq!(health_of(&scene), 90.0, "the admitted call did not land");
}
