// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q547's four apparent-time names through the frame's own request channel, so
//! the dispatch arms in `frame.rs` are exercised and not only the handlers in
//! [`crate::frame::scene_apparent_time`].
//!
//! What is pinned here is the wiring and the row's one decision, and not the
//! arithmetic: the two bodies and the rendering are
//! [`ferroan_scripting::apparent_time_seconds`] and
//! [`ferroan_scripting::apparent_time_string`], their own unit tests fix at the
//! C# types, and the pin's answers at the recording's five fixed clocks are
//! `crates/ferroan-scene/tests/apparent_time_recording.rs` against
//! `fixtures/script-oracle/apparent-time.txt`. [docs/found/Q547.md] records the
//! reading behind both.
//!
//! * **The module is asked for first and its absence is not a refusal.** All
//!   four bodies open `OsslCheck(); float f = OsslDayFraction();` with
//!   `OsslDayFraction` (`LSLSystemAPI.cs` 14116 at Pin10 7dbaf74dd6) ending
//!   `?? -1f`, so a region with no environment module is answered with `0f`,
//!   `"00:00:00"` or `"0:00:00 AM"` and the script keeps running. Every
//!   fallback case below runs with a gone owner on purpose: the body holds no
//!   `m_host`, so a gone part changes nothing, and a fallback that moved with
//!   the host would mean the frame read the position before the module.
//! * **The one refusal is the pin's throw.** `GetRegionDayFractionTime`
//!   (`EnvironmentModule.cs` 1021-1024) is `GetDayFractionTime(GetRegionEnvironment())`
//!   and the callee reads `env.DayLength` off the result with no null check, so
//!   a module installed and never loaded stops the script. The window is
//!   `AddRegion` (108-116) having registered the module and `RegionLoaded`
//!   (118-210) not having run yet, which production closes before logins and
//!   the rig is what holds open.
//! * **Neither pair reads the calling part's parcel.** That is the row's
//!   decision and the pin's own comment: the doc comment at 14130 says the
//!   region pair is "The same value as osGetApparentTime under EEP (one region
//!   day)", and all four reach `GetRegionEnvironment` (1007-1010) — `m_scene.RegionEnvironment
//!   ?? m_DefaultEnv` — and never `GetEnvironment(Vector3)` (987-994) or
//!   `GetEnvironment(x, y)` (997-1004), the two parcel-lookup forms. The test
//!   below stands the part on a parcel that carries an environment cell of its
//!   own and asserts all four names answer the **region's** day.
//! * **The two float names are one function apart and so are the two string
//!   names**, which is what the pin's two-lines-each means: at one frozen
//!   instant the region pair and the non-region pair answer the same value, and
//!   the string's fields are the same reading the float's seconds are.
//!
//! [docs/found/Q547.md]: ../../../../../docs/found/Q547.md

use super::*;
use ferroan_scripting::{SceneArgs, SessionId};

use crate::environment_module::EnvironmentModule;

/// The longest the replay waits for the frame's answer. The frame answers on
/// its own thread and these calls read no store, so this is a stall bound and
/// not a work bound.
const APPARENT_WAIT: Duration = Duration::from_secs(30);

/// The calling part, the gone part beside it and the region the module is built
/// for. Distinct per row: `0x5470` is Q547's block, the one the four binding
/// ids 54700-54703 sit in.
const APPARENT_ROOT: u128 = 0x5470_0001;
const APPARENT_GONE: u128 = 0x5470_0002;
const APPARENT_REGION: Uuid = Uuid::from_u128(0x5470_0003);

/// The part's placement. The four names read no position, so the offset and the
/// rotation are the identity and the altitude is only there because the frame
/// wants a part like any other.
const APPARENT_AT: [f32; 3] = [128.0, 128.0, 30.0];
const APPARENT_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The flat ground under the part. No call in this row samples it.
const APPARENT_GROUND: f32 = 20.0;

