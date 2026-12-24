// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q461's fifteen day-cycle names against the pin's **branch order**, driven
//! through the frame's own request channel so the dispatch arms in `frame.rs`
//! are exercised and not only the handlers in
//! [`crate::frame::scene_sun_moon_day`].
//!
//! The row's recording has landed with it:
//! `fixtures/script-oracle/sun-moon-day.txt`, the pin's own `EnvironmentModule`
//! answers on the harness scene, digest-checked and replayed by
//! `crates/ferroan-scene/tests/sun_moon_day_recording.rs` — which is also where
//! the three times of day are taken, and why the fixture cannot carry them: the
//! pin's clock has no seam, so an instant derived from the run's clock would
//! move the file on every run. What is pinned here is the half the recording
//! cannot carry and the half that is this row's own decision rather than the
//! module's; [docs/found/Q461.md] records the measurements behind both:
//!
//! * the pin asks for the environment module **first** in all fifteen bodies
//!   (`LSLSystemAPI.cs` 10157-10168, 19666-19756 at Pin10 7dbaf74dd6), so the
//!   no-module fallback is answered without the host and a gone part is met
//!   only where a module is installed — every fallback case below runs with a
//!   gone owner on purpose;
//! * the three refusals are the pin's three throws and not one: a null host
//!   (which none of the fifteen guards), a null land channel (`m_landChannel`
//!   at `EnvironmentModule.cs` 989 and 999, reached only by the six
//!   position forms — the bodies that call `GetEnvironment(pos)` and a null environment (`GetRegionEnvironment`'s
//!   `m_scene.RegionEnvironment ?? m_DefaultEnv` at 1007-1010, which every
//!   region form dereferences and the six position forms reach one line
//!   earlier at 993;
//! * `llGetRegionDayLength` (19682-19687) and `llGetRegionDayOffset`
//!   (19689-19694) contain no `m_host` read at all, so they are the only two
//!   of the thirteen module-reading names a gone part still gets an answer
//!   from;
//! * `llGetRegionTimeOfDay` (1921-1926) is `return llGetTimeOfDay();` and the
//!   region's day offset plays no part in it, and `llGetRegionLightDir`
//!   (19749-19756) is `llGetRegionSunDirection` with a different fallback and
//!   the same `GetRegionSunDir(z)`.
//!
//! The module's own arithmetic is not re-pinned here: every value below the
//! fallbacks comes out of [`EnvironmentModule`]'s getters, which
//! `tests/environment_module_recording.rs` compares against the pin's
//! recording. This file's assertions are about which getter the frame reaches,
//! with which position, and what happens when the pin would have thrown.
//!
//! [docs/found/Q461.md]: ../../../../../docs/found/Q461.md

use super::*;
use ferroan_scripting::{SceneArgs, SessionId};

use crate::environment_module::EnvironmentModule;

/// The longest the replay waits for the frame's answer. The frame answers on
/// its own thread and these calls read no store, so this is a stall bound and
/// not a work bound.
const SUN_WAIT: Duration = Duration::from_secs(30);

/// The calling part, the gone part beside it and the region the module is
/// built for. Distinct per row: `0x4610` is Q461's block.
const SUN_ROOT: u128 = 0x4610_0001;
const SUN_GONE: u128 = 0x4610_0002;
const SUN_REGION: Uuid = Uuid::from_u128(0x4610_0003);

/// The part's placement. The offset is zero and the rotation the identity, so
/// [`PartPose::world_position`] — the pin's `GetWorldPosition()`
/// (`SceneObjectPart.cs` 2747-2752) term for term — is the group position and
/// the altitude the region forms read is 30.0.
const SUN_AT: [f32; 3] = [128.0, 128.0, 30.0];
const SUN_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The flat ground under the part. No call in this row samples it; the frame
/// wants a terrain like any other.
const SUN_GROUND: f32 = 20.0;

/// Four instants of one UTC day, the four the four-hour cycle turns on:
/// midnight, the last second before the wrap, the wrap itself, and 12:34:56
/// (`2026-06-01T00:00:00Z` is 1780272000).
const SUN_MIDNIGHT: i64 = 1_780_272_000;
const SUN_LAST_SECOND: i64 = 1_780_286_399;
const SUN_WRAP: i64 = 1_780_286_400;
const SUN_AFTERNOON: i64 = 1_780_317_296;

