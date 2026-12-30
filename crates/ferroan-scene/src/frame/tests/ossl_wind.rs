// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q534's (P4.G18.5) proof of the three `os*` wind calls: every refusal the
//! pin's bodies carry, the weather's door on the write, and the answer each of
//! the module's throws folds to.
//!
//! The rig is the raw `Scene` [`super::super::scene_ossl_wind`] builds, not a
//! live region frame, because the three handlers are `Scene` methods and the
//! frame's dispatch adds nothing they read: `object_scene` stores the one part
//! the pin's `m_host` stands in for, the gate is the `Arc<OsslGate>` a region
//! installs from its own config, and the wind module is the region's own
//! [`crate::wind::WindModule`] built from the same config. No presence is
//! installed — no handler reads an avatar, and the write's door reads the
//! part's owner — and the estate rules the door reads are installed for the
//! part's owner, the two rules `Scene::may_change_wind` folds.
//!
//! The recording these mirror is `fixtures/script-oracle/ossl-wind.txt`, made
//! at Pin10 from the pin's own bodies; the Rust compare is
//! `frame/tests/ossl_wind_replay.rs`, which runs each section's script through
//! a script thread and dispatches through the frame's own arm list. What this
//! file adds is the shapes a recording cannot carry: a non-finite value, which
//! no LSL literal spells through the float the bridge carries, the estate
//! owner's own admission, and the missing-argument shapes the generated arm
//! cannot produce, and the two admissions the recorded sections reach only
//! through a seated caller or a handler-less region — the shipped grant's estate
//! tokens (`estate-manager` against `estate-line`) and the weather's door with
//! no permissions module subscribed (`unsubscribed`). Every value here is the
//! pin's, read off `LSLSystemAPI.cs`
//! 13604-13608, 13611-13620 and 13623-13629 at
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, with the two-argument
//! `OsslCheck` (11748-11749) routing each body's gate to `OsslGate.cs`
//! 121-128's parameterized `Check`, and the door is `WindVolumeRules.cs`
//! 144-148.

use super::*;

use ferroan_scripting::SceneArgs;

/// The ids this module names, in a block no other test in the crate uses.
const PART_ID: u128 = 0x534_0000_0000_0000_0010;
const OWNER_ID: u128 = 0x534_0000_0000_0000_0011;
const ESTATE_ID: u128 = 0x534_0000_0000_0000_0012;
const ITEM_ID: u128 = 0x534_0000_0000_0000_0100;

/// The gate a region holds with no config: Ferroan's own defaults, which agree
/// with the shipped ini on the two keys that decide these three — the master
/// switch on and `OSFunctionThreatLevel` at VeryLow. The name call asks for
/// `TlNone` and the two parameter calls for `TlVeryLow`, so the shipped
/// ceiling admits all three with no `Allow_` line at all: the constructor's
/// default `THREATLEVEL` control (`OsslGate.cs` 142) reads the ceiling at 210.
const GATE_DEFAULT: &str = "";

/// The master switch off (`AllowOSFunctions = false`, the throw inside
/// `check_call` at `OsslGate.cs` 123-124) at the shipped ceiling, which admits
/// both of this row's levels on its own, so a refusal here is the switch's and
/// not the level's: the switch runs before 125's `Test`.
const GATE_SWITCH_OFF: &str = "[OSSL]\nAllowOSFunctions = false\n";

/// The ceiling at None, the recording's `threat-none` section's own stance:
/// 210's `<=` admits the name call's `TlNone` at it and refuses the two
/// parameter calls' `TlVeryLow` with 211's ceiling text.
const GATE_THREAT_NONE: &str = "[OSSL]\nOSFunctionThreatLevel = None\n";

/// The estate-line section's gate: the boolean line opens the read at any
/// level (148's ALL, admitted at 214), the write's role tokens are the shipped
/// ini's own `ESTATE_MANAGER,ESTATE_OWNER`, and the name carries no line at
/// all, so the default control admits it at the ceiling.
const GATE_ROLE_TOKEN: &str =
    "[OSSL]\nAllow_osGetWindParam = true\nAllow_osSetWindParam = ESTATE_MANAGER,ESTATE_OWNER\n";