/// The region's day this test installs: the length and the offset Q461's rig
/// sets (`tools/script-oracle/Sets/SunMoonDay.cs` 122-123, `7200` and `1800`),
/// taken for the reason the four instants below need one — a 7200-second day
/// makes `((now + 1800) % 7200) / 7200` an exact quarter at each of them, so
/// the four answers are round numbers and not a solved fraction. **This row's
/// recording does not run that cycle.** Its rig installs
/// `ApparentTimeFrozenDayLength = int.MaxValue` with an offset solved per
/// section (`tools/script-oracle/Sets/ApparentTime.cs` 214-226, whose own note
/// says "Q461's two day cycles are the pair this replaces"), and
/// `fixtures/script-oracle/apparent-time.txt` carries no `7200` at all. What
/// the two share is the meaning of a fraction — a fraction of one region day,
/// which the pin scales by `86400f` for the seconds and by `24f` for the
/// rendered clock — and not a cycle length.
const APPARENT_DAY_LENGTH: i32 = 7200;
const APPARENT_DAY_OFFSET: i32 = 1800;

/// Four instants of one UTC day over the two above, each landing the day
/// fraction on an exact quarter: `((now + 1800) % 7200) / 7200` is 0, 0.25,
/// 0.5 and 0.75 at these four and nowhere between them moves. They are
/// midnight, six in the morning, noon and six in the evening of the *rendered*
/// day — `24f * f` — which is what the four names report, and they are not the
/// same instants as Q461's four, which turn on a four-hour cycle.
/// `2026-06-01T00:00:00Z` is 1780272000.
const APPARENT_MIDNIGHT: i64 = 1_780_277_400;
const APPARENT_MORNING: i64 = 1_780_272_000;
const APPARENT_NOON: i64 = 1_780_273_800;
const APPARENT_EVENING: i64 = 1_780_275_600;

/// One stored part for the replay: a blank part with the given uuid at
/// [`APPARENT_AT`] under the identity, and no item — no call here runs a script.
fn apparent_part(uuid: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = APPARENT_AT;
    part.rotation = APPARENT_IDENTITY;
    part.offset = [0.0; 3];
    part
}

/// A frame holding the one part over the flat terrain and the given parcels.
/// The parcel map is the row's witness and not its subject: no handler in
/// `frame/scene_apparent_time.rs` reads it, and the test that installs a parcel
/// with an environment of its own is the one that says so.
fn apparent_frame(parcels: Option<crate::parcels::ParcelMap>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![APPARENT_GROUND; 256 * 256]);
    TerrainFrame::with_object_settings(
        Some(map),
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![apparent_part(APPARENT_ROOT)],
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
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave. `ints` is
/// the format flag the two string names take, empty for the two that take none.
fn apparent_call(func: i32, owner: u128, ints: &[i32]) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(owner)),
        item: None,
        args: SceneArgs {
            ints: ints.to_vec(),
            ..SceneArgs::default()
        },
    }
}

fn apparent_answer(frame: &TerrainFrame, func: i32, owner: u128, ints: &[i32]) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: apparent_call(func, owner, ints),
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(APPARENT_WAIT)
        .expect("the frame did not answer")
}

/// Freeze the frame's wall clock at one of the four instants above. The pin
/// reads `Util.UnixTimeSinceEpochSecs` inside `GetDayFractionTime`
/// (`EnvironmentModule.cs` 1016) and has no seam, so the verification cell is
/// what fixes the instant, as it is for Q461's fifteen and Q510's four
/// unseamable "now" getters.
fn freeze(frame: &TerrainFrame, secs: i64) {
    frame.set_wallclock_override(Some(secs * 1_000_000_000));
}