/// One stored part for the replay: a blank part with the given uuid at
/// [`SUN_AT`] under the identity, and no item — no call here runs a script.
fn sun_part(uuid: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = SUN_AT;
    part.rotation = SUN_IDENTITY;
    part.offset = [0.0; 3];
    part
}

/// A frame holding the one part over the flat terrain and the given parcels.
/// `None` is the startup window the pin's `m_landChannel` null stands in for:
/// the frame holds no parcel map until the region joins one
/// ([`crate::frame::scene_sun_moon_day`]'s `day_cycle_parcels`).
fn sun_frame(parcels: Option<crate::parcels::ParcelMap>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![SUN_GROUND; 256 * 256]);
    TerrainFrame::with_object_settings(
        Some(map),
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![sun_part(SUN_ROOT)],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn sun_call(func: i32, owner: u128) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(owner)),
        item: None,
        args: SceneArgs::default(),
    }
}

fn sun_answer(frame: &TerrainFrame, func: i32, owner: u128) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: sun_call(func, owner),
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(SUN_WAIT).expect("the frame did not answer")
}

/// Freeze the frame's wall clock at one of the four instants above. The day
/// cycle has no seam of its own — the pin reads `DateTime.UtcNow` inside
/// `GetDayFractionTime` (`EnvironmentModule.cs` 1016) and `llGetTimeOfDay`
/// reads it in the LSL layer — so the verification cell is what fixes the
/// instant, as it is for Q510's four unseamable "now" getters.
fn freeze(frame: &TerrainFrame, secs: i64) {
    frame.set_wallclock_override(Some(secs * 1_000_000_000));
}

/// An enabled module that has run nothing else: `Initialise` on the stock
/// config's cap value and no `RegionLoaded`, so both `region_env` and
/// `default_env` are still null and every environment lookup answers `None`.
/// This is the pin's pre-`RegionLoaded` state and the rig that reaches it —
/// production closes the window before logins, so no live script meets it and
/// the recording's rig is what holds it open.
fn bare_module() -> EnvironmentModule {
    let mut module = EnvironmentModule::new(SUN_REGION, "Q461 day cycle".to_owned());
    module.initialise(Some("localhost"));
    assert!(module.enabled(), "the cap gate enables on localhost");
    module
}

/// The same module after `RegionLoaded` (`EnvironmentModule.cs` 118-210) with
/// no store and no asset: the default resolves through the null-asset branch
/// to the fresh environment at 170, so `get_region_environment` answers the
/// pin's field initialisers — day length 14400, day offset 57600 — and the
/// region forms answer instead of refusing.
///
/// The load is async and the frame's answer is not: the runtime is built,
/// driven and dropped before the module is installed, because
/// [`Pending::blocking_wait`] panics on a tokio worker.
fn loaded_module() -> EnvironmentModule {
    let mut module = bare_module();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the load");
    runtime
        .block_on(module.region_loaded(None, |_id: Uuid| std::future::ready(None::<Vec<u8>>)))
        .expect("the load");
    drop(runtime);
    module
}

/// Install a module through the region's own door, the way startup does
/// (`ferroan-region`'s `startup.rs`), and wait for the frame to take it.
fn install(frame: &TerrainFrame, module: EnvironmentModule) {
    frame
        .set_environment_module(Arc::new(tokio::sync::Mutex::new(module)))
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers");
}

/// The one-parcel test cover with an environment cell on it. The cell is the
/// parcel's own `LandData.Environment`, parsed per lookup by
/// [`EnvironmentModule::get_environment_at`], and the pin's
/// `GetEnvironment(pos)` answers it ahead of the region's and the default
/// (`EnvironmentModule.cs` 987-994).
fn parcel_cell(cell: &str) -> crate::parcels::ParcelMap {
    let map = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    let local_id = map
        .at_metres(SUN_AT[0], SUN_AT[1])
        .expect("the cover")
        .local_id;
    let mut parcel = map.by_local_id(local_id).cloned().expect("the parcel");
    parcel.environment = Some(cell.to_owned());
    map.replaced(local_id, parcel).expect("the replacement")
}