/// The `[Wind]` and `[Weather]` stances the tests name, each a config fragment
/// the builder parses beside the gate's. The first is the recording's ordinary
/// stance — the module on, the store on, the door shut for a caller holding no
/// role — and the second is the `weather-off` section's: the door skipped and
/// the write open. The third carries no `[Wind]` section at all, the shape the
/// pin's `RequestModuleInterface<IWindModule>()` answers null for and the
/// frame's disabled module converges on.
const WIND_ON: &str = "[Wind]\nenabled = true\n[Weather]\nenabled = true\n";
const WIND_ON_WEATHER_OFF: &str = "[Wind]\nenabled = true\n[Weather]\nenabled = false\n";
const NO_WIND_SECTION: &str = "[Weather]\nenabled = true\n";

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

/// A scene holding the pin's `m_host` — one part with one LSL script row
/// aboard — on the gate and the wind stance the test names, with the estate
/// rules the write's door reads installed for the part's owner: the manager
/// list holds the owner when `manager`, and the administrator rule answers the
/// owner when `god`. The estate owner is a stranger UUID either way, the
/// recording's own stance; the estate owner's own admission is installed by
/// the one test that names it.
fn wind_scene(gate: &str, wind: &str, manager: bool, god: bool) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = id(PART_ID);
    part.owner_id = id(OWNER_ID);
    let mut row = crate::xml::blank_item(1);
    row.item_id = id(ITEM_ID);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    // The rezzed script item's own owner, the part's, which is what the pin's
    // driver gives it after the rez and before the pump (`OsslWind.cs` 340):
    // the gate reads `item?.OwnerID ?? host.OwnerID` (`OsslGate.cs` 216), and a
    // row left at the zero UUID — which the pin's own `AddScript` helper leaves
    // (`TaskInventoryHelpers.cs` 146-150) — is a caller no region seats
    // (`EstateSettings.cs` 363-365). The rig carries the pin's fact so the
    // role tokens below read a caller the estate rules can answer for.
    row.owner_id = id(OWNER_ID);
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
    let config = ferroan_config::Config::parse(&format!("{gate}{wind}"))
        .expect("the section's config parses");
    scene.ossl = Arc::new(OsslGate::new(&config).expect("the section's gate reads"));
    scene.wind = crate::wind::WindModule::new(&config, "Test Region", None);
    let parcels =
        Arc::new(crate::parcels::ParcelMap::empty([256, 256]).expect("the rig's parcel map"));
    let owner = id(OWNER_ID);
    parcels.set_estate(
        Some(id(ESTATE_ID)),
        if manager { vec![owner] } else { Vec::new() },
        false,
    );
    parcels.set_administrator(Arc::new(move |agent| god && agent == owner));
    scene.parcels = Some(parcels);
    scene
}

/// The stored strength, read the way the recording's witness reads it: the
/// module's own `WindParamGet`, whose `Err` the handler folds to the zero.
fn strength_of(scene: &Scene) -> Result<f32, String> {
    scene.wind.wind_param_get("SimpleRandomWind", "strength")
}

/// One call: the texts and the floats the marker's own argument order carries.
fn call(func: i32, texts: &[Vec<u8>], floats: &[f32]) -> SceneCall {
    SceneCall {
        func,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(id(PART_ID)),
        item: Some(id(ITEM_ID)),
        args: SceneArgs {
            texts: texts.to_vec(),
            floats: floats.to_vec(),
            ..SceneArgs::default()
        },
    }
}

/// The name call, which carries no arguments at all.
fn name_call() -> SceneCall {
    call(SCENE_OS_WIND_ACTIVE_MODEL_PLUGIN_NAME, &[], &[])
}