/// An enabled module that has run nothing else: `Initialise` on the stock
/// config's cap value and no `RegionLoaded`, so both `region_env` and
/// `default_env` are still null. Installed, this is the state the pin answers
/// with its `NullReferenceException` on `.DayLength` (1013-1018).
fn bare_module() -> EnvironmentModule {
    let mut module = EnvironmentModule::new(APPARENT_REGION, "Q547 apparent time".to_owned());
    module.initialise(Some("localhost"));
    assert!(module.enabled(), "the cap gate enables on localhost");
    module
}

/// The same module after `RegionLoaded` (`EnvironmentModule.cs` 118-210) with
/// no store and no asset, then given the rig's day: the default resolves through
/// the null-asset branch to the fresh environment at 170, so
/// `get_region_environment` answers it and the two fields below are the pin's
/// `m_scene.RegionEnvironment ?? m_DefaultEnv` landing on the default.
///
/// The load is async and the frame's answer is not: the runtime is built,
/// driven and dropped before the module is installed, because
/// [`Pending::blocking_wait`] panics on a tokio worker.
fn region_module(day_length: i32, day_offset: i32) -> EnvironmentModule {
    let mut module = bare_module();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the load");
    runtime
        .block_on(module.region_loaded(None, |_id: Uuid| std::future::ready(None::<Vec<u8>>)))
        .expect("the load");
    drop(runtime);
    let environment = module
        .get_region_environment_mut()
        .expect("the load resolved a default environment");
    environment.day_length = day_length;
    environment.day_offset = day_offset;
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

/// The one-parcel test cover with an environment cell on it, the parcel's own
/// day and offset. The cell is parsed per lookup by
/// [`EnvironmentModule::get_environment_at`] and the pin's `GetEnvironment(pos)`
/// answers it ahead of the region's and the default (`EnvironmentModule.cs`
/// 987-994) — which is the lookup none of Q547's four names reaches.
fn parcel_cell(cell: &str) -> crate::parcels::ParcelMap {
    let map = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    let local_id = map
        .at_metres(APPARENT_AT[0], APPARENT_AT[1])
        .expect("the cover")
        .local_id;
    let mut parcel = map.by_local_id(local_id).cloned().expect("the parcel");
    parcel.environment = Some(cell.to_owned());
    map.replaced(local_id, parcel).expect("the replacement")
}

/// The answer's value, or a panic naming the call.
fn want_value<'a>(answer: &'a SceneAnswer, name: &str) -> &'a SceneValue {
    match answer {
        SceneAnswer::Value(value) => value,
        other => panic!("{name} did not answer a value: {other:?}"),
    }
}

fn want_float(answer: &SceneAnswer, name: &str) -> f32 {
    match want_value(answer, name) {
        SceneValue::Float(value) => *value,
        other => panic!("{name} is not a float: {other:?}"),
    }
}

fn want_text(answer: &SceneAnswer, name: &str) -> Vec<u8> {
    match want_value(answer, name) {
        SceneValue::Text(value) => value.clone(),
        other => panic!("{name} is not text: {other:?}"),
    }
}