/// The answer's value, or a panic naming the call: every assertion below is
/// about a value the pin answers and not about a refusal.
fn want_value<'a>(answer: &'a SceneAnswer, name: &str) -> &'a SceneValue {
    match answer {
        SceneAnswer::Value(value) => value,
        other => panic!("{name} did not answer a value: {other:?}"),
    }
}

fn want_int(answer: &SceneAnswer, name: &str) -> i32 {
    match want_value(answer, name) {
        SceneValue::Int(value) => *value,
        other => panic!("{name} is not an int: {other:?}"),
    }
}

fn want_float(answer: &SceneAnswer, name: &str) -> f32 {
    match want_value(answer, name) {
        SceneValue::Float(value) => *value,
        other => panic!("{name} is not a float: {other:?}"),
    }
}

fn want_vector(answer: &SceneAnswer, name: &str) -> [f32; 3] {
    match want_value(answer, name) {
        SceneValue::Vector(value) => *value,
        other => panic!("{name} is not a vector: {other:?}"),
    }
}

fn want_rotation(answer: &SceneAnswer, name: &str) -> [f32; 4] {
    match want_value(answer, name) {
        SceneValue::Rotation(value) => *value,
        other => panic!("{name} is not a rotation: {other:?}"),
    }
}

/// The answer is one of the pin's three throws, and it is the one named. The
/// three carry different words because the pin throws three different things
/// out of three different lines, and a readout that collapsed them would not
/// say which of the frame's states a script met.
fn want_refusal(answer: &SceneAnswer, name: &str, reason: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert!(
            text.starts_with(name) && text.contains(reason),
            "{name} refused with the wrong words: {text}"
        ),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// The pin's null host: the body dereferences `m_host` with no check, so the
/// engine stops the script.
const THROWN_HOST: &str = "the calling part is gone";
/// The pin's null land channel: `GetEnvironment` reaches
/// `m_landChannel.GetLandObject` at 989 and 999 with no null check.
const THROWN_LAND: &str = "the region holds no land channel";
/// The pin's null environment: `GetRegionEnvironment`'s `??` answers null
/// before `RegionLoaded` resolves the default, and every region-form getter
/// dereferences it.
const THROWN_ENVIRONMENT: &str = "the environment module holds no environment";

/// The thirteen module-reading names in the pin's own order — `llGetSunDirection`
/// first at 10157, the Tier 1 banner's twelve from 19668 — each beside its
/// `hostless` flag, true for a body that reads no `m_host` at all. Only
/// `llGetRegionDayLength` (19682-19687) and `llGetRegionDayOffset`
/// (19689-19694) are, and they are the only two of the thirteen a gone
/// part is not refused by.
const MODULE_READING: [(i32, &str, bool); 13] = [
    (SCENE_GET_SUN_DIRECTION, "llGetSunDirection", false),
    (SCENE_GET_DAY_LENGTH, "llGetDayLength", false),
    (SCENE_GET_DAY_OFFSET, "llGetDayOffset", false),
    (SCENE_GET_REGION_DAY_LENGTH, "llGetRegionDayLength", true),
    (SCENE_GET_REGION_DAY_OFFSET, "llGetRegionDayOffset", true),
    (SCENE_GET_MOON_DIRECTION, "llGetMoonDirection", false),
    (SCENE_GET_MOON_ROTATION, "llGetMoonRotation", false),
    (SCENE_GET_SUN_ROTATION, "llGetSunRotation", false),
    (
        SCENE_GET_REGION_SUN_DIRECTION,
        "llGetRegionSunDirection",
        false,
    ),
    (
        SCENE_GET_REGION_SUN_ROTATION,
        "llGetRegionSunRotation",
        false,
    ),
    (
        SCENE_GET_REGION_MOON_DIRECTION,
        "llGetRegionMoonDirection",
        false,
    ),
    (
        SCENE_GET_REGION_MOON_ROTATION,
        "llGetRegionMoonRotation",
        false,
    ),
    (SCENE_GET_REGION_LIGHT_DIR, "llGetRegionLightDir", false),
];

/// With no module installed every one of the fifteen answers the LSL layer's
/// own fallback, and the owner is a part no live part carries: the pin asks
/// for the module first in all fifteen bodies, so the fallback is reached
/// without `m_host` and a gone part changes nothing. A fallback that moved
/// with the host would mean the frame read the position before the module.
#[test]
// The pin's `0.7071068f` is one ulp above `f32::consts::FRAC_1_SQRT_2`
// (0x3f3504f4 against 0x3f3504f3), so the lint's suggested constant would
// move the answer's bits; see `scene_get_region_light_dir`.
#[allow(clippy::approx_constant)]
fn the_fifteen_fallbacks_are_the_pins_and_never_reach_the_host() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    freeze(&frame, SUN_MIDNIGHT);

    // The two clock names, which read no module at all.
    assert_eq!(
        want_float(
            &sun_answer(&frame, SCENE_GET_TIME_OF_DAY, SUN_GONE),
            "llGetTimeOfDay"
        ),
        0.0
    );
    assert_eq!(
        want_float(
            &sun_answer(&frame, SCENE_GET_REGION_TIME_OF_DAY, SUN_GONE),
            "llGetRegionTimeOfDay"
        ),
        0.0
    );

    for (func, name, _) in MODULE_READING {
        let answer = sun_answer(&frame, func, SUN_GONE);
        match name {
            // `llGetSunDirection` computes its own angle at midnight:
            // `hours` is 0.0, `angle` is 0.0, so the vector is the pin's
            // `(cos 0, sin 0, 0.4f)` exactly. Its length is 1.0770 and not 1 —
            // nothing in the body normalises it — which
            // `the_sun_direction_fallback_is_not_normalised` pins.
            "llGetSunDirection" => {
                assert_eq!(want_vector(&answer, name), [1.0, 0.0, 0.4]);
            }
            "llGetSunRotation"
            | "llGetMoonRotation"
            | "llGetRegionSunRotation"
            | "llGetRegionMoonRotation" => {
                assert_eq!(want_rotation(&answer, name), SUN_IDENTITY);
            }
            "llGetMoonDirection" | "llGetRegionMoonDirection" | "llGetRegionSunDirection" => {
                assert_eq!(want_vector(&answer, name), [0.0; 3]);
            }
            "llGetRegionLightDir" => {
                assert_eq!(want_vector(&answer, name), [0.0, 0.7071068, 0.7071068]);
            }
            "llGetDayLength" | "llGetRegionDayLength" => {
                assert_eq!(want_int(&answer, name), 14400);
            }
            "llGetDayOffset" | "llGetRegionDayOffset" => {
                assert_eq!(want_int(&answer, name), 57600);
            }
            other => panic!("the table names a call this test does not know: {other}"),
        }
    }
}