/// The read call: the plugin and the parameter.
fn get_call(plugin: &str, param: &str) -> SceneCall {
    call(
        SCENE_OS_GET_WIND_PARAM,
        &[plugin.as_bytes().to_vec(), param.as_bytes().to_vec()],
        &[],
    )
}

/// The write call: the plugin and the parameter beside the value.
fn set_call(plugin: &str, param: &str, value: f32) -> SceneCall {
    call(
        SCENE_OS_SET_WIND_PARAM,
        &[plugin.as_bytes().to_vec(), param.as_bytes().to_vec()],
        &[value],
    )
}

/// The call `func`'s marker carries: the name takes no arguments, the read the
/// plugin and the parameter, the write both beside the value — the ordinary
/// arguments, so what a loop of these varies is the gate.
fn wind_request(func: i32) -> SceneCall {
    match func {
        SCENE_OS_WIND_ACTIVE_MODEL_PLUGIN_NAME => name_call(),
        SCENE_OS_GET_WIND_PARAM => get_call("SimpleRandomWind", "strength"),
        SCENE_OS_SET_WIND_PARAM => set_call("SimpleRandomWind", "strength", 3.5),
        other => panic!("not one of the three os wind ids: {other}"),
    }
}

/// The call `frame.rs`'s arm raises for `func`, so a test that names the three
/// ids reaches the handler it names. Dispatching on the id and not on the
/// caller is what makes the name in a loop mean the call: the gate tests below
/// iterate the ids, and either would prove one handler alone if `func` went
/// into [`wind_request`] and were never read back out. The arms are in the
/// name order `frame.rs` lists them.
fn os_call(scene: &mut Scene, request: &SceneCall) -> SceneAnswer {
    match request.func {
        SCENE_OS_GET_WIND_PARAM => scene.scene_os_get_wind_param(request),
        SCENE_OS_SET_WIND_PARAM => scene.scene_os_set_wind_param(request),
        SCENE_OS_WIND_ACTIVE_MODEL_PLUGIN_NAME => {
            scene.scene_os_wind_active_model_plugin_name(request)
        }
        other => panic!("not one of the three os wind ids: {other}"),
    }
}

/// The refusal text an answer carries, or a panic when the gate admitted the
/// call. The text is what the pin throws with `Check`'s 127 prefix, and
/// upstream's "funtions" spelling is kept as it is and not corrected here.
fn refusal(answer: SceneAnswer) -> String {
    match answer {
        SceneAnswer::Failed(text) => text.into_owned(),
        other => panic!("the gate admitted a call it refuses: {other:?}"),
    }
}

#[test]
fn the_name_answers_the_module_and_the_disabled_one() {
    // 13604-13608: the gate at `TlNone`, then the property — `WindModule.cs`
    // 639-651's active plugin's `Name`, and `SimpleRandomWind.cs` 52-55's
    // "SimpleRandomWind" is the pin's default model (WindModule.cs 57).
    let scene = wind_scene(GATE_DEFAULT, WIND_ON, false, false);
    assert_eq!(
        scene.scene_os_wind_active_model_plugin_name(&name_call()),
        SceneAnswer::Value(SceneValue::Text(b"SimpleRandomWind".to_vec())),
        "the name did not answer the default model's own"
    );
    // 13607: `?? string.Empty`. The frame owns its module for the region's
    // whole life, and the disabled one answers the empty name through the
    // empty plugin map, converging on the pin's null arm — the recording's
    // `no-wind-module` section's first say.
    let scene = wind_scene(GATE_DEFAULT, NO_WIND_SECTION, false, false);
    assert_eq!(
        scene.scene_os_wind_active_model_plugin_name(&name_call()),
        SceneAnswer::Value(SceneValue::Text(Vec::new())),
        "the disabled module did not answer the empty name"
    );
}