/// The answer is the pin's throw and it names the function that reached it.
fn want_refusal(answer: &SceneAnswer, name: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert!(
            text.starts_with(name) && text.contains("the environment module holds no environment"),
            "{name} refused with the wrong words: {text}"
        ),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// The four names, in the pin's own order — 14127, 14129, 14131, 14133 — each
/// beside the format flag its string body takes and `None` for the two that
/// take no argument.
const APPARENT_NAMES: [(i32, &str, Option<i32>); 4] = [
    (SCENE_GET_APPARENT_TIME, "osGetApparentTime", None),
    (
        SCENE_GET_APPARENT_TIME_STRING,
        "osGetApparentTimeString",
        Some(1),
    ),
    (
        SCENE_GET_APPARENT_REGION_TIME,
        "osGetApparentRegionTime",
        None,
    ),
    (
        SCENE_GET_APPARENT_REGION_TIME_STRING,
        "osGetApparentRegionTimeString",
        Some(1),
    ),
];

/// With no module installed all four answer the LSL layer's own fallback —
/// `0f` and the two literals — and the owner is a part no live part carries:
/// the pin asks for the module first in all four bodies, so the fallback is
/// reached without `m_host` and a gone part changes nothing.
#[test]
fn with_no_module_all_four_answer_the_pins_fallbacks() {
    let frame = apparent_frame(None);
    freeze(&frame, APPARENT_NOON);

    for (func, name, format24) in APPARENT_NAMES {
        let ints: Vec<i32> = format24.into_iter().collect();
        let answer = apparent_answer(&frame, func, APPARENT_GONE, &ints);
        match format24 {
            None => assert_eq!(
                want_float(&answer, name),
                0.0,
                "{name} answered the wrong seconds with no module"
            ),
            Some(flag) => {
                let want: &[u8] = if flag != 0 {
                    b"00:00:00"
                } else {
                    b"0:00:00 AM"
                };
                assert_eq!(
                    want_text(&answer, name),
                    want,
                    "{name} answered the wrong text with no module"
                );
            }
        }
    }
}

/// The format flag is the pin's `format24 != 0` and not a truthiness test on a
/// boolean: **any** value but zero asks for the 24-hour form and only zero asks
/// for the 12-hour one, because the body tests `format24 != 0` and not
/// `format24 > 0` (`LSLSystemAPI.cs` 14129, and the legacy engine's copy at
/// `OSSL_Api.cs` 1570-1589 tests the same). Both string names take the same
/// six values and answer the same six readings.
#[test]
fn any_non_zero_format_flag_asks_for_the_24_hour_form() {
    let frame = apparent_frame(None);
    freeze(&frame, APPARENT_NOON);

    for (func, name) in [
        (SCENE_GET_APPARENT_TIME_STRING, "osGetApparentTimeString"),
        (
            SCENE_GET_APPARENT_REGION_TIME_STRING,
            "osGetApparentRegionTimeString",
        ),
    ] {
        for (flag, want) in [
            (1i32, &b"00:00:00"[..]),
            (24, &b"00:00:00"[..]),
            (i32::MAX, &b"00:00:00"[..]),
            // The one place the two readings part company: a negative flag is
            // still not zero, so it asks for the 24-hour form and not the
            // 12-hour one a `> 0` test would give it.
            (-1, &b"00:00:00"[..]),
            (i32::MIN, &b"00:00:00"[..]),
            (0, &b"0:00:00 AM"[..]),
        ] {
            assert_eq!(
                want_text(&apparent_answer(&frame, func, APPARENT_GONE, &[flag]), name),
                want,
                "{name} answered the wrong form for format24 {flag}"
            );
        }
    }
}

/// A module installed and never loaded: `GetRegionEnvironment` (1007-1010)
/// answers null out of `m_scene.RegionEnvironment ?? m_DefaultEnv` and
/// `GetDayFractionTime` (1013-1018) reads `env.DayLength` off it, so the pin
/// throws and all four names refuse with the same words. The words name the
/// function that reached them, so a readout says which of the four a script met.
#[test]
fn a_module_that_never_loaded_refuses_all_four() {
    let frame = apparent_frame(None);
    freeze(&frame, APPARENT_NOON);
    install(&frame, bare_module());

    for (func, name, format24) in APPARENT_NAMES {
        let ints: Vec<i32> = format24.into_iter().collect();
        want_refusal(&apparent_answer(&frame, func, APPARENT_GONE, &ints), name);
    }
}

/// The rig's region day at the four frozen instants: the seconds are
/// `86400f * f` and the two renderings are the same reading, so the float pair
/// and the string pair agree at every instant and the four names are one
/// function apart in pairs, as the pin's two-lines-each says.
#[test]
fn the_region_day_answers_the_same_reading_from_all_four() {
    let frame = apparent_frame(None);
    install(
        &frame,
        region_module(APPARENT_DAY_LENGTH, APPARENT_DAY_OFFSET),
    );
    // The rig's own cycle, read here so the four instants below are proved to
    // land on the fractions they claim rather than assumed to. The module's
    // arithmetic is Q461's and `tests/environment_module_recording.rs` pins it
    // against the pin's recording; nothing here re-pins it.
    let cycle = region_module(APPARENT_DAY_LENGTH, APPARENT_DAY_OFFSET);
    let environment = cycle
        .get_region_environment()
        .expect("the rig's environment");

    // (instant, fraction, seconds, 24-hour form, 12-hour form).
    for (secs, fraction, seconds, hour24, hour12) in [
        (APPARENT_MIDNIGHT, 0.0f32, 0.0f32, "00:00:00", "0:00:00 AM"),
        (
            APPARENT_MORNING,
            0.25,
            21_600.0f32,
            "06:00:00",
            "6:00:00 AM",
        ),
        (APPARENT_NOON, 0.5, 43_200.0f32, "12:00:00", "12:00:00 PM"),
        (
            APPARENT_EVENING,
            0.75,
            64_800.0f32,
            "18:00:00",
            "6:00:00 PM",
        ),
    ] {
        freeze(&frame, secs);
        let read = EnvironmentModule::get_day_fraction_time(&cycle, environment, secs as f64);
        assert!(
            (read - fraction).abs() < f32::EPSILON,
            "the rig's cycle lands {read} at {secs}, not {fraction}"
        );

        assert_eq!(
            want_float(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME, APPARENT_ROOT, &[]),
                "osGetApparentTime"
            ),
            seconds,
            "osGetApparentTime answered the wrong seconds at {secs}"
        );
        assert_eq!(
            want_float(
                &apparent_answer(&frame, SCENE_GET_APPARENT_REGION_TIME, APPARENT_ROOT, &[]),
                "osGetApparentRegionTime"
            ),
            seconds,
            "osGetApparentRegionTime answered the wrong seconds at {secs}"
        );
        assert_eq!(
            want_text(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME_STRING, APPARENT_ROOT, &[1]),
                "osGetApparentTimeString"
            ),
            hour24.as_bytes(),
            "osGetApparentTimeString answered the wrong 24-hour form at {secs}"
        );
        assert_eq!(
            want_text(
                &apparent_answer(
                    &frame,
                    SCENE_GET_APPARENT_REGION_TIME_STRING,
                    APPARENT_ROOT,
                    &[1]
                ),
                "osGetApparentRegionTimeString"
            ),
            hour24.as_bytes(),
            "osGetApparentRegionTimeString answered the wrong 24-hour form at {secs}"
        );
        assert_eq!(
            want_text(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME_STRING, APPARENT_ROOT, &[0]),
                "osGetApparentTimeString"
            ),
            hour12.as_bytes(),
            "osGetApparentTimeString answered the wrong 12-hour form at {secs}"
        );
    }
}