/// `llGetTimeOfDay`'s four-hour cycle and the wrap at its end, and
/// `llGetRegionTimeOfDay`'s identity with it: the region body is
/// `return llGetTimeOfDay();` (`LSLSystemAPI.cs` 1921-1926) and nothing else,
/// so the region's day offset is not applied and the two answer the same
/// number at every instant. 03:59:59 is 14399 s into the day, 04:00:00 is
/// 14400 and wraps to 0, and 12:34:56 is 45296 less 43200.
#[test]
fn the_time_of_day_pair_wraps_the_four_hour_day_and_agrees() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    let cases: [(i64, f32); 4] = [
        (SUN_MIDNIGHT, 0.0),
        (SUN_LAST_SECOND, 14399.0),
        (SUN_WRAP, 0.0),
        (SUN_AFTERNOON, 2096.0),
    ];
    for (secs, want) in cases {
        freeze(&frame, secs);
        let name = format!("{secs}");
        let local = sun_answer(&frame, SCENE_GET_TIME_OF_DAY, SUN_ROOT);
        let region = sun_answer(&frame, SCENE_GET_REGION_TIME_OF_DAY, SUN_ROOT);
        assert_eq!(
            want_float(&local, "llGetTimeOfDay"),
            want,
            "the day's seconds at {name}"
        );
        assert_eq!(
            want_float(&region, "llGetRegionTimeOfDay"),
            want_float(&local, "llGetTimeOfDay"),
            "the region body is one call to the local one at {name}"
        );
    }
}