#[test]
fn the_read_answers_the_default_then_the_written_value() {
    // 13623-13629: the gate at `TlVeryLow`, then `WindParamGet` inside the
    // try whose catch answers `0f`. The default is the module's stored
    // `m_strength`, `SimpleRandomWind.cs` 43's 1.0 — the recording's `params`
    // section's first read.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
    assert_eq!(
        scene.scene_os_get_wind_param(&get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(1.0)),
        "the read did not answer the default strength"
    );
    // The write lands through the door the estate manager opens, and the next
    // read answers it — the section's own 3.5, which the recording's LSL
    // integer cast reads back truncated at 3 and this rig does not.
    scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 3.5));
    assert_eq!(
        scene.scene_os_get_wind_param(&get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(3.5)),
        "the read did not answer the written strength"
    );
}

#[test]
fn the_read_answers_zero_for_every_unresolved() {
    // Every case is the pin's catch answering `0f` (13628): the plugin's
    // `Unknown {0} parameter {1}` throw for the unknown parameter and for the
    // wrong case its own `==` comparison refuses (`SimpleRandomWind.cs`
    // 157-166), and the module's `Could not find plugin {0}` throw for the
    // unknown model — the recording's own `FerroanRecordingHasNoWindModel`, a
    // name real plugins do not carry — and for the two empties
    // (`WindModule.cs` 621-632).
    let scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
    for (plugin, param) in [
        ("SimpleRandomWind", "unknown-param"),
        ("SimpleRandomWind", "STRENGTH"),
        ("FerroanRecordingHasNoWindModel", "strength"),
        ("", "strength"),
        ("SimpleRandomWind", ""),
    ] {
        assert_eq!(
            scene.scene_os_get_wind_param(&get_call(plugin, param)),
            SceneAnswer::Value(SceneValue::Float(0.0)),
            "the read did not answer 0 for ({plugin}, {param})"
        );
    }
    // The disabled module answers the same `Err` through the empty plugin map,
    // converging on the null module's `return 0f` (13625) — the recording's
    // `no-wind-module` section's read.
    let scene = wind_scene(GATE_DEFAULT, NO_WIND_SECTION, true, false);
    assert_eq!(
        scene.scene_os_get_wind_param(&get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(0.0)),
        "the read did not answer 0 for the disabled module"
    );
}

#[test]
fn the_write_lands_through_every_open_door() {
    // 13618's door: with the store on, `WindVolumeAccess.MayChangeWind`
    // (`WindVolumeRules.cs` 144-148) admits the estate command holder —
    // `CanIssueEstateCommand(owner, false)` (867-880), which folds to the
    // estate owner or a manager — or a god (`IsGod`, 883-895). The recording
    // witnesses the manager (`params`, at 3.5) and the god (`god`, at 5.25);
    // the estate owner is the third admission and is installed here directly,
    // the pin's random estate owner matching no caller in every recorded
    // section.
    for (manager, god, estate_owner) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, manager, god);
        if estate_owner {
            scene
                .parcels
                .as_ref()
                .expect("the rig's parcels")
                .set_estate(Some(id(OWNER_ID)), Vec::new(), false);
        }
        scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 5.25));
        assert_eq!(
            strength_of(&scene),
            Ok(5.25),
            "the write did not land for (manager {manager}, god {god}, estate owner {estate_owner})"
        );
    }
    // With the store off the door is skipped and the call is open to every
    // script that passes the gate — the recording's `weather-off` section,
    // whose caller holds no estate role and whose write is the 7.5.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON_WEATHER_OFF, false, false);
    scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 7.5));
    assert_eq!(
        strength_of(&scene),
        Ok(7.5),
        "the weather-off write did not land"
    );
}

#[test]
fn the_write_is_refused_silently_when_the_door_is_shut() {
    // 13618: the body returns, the write never happens and the script goes on
    // — the answer is the pin's nothing, not a refusal, and the door's refusal
    // is silent on both sides. The recording's `refused` section: weather on,
    // no estate role, and the strength the section records is the default.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, false, false);
    assert_eq!(
        scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 9.0)),
        SceneAnswer::Value(SceneValue::Void),
        "the door's refusal did not answer the pin's nothing"
    );
    assert_eq!(
        strength_of(&scene),
        Ok(1.0),
        "the door's refusal landed a write"
    );
    // The read carries no door — 13623-13629 has no `MayChangeWind` — so it
    // answers the stored value while the write is refused.
    assert_eq!(
        scene.scene_os_get_wind_param(&get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(1.0)),
        "the read took the write's door"
    );
}