/// **The row's decision, witnessed.** The part stands on a parcel that carries
/// an environment cell of its own with a day length and an offset nothing else
/// in the rig has, and all four names answer the **region's** day. The pin's
/// four bodies reach `GetRegionEnvironment` (1007-1010) and never
/// `GetEnvironment(pos)` (987-994) or `GetEnvironment(x, y)` (997-1004), the two
/// forms that read the land channel; the word "Region" in two of the four names
/// marks no distinction the code makes. Had the frame read the parcel, the
/// seconds below would be the cell's and not the region's — which is only a
/// contrast worth drawing if the cell is live, so the test reads the pin's
/// land-channel lookup on the very map and the very position the frame is built
/// from and requires the cell's own day before it asks the four names anything.
#[test]
fn a_parcel_with_its_own_environment_answers_the_regions_day() {
    let parcels = parcel_cell(r#"{"day_length":9000,"day_offset":1234}"#);
    let module = region_module(APPARENT_DAY_LENGTH, APPARENT_DAY_OFFSET);

    // `GetEnvironment(Vector3)` (987-994) and `GetEnvironment(x, y)` (997-1004)
    // are one method here, [`EnvironmentModule::get_environment_at`], and this
    // is the lookup neither of Q547's four names reaches. A cell that did not
    // resolve — one the map does not cover, or one the parser refuses — would
    // answer the region's 7200 and 1800 and the four assertions below would
    // then prove nothing the file's other tests do not.
    let (cell_length, cell_offset) = {
        let at = module
            .get_environment_at(&parcels, APPARENT_AT[0], APPARENT_AT[1])
            .expect("the parcel lookup the pin's land-channel forms make");
        (at.day_length, at.day_offset)
    };
    assert_eq!(
        cell_length, 9000,
        "the parcel cell did not resolve to its own day length"
    );
    assert_eq!(
        cell_offset, 1234,
        "the parcel cell did not resolve to its own day offset"
    );

    let frame = apparent_frame(Some(parcels));
    install(&frame, module);
    freeze(&frame, APPARENT_NOON);

    assert_eq!(
        want_float(
            &apparent_answer(&frame, SCENE_GET_APPARENT_TIME, APPARENT_ROOT, &[]),
            "osGetApparentTime"
        ),
        43_200.0,
        "the non-region float name read the parcel's day, not the region's"
    );
    assert_eq!(
        want_float(
            &apparent_answer(&frame, SCENE_GET_APPARENT_REGION_TIME, APPARENT_ROOT, &[]),
            "osGetApparentRegionTime"
        ),
        43_200.0,
        "the region float name read the parcel's day, not the region's"
    );
    assert_eq!(
        want_text(
            &apparent_answer(&frame, SCENE_GET_APPARENT_TIME_STRING, APPARENT_ROOT, &[1]),
            "osGetApparentTimeString"
        ),
        b"12:00:00",
        "the non-region string name read the parcel's day, not the region's"
    );
    assert_eq!(
        want_text(
            &apparent_answer(
                &frame,
                SCENE_GET_APPARENT_REGION_TIME_STRING,
                APPARENT_ROOT,
                &[1]
            ),
            "osGetApparentRegionTimeString"
        ),
        b"12:00:00",
        "the region string name read the parcel's day, not the region's"
    );
}

/// A zero day length reaches the clamp's maximum and not a refusal:
/// `x % 0.0` is NaN in both languages, and the clamp `GetDayFractionTime` calls
/// at `EnvironmentModule.cs` 1017 answers its maximum, so the fraction is
/// `1.0f` at every instant and the four names answer a full day —
/// `86400`, `24:00:00` and `12:00:00 PM`, the 24-hour form printing the hour 24
/// the 12-hour one wrapping through its `h > 12` arm.
#[test]
fn a_zero_day_length_reads_a_full_day_at_every_instant() {
    let frame = apparent_frame(None);
    install(&frame, region_module(0, APPARENT_DAY_OFFSET));

    for secs in [APPARENT_MIDNIGHT, APPARENT_NOON, APPARENT_EVENING] {
        freeze(&frame, secs);
        assert_eq!(
            want_float(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME, APPARENT_ROOT, &[]),
                "osGetApparentTime"
            ),
            86_400.0,
            "a zero day length did not read a full day at {secs}"
        );
        assert_eq!(
            want_text(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME_STRING, APPARENT_ROOT, &[1]),
                "osGetApparentTimeString"
            ),
            b"24:00:00",
            "a zero day length did not read the full day's 24-hour form at {secs}"
        );
        assert_eq!(
            want_text(
                &apparent_answer(&frame, SCENE_GET_APPARENT_TIME_STRING, APPARENT_ROOT, &[0]),
                "osGetApparentTimeString"
            ),
            b"12:00:00 PM",
            "a zero day length did not read the full day's 12-hour form at {secs}"
        );
    }
}