/// The day offset moves the module's day fraction and not the clock's
/// seconds: with a loaded module whose offset is the pin's 57600, the two
/// time-of-day names still answer the wall clock while `llGetDayOffset`
/// answers the environment's field. The two quantities are different and the
/// pin keeps them apart — `GetRegionDayFractionTime` (1021-1024) is the
/// offset-bearing one and no LSL name in this row reaches it.
#[test]
fn the_day_offset_moves_the_module_and_not_the_clock() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    install(&frame, loaded_module());
    freeze(&frame, SUN_MIDNIGHT);

    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_DAY_OFFSET, SUN_ROOT),
            "llGetDayOffset"
        ),
        57600,
        "the module answers the environment's offset"
    );
    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_REGION_DAY_OFFSET, SUN_ROOT),
            "llGetRegionDayOffset"
        ),
        57600
    );
    assert_eq!(
        want_float(
            &sun_answer(&frame, SCENE_GET_TIME_OF_DAY, SUN_ROOT),
            "llGetTimeOfDay"
        ),
        0.0,
        "the clock's seconds are the clock's and the offset does not touch them"
    );
    assert_eq!(
        want_float(
            &sun_answer(&frame, SCENE_GET_REGION_TIME_OF_DAY, SUN_ROOT),
            "llGetRegionTimeOfDay"
        ),
        0.0
    );
}

/// A gone part is refused by the eleven module-reading names that read the host
/// and answered for by the two that read none. The module is loaded, so the
/// refusal is the host's and not the environment's, and
/// `llGetRegionDayLength` and `llGetRegionDayOffset` — whose bodies contain no
/// `m_host` read at all (19682-19687, 19689-19694) — answer the region's day
/// cycle like any other caller. The other two of the fifteen are out of the
/// loop: the time-of-day pair reads no host gone or live, and is asserted
/// below.
#[test]
fn a_gone_part_is_refused_by_the_eleven_and_answered_for_by_the_two() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    install(&frame, loaded_module());
    freeze(&frame, SUN_MIDNIGHT);

    for (func, name, hostless) in MODULE_READING {
        let answer = sun_answer(&frame, func, SUN_GONE);
        if hostless {
            let want = if name == "llGetRegionDayLength" {
                14400
            } else {
                57600
            };
            assert_eq!(
                want_int(&answer, name),
                want,
                "{name} reads no host, so a gone part still gets the region's answer"
            );
        } else {
            want_refusal(&answer, name, THROWN_HOST);
        }
    }

    // The two clock names read no host either, gone or not.
    assert_eq!(
        want_float(
            &sun_answer(&frame, SCENE_GET_TIME_OF_DAY, SUN_GONE),
            "llGetTimeOfDay"
        ),
        0.0
    );
}

/// The parcel's own environment answers the position forms and the region
/// form refuses: the pin's `GetEnvironment(pos)` reads the parcel's land data
/// first (987-994) and `GetRegionEnvironment` (1007-1010) never does, so a
/// part standing on a parcel with its own environment answers that parcel's
/// day cycle from `llGetDayLength` and the **region's** — or, here, nothing —
/// from `llGetRegionDayLength`, in the same script at the same instant. The
/// module is the bare one, so the region's is null and the region form throws.
#[test]
fn the_parcel_answers_the_position_forms_and_the_region_form_refuses() {
    let frame = sun_frame(Some(parcel_cell(
        r#"{"day_length":9000,"day_offset":1234}"#,
    )));
    install(&frame, bare_module());
    freeze(&frame, SUN_MIDNIGHT);

    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_DAY_LENGTH, SUN_ROOT),
            "llGetDayLength"
        ),
        9000,
        "the parcel's day length, not the fallback's 14400"
    );
    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_DAY_OFFSET, SUN_ROOT),
            "llGetDayOffset"
        ),
        1234,
        "the parcel's day offset, not the fallback's 57600"
    );
    for (func, name) in [
        (SCENE_GET_SUN_DIRECTION, "llGetSunDirection"),
        (SCENE_GET_SUN_ROTATION, "llGetSunRotation"),
        (SCENE_GET_MOON_DIRECTION, "llGetMoonDirection"),
        (SCENE_GET_MOON_ROTATION, "llGetMoonRotation"),
    ] {
        let answer = sun_answer(&frame, func, SUN_ROOT);
        assert!(
            matches!(answer, SceneAnswer::Value(_)),
            "{name} did not answer from the parcel's environment: {answer:?}"
        );
    }

    for (func, name) in [
        (SCENE_GET_REGION_DAY_LENGTH, "llGetRegionDayLength"),
        (SCENE_GET_REGION_DAY_OFFSET, "llGetRegionDayOffset"),
        (SCENE_GET_REGION_SUN_DIRECTION, "llGetRegionSunDirection"),
        (SCENE_GET_REGION_SUN_ROTATION, "llGetRegionSunRotation"),
        (SCENE_GET_REGION_MOON_DIRECTION, "llGetRegionMoonDirection"),
        (SCENE_GET_REGION_MOON_ROTATION, "llGetRegionMoonRotation"),
        (SCENE_GET_REGION_LIGHT_DIR, "llGetRegionLightDir"),
    ] {
        want_refusal(
            &sun_answer(&frame, func, SUN_ROOT),
            name,
            THROWN_ENVIRONMENT,
        );
    }
}