#[test]
fn the_write_swallows_what_the_module_refuses() {
    // 13619's catch swallows everything: the unknown model's `Could not find
    // plugin {0}` throw (`WindModule.cs` 600-618) and the plugin's own
    // no-default `switch` (`SimpleRandomWind.cs` 147-155) leave the value
    // unchanged, and a non-finite value is refused with the pin's own warning
    // (`WindModule.cs` 604-610). The pairs are the recording's `params`
    // section's own writes; an LSL script has no literal that spells a NaN
    // through the float the bridge carries, so the module doc records the
    // handler tests passing one directly.
    for (plugin, param, value) in [
        ("FerroanRecordingHasNoWindModel", "strength", 1.0),
        ("SimpleRandomWind", "no-such-param", 9.0),
        ("SimpleRandomWind", "strength", f32::NAN),
        ("SimpleRandomWind", "strength", f32::INFINITY),
        ("", "", 2.0),
    ] {
        let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
        assert_eq!(
            scene.scene_os_set_wind_param(&set_call(plugin, param, value)),
            SceneAnswer::Value(SceneValue::Void),
            "the swallowed write did not answer the pin's nothing for ({plugin}, {param})"
        );
        assert_eq!(
            strength_of(&scene),
            Ok(1.0),
            "the swallowed write for ({plugin}, {param}) landed"
        );
    }
    // The disabled module converges on the pin's null-module return (13615):
    // the swallowed `Err` is the same throw the pin's module never answers,
    // `RequestModuleInterface` being null there. The door stands open here so
    // what this witnesses is the frame's own swallow, and the 4.0 is the
    // recording's `no-wind-module` section's write.
    let mut scene = wind_scene(GATE_DEFAULT, NO_WIND_SECTION, true, false);
    scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 4.0));
    assert_eq!(
        strength_of(&scene),
        Err("Could not find plugin SimpleRandomWind".to_owned()),
        "the disabled module answered a write"
    );
}

#[test]
fn the_master_switch_stops_every_call_before_the_level() {
    // The switch's throw (`OsslGate.cs` 123-124) runs before 125's `Test`, so
    // the refusal names no function and no level, and the text is the pin's
    // with `check_call`'s prefix — upstream's "funtions" spelling kept as it
    // is. The recording's `master-off` section: the script's first call is the
    // name call, and it is where the script stopped.
    for func in [
        SCENE_OS_GET_WIND_PARAM,
        SCENE_OS_SET_WIND_PARAM,
        SCENE_OS_WIND_ACTIVE_MODEL_PLUGIN_NAME,
    ] {
        let mut scene = wind_scene(GATE_SWITCH_OFF, WIND_ON, false, false);
        let request = wind_request(func);
        assert_eq!(
            refusal(os_call(&mut scene, &request)),
            "OSSL Permission Error: All unsafe OSSL funtions disabled",
            "the switch-off refusal for {func} is not the pin's text"
        );
    }
}

#[test]
fn the_ceiling_admits_none_and_refuses_verylow() {
    // 210's `<=` admits the name call's `TlNone` at a ceiling of None — every
    // ceiling admits it, and here the ceiling is None itself — while the two
    // parameter calls' `TlVeryLow` is refused with 211's ceiling text through
    // `Check`'s 127 prefix, the two spaces after "denied." upstream's string
    // carries. The recording's `threat-none` section witnesses both halves:
    // the name's say is recorded before the kill, and the write's refusal
    // carries the text at the section's own 13.0.
    let mut scene = wind_scene(GATE_THREAT_NONE, WIND_ON, false, false);
    assert_eq!(
        os_call(&mut scene, &name_call()),
        SceneAnswer::Value(SceneValue::Text(b"SimpleRandomWind".to_vec())),
        "the ceiling refused the name call's TlNone at None"
    );
    assert_eq!(
        refusal(os_call(
            &mut scene,
            &get_call("SimpleRandomWind", "strength")
        )),
        "OSSL Permission Error: osGetWindParam permission denied.  Allowed threat level is None but function threat level is VeryLow",
        "the ceiling's refusal of the read is not the pin's text"
    );
    assert_eq!(
        refusal(os_call(
            &mut scene,
            &set_call("SimpleRandomWind", "strength", 13.0)
        )),
        "OSSL Permission Error: osSetWindParam permission denied.  Allowed threat level is None but function threat level is VeryLow",
        "the ceiling's refusal of the write is not the pin's text"
    );
}

#[test]
fn the_shipped_stance_admits_and_the_role_tokens_refuse_the_write() {
    // The shipped stance — no `[OSSL]` line at all — is the constructor's
    // default `THREATLEVEL` control (142): the ceiling admits the `TlNone`
    // name and both `TlVeryLow` calls at the shipped VeryLow. The recording's
    // `params` section runs every one of the three under it.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
    assert!(
        matches!(os_call(&mut scene, &name_call()), SceneAnswer::Value(_)),
        "the shipped stance refused the name call"
    );
    assert!(
        matches!(
            os_call(&mut scene, &get_call("SimpleRandomWind", "strength")),
            SceneAnswer::Value(_)
        ),
        "the shipped stance refused the read"
    );
    assert_eq!(
        os_call(&mut scene, &set_call("SimpleRandomWind", "strength", 3.5)),
        SceneAnswer::Value(SceneValue::Void),
        "the shipped stance refused the write"
    );
    // The estate-line section's gate: the boolean line opens the read at any
    // level (148's ALL, admitted at 214), and the write's role tokens are
    // unmet — the gate runs against `WindEstateWorld`, which reads the region's
    // own estate mirror, and the caller is not seated there and is not the
    // estate owner, so 229-232's estate reads find no matching caller and the
    // grant carries no `CREATORUUID`, leaving 240-241's bare token denial under
    // `Check`'s 127 prefix. The name carries no grant line at all and the
    // default control admits it at the ceiling. The 11.0 is the section's own
    // refused write, and the pin recorded it (`estate-line`, `param strength
    // 1` after the run — the write never landed).
    let mut scene = wind_scene(GATE_ROLE_TOKEN, WIND_ON, false, false);
    assert!(
        matches!(os_call(&mut scene, &name_call()), SceneAnswer::Value(_)),
        "the role-token gate refused the name call, which carries no grant line"
    );
    assert!(
        matches!(
            os_call(&mut scene, &get_call("SimpleRandomWind", "strength")),
            SceneAnswer::Value(_)
        ),
        "the boolean line did not admit the read"
    );
    assert_eq!(
        refusal(os_call(
            &mut scene,
            &set_call("SimpleRandomWind", "strength", 11.0)
        )),
        "OSSL Permission Error: osSetWindParam permission denied",
        "the role-token gate did not answer the bare token denial"
    );
}