/// A loaded module answers the region forms, and the position forms fall
/// through to the same environment when no parcel carries one:
/// `GetEnvironment`'s `??` chain (987-994) ends at `m_scene.RegionEnvironment
/// ?? m_DefaultEnv`, which is the default the null-asset branch resolved at
/// 170. So `llGetDayLength` answers 14400 by fall-through here and by the
/// LSL layer's literal with no module at all — the same number by two routes,
/// and the arm below it is what says which one ran.
#[test]
fn the_loaded_module_answers_the_region_forms_and_the_position_forms_fall_through() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    install(&frame, loaded_module());
    freeze(&frame, SUN_MIDNIGHT);

    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_REGION_DAY_LENGTH, SUN_ROOT),
            "llGetRegionDayLength"
        ),
        14400
    );
    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_REGION_DAY_OFFSET, SUN_ROOT),
            "llGetRegionDayOffset"
        ),
        57600
    );
    for (func, name, _) in MODULE_READING {
        let answer = sun_answer(&frame, func, SUN_ROOT);
        assert!(
            matches!(answer, SceneAnswer::Value(_)),
            "{name} refused with a loaded module and a live part: {answer:?}"
        );
    }
}

/// A module installed and holding no environment refuses all thirteen, and the
/// words name the environment and not the land channel: the parcel map is
/// present, the parcel at the part carries no environment of its own, and the
/// region and the default are both null, so `GetEnvironment(pos)` ends at the
/// same `m_scene.RegionEnvironment ?? m_DefaultEnv` (993) the region forms read
/// at 1007-1010 and answers null out of it. The live part rules the host out.
#[test]
fn a_module_with_no_environment_refuses_all_thirteen_on_the_same_null() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    install(&frame, bare_module());
    freeze(&frame, SUN_MIDNIGHT);

    for (func, name, _) in MODULE_READING {
        want_refusal(
            &sun_answer(&frame, func, SUN_ROOT),
            name,
            THROWN_ENVIRONMENT,
        );
    }
}

/// The order of the two checks inside one position form: with no parcel map at
/// all, the six refuse on the **land channel** and not on the environment,
/// because the pin's `GetEnvironment` dereferences `m_landChannel` at 989
/// before it reaches the `??` at 993. The seven region forms never reach the
/// map, so they refuse on the environment in the same frame at the same
/// instant — which is the witness that the two wordings are two states and not
/// one.
#[test]
fn the_land_channel_is_measured_before_the_environment() {
    let frame = sun_frame(None);
    install(&frame, bare_module());
    freeze(&frame, SUN_MIDNIGHT);

    for (func, name) in [
        (SCENE_GET_DAY_LENGTH, "llGetDayLength"),
        (SCENE_GET_DAY_OFFSET, "llGetDayOffset"),
        (SCENE_GET_SUN_DIRECTION, "llGetSunDirection"),
        (SCENE_GET_SUN_ROTATION, "llGetSunRotation"),
        (SCENE_GET_MOON_DIRECTION, "llGetMoonDirection"),
        (SCENE_GET_MOON_ROTATION, "llGetMoonRotation"),
    ] {
        want_refusal(&sun_answer(&frame, func, SUN_ROOT), name, THROWN_LAND);
    }
    for (func, name, _) in MODULE_READING {
        if !name.starts_with("llGetRegion") {
            continue;
        }
        want_refusal(
            &sun_answer(&frame, func, SUN_ROOT),
            name,
            THROWN_ENVIRONMENT,
        );
    }
}