#[test]
fn the_seated_caller_answers_the_shipped_grant_and_the_outsider_does_not() {
    // FIX 1. The shipped ini grants the setter to the estate manager and the
    // estate owner — `osslDefaultEnable.ini` 111, `ESTATE_MANAGER,ESTATE_OWNER`
    // under the `${OSSL|osslParcelOG}` macro, with the read open at 100 — and
    // `OsslGate.Test` reads both tokens through the world the caller supplies
    // (229-232), against the item owner where there is one (216). The pin's two
    // sections are the pair this test replays: `estate-manager` seats the caller
    // and the pin stored `3.5`; `estate-line` seats nobody and the pin refused
    // the write, keeping `1.0`. `GATE_ROLE_TOKEN` is that grant spelled out,
    // and the rig's script row carries the part's owner as the pin's driver
    // gives it after the rez (`OsslWind.cs` 340).
    //
    // The gate answered `NoWorld` before this row's fix, which grants no role
    // token, so the seated manager was refused the write the shipped ini
    // grants it. The world is `scene_ossl_wind::WindEstateWorld`, which reads
    // the region's own estate mirror.
    let mut seated = wind_scene(GATE_ROLE_TOKEN, WIND_ON, true, false);
    assert_eq!(
        os_call(&mut seated, &set_call("SimpleRandomWind", "strength", 3.5)),
        SceneAnswer::Value(SceneValue::Void),
        "the seated manager's write did not answer the pin's nothing"
    );
    assert_eq!(
        strength_of(&seated),
        Ok(3.5),
        "the seated manager's write did not land — the pin stored 3.5"
    );
    // The read opens at every level under the same ini's `true` (100), so it
    // answers for the seated caller and the seat moves only the write.
    assert_eq!(
        os_call(&mut seated, &get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(3.5)),
        "the seated caller's read did not answer the stored value"
    );

    // The grant's other half. The estate owner is admitted through
    // `ESTATE_OWNER`, which the world answers from `ParcelMap::estate_owner`
    // rather than from the manager list, so this caller holds no manager seat
    // and is the estate owner instead — the same `set_estate` the door's own
    // estate-owner admission uses above.
    let mut owner = wind_scene(GATE_ROLE_TOKEN, WIND_ON, false, false);
    owner
        .parcels
        .as_ref()
        .expect("the rig's parcels")
        .set_estate(Some(id(OWNER_ID)), Vec::new(), false);
    assert_eq!(
        os_call(&mut owner, &set_call("SimpleRandomWind", "strength", 3.5)),
        SceneAnswer::Value(SceneValue::Void),
        "the estate owner's write did not answer the pin's nothing"
    );
    assert_eq!(
        strength_of(&owner),
        Ok(3.5),
        "the estate owner's write did not land"
    );

    // The outsider, and the pin's `estate-line`: the same grant, the same
    // caller, no seat and no ownership — 240-241's bare token denial under
    // `Check`'s 127 prefix, and the write never happens.
    let mut outsider = wind_scene(GATE_ROLE_TOKEN, WIND_ON, false, false);
    assert_eq!(
        refusal(os_call(
            &mut outsider,
            &set_call("SimpleRandomWind", "strength", 3.5)
        )),
        "OSSL Permission Error: osSetWindParam permission denied",
        "the outsider's write was not refused with the bare token denial"
    );
    assert_eq!(strength_of(&outsider), Ok(1.0), "the refused write landed");
}

#[test]
fn the_handler_less_region_admits_the_write_the_facade_answers_true_for() {
    // FIX 2. `OSSL_Api.cs` 1701 opens the weather's door on
    // `WindVolumeAccess.MayChangeWind` (`WindVolumeRules.cs` 144-148), which
    // reads the scene permissions facade, and both of its events answer **true**
    // with no subscriber (`Scene.Permissions.cs` 878 and 894). A region with no
    // `DefaultPermissionsModule` therefore admits every caller that passes the
    // `[OSSL]` gate. The pin's `unsubscribed` section is that region — neither
    // handler subscribed, the caller holding no estate role — and the pin stored
    // `9.0`.
    //
    // The frame's state for a region with no permissions module is
    // `PermissionMode::NoModule`, under which `Scene::is_god` — the facade this
    // door reads — answers true without consulting the administrator rule. The
    // defect was reading `permissions_is_god` here instead, which keeps
    // `NoModule` on the folded rule as Q386 records, and it reported normal
    // completion while keeping `1.0`.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, false, false);
    // The pin subscribed nothing, so the rig installs no rule for the door to
    // read and puts the region in the state that means "no permissions module".
    scene.parcels = None;
    scene.permission_mode = PermissionMode::NoModule;
    assert_eq!(
        scene.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 9.0)),
        SceneAnswer::Value(SceneValue::Void),
        "the handler-less region's write did not answer the pin's nothing"
    );
    assert_eq!(
        strength_of(&scene),
        Ok(9.0),
        "the handler-less region did not store the value the pin stored"
    );

    // The same caller in a region that does hold the rules: the door reads a
    // rule that answers false and the write is refused silently, which is the
    // `refused` section and the shape `NoModule` must not converge on.
    let mut enforced = wind_scene(GATE_DEFAULT, WIND_ON, false, false);
    assert_eq!(
        enforced.scene_os_set_wind_param(&set_call("SimpleRandomWind", "strength", 9.0)),
        SceneAnswer::Value(SceneValue::Void),
        "the enforced region's refused write did not answer the pin's nothing"
    );
    assert_eq!(
        strength_of(&enforced),
        Ok(1.0),
        "the enforced region's refused write landed"
    );
}