/// A frame holding no parcel map refuses the six position forms and not the
/// region forms': the region bodies never reach the land channel, so the map
/// is out of their picture entirely. This is the pin's `m_landChannel` null
/// before `RegionLoaded` assigned it (144), and the frame's own startup
/// window is the state that stands in for it.
#[test]
fn a_frame_with_no_parcel_map_refuses_the_six_position_forms_only() {
    let frame = sun_frame(None);
    install(&frame, loaded_module());
    freeze(&frame, SUN_MIDNIGHT);

    for (func, name) in [
        (SCENE_GET_DAY_LENGTH, "llGetDayLength"),
        (SCENE_GET_DAY_OFFSET, "llGetDayOffset"),
        (SCENE_GET_SUN_DIRECTION, "llGetSunDirection"),
        (SCENE_GET_SUN_ROTATION, "llGetSunRotation"),
        (SCENE_GET_MOON_DIRECTION, "llGetMoonDirection"),
        (SCENE_GET_MOON_ROTATION, "llGetMoonRotation"),
    ] {
        want_refusal(&sun_answer(&frame, func, SUN_ROOT), name, THROWN_LAND);
    }

    for (func, name, _) in MODULE_READING {
        if name.starts_with("llGetRegion")
            && !name.ends_with("DayLength")
            && !name.ends_with("DayOffset")
        {
            let answer = sun_answer(&frame, func, SUN_ROOT);
            assert!(
                matches!(answer, SceneAnswer::Value(_)),
                "{name} read the parcel map the region forms never reach: {answer:?}"
            );
        }
    }
}

/// A day length of zero is the pin's and not a refusal: `GetDayLength`
/// answers the field (1027-1030), so `llGetDayLength` answers `0`, and the
/// day fraction's `x % 0.0` is NaN, which OpenMetaverse's `Utils.Clamp`
/// answers as its maximum — `1.0f`, not a throw (`EnvironmentModule.cs`
/// 1013-1018). The clamp's shape and the NaN answer are Q569c's measurement
/// and not this row's, and the witness is in the tree beside it:
/// `the_day_fraction_is_the_pins_formula_with_its_clamp` in
/// `crates/ferroan-scene/src/environment_module.rs` asserts the fraction is
/// 1.0 at a zero day length, and the fixture case `getter-clamp-zero-length`
/// (`fixtures/environment-module/module.json`, described in that folder's
/// `README.md`) records the same probe at `{"day_length":0,"day_offset":57600}`.
/// This test asserts neither figure again — it asserts that the four
/// direction and rotation names answer a value rather than refuse, which is
/// the row's own question. The direction then answers the module's own
/// refusal default, because a fresh environment carries no sky track.
#[test]
fn a_zero_day_length_is_the_pins_answer_and_not_a_refusal() {
    let frame = sun_frame(Some(parcel_cell(r#"{"day_length":0,"day_offset":0}"#)));
    install(&frame, bare_module());
    freeze(&frame, SUN_MIDNIGHT);

    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_DAY_LENGTH, SUN_ROOT),
            "llGetDayLength"
        ),
        0
    );
    assert_eq!(
        want_int(
            &sun_answer(&frame, SCENE_GET_DAY_OFFSET, SUN_ROOT),
            "llGetDayOffset"
        ),
        0
    );
    for (func, name) in [
        (SCENE_GET_SUN_DIRECTION, "llGetSunDirection"),
        (SCENE_GET_SUN_ROTATION, "llGetSunRotation"),
        (SCENE_GET_MOON_DIRECTION, "llGetMoonDirection"),
        (SCENE_GET_MOON_ROTATION, "llGetMoonRotation"),
    ] {
        let answer = sun_answer(&frame, func, SUN_ROOT);
        assert!(
            matches!(answer, SceneAnswer::Value(_)),
            "a zero day length is the pin's NaN-through-clamp case and not a throw: {name} gave {answer:?}"
        );
    }
}