#[test]
fn the_missing_arguments_answer_the_shapes_the_generated_arm_cannot_produce() {
    // The generated arm checked the marker's counts before the bridge ran, so
    // a call without its arguments is a shape that check cannot produce; the
    // handler answers it with a refusal of its own rather than a panic. The
    // gate stands open here, so the shape — not the gate — is what each case
    // witnesses.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
    assert_eq!(
        refusal(scene.scene_os_set_wind_param(&call(SCENE_OS_SET_WIND_PARAM, &[], &[]))),
        "osSetWindParam arrived without its plugin",
        "the write without its plugin is not refused as such"
    );
    assert_eq!(
        refusal(scene.scene_os_set_wind_param(&call(
            SCENE_OS_SET_WIND_PARAM,
            &[b"SimpleRandomWind".to_vec()],
            &[]
        ))),
        "osSetWindParam arrived without its parameter",
        "the write without its parameter is not refused as such"
    );
    assert_eq!(
        refusal(scene.scene_os_set_wind_param(&call(
            SCENE_OS_SET_WIND_PARAM,
            &[b"SimpleRandomWind".to_vec(), b"strength".to_vec()],
            &[]
        ))),
        "osSetWindParam arrived without its value",
        "the write without its value is not refused as such"
    );
    assert_eq!(
        refusal(scene.scene_os_get_wind_param(&call(SCENE_OS_GET_WIND_PARAM, &[], &[]))),
        "osGetWindParam arrived without its plugin",
        "the read without its plugin is not refused as such"
    );
    assert_eq!(
        refusal(scene.scene_os_get_wind_param(&call(
            SCENE_OS_GET_WIND_PARAM,
            &[b"SimpleRandomWind".to_vec()],
            &[]
        ))),
        "osGetWindParam arrived without its parameter",
        "the read without its parameter is not refused as such"
    );
}

#[test]
fn the_three_ids_reach_the_three_handlers() {
    // The three ids produce three different answers on one scene, and a
    // `func` that went in unread would fail one of them. The recording's
    // replay dispatches through `Scene::scene_call`, which reads the frame's
    // own arm list; this is the same three ids against the same three
    // handlers, and the write's landing is the tie that the id reached the
    // write handler and not another.
    let mut scene = wind_scene(GATE_DEFAULT, WIND_ON, true, false);
    assert_eq!(
        os_call(&mut scene, &name_call()),
        SceneAnswer::Value(SceneValue::Text(b"SimpleRandomWind".to_vec())),
        "the name id did not reach the name handler"
    );
    assert_eq!(
        os_call(&mut scene, &get_call("SimpleRandomWind", "strength")),
        SceneAnswer::Value(SceneValue::Float(1.0)),
        "the read id did not reach the read handler"
    );
    assert_eq!(
        os_call(&mut scene, &set_call("SimpleRandomWind", "strength", 3.5)),
        SceneAnswer::Value(SceneValue::Void),
        "the write id did not reach the write handler"
    );
    assert_eq!(
        strength_of(&scene),
        Ok(3.5),
        "the dispatched write did not land"
    );
}