/// `llGetRegionLightDir` (19749-19756) is `llGetRegionSunDirection` (19717-19723)
/// under the pin's own comment "Dominant light direction = sun direction for
/// the region": the same `GetRegionSunDir(z)` with a different fallback. So
/// with a module installed the two answer the same vector, and with none
/// installed they answer two different ones — `[0, 0.7071068, 0.7071068]`, a
/// unit vector on the 45-degree diagonal, against `Vector3.Zero`. Neither
/// reads `RegionLightShareData`, so a region whose light share differs from
/// its sun answers the sun here.
#[test]
// The same literal, and the assertion below proves it is the pin's and not
// the constant's.
#[allow(clippy::approx_constant)]
fn the_region_light_dir_is_the_region_sun_directions_alias() {
    let with_module = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    install(&with_module, loaded_module());
    freeze(&with_module, SUN_MIDNIGHT);
    assert_eq!(
        want_vector(
            &sun_answer(&with_module, SCENE_GET_REGION_LIGHT_DIR, SUN_ROOT),
            "llGetRegionLightDir"
        ),
        want_vector(
            &sun_answer(&with_module, SCENE_GET_REGION_SUN_DIRECTION, SUN_ROOT),
            "llGetRegionSunDirection"
        ),
        "the light dir is the sun dir with a different fallback and nothing else"
    );

    let without = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    freeze(&without, SUN_MIDNIGHT);
    let light = want_vector(
        &sun_answer(&without, SCENE_GET_REGION_LIGHT_DIR, SUN_ROOT),
        "llGetRegionLightDir",
    );
    let sun = want_vector(
        &sun_answer(&without, SCENE_GET_REGION_SUN_DIRECTION, SUN_ROOT),
        "llGetRegionSunDirection",
    );
    assert_eq!(light, [0.0, 0.7071068, 0.7071068]);
    assert_eq!(sun, [0.0; 3]);
    assert_ne!(light, sun);

    // The pin's truncated decimal is one ulp above the nearest `f32` to
    // 1/sqrt(2), so the two are not interchangeable and the port keeps the
    // pin's bits. Measured: `0.7071068f32` is `0x3f3504f4` and
    // `f32::consts::FRAC_1_SQRT_2 as f32` is `0x3f3504f3`.
    assert_ne!(0.7071068f32, std::f64::consts::FRAC_1_SQRT_2 as f32);
    // And the diagonal is a unit vector to within 6.8e-8 and not exactly one:
    // the two literals' exact length is 1.000000067179426, which an `f32`
    // square root rounds back to 1.0. The pin's bits are kept and its rounded
    // length is not claimed.
    let exact = (2.0 * f64::from(light[1]) * f64::from(light[1])).sqrt();
    assert!((exact - 1.0).abs() < 1e-7, "the diagonal's length: {exact}");
    assert_ne!(exact, 1.0);
}

/// `llGetSunDirection`'s no-module fallback is not normalised. The pin builds
/// `(cos angle, sin angle, 0.4f)` and returns it (10157-10168), so at midnight
/// — where `hours` is 0.0 and the angle exactly 0.0 — the answer is
/// `[1.0, 0.0, 0.4]` and its length is 1.0770, not 1. A script that treats the
/// answer as a unit vector is wrong against the pin, and this is the row's
/// evidence that the port does not quietly normalise it.
#[test]
fn the_sun_direction_fallback_is_not_normalised() {
    let frame = sun_frame(Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)));
    freeze(&frame, SUN_MIDNIGHT);
    let direction = want_vector(
        &sun_answer(&frame, SCENE_GET_SUN_DIRECTION, SUN_ROOT),
        "llGetSunDirection",
    );
    assert_eq!(direction, [1.0, 0.0, 0.4]);
    let squared: f32 = direction
        .iter()
        .map(|component| component * component)
        .sum();
    assert_ne!(
        squared, 1.0,
        "the fallback is the pin's unnormalised vector"
    );
    assert!(
        (squared - 1.16).abs() < 1e-6,
        "the squared length is 1 + 0.4 squared, which is 1.16: {squared}"
    );
    let length = f64::from(squared).sqrt();
    assert!(
        (length - 1.0770329614).abs() < 1e-6,
        "the pin's length is sqrt(1.16), not 1: {length}"
    );
}
