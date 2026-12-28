// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q520's seven sun names through the frame's own request channel, so the
//! dispatch arms in `frame.rs` are exercised and not only the handlers in
//! [`crate::frame::scene_sun_settings`].
//!
//! What is pinned here is the wiring, the gate's stances and the one write, and
//! not the arithmetic: the day fraction is
//! [`EnvironmentModule::get_day_fraction_time`] and its own unit tests fix it at
//! the C# types. The second half of this file is the recording —
//! `fixtures/script-oracle/sun-settings.txt`, the pin's own engine answering all
//! seven names through its own environment module — and the five tests at its
//! end compare this rig's answers against it, seventeen reads, four frozen
//! hours, four gate refusals and two admitted writes. What the recording cannot
//! reach is the same list [docs/found/Q520.md] has always carried, plus one the
//! rig's shape forces: the two rigs differ in geometry and the comparison is of
//! answers and not of bands, which the recording's own note at
//! [`SUN_SETTINGS_RECORDING`] states.
//! [docs/found/Q520.md] records the readings, what no recording can reach, and
//! the one point of this file the pin has no case for — a refused admission.
//!
//! * **Five of the seven carry their gate in the handler and two do not** —
//!   the five handler-gated names and the two master-switch names — and the
//!   split is the markers' `gate=` key. The five that carry
//!   `gate=handler` run the pin's own `OsslCheck(Tl…, name)` here, so the
//!   `switch-off` test below kills all five. The two with no `gate=` key —
//!   `osGetCurrentSunHour` and `osGetSunParam`, whose bodies open with the
//!   bare `OsslCheck()` — are gated by the generated shim arm in front of the
//!   handler, which the replay does not run because it posts the call straight
//!   to the frame's dispatch. They answer under the switch-off stance here,
//!   and the witness that the master switch stops them under it is
//!   `crates/ferroan-scripting/tests/sun_settings_bindings.rs`, which drives
//!   the generated arm through a real script with the switch off.
//! * **The shipped stance refuses the two `TlHigh` writes and admits the
//!   other five**, which is the threat test and not an estate line. Ferroan
//!   ships no `[OSSL]` key (`ossl_gate.rs` 61-65), so every one of the seven
//!   takes the threat test at the `VeryLow` default: `TlHigh` (5) is above it
//!   and refused, `TlNone` (0) is under it and passes. The pin's shipped
//!   `osslDefaultEnable.ini` carries estate-form lines for three of them (88,
//!   93, 94) and a region that ships that ini refuses `osSetSunParam` too, but
//!   Ferroan's scene gate carries [`NoWorld`], which grants no role token
//!   (D229), so those three lines refuse in both directions and the `allowed`
//!   and `disabled` tests below carry the `true` and `false` forms.
//! * **A line naming a part's owner admits that part and refuses the part
//!   beside it**, on all five handler-gated names. The pin reads
//!   `host.OwnerID` at `OsslGate.cs` 216-218, so a check handed a nil host owner
//!   refuses an explicitly authorised caller, and a uuid line is the one grant
//!   form that reads no world. The two parts the test holds carry four uuids
//!   between them — each answers by its own and the gate reads its owner —
//!   because a part given the uuid its own line names would pass against a nil
//!   host and prove nothing.
//! * **The write is one bool and the pin's other two assignments are nothing.**
//!   `rs.SunPosition = sunHour + 6` and `rs.FixedSun = sunFixed != 0`
//!   (`LSLSystemAPI.cs` 13547-13548) are constant getters over empty setters,
//!   so the two wrap loops compute and store nothing, and `ISunModule.cs` 30-37
//!   is the only file in the reference tree that names the interface the two
//!   setter bodies call and no class implements it. The witnesses below are
//!   therefore the model's one field, the bool the admitted save carries, and
//!   the arguments the pin discards being passed anyway: an hour of 25.0 and a
//!   flag of 1 move nothing.
//! * **`rs.Save()` is admitted and not awaited, and the admission can be
//!   refused.** The pin's `Save()` is an event invoke with no answer channel
//!   (`RegionSettings.cs` 120-123) and the LSL call answers void whatever the
//!   store does with the row, so the test reads the job off the region's
//!   write-worker queue and asserts the call answered void beside it. Ferroan's
//!   queue is bounded by
//!   [`SETTINGS_SAVE_JOBS`](crate::environment_door::SETTINGS_SAVE_JOBS) and the
//!   pin's has no bound at all, so the three tests at the end of this file carry
//!   the halves of that: one call admits one job carrying that call's own bool,
//!   the call past the bound is refused with the model put back where it was,
//!   and the call to a queue whose receiver no worker holds is refused with the
//!   other of `admit_settings_save`'s two words and the model put back the same
//!   way. The refusals are Ferroan's and not the pin's, and
//!   [docs/found/Q520.md] records it.
//!
//! [docs/found/Q520.md]: ../../../../../docs/found/Q520.md

use super::*;
use ferroan_scripting::{SceneArgs, SessionId};

use crate::environment_door::SettingsSave;
use crate::environment_module::EnvironmentModule;

/// The longest the replay waits for the frame's answer. The frame answers on
/// its own thread and these calls read no store, so this is a stall bound and
/// not a work bound.
const SUN_SETTINGS_WAIT: Duration = Duration::from_secs(30);

/// The calling part, the gone part beside it and the region the module is built
/// for. Distinct per row: `0x5200` is Q520's block, the one the seven binding
/// ids 52000-52006 sit in.
const SUN_SETTINGS_ROOT: u128 = 0x5200_0001;
const SUN_SETTINGS_GONE: u128 = 0x5200_0002;
const SUN_SETTINGS_REGION: Uuid = Uuid::from_u128(0x5200_0003);

/// The part's placement, under the identity and over the flat ground. Only
/// `day_length` reads it, through `GetDayLength(m_host.AbsolutePosition)`.
const SUN_SETTINGS_AT: [f32; 3] = [128.0, 128.0, 30.0];
const SUN_SETTINGS_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const SUN_SETTINGS_GROUND: f32 = 20.0;

/// The region's day, the same `7200` and `1800` Q461's and Q547's rigs set and
/// for the same reason: a 7200-second day makes `((now + 1800) % 7200) / 7200`
/// an exact quarter at each of the four instants below, so the four hours are
/// round numbers and not a solved fraction.
const SUN_SETTINGS_DAY_LENGTH: i32 = 7200;
const SUN_SETTINGS_DAY_OFFSET: i32 = 1800;

/// Four instants of one UTC day over the two above, landing the day fraction on
/// an exact quarter: `24f * f` is midnight, six in the morning, noon and six in
/// the evening. `2026-06-01T00:00:00Z` is 1780272000.
const SUN_SETTINGS_MIDNIGHT: i64 = 1_780_277_400;
const SUN_SETTINGS_MORNING: i64 = 1_780_272_000;
const SUN_SETTINGS_NOON: i64 = 1_780_273_800;
const SUN_SETTINGS_EVENING: i64 = 1_780_275_600;

/// The region ini the three gate stances run on. `SUN_SETTINGS_SHIPPED_INI`
/// carries no `[OSSL]` key, which is the shipped stance the oracle's `default`
/// section records and the one Ferroan's gate defaults to: the master switch on
/// and the threat maximum at its own `VeryLow` (`ossl_gate.rs` 61-65).
const SUN_SETTINGS_SHIPPED_INI: &str = "[Startup]\nphysics = Jolt\n";

/// The allowed stance: the two `TlHigh` writes' lines set to `true`, the form
/// the gate reads without a world (`OsslGate.cs` 146-150, `control == ALL`).
const SUN_SETTINGS_ALLOWED_INI: &str = "[Startup]\nphysics = Jolt\n[OSSL]\n\
     Allow_osSetRegionSunSettings = true\nAllow_osSetEstateSunSettings = true\n";

/// The disabled stance: one of the two lines set to `false`, which the gate
/// answers with its own words (`OsslGate.cs` 213-215) and which leaves the other
/// name on the threat test — the pair says the gate reads the line for the
/// function the script called and not a neighbour's.
const SUN_SETTINGS_DISABLED_INI: &str =
    "[Startup]\nphysics = Jolt\n[OSSL]\nAllow_osSetRegionSunSettings = false\n";

/// The master switch off (`OsslGate.cs` 115-119), the upstream "funtions" typo
/// and all, which the pin's `Check(level, function, …)` tests before the
/// per-function test (121-123).
const SUN_SETTINGS_SWITCH_OFF_INI: &str =
    "[Startup]\nphysics = Jolt\n[OSSL]\nAllowOSFunctions = false\n";

/// The master switch's own stop text, and the two refusals of the `TlHigh`
/// writes: the threat reason (`OsslGate.cs` 208-212) inside `Check`'s wrap
/// (121-128), with the reason's own two spaces after "denied", and the
/// disabled line's.
const SUN_SETTINGS_SWITCH_OFF_REFUSAL: &str =
    "OSSL Permission Error: All unsafe OSSL funtions disabled";

fn sun_high_refusal(function: &str) -> String {
    format!(
        "OSSL Permission Error: {function} permission denied.  Allowed threat \
         level is VeryLow but function threat level is High"
    )
}

fn sun_disabled_refusal(function: &str) -> String {
    format!("OSSL Permission Error: {function} disabled in region configuration")
}

/// The two part owners the owner-named ini distinguishes, and the two parts
/// each owns. The gate reads `host.OwnerID` and not the part's uuid
/// (`OsslGate.cs` 216-218), so the uuids the parts answer by and the owners the
/// ini names are four different values on purpose: a test that gave a part the
/// uuid the line names would pass against the nil-host caller this row replaced
/// and prove nothing.
const SUN_SETTINGS_OWNER: Uuid = Uuid::from_u128(0x5200_0004);
const SUN_SETTINGS_STRANGER: Uuid = Uuid::from_u128(0x5200_0005);
const SUN_SETTINGS_OWNED_PART: u128 = 0x5200_0006;
const SUN_SETTINGS_STRANGERS_PART: u128 = 0x5200_0007;

/// The five names whose gate the handler runs, in the markers' order.
const SUN_SETTINGS_GATED: [&str; 5] = [
    "osSetRegionSunSettings",
    "osSetEstateSunSettings",
    "osSetSunParam",
    "osSunGetParam",
    "osSunSetParam",
];

/// The owner-named stance: one `Allow_<name>` line per name given, naming
/// [`SUN_SETTINGS_OWNER`]. This is the form `OsslGate.cs` 217 admits and the
/// estate form the pin ships at `osslDefaultEnable.ini` 88, 93 and 94 is not —
/// that one expands to `ESTATE_MANAGER,ESTATE_OWNER`, whose tokens read
/// `world.RegionInfo.EstateSettings` (229-232) and so fail closed under the
/// scene's [`NoWorld`] caller (D229). A UUID line reads `host.OwnerID` alone and
/// needs no world, which is why it is the form this row can witness.
fn sun_owner_ini(names: &[&str]) -> String {
    let mut ini = String::from("[Startup]\nphysics = Jolt\n[OSSL]\n");
    for name in names {
        ini.push_str(&format!("Allow_{name} = {SUN_SETTINGS_OWNER}\n"));
    }
    ini
}

/// The stranger's refusal: no token admits it and no `Creators_` line is set, so
/// the gate answers its own words at `OsslGate.cs` 240-241 inside `Check`'s wrap
/// (121-128).
fn sun_stranger_refusal(function: &str) -> String {
    format!("OSSL Permission Error: {function} permission denied")
}

/// One of the five's dispatch id, for the loop below to post by name.
fn sun_gated_func(name: &str) -> i32 {
    match name {
        "osSetRegionSunSettings" => SCENE_SET_REGION_SUN_SETTINGS,
        "osSetEstateSunSettings" => SCENE_SET_ESTATE_SUN_SETTINGS,
        "osSetSunParam" => SCENE_SET_SUN_PARAM,
        "osSunGetParam" => SCENE_SUN_GET_PARAM,
        "osSunSetParam" => SCENE_SUN_SET_PARAM,
        other => panic!("no dispatch id for {other}"),
    }
}

/// The arguments one of the five takes. The loop below calls each name twice, so
/// the arguments are built per call and not stored.
fn sun_gated_args(name: &str) -> SceneArgs {
    match name {
        "osSetRegionSunSettings" => region_args(0, 0, 0.0),
        "osSetEstateSunSettings" => estate_args(0, 0.0),
        "osSetSunParam" => param_args("year_length", 365.0),
        "osSunGetParam" => name_args("year_length"),
        "osSunSetParam" => param_args("year_length", 365.0),
        other => panic!("no arguments for {other}"),
    }
}

/// One stored part for the replay: a blank part with the given uuid at
/// [`SUN_SETTINGS_AT`] under the identity, and no item — no call here runs a
/// script.
fn sun_part(uuid: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = SUN_SETTINGS_AT;
    part.rotation = SUN_SETTINGS_IDENTITY;
    part.offset = [0.0; 3];
    part
}

/// A frame holding the one part over the flat terrain, on the given parcels and
/// the given region ini. The parcel map is the row's subject for one name only:
/// `day_length` is the one of the seven that reaches `GetEnvironment(x, y)`.
fn sun_frame(parcels: Option<crate::parcels::ParcelMap>, ini: &str) -> TerrainFrame {
    sun_parts_frame(parcels, ini, vec![sun_part(SUN_SETTINGS_ROOT)])
}

/// [`sun_frame`] with the parts given, so the gate tests below can hold a
/// calling part beside a stranger's.
fn sun_parts_frame(
    parcels: Option<crate::parcels::ParcelMap>,
    ini: &str,
    parts: Vec<ObjectPart>,
) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![SUN_SETTINGS_GROUND; 256 * 256]);
    TerrainFrame::with_object_settings(
        Some(map),
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// A stored part with an owner. The gate reads `host.OwnerID`, the part's own
/// owner, and not its uuid (`OsslGate.cs` 216-218), so an `Allow_` line can name
/// one and not the other; [`sun_part`] leaves the owner at the pin's nil.
fn sun_owned_part(uuid: u128, owner: Uuid) -> ObjectPart {
    let mut part = sun_part(uuid);
    part.owner_id = owner;
    part
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn sun_answer(frame: &TerrainFrame, func: i32, owner: u128, args: SceneArgs) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(owner)),
                item: None,
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(SUN_SETTINGS_WAIT)
        .expect("the frame did not answer")
}

/// No argument: `osGetCurrentSunHour` and the two bare master-switch reads take
/// none, and the two setter names below are called with theirs.
fn no_args() -> SceneArgs {
    SceneArgs::default()
}

/// The one string `osGetSunParam` and `osSunGetParam` take.
fn name_args(name: &str) -> SceneArgs {
    SceneArgs {
        texts: vec![name.as_bytes().to_vec()],
        ..SceneArgs::default()
    }
}

/// The two `osSetSunParam` and `osSunSetParam` take: the parameter name and the
/// value, neither of which reaches an interface at the pin.
fn param_args(name: &str, value: f32) -> SceneArgs {
    SceneArgs {
        texts: vec![name.as_bytes().to_vec()],
        floats: vec![value],
        ..SceneArgs::default()
    }
}

/// The two `osSetEstateSunSettings` takes: the fixed-sun flag and the hour.
fn estate_args(sun_fixed: i32, sun_hour: f32) -> SceneArgs {
    SceneArgs {
        ints: vec![sun_fixed],
        floats: vec![sun_hour],
        ..SceneArgs::default()
    }
}

/// The three `osSetRegionSunSettings` takes: the estate-sun flag, the
/// fixed-sun flag and the hour.
fn region_args(use_estate_sun: i32, sun_fixed: i32, sun_hour: f32) -> SceneArgs {
    SceneArgs {
        ints: vec![use_estate_sun, sun_fixed],
        floats: vec![sun_hour],
        ..SceneArgs::default()
    }
}

/// Freeze the frame's wall clock at one of the four instants above. The pin
/// reads `Util.UnixTimeSinceEpochSecs` inside `GetDayFractionTime`
/// (`EnvironmentModule.cs` 1016) and has no seam, so the verification cell is
/// what fixes the instant, as it is for Q461's fifteen and Q547's four.
fn freeze(frame: &TerrainFrame, secs: i64) {
    frame.set_wallclock_override(Some(secs * 1_000_000_000));
}

/// An enabled module that has run nothing else: `Initialise` on the stock
/// config's cap value and no `RegionLoaded`, so both `region_env` and
/// `default_env` are still null. Installed, this is the state the pin answers
/// with its `NullReferenceException` on `.DayLength` (1013-1018).
fn bare_module() -> EnvironmentModule {
    let mut module = EnvironmentModule::new(SUN_SETTINGS_REGION, "Q520 sun settings".to_owned());
    module.initialise(Some("localhost"));
    assert!(module.enabled(), "the cap gate enables on localhost");
    module
}

/// The same module after `RegionLoaded` (`EnvironmentModule.cs` 118-210) with
/// no store and no asset, then given the rig's day, so `get_region_environment`
/// answers the default and the two fields below are the pin's
/// `m_scene.RegionEnvironment ?? m_DefaultEnv` landing on it.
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
/// [`EnvironmentModule::get_environment_at`] and the pin's `GetEnvironment(x,
/// y)` answers it ahead of the region's and the default (`EnvironmentModule.cs`
/// 997-1004) — which is the lookup `day_length` is the one of the seven that
/// reaches.
fn parcel_cell(cell: &str) -> crate::parcels::ParcelMap {
    let map = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    let local_id = map
        .at_metres(SUN_SETTINGS_AT[0], SUN_SETTINGS_AT[1])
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

/// The answer is nothing and the script keeps running, which is what all five
/// void names answer when their gate admits them.
fn want_void(answer: &SceneAnswer, name: &str) {
    match want_value(answer, name) {
        SceneValue::Void => {}
        other => panic!("{name} is not void: {other:?}"),
    }
}

/// The answer is the pin's null environment and it names the function that
/// reached it.
fn want_gone_environment(answer: &SceneAnswer, name: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert!(
            text.starts_with(name) && text.contains("the environment module holds no environment"),
            "{name} refused with the wrong words: {text}"
        ),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// The answer is the pin's null land channel, in the words Q461's and Q547's
/// copies state.
fn want_gone_land_channel(answer: &SceneAnswer, name: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert!(
            text.starts_with(name) && text.contains("the region holds no land channel"),
            "{name} refused with the wrong words: {text}"
        ),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// The answer is a gate refusal carrying exactly these words.
fn want_refusal(answer: &SceneAnswer, name: &str, want: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert_eq!(*text, want, "{name} refused with the wrong words"),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// The region's model as the frame holds it, and the one bool of it this row
/// writes.
fn use_estate_sun(frame: &TerrainFrame) -> bool {
    frame
        .region_info_state()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers")
        .0
        .settings
        .use_estate_sun
}

/// The four fixed parameter names and the default arm, each with the answer the
/// pin's `OsslSunParam` (13568-13581) gives for it. None of the five reaches the
/// module or the host, so they are read beside the no-module frame and beside
/// the gone part and the answer does not move.
const SUN_SETTINGS_FIXED_PARAMS: [(&str, f32); 5] = [
    ("year_length", 365.0),
    ("day_night_offset", 0.0),
    ("update_interval", 0.1),
    ("day_time_sun_hour_scale", 1.0),
    ("no_such_param", 0.0),
];

/// With no module installed the hour answers the LSL layer's own `0f` and
/// `day_length` the pin's `14400f`, and the five fixed names answer their
/// literals. Every one of the seven is called with the gone part beside the
/// live one: the bodies ask for the module first, so neither fallback is
/// reached through `m_host`.
#[test]
fn with_no_module_the_seven_answer_the_pins_fallbacks() {
    let frame = sun_frame(None, SUN_SETTINGS_SHIPPED_INI);
    freeze(&frame, SUN_SETTINGS_NOON);

    for owner in [SUN_SETTINGS_ROOT, SUN_SETTINGS_GONE] {
        for (name, want) in SUN_SETTINGS_FIXED_PARAMS {
            assert_eq!(
                want_float(
                    &sun_answer(&frame, SCENE_GET_SUN_PARAM, owner, name_args(name)),
                    "osGetSunParam"
                ),
                want,
                "osGetSunParam({name}) answered wrong with no module"
            );
            assert_eq!(
                want_float(
                    &sun_answer(&frame, SCENE_SUN_GET_PARAM, owner, name_args(name)),
                    "osSunGetParam"
                ),
                want,
                "osSunGetParam({name}) answered wrong with no module"
            );
        }
        assert_eq!(
            want_float(
                &sun_answer(&frame, SCENE_GET_SUN_PARAM, owner, name_args("day_length")),
                "osGetSunParam"
            ),
            14400.0,
            "osGetSunParam(day_length) did not answer the pin's 14400f with no module"
        );
        assert_eq!(
            want_float(
                &sun_answer(&frame, SCENE_GET_CURRENT_SUN_HOUR, owner, no_args()),
                "osGetCurrentSunHour"
            ),
            0.0,
            "osGetCurrentSunHour did not answer the pin's 0f with no module"
        );
    }

    // A missing text is the pin's null and `?? string.Empty` (13570) makes it
    // the empty name, which is the default arm's `0f`.
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                SceneArgs::default()
            ),
            "osGetSunParam"
        ),
        0.0,
        "osGetSunParam with no text did not answer the default arm"
    );
}

/// The name folds under the invariant culture — `(param ?? string.Empty)
/// .ToLowerInvariant()` (13570) — and the fold is [`crate::bot::dotnet_lower_invariant`].
/// What this witnesses is that the handler applies a fold at all: the three
/// spellings below are one parameter, and a handler that compared the raw text
/// would answer `0f` for the upper-case two and for the mixed one.
///
/// **The fold's own Unicode is not observable at this seam, and the name says
/// so.** The two characters that part `dotnet_lower_invariant` from Rust's
/// `to_lowercase` are `U+0130`, which the pin leaves alone and `to_lowercase`
/// expands, and a final-position `U+03A3`, which the pin folds to `U+03C3` and
/// `to_lowercase` to `U+03C2` (`bot.rs` and D220 record both). Neither can
/// reach an arm: every name carrying either lands on the default arm's `0f`
/// under both folds, so substituting `to_lowercase` for the pin's fold reddens
/// nothing here. The mutation battery measured exactly that, and the fold's
/// witness is `bot.rs`'s own test rather than this file's.
#[test]
fn the_parameter_name_folds_ascii_case_before_the_match() {
    let frame = sun_frame(None, SUN_SETTINGS_SHIPPED_INI);
    freeze(&frame, SUN_SETTINGS_NOON);

    for name in ["day_length", "DAY_LENGTH", "Day_Length"] {
        assert_eq!(
            want_float(
                &sun_answer(
                    &frame,
                    SCENE_GET_SUN_PARAM,
                    SUN_SETTINGS_ROOT,
                    name_args(name)
                ),
                "osGetSunParam"
            ),
            14400.0,
            "osGetSunParam({name}) did not fold to day_length"
        );
    }
    for name in ["year_length", "YEAR_LENGTH", "Year_Length"] {
        assert_eq!(
            want_float(
                &sun_answer(
                    &frame,
                    SCENE_GET_SUN_PARAM,
                    SUN_SETTINGS_ROOT,
                    name_args(name)
                ),
                "osGetSunParam"
            ),
            365.0,
            "osGetSunParam({name}) did not fold to year_length"
        );
    }
}

/// A gone part answers `day_length`'s `14400f` and nothing else moves: the pin's
/// branch is that arm's own `env == null || m_host == null ? 14400f` (13574), so
/// the module has to be installed for the second half to be the one reached, and
/// the hour — whose body holds no `m_host` at all — still reads the region's day
/// at the same instant.
#[test]
fn a_gone_part_answers_the_day_length_fallback_and_the_hour_still_reads() {
    let parcels = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    let frame = sun_frame(Some(parcels), SUN_SETTINGS_SHIPPED_INI);
    install(
        &frame,
        region_module(SUN_SETTINGS_DAY_LENGTH, SUN_SETTINGS_DAY_OFFSET),
    );
    freeze(&frame, SUN_SETTINGS_NOON);

    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_GONE,
                name_args("day_length")
            ),
            "osGetSunParam"
        ),
        14400.0,
        "the gone part did not reach the pin's 14400f branch"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("day_length")
            ),
            "osGetSunParam"
        ),
        SUN_SETTINGS_DAY_LENGTH as f32,
        "the live part did not read the region's day length"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_CURRENT_SUN_HOUR,
                SUN_SETTINGS_GONE,
                no_args()
            ),
            "osGetCurrentSunHour"
        ),
        12.0,
        "osGetCurrentSunHour moved with the gone part"
    );
}

/// The parcel's own environment answers `day_length` ahead of the region's,
/// which is the pin's `GetEnvironment(x, y)` reading the land data first
/// (997-1004) — and the one of the seven names that reaches it. The region's own
/// day answers where the parcel carries no cell, and neither is the `14400f`
/// fallback.
#[test]
fn the_parcel_answers_day_length_ahead_of_the_region() {
    let frame = sun_frame(
        Some(parcel_cell(r#"{"day_length":9000,"day_offset":1234}"#)),
        SUN_SETTINGS_SHIPPED_INI,
    );
    install(
        &frame,
        region_module(SUN_SETTINGS_DAY_LENGTH, SUN_SETTINGS_DAY_OFFSET),
    );
    freeze(&frame, SUN_SETTINGS_NOON);

    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("day_length")
            ),
            "osGetSunParam"
        ),
        9000.0,
        "day_length answered the region's day and not the parcel's"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_SUN_GET_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("day_length")
            ),
            "osSunGetParam"
        ),
        9000.0,
        "the deprecated name answered a different day length"
    );

    let bare = sun_frame(
        Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)),
        SUN_SETTINGS_SHIPPED_INI,
    );
    install(
        &bare,
        region_module(SUN_SETTINGS_DAY_LENGTH, SUN_SETTINGS_DAY_OFFSET),
    );
    freeze(&bare, SUN_SETTINGS_NOON);
    assert_eq!(
        want_float(
            &sun_answer(
                &bare,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("day_length")
            ),
            "osGetSunParam"
        ),
        SUN_SETTINGS_DAY_LENGTH as f32,
        "a parcel with no environment cell did not fall through to the region's day"
    );
}

/// The module installed and holding no environment is the pin's throw, and the
/// two throws part where the pin's two dereferences do: the hour reaches
/// `GetRegionDayFractionTime` (1021-1024) with no parcel lookup at all, and
/// `day_length` reaches `GetEnvironment(x, y)` (997-1004), whose land-channel
/// read comes first (999) and whose environment comes second (1003). A frame
/// holding no parcel map therefore answers the land channel's words and a map
/// holding no environment answers the environment's, and the two name the
/// function the script called.
#[test]
fn a_bare_module_refuses_and_the_two_throws_part() {
    let covered = sun_frame(
        Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)),
        SUN_SETTINGS_SHIPPED_INI,
    );
    install(&covered, bare_module());

    want_gone_environment(
        &sun_answer(
            &covered,
            SCENE_GET_CURRENT_SUN_HOUR,
            SUN_SETTINGS_ROOT,
            no_args(),
        ),
        "osGetCurrentSunHour",
    );
    want_gone_environment(
        &sun_answer(
            &covered,
            SCENE_GET_SUN_PARAM,
            SUN_SETTINGS_ROOT,
            name_args("day_length"),
        ),
        "osGetSunParam",
    );
    want_gone_environment(
        &sun_answer(
            &covered,
            SCENE_SUN_GET_PARAM,
            SUN_SETTINGS_ROOT,
            name_args("day_length"),
        ),
        "osSunGetParam",
    );

    let uncovered = sun_frame(None, SUN_SETTINGS_SHIPPED_INI);
    install(&uncovered, bare_module());
    want_gone_land_channel(
        &sun_answer(
            &uncovered,
            SCENE_GET_SUN_PARAM,
            SUN_SETTINGS_ROOT,
            name_args("day_length"),
        ),
        "osGetSunParam",
    );

    // The four fixed names never reach either dereference, so the bare module
    // changes nothing for them.
    for (name, want) in SUN_SETTINGS_FIXED_PARAMS {
        assert_eq!(
            want_float(
                &sun_answer(
                    &uncovered,
                    SCENE_GET_SUN_PARAM,
                    SUN_SETTINGS_ROOT,
                    name_args(name)
                ),
                "osGetSunParam"
            ),
            want,
            "osGetSunParam({name}) reached the module through a fixed name"
        );
    }
}

/// The four frozen hours are `24f * f` over the region's day: midnight, six in
/// the morning, noon and six in the evening, and the day length does not move
/// with the clock. The scale is the row's one difference from Q547's four names,
/// which render the same fraction as seconds.
///
/// The cover carries a parcel and no environment cell, so `day_length` reaches
/// past the parcel to the region's own environment and answers there. That is
/// the same fall-through `EnvironmentModule.cs` 997-1004 states, and it is what
/// makes the second assertion below a reading of the region's day rather than of
/// a cell.
#[test]
fn the_hour_is_twenty_four_times_the_regions_day_fraction() {
    let frame = sun_frame(
        Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)),
        SUN_SETTINGS_SHIPPED_INI,
    );
    install(
        &frame,
        region_module(SUN_SETTINGS_DAY_LENGTH, SUN_SETTINGS_DAY_OFFSET),
    );

    for (secs, want) in [
        (SUN_SETTINGS_MIDNIGHT, 0.0),
        (SUN_SETTINGS_MORNING, 6.0),
        (SUN_SETTINGS_NOON, 12.0),
        (SUN_SETTINGS_EVENING, 18.0),
    ] {
        freeze(&frame, secs);
        assert_eq!(
            want_float(
                &sun_answer(
                    &frame,
                    SCENE_GET_CURRENT_SUN_HOUR,
                    SUN_SETTINGS_ROOT,
                    no_args()
                ),
                "osGetCurrentSunHour"
            ),
            want,
            "osGetCurrentSunHour answered the wrong hour at {secs}"
        );
        assert_eq!(
            want_float(
                &sun_answer(
                    &frame,
                    SCENE_GET_SUN_PARAM,
                    SUN_SETTINGS_ROOT,
                    name_args("day_length")
                ),
                "osGetSunParam"
            ),
            SUN_SETTINGS_DAY_LENGTH as f32,
            "day_length moved with the clock at {secs}"
        );
    }
}

/// The shipped stance: the two `TlHigh` writes are refused with the gate's
/// threat text and the other five are admitted. The model keeps its C# fresh
/// default (`m_UseEstateSun = true`, `RegionSettings.cs` 363) because no write
/// ran, and the queue holds nothing.
#[test]
fn the_shipped_stance_refuses_the_two_high_writes_and_admits_the_five() {
    let frame = sun_frame(None, SUN_SETTINGS_SHIPPED_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");
    freeze(&frame, SUN_SETTINGS_NOON);

    assert!(
        use_estate_sun(&frame),
        "a fresh region does not carry the pin's true initializer"
    );

    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(0, 1, 25.0),
        ),
        "osSetRegionSunSettings",
        &sun_high_refusal("osSetRegionSunSettings"),
    );
    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_ESTATE_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            estate_args(1, 13.5),
        ),
        "osSetEstateSunSettings",
        &sun_high_refusal("osSetEstateSunSettings"),
    );

    want_void(
        &sun_answer(
            &frame,
            SCENE_SET_SUN_PARAM,
            SUN_SETTINGS_ROOT,
            param_args("year_length", 1.0),
        ),
        "osSetSunParam",
    );
    want_void(
        &sun_answer(
            &frame,
            SCENE_SUN_SET_PARAM,
            SUN_SETTINGS_ROOT,
            param_args("year_length", 1.0),
        ),
        "osSunSetParam",
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_SUN_GET_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("year_length")
            ),
            "osSunGetParam"
        ),
        365.0,
        "osSunGetParam did not answer under the shipped stance"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("year_length")
            ),
            "osGetSunParam"
        ),
        365.0,
        "osGetSunParam did not answer under the shipped stance"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_CURRENT_SUN_HOUR,
                SUN_SETTINGS_ROOT,
                no_args()
            ),
            "osGetCurrentSunHour"
        ),
        0.0,
        "osGetCurrentSunHour did not answer under the shipped stance"
    );

    assert!(use_estate_sun(&frame), "a refused write moved the model");
    assert!(inbox.try_recv().is_err(), "a refused write admitted a save");
}

/// The allowed line lets the one write land: the model's bool moves with the
/// argument, the admitted job carries the same bool, and the call answers void.
/// The second call moves it back, which is what says the handler read the
/// argument and not a constant; the hour of 25.0 and the flag of 1 go past the
/// pin's two wrap loops and its `+ 6` and move nothing, because those two
/// assignments are the pin's discarded ones.
#[test]
fn the_allowed_line_lets_the_write_land_and_the_save_carry_the_same_bool() {
    let frame = sun_frame(None, SUN_SETTINGS_ALLOWED_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");

    assert!(
        use_estate_sun(&frame),
        "a fresh region does not carry the pin's true initializer"
    );

    want_void(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(0, 1, 25.0),
        ),
        "osSetRegionSunSettings",
    );
    assert!(
        !use_estate_sun(&frame),
        "the write did not move the model's bool"
    );
    match inbox.try_recv().expect("the write admitted a save").what {
        SettingsSave::Sun(value) => assert!(!value, "the save carried the wrong bool"),
        other => panic!("the write admitted the wrong column: {other:?}"),
    }

    want_void(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(1, 0, 6.0),
        ),
        "osSetRegionSunSettings",
    );
    assert!(
        use_estate_sun(&frame),
        "the second write did not move the model back"
    );
    match inbox
        .try_recv()
        .expect("the second write admitted a save")
        .what
    {
        SettingsSave::Sun(value) => assert!(value, "the second save carried the wrong bool"),
        other => panic!("the second write admitted the wrong column: {other:?}"),
    }

    // The estate setter is a gated no-op at the pin: its body is one gate line
    // and the two arguments are read by nobody.
    want_void(
        &sun_answer(
            &frame,
            SCENE_SET_ESTATE_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            estate_args(1, 13.5),
        ),
        "osSetEstateSunSettings",
    );
    assert!(
        use_estate_sun(&frame),
        "osSetEstateSunSettings moved the model"
    );
    assert!(
        inbox.try_recv().is_err(),
        "osSetEstateSunSettings admitted a save"
    );

    // The two setter forms answer nothing on every region: `ISunModule` has no
    // implementing class, so the pin's null-conditional answers nothing and the
    // gate is the whole of the call.
    want_void(
        &sun_answer(
            &frame,
            SCENE_SET_SUN_PARAM,
            SUN_SETTINGS_ROOT,
            param_args("day_time_sun_hour_scale", 2.5),
        ),
        "osSetSunParam",
    );
    want_void(
        &sun_answer(
            &frame,
            SCENE_SUN_SET_PARAM,
            SUN_SETTINGS_ROOT,
            param_args("day_time_sun_hour_scale", 2.5),
        ),
        "osSunSetParam",
    );
    assert!(use_estate_sun(&frame), "a setter form moved the model");
    assert!(inbox.try_recv().is_err(), "a setter form admitted a save");
}

/// The disabled line refuses the write with the gate's own words and leaves the
/// neighbour on the threat test, which is what says the gate reads the line for
/// the function the script called.
#[test]
fn the_disabled_line_refuses_the_write_with_the_gates_own_words() {
    let frame = sun_frame(None, SUN_SETTINGS_DISABLED_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");

    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(0, 0, 0.0),
        ),
        "osSetRegionSunSettings",
        &sun_disabled_refusal("osSetRegionSunSettings"),
    );
    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_ESTATE_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            estate_args(0, 0.0),
        ),
        "osSetEstateSunSettings",
        &sun_high_refusal("osSetEstateSunSettings"),
    );
    assert!(use_estate_sun(&frame), "a disabled write moved the model");
    assert!(
        inbox.try_recv().is_err(),
        "a disabled write admitted a save"
    );
}

/// The master switch off kills the five whose gate the handler runs, with the
/// switch's own text and before any per-function test (`OsslGate.cs` 121-123),
/// and leaves the two the generated shim arm gates answering. The replay posts
/// the call straight to the frame's dispatch, so those two never meet the
/// switch here; the witness that the master switch stops them under it is
/// `crates/ferroan-scripting/tests/sun_settings_bindings.rs`, which drives the
/// generated arm through a real script with the switch off.
#[test]
fn the_switch_off_kills_the_five_and_leaves_the_two_the_shim_gates() {
    let frame = sun_frame(None, SUN_SETTINGS_SWITCH_OFF_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");

    for (func, name, args) in [
        (
            SCENE_SET_REGION_SUN_SETTINGS,
            "osSetRegionSunSettings",
            region_args(1, 1, 12.0),
        ),
        (
            SCENE_SET_ESTATE_SUN_SETTINGS,
            "osSetEstateSunSettings",
            estate_args(1, 12.0),
        ),
        (
            SCENE_SET_SUN_PARAM,
            "osSetSunParam",
            param_args("year_length", 365.0),
        ),
        (
            SCENE_SUN_GET_PARAM,
            "osSunGetParam",
            name_args("year_length"),
        ),
        (
            SCENE_SUN_SET_PARAM,
            "osSunSetParam",
            param_args("year_length", 365.0),
        ),
    ] {
        want_refusal(
            &sun_answer(&frame, func, SUN_SETTINGS_ROOT, args),
            name,
            SUN_SETTINGS_SWITCH_OFF_REFUSAL,
        );
    }

    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_CURRENT_SUN_HOUR,
                SUN_SETTINGS_ROOT,
                no_args()
            ),
            "osGetCurrentSunHour"
        ),
        0.0,
        "osGetCurrentSunHour is gated by the shim and not the handler"
    );
    assert_eq!(
        want_float(
            &sun_answer(
                &frame,
                SCENE_GET_SUN_PARAM,
                SUN_SETTINGS_ROOT,
                name_args("year_length")
            ),
            "osGetSunParam"
        ),
        365.0,
        "osGetSunParam is gated by the shim and not the handler"
    );

    assert!(use_estate_sun(&frame), "a switch-off call moved the model");
    assert!(
        inbox.try_recv().is_err(),
        "a switch-off call admitted a save"
    );
}

/// One call admits one job, and the job carries the argument that call sent:
/// four calls alternating the flag put four `Sun(bool)` jobs on the region's
/// write-worker queue in that order. What this says is that the handler admits
/// rather than writes, once per call, with the caller's own bool and not a read
/// of the model. The bound itself, and the call that meets it, are the next
/// test's.
#[test]
fn the_write_admits_one_job_per_call_carrying_that_calls_own_bool() {
    let frame = sun_frame(None, SUN_SETTINGS_ALLOWED_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");

    let want = vec![false, true, false, true];
    for (index, value) in want.iter().enumerate() {
        want_void(
            &sun_answer(
                &frame,
                SCENE_SET_REGION_SUN_SETTINGS,
                SUN_SETTINGS_ROOT,
                region_args(i32::from(*value), 0, 12.0),
            ),
            "osSetRegionSunSettings",
        );
        assert_eq!(
            use_estate_sun(&frame),
            *value,
            "call {index} did not put its own bool on the model"
        );
    }

    let admitted: Vec<bool> = {
        let mut values = Vec::new();
        while let Ok(job) = inbox.try_recv() {
            values.push(match job.what {
                SettingsSave::Sun(value) => value,
                other => panic!("a save carried a column this row does not write: {other:?}"),
            });
        }
        values
    };
    assert_eq!(
        admitted, want,
        "the admitted saves are not the arguments the script sent, in order"
    );
    assert!(
        inbox.try_recv().is_err(),
        "a fifth save was admitted for four calls"
    );
}

/// The bound's own edge: four writes are admitted and the fifth is refused, and
/// the refusal takes the model back with it.
///
/// The pin has no case for this. `rs.Save()` is an event invoke with no answer
/// channel (`RegionSettings.cs` 120-123) and its queue is unbounded in the sense
/// that there is no queue — the save runs inline — so at the pin the model always
/// holds the last bool the script sent and the call answers void. Ferroan admits
/// the save on the region's write worker and the frame thread does not wait (D39),
/// so the admission can be refused where the pin's cannot. Assigning the model
/// first and admitting second would leave the frame holding a value no job
/// carries, and a restart would load the last *admitted* one: the two halves of
/// one call parting company, with the script told the write landed. So the
/// assignment and the admission are one step, the four-job bound stays, and the
/// refused call puts the model back and answers the refusal.
///
/// [docs/found/Q520.md](../../../../../docs/found/Q520.md) records the two words
/// the script now reads and why they are Ferroan's and not the pin's.
#[test]
fn the_full_queue_refuses_the_write_and_puts_the_model_back() {
    let frame = sun_frame(None, SUN_SETTINGS_ALLOWED_INI);
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");
    let bound = crate::environment_door::SETTINGS_SAVE_JOBS;

    // One call per admitted job, alternating the bool, so the queue's contents
    // say whether each job carries its own caller's argument or a read of the
    // model. The bound is read from the constant and not written out, so the test
    // follows the bound rather than going quiet beside it.
    let want: Vec<bool> = (0..bound).map(|index| index % 2 == 1).collect();
    for (index, value) in want.iter().enumerate() {
        want_void(
            &sun_answer(
                &frame,
                SCENE_SET_REGION_SUN_SETTINGS,
                SUN_SETTINGS_ROOT,
                region_args(i32::from(*value), 0, 12.0),
            ),
            "osSetRegionSunSettings",
        );
        assert_eq!(
            use_estate_sun(&frame),
            *value,
            "call {index} did not put its own bool on the model"
        );
    }

    // The queue is now at its bound, so the next call meets the refusal. It sends
    // the *opposite* bool of the last admitted one, which is what makes "the model
    // was put back" observable rather than assumed: an assignment left in place
    // would read the other value here and the assertion below would redden.
    let last = *want.last().expect("the bound admits at least one save");
    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(i32::from(!last), 0, 0.0),
        ),
        "osSetRegionSunSettings",
        "osSetRegionSunSettings: the settings-save queue is full",
    );
    assert_eq!(
        use_estate_sun(&frame),
        last,
        "the refused write left the model at a value no admitted job carries"
    );

    let admitted: Vec<bool> = {
        let mut values = Vec::new();
        while let Ok(job) = inbox.try_recv() {
            values.push(match job.what {
                SettingsSave::Sun(value) => value,
                other => panic!("a save carried a column this row does not write: {other:?}"),
            });
        }
        values
    };
    assert_eq!(
        admitted, want,
        "the refused write admitted a save, or an admitted one carried another caller's bool"
    );
}

/// The closed arm of the same admission, which the bound's edge above cannot
/// reach: with no worker holding the receiver the queue is not full, it is gone,
/// and the write answers the other of the two words `Scene::admit_settings_save`
/// carries.
///
/// That function returns `"the settings-save queue is full"` at
/// `scene_environment_door.rs` 201 and `"the settings-save queue is closed"` at
/// 221, and the handler wraps either into the script's answer
/// (`scene_sun_settings.rs` 444), so the two arms are two sentences a script can
/// read. Only the first had a witness, and the split is not cosmetic: the full
/// arm meets a bound and reports `region.settings-saves`, while the closed arm
/// reports nothing, because a queue with no receiver is not a queue at that
/// bound (`scene_environment_door.rs` 102-105 and the sibling admit's own
/// wording at 233-236). The two arms are two facts about the region.
///
/// The rig is the whole of the witness and changes no product code.
/// `TerrainFrame::settings_save_inbox` **takes** the receiver out of the frame's
/// own mutex (123-128), and `SettingsSaveInbox` is a bare
/// `tokio::sync::mpsc::Receiver` (`environment_door.rs` 179), so dropping the
/// guard this test holds is exactly what a region whose worker never started
/// looks like from the frame thread, and the next `try_send` answers
/// `TrySendError::Closed` at 205.
///
/// Two things this does **not** witness, both named rather than left as silence.
/// The arm's `tracing::warn!` is not observed and cannot be: the note at
/// 206-217 gives the wall — the arm runs on the frame thread, and a frame-thread
/// emission is what no test-thread subscriber reaches (Q665). Nor is the
/// readout split above asserted. `ferroan_diag`'s counters are process-global
/// and this binary's tests run in parallel, so a `metrics()` delta taken here
/// would race with every other test in the crate that crosses a bound, and a
/// test that reddens under load is worse than the gap it would close. The split
/// is `scene_environment_door.rs`'s to state; what this test pins is the half a
/// caller can observe, which is the word and the model.
///
/// The pin has no case for it either. Its save runs inline and cannot be closed,
/// so as with the full arm the divergence is Ferroan's bound showing itself and
/// [docs/found/Q520.md](../../../../../docs/found/Q520.md) records it.
#[test]
fn the_closed_queue_refuses_the_write_with_its_own_word() {
    let frame = sun_frame(None, SUN_SETTINGS_ALLOWED_INI);
    let inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");
    // No worker holds the receiver, so the queue is closed and not full.
    drop(inbox);

    // The opposite of the model's own value, which is what makes "the model was
    // put back" observable rather than assumed, as in the full arm above.
    let before = use_estate_sun(&frame);
    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_ROOT,
            region_args(i32::from(!before), 0, 0.0),
        ),
        "osSetRegionSunSettings",
        "osSetRegionSunSettings: the settings-save queue is closed",
    );
    assert_eq!(
        use_estate_sun(&frame),
        before,
        "the refused write left the model at a value no job carries"
    );
}

/// The owner-named line admits the part it names and refuses the part beside it,
/// on all five names whose gate the handler runs.
///
/// This is `OsslGate.cs` 216-218 — `if ((functionControl & OWNERUUID) != 0 &&
/// perms.AllowedOwners.Contains(host.OwnerID)) return string.Empty;` — read off
/// the *calling* part and not off a nil one, and the pair is what makes it a
/// witness rather than a tautology. An implementation that handed the gate a nil
/// host owner, the stance this row replaced, refuses the owner here too and the
/// first assertion reddens; an implementation that admitted every caller reddens
/// the second. The four uuids are distinct on purpose for the same reason: a part
/// given the uuid its own line names would pass against a nil host and prove
/// nothing, because the gate reads `host.OwnerID` and not the part's uuid.
///
/// The two `TlHigh` writes are admitted here without meeting the threat test, and
/// that is the pin's order and not a hole in it: a uuid line leaves
/// `AllowedControl` at `OWNERUUID`, which is neither `THREATLEVEL`, `0` nor
/// `ALL`, so `Test` falls past the threat arm at 208-212 to the owner admission at
/// 217. The shipped estate-form lines the pin carries for three of these names
/// (`osslDefaultEnable.ini` 88, 93, 94) cannot witness this, because they expand
/// to role tokens that read `world.RegionInfo.EstateSettings` (229-232) and the
/// scene's caller carries [`NoWorld`], which grants no role token (D229).
#[test]
fn the_owner_line_admits_the_calling_part_and_refuses_the_one_beside_it() {
    let frame = sun_parts_frame(
        None,
        &sun_owner_ini(&SUN_SETTINGS_GATED),
        vec![
            sun_owned_part(SUN_SETTINGS_OWNED_PART, SUN_SETTINGS_OWNER),
            sun_owned_part(SUN_SETTINGS_STRANGERS_PART, SUN_SETTINGS_STRANGER),
        ],
    );
    let mut inbox = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");

    for name in SUN_SETTINGS_GATED {
        let func = sun_gated_func(name);
        let admitted = sun_answer(&frame, func, SUN_SETTINGS_OWNED_PART, sun_gated_args(name));
        if name == "osSunGetParam" {
            assert_eq!(
                want_float(&admitted, name),
                365.0,
                "the named owner's osSunGetParam did not answer its line"
            );
        } else {
            want_void(&admitted, name);
        }

        want_refusal(
            &sun_answer(
                &frame,
                func,
                SUN_SETTINGS_STRANGERS_PART,
                sun_gated_args(name),
            ),
            name,
            &sun_stranger_refusal(name),
        );
    }

    // The five names carry one write between them. It was admitted once and
    // refused once, so the model holds the admitted call's bool and the queue
    // holds that one job and no more.
    assert!(
        !use_estate_sun(&frame),
        "the refused write moved the model off the admitted call's value"
    );
    match inbox
        .try_recv()
        .expect("the admitted write holds a job")
        .what
    {
        SettingsSave::Sun(value) => {
            assert!(!value, "the admitted save carries a bool no call sent")
        }
        other => panic!("the write admitted the wrong column: {other:?}"),
    }
    assert!(
        inbox.try_recv().is_err(),
        "the refused write admitted a save"
    );
}

// ── The recording of the seven names ────────────────────────────────────────

/// `fixtures/script-oracle/sun-settings.txt` — the pin's own Phlox engine over
/// the pin's own environment module, answering the seven names through the LSL
/// prelude `tools/script-oracle/Program.cs` 765-779 spells into every set's
/// script — and the digest beside it. `cargo xtask script-oracle verify --only
/// sun-settings` reproduces the file byte for byte from the clean Pin10
/// checkout, and the digest is what turns that from a claim in a log into a
/// claim this test makes.
///
/// **What this adds to the tests above.** Those read the pin's C# and assert
/// what the source says the engine does. These read the engine's own answers and
/// assert what it gave: a handler that answered the source's reading and not the
/// engine's behaviour passes the tests above and reddens here.
///
/// **What it does not claim.** The two rigs differ in shape, and what is
/// compared is answers and not geometry. The set rezzes one part per section
/// from three shapes over a two-band land channel it builds itself — band a
/// 0-128 m, owned by one uuid and carrying a parcel environment, band b 128-256 m,
/// owned by another and carrying a parcel with no environment cell on it — and
/// the three shapes are the owner's part inside band a, the owner's part inside
/// band b, which is a band its owner does not own, and the stranger's part inside
/// band a. This replay's parts sit at [`SUN_SETTINGS_AT`] over a one-parcel test
/// cover, or over no parcel map at all where no `day_length` is read. A parcel's
/// day length ahead of the region's is the same fact whether the parcel is band a
/// or the whole cover, and a part's owner is the same fact whether it was rezzed
/// or stored. The section's own `band-a`, `band-b`, `band-a-land-object-is-stable`,
/// `module-land-channel-is-the-scene-object`, `part-owner` and `part-position`
/// lines are the set's record of its own rig; no test below reads them, and the
/// uuids on both sides are four different sets of values whose *relationship* is
/// what the comparison ties.
///
/// **The clock.** Each of the four frozen sections carries `clock t <before>
/// <after> target <value> day-offset <n> [parcel-day-offset <m>]`: the two
/// instants the pin's clock read either side of the run, the fraction it was
/// pinned to, and the offsets that put `now + DayOffset` there with `DayLength`
/// at `int.MaxValue` — Q547's technique, and `sun-hour-midnight`'s
/// `day-offset -1798463169` is its midnight arm, `now + DayOffset` about −300 s,
/// so the pin's `%` answers a negative remainder and `Utils.Clamp` maps it to
/// `0.0f` rather than an exact zero. The tool masks every `clock ` line to
/// `clock *` on both sides before it compares, so those numbers are the set's to
/// vouch for and not the recording's to freeze; what *is* compared below is the
/// arithmetic they stand on.
const SUN_SETTINGS_RECORDING: &str =
    include_str!("../../../../../fixtures/script-oracle/sun-settings.txt");
const SUN_SETTINGS_DIGEST: &str =
    include_str!("../../../../../fixtures/script-oracle/sun-settings.sha256");

/// The pin the recording was written at: the same `7dbaf74dd6…` the tree's
/// other recordings name and [`REFERENCES.md`] pins.
const SUN_SETTINGS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The thirteen sections, in the order the set runs them. The list is a tie and
/// not a curiosity: a section the set stops running leaves a hole the
/// per-section tests below would each find by name in their own turn, and this
/// one finds it first and says which.
const SUN_SETTINGS_SECTIONS: [&str; 13] = [
    "params-parcel",
    "params-region-band",
    "params-no-module",
    "sun-hour-quarter",
    "sun-hour-noon",
    "sun-hour-afternoon",
    "sun-hour-midnight",
    "write-refused-region",
    "write-refused-estate",
    "write-owner-off",
    "write-owner-wrap",
    "write-owner-refused",
    "switch-off",
];

/// The longest the two recorded clock instants of one frozen section may be
/// apart. At `DayLength = int.MaxValue` the pinned fraction moves `dt / 2^31`,
/// and an `f32` at 0.25 has a half-ulp of 1.49e-8, so the window in which the
/// pinned fraction is still the same `f32` is about 32 s; at 0.5 and 0.75 it is
/// about 64 s. The recorded pair is required inside the tightest of them, which
/// is what makes reading the hour at `before` and comparing it to the answer the
/// engine gave at `after` a sound comparison and not a coincidence.
const SUN_SETTINGS_FROZEN_WINDOW: f64 = 30.0;

/// The channel the pin's engine shouts a script's stop on. The set's `death`
/// line carries it and no test compares the shout's own text, because the shout
/// embeds the asset id `RezScriptInto` drew at random (`UUID.Random()` for both
/// the item and the asset, which is also what keeps every section's bytecode
/// cache key distinct) and so cannot be recorded byte for byte. The gate's words
/// ride the `status` line's `terminated=` field instead, and that is compared.
const SUN_SETTINGS_DEATH_CHANNEL: i32 = 2147483647;

/// One `clock ` line's five numbers.
struct SunClock {
    before: f64,
    after: f64,
    target: f64,
    day_offset: i64,
    parcel_day_offset: Option<i64>,
}

/// One section of the recording: its name and its lines, in the order the set
/// wrote them.
struct SunRecorded {
    name: &'static str,
    lines: Vec<&'static str>,
}

impl SunRecorded {
    /// The section's one `key value` line's value. Two, or none, is a panic and
    /// not a null: a set that stops writing a line this comparison reads has to
    /// fail here and not answer something quiet.
    fn field(&self, key: &str) -> &str {
        self.maybe(key)
            .unwrap_or_else(|| panic!("the {} section carries no {key} line", self.name))
    }

    /// The section's one `key value` line, or nothing. `clock ` is the one line
    /// not every section carries, and the four frozen ones are found by it and
    /// not by name.
    fn maybe(&self, key: &str) -> Option<&str> {
        let mut found: Option<&str> = None;
        for line in &self.lines {
            if let Some(rest) = Self::value_of(line, key) {
                assert!(
                    found.is_none(),
                    "the {} section carries two {key} lines",
                    self.name
                );
                found = Some(rest);
            }
        }
        found
    }

    /// Every `key value` line's value, in the order the set wrote them. The
    /// lines are `'static` — the file is an `include_str!` — so the values are
    /// too, and a section's cases can be held beside a test's own names without
    /// borrowing the recording.
    fn fields(&self, key: &str) -> Vec<&'static str> {
        self.lines
            .iter()
            .filter_map(|line| Self::value_of(line, key))
            .collect()
    }

    /// The section's `case` lines as `(name, hash)` pairs, in the order the set
    /// wrote them. A `case` line carries the statement's text and its sha256, so
    /// the name is one word and not the rest of the line, and the hash is
    /// required to be sixty-four lower-case hex digits: a `case` line the set did
    /// not write fails here rather than answering a name nobody can look up.
    fn cases(&self) -> Vec<(&'static str, &'static str)> {
        self.fields("case")
            .into_iter()
            .map(|line| {
                let (name, hash) = line.split_once(' ').unwrap_or_else(|| {
                    panic!(
                        "the {} section's case line is {:?}, a name and nothing else",
                        self.name, line
                    )
                });
                assert_eq!(
                    hash.len(),
                    64,
                    "the {} section's {} case hash is {} characters, not 64",
                    self.name,
                    name,
                    hash.len()
                );
                assert!(
                    hash.bytes()
                        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')),
                    "the {} section's {} case hash is not lower-case hex: {hash}",
                    self.name,
                    name
                );
                (name, hash)
            })
            .collect()
    }

    /// One `key value` line's value, or nothing. The key has to be a whole word
    /// at the start of the line, so `region-day-length` does not answer for a
    /// line that merely begins with it.
    fn value_of<'a>(line: &'a str, key: &str) -> Option<&'a str> {
        line.strip_prefix(key)
            .filter(|rest| rest.starts_with(' '))
            .map(|rest| &rest[1..])
    }

    fn bool_word(word: &str, section: &str, key: &str) -> bool {
        match word {
            "true" => true,
            "false" => false,
            other => panic!("the {section} section's {key} is {other}, not a bool"),
        }
    }

    fn number(&self, key: &str) -> i64 {
        Self::integer(Some(self.field(key)), self.name, key)
    }

    /// One word as an integer, or a panic naming the line.
    fn integer(word: Option<&str>, section: &str, key: &str) -> i64 {
        let word = word.unwrap_or_else(|| panic!("the {section} section's {key} line is empty"));
        word.parse()
            .unwrap_or_else(|_| panic!("the {section} section's {key} is not an integer: {word}"))
    }

    /// One word as a real number, or a panic naming the line.
    fn real(word: Option<&str>, section: &str, key: &str) -> f64 {
        let word = word.unwrap_or_else(|| panic!("the {section} section's {key} is missing"));
        word.parse()
            .unwrap_or_else(|_| panic!("the {section} section's {key} is not a number: {word}"))
    }

    /// The `status` line's `terminated=` field: the gate's own words where the
    /// script died and `-` where it did not. The harness writes the run state
    /// and the termination reason into one line, so the reason has to be lifted
    /// out of it rather than read as a line of its own.
    fn terminated(&self) -> &str {
        self.field("status")
            .rsplit_once(" terminated=")
            .map_or_else(
                || {
                    panic!(
                        "the {} section's status line carries no terminated= field",
                        self.name
                    )
                },
                |(_, reason)| reason,
            )
    }

    /// The `region-settings-<side>` line as the pin's three words, in the order
    /// the set wrote them: `use-estate-sun <bool> fixed-sun <bool> sun-position
    /// <number>`.
    fn settings_words(&self, side: &str) -> (bool, bool, f64) {
        let line = self.field(&format!("region-settings-{side}"));
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(
            words.len(),
            6,
            "the {} section's region-settings-{side} line is not three key-value pairs: {line}",
            self.name
        );
        assert_eq!(
            words[0], "use-estate-sun",
            "the {line} is not the pin's three words"
        );
        assert_eq!(
            words[2], "fixed-sun",
            "the {line} is not the pin's three words"
        );
        assert_eq!(
            words[4], "sun-position",
            "the {line} is not the pin's three words"
        );
        (
            Self::bool_word(words[1], self.name, "use-estate-sun"),
            Self::bool_word(words[3], self.name, "fixed-sun"),
            Self::real(Some(words[5]), self.name, "sun-position"),
        )
    }

    /// The `death <count> [<channel>]` line's two words. `death 0` is the live
    /// section; `death 1 2147483647` is the one the engine stopped.
    fn deaths(&self) -> (i64, Option<i32>) {
        let mut words = self
            .field("death")
            .split(' ')
            .filter(|word| !word.is_empty());
        let count = Self::integer(words.next(), self.name, "death");
        match words.next() {
            None => {
                assert_eq!(
                    count, 0,
                    "the {} section lost a script and names no channel",
                    self.name
                );
                (count, None)
            }
            Some(channel) => {
                assert!(
                    count > 0,
                    "the {} section names a death channel and lost nothing",
                    self.name
                );
                assert!(
                    words.next().is_none(),
                    "the {} section's death line carries a third word",
                    self.name
                );
                let channel = Self::integer(Some(channel), self.name, "death channel");
                (
                    count,
                    Some(i32::try_from(channel).unwrap_or_else(|_| {
                        panic!(
                            "the {} section's death channel does not fit an i32: {channel}",
                            self.name
                        )
                    })),
                )
            }
        }
    }

    /// The `clock ` line, or nothing for a section that did not freeze one.
    fn clock(&self) -> Option<SunClock> {
        let words: Vec<&str> = self
            .maybe("clock")?
            .split(' ')
            .filter(|word| !word.is_empty())
            .collect();
        let mut words = words.into_iter();
        let section = self.name;
        assert_eq!(
            words.next(),
            Some("t"),
            "the {section} section's clock line is not a `t` clock"
        );
        let before = Self::real(words.next(), section, "clock before");
        let after = Self::real(words.next(), section, "clock after");
        assert_eq!(
            words.next(),
            Some("target"),
            "the {section} section's clock line has no target"
        );
        let target = Self::real(words.next(), section, "clock target");
        assert_eq!(
            words.next(),
            Some("day-offset"),
            "the {section} section's clock line has no day-offset"
        );
        let day_offset = Self::integer(words.next(), section, "clock day-offset");
        let parcel_day_offset = match words.next() {
            None => None,
            Some(name) => {
                assert_eq!(
                    name, "parcel-day-offset",
                    "the {section} section's clock line carries {name} after day-offset"
                );
                Some(Self::integer(
                    words.next(),
                    section,
                    "clock parcel-day-offset",
                ))
            }
        };
        assert!(
            words.next().is_none(),
            "the {section} section's clock line carries a word past its offsets"
        );
        Some(SunClock {
            before,
            after,
            target,
            day_offset,
            parcel_day_offset,
        })
    }

    /// Every `said <channel> <hex>` line, decoded. The hex is the set's own
    /// UTF-8 encoding of what the script said, and channel 0 is the only channel
    /// this set says on: a script that shouted on 2147483647 is a death and not
    /// a say, and [`SunRecorded::deaths`] counts those instead.
    fn says(&self) -> Vec<String> {
        self.fields("said")
            .iter()
            .map(|line| {
                let (channel, hex) = line.split_once(' ').unwrap_or_else(|| {
                    panic!(
                        "the {} section carries a said line with no channel",
                        self.name
                    )
                });
                assert_eq!(
                    channel, "0",
                    "the {} section said on channel {channel}, which no test here reads",
                    self.name
                );
                let bytes: Vec<u8> = (0..hex.len())
                    .step_by(2)
                    .map(|at| {
                        let pair = hex.get(at..at + 2).unwrap_or_else(|| {
                            panic!("the {} section's said line ends mid-pair", self.name)
                        });
                        u8::from_str_radix(pair, 16).unwrap_or_else(|_| {
                            panic!("the {} section's said line is not hex", self.name)
                        })
                    })
                    .collect();
                String::from_utf8(bytes).unwrap_or_else(|_| {
                    panic!("the {} section's said line is not utf-8", self.name)
                })
            })
            .collect()
    }
}

/// The recording and its thirteen sections, with the digest and the pin tied in
/// the parse: a file that is not the one the set wrote, or that moved under this
/// round, fails every test below at once rather than one at a time.
struct SunRecording {
    pin: &'static str,
    sections: Vec<SunRecorded>,
}

impl SunRecording {
    /// One section by name, or a panic naming what the recording holds instead.
    fn section(&self, name: &str) -> &SunRecorded {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| {
                let held: Vec<&str> = self.sections.iter().map(|section| section.name).collect();
                panic!("the recording holds no {name} section; it holds {held:?}")
            })
    }

    /// One recorded case paired with the text its own `said` line carries after
    /// the case name: the float `F(…)` spelled for a read, and `done` for one of
    /// the five writes, whose script says a word and not a number.
    fn answers(&self, name: &str) -> Vec<SunAnswered> {
        let section = self.section(name);
        let cases = section.cases();
        let says = section.says();
        assert_eq!(
            cases.len(),
            says.len(),
            "the {} section carries {} cases and {} says",
            name,
            cases.len(),
            says.len()
        );
        cases
            .into_iter()
            .zip(says)
            .map(|((case, _hash), text)| {
                let (said, value) = text.split_once(' ').unwrap_or_else(|| {
                    panic!(
                        "the {} section's say {:?} is a name and nothing else",
                        name, text
                    )
                });
                assert_eq!(
                    said, case,
                    "the {} section's says are not in its case order: {said} answered for {case}",
                    name
                );
                SunAnswered {
                    case,
                    value: value.to_owned(),
                }
            })
            .collect()
    }
}

/// One recorded case and what the engine said for it.
struct SunAnswered {
    case: &'static str,
    value: String,
}

/// The recording, its pin and its sections. The digest is checked here and not
/// in a test, so no test below can run against a file the digest does not cover.
fn sun_recording() -> SunRecording {
    assert_eq!(
        sun_sha256(SUN_SETTINGS_RECORDING.as_bytes()),
        SUN_SETTINGS_DIGEST.trim(),
        "the digest does not cover the recording"
    );

    let mut pin: Option<&'static str> = None;
    let mut sections: Vec<SunRecorded> = Vec::new();
    for line in SUN_SETTINGS_RECORDING.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("pin ") {
            assert!(pin.is_none(), "the recording carries two pin lines");
            pin = Some(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("section ") {
            assert!(
                !rest.is_empty(),
                "the recording carries a section line with no name"
            );
            sections.push(SunRecorded {
                name: rest,
                lines: Vec::new(),
            });
            continue;
        }
        assert!(
            !sections.is_empty(),
            "the recording carries {line:?} before its first section"
        );
        sections
            .last_mut()
            .expect("a section was pushed above")
            .lines
            .push(line);
    }
    SunRecording {
        pin: pin.unwrap_or_else(|| panic!("the recording carries no pin line")),
        sections,
    }
}

fn sun_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One float as the recording's LSL prelude spells it — the same `F` above at
/// [`velocity_mass_exact`]'s source, and decoded the same way there: `+0`, `-0`,
/// `nan`, `+inf`, `-inf`, or a sign, a significand below 2^24 and a power of two
/// (`tools/script-oracle/Program.cs` `ExactText` 758-775, whose `F` halves a
/// value at or above 2 and doubles one below 1, so no bit is lost and the
/// significand is an integer). The exponents this recording carries are the ones
/// a day length, an hour and a hundredfold product land in, well inside the
/// range where `2f32.powi` is the exact power of two it names.
fn sun_exact(text: &str, what: &str) -> f32 {
    if text == "nan" {
        return f32::NAN;
    }
    let (sign, rest) = if let Some(rest) = text.strip_prefix('+') {
        (1.0, rest)
    } else if let Some(rest) = text.strip_prefix('-') {
        (-1.0, rest)
    } else {
        panic!("the {what} number carries no sign: {text}")
    };
    if rest == "inf" {
        return sign * f32::INFINITY;
    }
    if rest == "0" {
        // The prelude reads the sign of a zero with `llAtan2`, so `-0` and `+0`
        // are two different recorded answers and the decode keeps them apart.
        // The midnight section's `+0` is that arm, and not a clamped negative:
        // a negative hour would arrive here as `-<significand>p<exponent>`.
        return sign * 0.0;
    }
    let (mantissa, exponent) = rest
        .split_once('p')
        .unwrap_or_else(|| panic!("the {what} number has no exponent: {text}"));
    let mantissa: i64 = mantissa
        .parse()
        .unwrap_or_else(|_| panic!("the {what} significand is an integer: {text}"));
    let exponent: i32 = exponent
        .parse()
        .unwrap_or_else(|_| panic!("the {what} exponent is an integer: {text}"));
    assert!(
        mantissa.unsigned_abs() < 1 << 24,
        "the {what} significand is not 24 bits: {text}"
    );
    sign * (mantissa as f32) * 2f32.powi(exponent)
}

/// The sixteen recorded parameter reads: the case the set named it, the parameter
/// name it asks for, and which of the two getter twins it goes through —
/// `osSunGetParam` (`LSLSystemAPI.cs` 13587) or the one the row names first,
/// `osGetSunParam` (13584). The two share one body (13568-13581) and part
/// company only on the gate's threat level, both of them `TlNone` and both
/// admitted at the ceiling Ferroan ships, so the pair is one parameter read
/// twice and the recording says so: `parcel-day-length` and
/// `parcel-deprecated-day-length` answer the same number.
const SUN_SETTINGS_PARAM_READS: [(&str, &str, bool); 16] = [
    ("parcel-day-length", "day_length", false),
    ("parcel-year-length", "year_length", false),
    ("parcel-day-night-offset", "day_night_offset", false),
    ("parcel-update-interval", "update_interval", false),
    ("parcel-day-time-scale", "day_time_sun_hour_scale", false),
    ("parcel-unknown-name", "no-such-parameter", false),
    ("parcel-upper-case-name", "DAY_LENGTH", false),
    ("parcel-empty-name", "", false),
    ("parcel-deprecated-day-length", "day_length", true),
    ("parcel-deprecated-year-length", "year_length", true),
    ("region-band-day-length", "day_length", false),
    ("region-band-deprecated-day-length", "day_length", true),
    ("region-band-year-length", "year_length", false),
    ("no-module-day-length", "day_length", false),
    ("no-module-deprecated-day-length", "day_length", true),
    ("no-module-year-length", "year_length", false),
];

/// The calls one recorded case posts, in the order the set's own script states
/// them. Every case posts one call whose answer the script said, except the two
/// in `params-parcel` that write a parameter and then read it back: those post
/// the write first and the read last, and the recorded answer is the last
/// one's.
///
/// The key is the section and the case together, because `write` is one name in
/// five sections and each section's own call is what its own LSL says
/// (`fixtures/script-oracle/sun-settings-write-owner-wrap.lsl` posts
/// `osSetRegionSunSettings(1, 1, 30.0)` where `write-owner-off` posts
/// `(0, 0, 6.0)`). A case the recording names and this table does not panics,
/// and [`the_recording_holds_every_case_this_table_names`] walks the file's
/// cases through it in both directions, so the two cannot drift without
/// reddening.
fn sun_recorded_calls(section: &str, case: &str) -> Vec<(i32, SceneArgs)> {
    if let Some((_, param, deprecated)) = SUN_SETTINGS_PARAM_READS
        .iter()
        .find(|(name, _, _)| *name == case)
    {
        let func = if *deprecated {
            SCENE_SUN_GET_PARAM
        } else {
            SCENE_GET_SUN_PARAM
        };
        return vec![(func, name_args(param))];
    }
    match (section, case) {
        ("params-parcel", "set-sun-param") => vec![
            (SCENE_SET_SUN_PARAM, param_args("day_length", 1000.0)),
            (SCENE_GET_SUN_PARAM, name_args("day_length")),
        ],
        ("params-parcel", "set-sun-param-deprecated") => vec![
            (SCENE_SUN_SET_PARAM, param_args("year_length", 500.0)),
            (SCENE_SUN_GET_PARAM, name_args("year_length")),
        ],
        // The six hour reads: the four frozen sections' `t`, the no-module
        // section's `no-module-sun-hour`, whose body holds no clock and answers
        // the `0f` fallback, and the master switch's `hour`.
        (_, "t") | (_, "hour") | (_, "no-module-sun-hour") => {
            vec![(SCENE_GET_CURRENT_SUN_HOUR, no_args())]
        }
        ("write-refused-region", "write") => {
            vec![(SCENE_SET_REGION_SUN_SETTINGS, region_args(1, 0, 6.0))]
        }
        ("write-refused-estate", "write") => {
            vec![(SCENE_SET_ESTATE_SUN_SETTINGS, estate_args(0, 6.0))]
        }
        ("write-owner-off", "write") => {
            vec![(SCENE_SET_REGION_SUN_SETTINGS, region_args(0, 0, 6.0))]
        }
        ("write-owner-wrap", "write") => {
            vec![(SCENE_SET_REGION_SUN_SETTINGS, region_args(1, 1, 30.0))]
        }
        ("write-owner-refused", "write") => {
            vec![(SCENE_SET_REGION_SUN_SETTINGS, region_args(1, 0, 6.0))]
        }
        (section, case) => panic!(
            "the {section} section's {case} case has no call in this replay's table, or the \
             table names a case the recording does not hold"
        ),
    }
}

/// One case's recorded answer as a float, or a panic naming the case.
fn sun_recorded_float(answers: &[SunAnswered], case: &str, section: &str) -> f32 {
    let answered = answers
        .iter()
        .find(|answered| answered.case == case)
        .unwrap_or_else(|| panic!("the {section} section answers no {case} case"));
    sun_exact(&answered.value, &format!("{section}/{case}"))
}

/// The frame a `params-*` section ran on: the module installed with the
/// section's own region day where its `module` line says `installed`, and the
/// clock frozen at the instant the rest of the tree's rigs freeze to.
///
/// The three `params-*` sections read no hour but `no-module-sun-hour`, whose
/// body holds no clock at all and answers the `0f` fallback with no module
/// installed, so the instant below is not the recording's and nothing compared
/// here depends on it.
fn sun_params_frame(
    section: &SunRecorded,
    parcels: Option<crate::parcels::ParcelMap>,
) -> TerrainFrame {
    let frame = sun_frame(parcels, SUN_SETTINGS_SHIPPED_INI);
    let module = section.field("module");
    if module == "installed" {
        install(
            &frame,
            region_module(
                i32::try_from(section.number("region-day-length"))
                    .expect("the recorded region day length fits an i32"),
                i32::try_from(section.number("region-day-offset"))
                    .expect("the recorded region day offset fits an i32"),
            ),
        );
    } else {
        assert_eq!(
            module, "none",
            "the {} section's module line is {module}",
            section.name
        );
    }
    freeze(&frame, SUN_SETTINGS_NOON);
    frame
}

/// The frame's three sun words against the recording's, on one side.
fn sun_recorded_settings(frame: &TerrainFrame, section: &SunRecorded, side: &str) {
    let (estate, fixed, position) = section.settings_words(side);
    let model = frame
        .region_info_state()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers")
        .0;
    assert_eq!(
        model.settings.use_estate_sun, estate,
        "the {} section's {side} use-estate-sun is not the recording's",
        section.name
    );
    assert_eq!(
        model.settings.fixed_sun(),
        fixed,
        "the {} section's {side} fixed-sun is not the recording's",
        section.name
    );
    assert_eq!(
        model.settings.sun_position(),
        position,
        "the {} section's {side} sun-position is not the recording's",
        section.name
    );
}

/// A stopped section's other three witnesses: the script died on the engine's
/// shout channel, the run state is the pin's `Killed`, nothing was said, and —
/// where the set watched it, which `switch-off` did not — the model moved
/// nothing between the two sides.
fn sun_refused(frame: &TerrainFrame, section: &SunRecorded, watched: bool) {
    let (deaths, channel) = section.deaths();
    assert_eq!(
        (deaths, channel),
        (1, Some(SUN_SETTINGS_DEATH_CHANNEL)),
        "the {} section's death is not one script on the engine's shout channel",
        section.name
    );
    assert_eq!(
        section.field("state"),
        "Killed",
        "the {} section's run state is not the pin's Killed",
        section.name
    );
    assert!(
        section.says().is_empty(),
        "the {} section said something after its script was stopped",
        section.name
    );
    if watched {
        sun_recorded_settings(frame, section, "before");
        sun_recorded_settings(frame, section, "after");
        assert_eq!(
            section.settings_words("before"),
            section.settings_words("after"),
            "a refused write moved the model"
        );
    } else {
        assert!(
            section.maybe("region-settings-before").is_none()
                && section.maybe("region-settings-after").is_none(),
            "the {} section watched its model and the set says it did not",
            section.name
        );
    }
}

/// The recording's shape, and the table's completeness in both directions.
///
/// Thirteen sections in the set's own order, each on the pin's Phlox engine,
/// each's death agreeing with its run state and with whether anything was said,
/// each's queue empty, and every one of its 29 cases carrying a call in
/// [`sun_recorded_calls`]. The last is the tie that keeps the two from drifting:
/// a case added to the set without a call reddens the panic in that function,
/// and a call left there after its case went reddens the walk back over the
/// table below.
#[test]
fn the_recording_holds_every_case_this_table_names() {
    let recording = sun_recording();
    assert_eq!(
        recording.pin, SUN_SETTINGS_PIN,
        "sun-settings.txt is not the recording at the pin"
    );
    let names: Vec<&str> = recording
        .sections
        .iter()
        .map(|section| section.name)
        .collect();
    assert_eq!(
        names, SUN_SETTINGS_SECTIONS,
        "the recording's sections are not the thirteen the set runs, in the set's order"
    );

    let mut held: Vec<(&str, &str)> = Vec::new();
    let mut reads = 0;
    for name in SUN_SETTINGS_SECTIONS {
        let section = recording.section(name);
        assert_eq!(
            section.field("engine"),
            "InWorldz.Phlox",
            "the {name} section did not run the pin's Phlox engine"
        );
        let module = section.field("module");
        assert!(
            module == "installed" || module == "none",
            "the {name} section's module line is {module}"
        );
        assert_eq!(
            section.field("on-run-queue"),
            "false",
            "the {name} section's script was not on the run queue"
        );
        assert_eq!(
            section.number("queue"),
            0,
            "the {} section's run queue is not empty",
            name
        );

        let (deaths, channel) = section.deaths();
        match (deaths, channel) {
            (0, None) => {
                assert_eq!(
                    section.field("state"),
                    "Waiting",
                    "the {} section lost nothing and did not wait",
                    name
                );
                assert_eq!(
                    section.terminated(),
                    "-",
                    "the {} section lost nothing and carries a termination reason",
                    name
                );
                assert!(
                    !section.says().is_empty(),
                    "the {} section ran to the end and said nothing",
                    name
                );
            }
            (1, Some(SUN_SETTINGS_DEATH_CHANNEL)) => {
                assert_eq!(
                    section.field("state"),
                    "Killed",
                    "the {} section lost a script and did not die",
                    name
                );
                assert_ne!(
                    section.terminated(),
                    "-",
                    "the {} section lost a script with no reason recorded",
                    name
                );
            }
            (lost, other) => panic!(
                "the {name} section lost {lost} scripts on channel {other:?}, which is neither \
                 the live shape nor the stopped one"
            ),
        }

        for (case, _hash) in section.cases() {
            held.push((name, case));
            reads += usize::from(
                SUN_SETTINGS_PARAM_READS
                    .iter()
                    .any(|(named, _, _)| *named == case),
            );
        }
    }

    assert_eq!(
        reads,
        SUN_SETTINGS_PARAM_READS.len(),
        "the recording holds {reads} parameter reads and the table names {}",
        SUN_SETTINGS_PARAM_READS.len()
    );
    assert_eq!(
        held.len(),
        29,
        "the recording holds {} cases and the set's case list names 29",
        held.len()
    );
    for (case, _, _) in &SUN_SETTINGS_PARAM_READS {
        assert!(
            held.iter().any(|(_, named)| named == case),
            "the table names a {case} read the recording does not hold"
        );
    }
    for (section, case) in [
        ("params-parcel", "set-sun-param"),
        ("params-parcel", "set-sun-param-deprecated"),
        ("params-no-module", "no-module-sun-hour"),
        ("sun-hour-quarter", "t"),
        ("sun-hour-noon", "t"),
        ("sun-hour-afternoon", "t"),
        ("sun-hour-midnight", "t"),
        ("write-refused-region", "write"),
        ("write-refused-estate", "write"),
        ("write-owner-off", "write"),
        ("write-owner-wrap", "write"),
        ("write-owner-refused", "write"),
        ("switch-off", "hour"),
    ] {
        assert!(
            held.contains(&(section, case)),
            "the table names a {section}/{case} the recording does not hold"
        );
    }
}

/// The seventeen recorded reads of the three `params-*` sections, against the
/// frame each section ran on.
///
/// **What this says that the tests above do not.** They say the handler answers
/// what the pin's C# says; these say the handler answered what the engine
/// answered, at the numbers the engine's own rig held. `day_length` reaching the
/// parcel's `86400` and not the region's `7200` is a fact the pin stated in
/// source and the engine gave; so is the fold answering `86400` for `DAY_LENGTH`
/// and `0f` for the unknown and the empty name; so is the pair of deprecated
/// twins answering beside their own names; and so is the two-value write that
/// the read after it does not carry.
#[test]
fn the_recorded_reads_are_what_the_frame_answers() {
    let recording = sun_recording();
    let mut compared = 0;
    for name in ["params-parcel", "params-region-band", "params-no-module"] {
        let section = recording.section(name);
        // The parcel map is the test's and not the recording's, for the reason
        // the recording's own note gives: band a is a parcel carrying an
        // environment cell and band b a parcel carrying none, and this cover
        // differs the same way. `params-no-module` holds no parcel map at all,
        // because with no module the `14400f` arm is reached before the land
        // channel is.
        let parcels = match name {
            "params-parcel" => Some(parcel_cell(&format!(
                r#"{{"day_length":{},"day_offset":{}}}"#,
                section.number("parcel-day-length"),
                section.number("parcel-day-offset")
            ))),
            "params-region-band" => Some(crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0)),
            _ => None,
        };
        let frame = sun_params_frame(section, parcels);

        for answered in recording.answers(name) {
            // Every case posts the calls its own script states, in order, and
            // the recorded `said` line answers the **last** of them. The two
            // `set-sun-param` cases are the only ones that post more than one:
            // a write and then a read of the name it wrote, and the write is the
            // one that has to answer void.
            let outcomes: Vec<SceneAnswer> = sun_recorded_calls(name, answered.case)
                .into_iter()
                .map(|(func, args)| sun_answer(&frame, func, SUN_SETTINGS_ROOT, args))
                .collect();
            let (answer, before) = outcomes
                .split_last()
                .expect("every recorded case posts at least one call");
            let want = sun_exact(&answered.value, &format!("{name}/{}", answered.case));
            assert_eq!(
                want_float(answer, name),
                want,
                "{name} answered {} {want} and the pin answered {}",
                answered.case,
                answered.value
            );

            if let [write] = before {
                want_void(write, answered.case);
                let written = if answered.case == "set-sun-param" {
                    1000.0
                } else {
                    500.0
                };
                assert_ne!(
                    want, written,
                    "the {} case read back the {written} it wrote, so the setter is not the \
                     pin's no-op over an interface no class implements",
                    answered.case
                );
            }
            compared += 1;
        }
    }
    // Nineteen: `params-parcel`'s twelve (the eight fold names, the two
    // deprecated ones and the two setters), `params-region-band`'s three and
    // `params-no-module`'s four. The literal is the point of the assertion — the
    // loop above walks whatever the file holds, so a set that grew or lost a case
    // would still pass without it.
    assert_eq!(
        compared, 19,
        "the three params sections answer 19 cases — 12, 3 and 4 — and {compared} were compared"
    );
}

/// The four frozen hours, against the pin's own four.
///
/// Each section's `clock ` line carries the offset the set put on the region's
/// clock and the two instants it read either side of the run. This replay
/// freezes its own rig at the integer second of the first, installs a module
/// carrying that offset and the pin's `int.MaxValue` day length, and requires
/// the frame's hour to be the float the engine said. The recorded `target` is
/// tied to the recorded answer by the `24f` the pin's body multiplies by
/// (`LSLSystemAPI.cs` 13560-13565), so a section whose target and answer
/// disagree reddens before the frame is even built.
///
/// **What this witnesses and what it does not.** It sets
/// [`EnvironmentModule::get_day_fraction_time`] against the pin at four points
/// on one scale — a quarter, a half, three quarters and the midnight the clamp
/// makes — and it ties the two rigs' instants together through
/// [`SUN_SETTINGS_FROZEN_WINDOW`]. It does not witness the offsets' own
/// arithmetic: the set solves them against the wall clock it ran under and this
/// replay is given the same offset at the same instant, so the two agree by
/// construction on the instant and by comparison on the answer. The `after`
/// instant is read for that window and for nothing else; the post-pump check
/// that vouches for it is the set's, and this replay has no pump.
///
/// **The quarter's frozen parcel is installed, and that is what makes the
/// comparison a comparison.** `GetRegionDayFractionTime` (`EnvironmentModule.cs`
/// 1020-1024) answers `GetRegionEnvironment` (1007-1010), which reads the stored
/// row and the default and never the land channel, so a parcel beside the region
/// is inert for `osGetCurrentSunHour` — and a rig built on an empty parcel map
/// cannot say so, because no getter of either kind can be told apart by it.
/// `sun-hour-quarter` froze a parcel clock as well as the region's, at 0.75
/// against 0.25, so at its recorded instant the parcel's hour is 18 and the
/// region's is the 6 the pin answered. This replay builds that frame with the
/// covering parcel carrying the recording's own `parcel-day-length` and
/// `parcel-day-offset`, requires the hour to be the recorded 6 with it present,
/// requires the two frozen targets to be an hour apart, so a getter that
/// preferred a parcel clock reddens here and a section whose two clocks happened
/// to agree reddens rather than passing on nothing, and requires exactly one of
/// the four frames to carry a parcel at all, so a recording that lost the line
/// reddens instead of quietly comparing four hours on an empty map.
///
/// **The midnight arm is the one worth the four.** `now + DayOffset` is about
/// −300 s there, the pin's `%` answers a negative remainder, `Utils.Clamp` maps
/// it to `0.0f` and the answer is `+0` and not a negative hour. Rust's `%` on
/// `f64` keeps the sign as C#'s does, so the port's own `clamp_unit`
/// (`environment_module.rs` 921-927) is the same arm, and a port that used
/// `rem_euclid` would answer `23.999996` here — two `f32` ulps below 24, the
/// complement of a fraction the clamp would have taken to zero — and redden
/// against the recorded `+0`.
#[test]
fn the_frozen_hours_are_the_targets_scaled_by_24() {
    let recording = sun_recording();
    let mut frozen = 0;
    let mut with_parcel = 0;
    for name in SUN_SETTINGS_SECTIONS {
        let section = recording.section(name);
        let Some(clock) = section.clock() else {
            continue;
        };
        frozen += 1;

        let answers = recording.answers(name);
        let said = sun_recorded_float(&answers, "t", name);
        assert!(
            (clock.target * 24.0 - f64::from(said)).abs() < 1e-4,
            "the {name} section pinned {:.6} and answered {said}",
            clock.target
        );
        assert!(
            clock.after > clock.before && clock.after - clock.before < SUN_SETTINGS_FROZEN_WINDOW,
            "the {name} section's two instants are {} s apart, which is outside the window the \
             pinned fraction holds its f32 in",
            clock.after - clock.before
        );
        // Only `sun-hour-quarter` froze a parcel as well, and the head line that
        // says so is the one the set writes beside it.
        assert_eq!(
            clock.parcel_day_offset.is_some(),
            section_froze_a_parcel(&recording, name),
            "the {name} section's clock line and its head lines disagree on the parcel"
        );

        // The parcel the section froze, installed over the one part. Both numbers
        // are the recording's and not this file's: the head's `parcel-day-length`
        // and the clock line's `parcel-day-offset` are the pair `GetEnvironment`
        // (`EnvironmentModule.cs` 997-1004) reads off band a at the position the
        // set wrote, and `SunSettingsFrozen` (`Sets/SunSettings.cs` 810-821)
        // solved that offset from the section's parcel target.
        //
        // Installing it is the whole of the change. The pin's
        // `GetRegionDayFractionTime` (1020-1024) answers `GetRegionEnvironment`
        // (1007-1010), which reads the stored row and the default and never the
        // land channel, so the parcel beside the region is inert for
        // `osGetCurrentSunHour` — and a rig with no parcel in it cannot say so.
        // `sun-hour-quarter` is the one section that froze a parcel clock as well
        // as the region's, at 0.75 against 0.25, so at the recorded instant the
        // parcel's hour is 18 and the region's is the 6 the pin answered: a getter
        // that preferred a parcel clock whenever one was available would answer
        // 18 here and still have passed a comparison built on an empty map.
        let frozen_parcel = clock.parcel_day_offset.map(|offset| {
            parcel_cell(&format!(
                "{{\"day_length\":{},\"day_offset\":{}}}",
                section.field("parcel-day-length"),
                offset
            ))
        });
        if frozen_parcel.is_some() {
            with_parcel += 1;
        }

        let frame = sun_frame(frozen_parcel, SUN_SETTINGS_SHIPPED_INI);
        install(
            &frame,
            region_module(
                i32::MAX,
                i32::try_from(clock.day_offset).unwrap_or_else(|_| {
                    panic!("the {name} section's day offset does not fit an i32")
                }),
            ),
        );
        freeze(&frame, clock.before as i64);
        assert_eq!(
            want_float(
                &sun_answer(
                    &frame,
                    SCENE_GET_CURRENT_SUN_HOUR,
                    SUN_SETTINGS_ROOT,
                    no_args()
                ),
                "osGetCurrentSunHour"
            ),
            said,
            "the {name} section's hour is not what the pin answered at offset {} and t {} with its \
             frozen parcel installed",
            clock.day_offset,
            clock.before
        );
        // The parcel's own hour at the same instant, from the target the pin froze
        // it at under the same `24f` the pin's body multiplies by. The comparison
        // above tells the two getters apart only while the two hours differ, so
        // this says they do: a section whose parcel happened to read the region's
        // hour would pass with the parcel installed and witness nothing.
        if let Some(parcel_hour) = frozen_parcel_hour(&recording, name) {
            assert!(
                (parcel_hour - f64::from(said)).abs() > 1.0,
                "the {name} section froze its parcel at {parcel_hour} against the region's {}, an \
                 hour apart by less than one, so the parcel installed above cannot tell a region \
                 getter from one that preferred the parcel's",
                said
            );
        }
    }
    assert_eq!(
        frozen, 4,
        "the recording froze the clock in {frozen} sections and the set runs four"
    );
    // The rig is what makes the comparison a comparison, and it is built out of
    // the recording like everything else here: if the quarter's `parcel-day-offset`
    // line went missing, all four frames would be built on an empty parcel map and
    // every assertion above would still pass, because no getter of either kind can
    // be told apart by a rig with no parcel in it. One section freezes a parcel
    // clock and one frame carries it, and this says so.
    assert_eq!(
        with_parcel, 1,
        "{with_parcel} of the {frozen} frozen sections carried a frozen parcel clock into the rig \
         and the set freezes one, so the hours above were compared on an empty parcel map"
    );
}

/// Whether the section froze a parcel environment as well as the region's, read
/// from its head lines rather than from the clock line, so the two are compared
/// and not taken from one another.
fn section_froze_a_parcel(recording: &SunRecording, name: &str) -> bool {
    let section = recording.section(name);
    let head = frozen_parcel_hour(recording, name).is_some();
    let offset = section
        .clock()
        .and_then(|clock| clock.parcel_day_offset)
        .is_some();
    assert_eq!(
        head, offset,
        "the {name} section's frozen-parcel head line and its clock line disagree"
    );
    head
}

/// The hour the section's frozen parcel environment reads, from the target the
/// pin froze it at — `Sets/SunSettings.cs` 481 writes the line, and 810-821
/// solves the offset that puts `now + DayOffset` at `target * DayLength` — under
/// the same `24f` the pin's `osGetCurrentSunHour` body multiplies by
/// (`LSLSystemAPI.cs` 13564). Nothing for a section that froze no parcel, which
/// is three of the four: the other three leave band a on the parcel's own
/// `86400`/`43200` with the region frozen, and only the quarter solves two.
fn frozen_parcel_hour(recording: &SunRecording, name: &str) -> Option<f64> {
    recording
        .section(name)
        .maybe("parcel-environment-frozen-target")
        .map(|target| {
            SunRecorded::real(Some(target), name, "parcel-environment-frozen-target") * 24.0
        })
}

/// The four sections the gate stopped, against the gate's own words in both
/// trees.
///
/// Three of them are stopped by the handler's own `OsslCheck(Tl…, name)`, which
/// this replay runs, and the fourth — `switch-off` — stops `osGetCurrentSunHour`,
/// whose bare `OsslCheck()` the Rust handler does not run and the generated shim
/// arm in front of it does; the witness that it does is
/// `crates/ferroan-scripting/tests/sun_settings_bindings.rs`, which drives a real
/// script with the switch off. What is compared for that section is therefore the
/// text and not the handler's answer: the engine's stop and Ferroan's gate's
/// answer are the same words character for character, and the recording says
/// which of the gate's three refusals each section met — the threat-level
/// sentence, the owner-list one with no sentence, or the master switch's.
#[test]
fn the_gate_refused_what_the_pin_refused_with_the_gates_own_words() {
    let recording = sun_recording();

    // The two TlHigh writes under the shipped ini, which carries no `[OSSL]` key
    // and so leaves the maximum at the gate's own `VeryLow`.
    for (name, func, args, want) in [
        (
            "write-refused-region",
            SCENE_SET_REGION_SUN_SETTINGS,
            region_args(1, 0, 6.0),
            sun_high_refusal("osSetRegionSunSettings"),
        ),
        (
            "write-refused-estate",
            SCENE_SET_ESTATE_SUN_SETTINGS,
            estate_args(0, 6.0),
            sun_high_refusal("osSetEstateSunSettings"),
        ),
    ] {
        let section = recording.section(name);
        assert_eq!(
            section.terminated(),
            want,
            "the {name} section's stop is not the threat-level refusal"
        );
        let frame = sun_frame(None, SUN_SETTINGS_SHIPPED_INI);
        want_refusal(
            &sun_answer(&frame, func, SUN_SETTINGS_ROOT, args),
            name,
            section.terminated(),
        );
        sun_refused(&frame, section, true);
    }

    // The owner line naming one part and the part beside it. The gate reads
    // `host.OwnerID` and not the part's uuid (`OsslGate.cs` 216-218), so the
    // stranger's part is refused by the owner test at 240-241 and not by the
    // threat test, and its words carry no threat-level sentence.
    let section = recording.section("write-owner-refused");
    assert_eq!(
        section.terminated(),
        sun_stranger_refusal("osSetRegionSunSettings"),
        "the write-owner-refused section's stop is not the owner-list refusal"
    );
    let frame = sun_parts_frame(
        None,
        &sun_owner_ini(&["osSetRegionSunSettings"]),
        vec![sun_owned_part(
            SUN_SETTINGS_STRANGERS_PART,
            SUN_SETTINGS_STRANGER,
        )],
    );
    want_refusal(
        &sun_answer(
            &frame,
            SCENE_SET_REGION_SUN_SETTINGS,
            SUN_SETTINGS_STRANGERS_PART,
            region_args(1, 0, 6.0),
        ),
        "write-owner-refused",
        section.terminated(),
    );
    sun_refused(&frame, section, true);

    // The master switch off, which the pin's `Check` tests before the
    // per-function one (`OsslGate.cs` 121-123) and so answers with the switch's
    // own words and not a threat level.
    let section = recording.section("switch-off");
    assert_eq!(
        section.terminated(),
        SUN_SETTINGS_SWITCH_OFF_REFUSAL,
        "the switch-off section's stop is not the master switch's words"
    );
    assert!(
        !section.terminated().contains("threat level"),
        "the switch-off section met the threat test and not the master switch"
    );
    let frame = sun_frame(None, SUN_SETTINGS_SWITCH_OFF_INI);
    for name in SUN_SETTINGS_GATED {
        want_refusal(
            &sun_answer(
                &frame,
                sun_gated_func(name),
                SUN_SETTINGS_ROOT,
                sun_gated_args(name),
            ),
            name,
            section.terminated(),
        );
    }
    assert_eq!(
        section.deaths(),
        (1, Some(SUN_SETTINGS_DEATH_CHANNEL)),
        "the switch-off section's death is not one script on the shout channel"
    );
    assert_eq!(
        section.field("state"),
        "Killed",
        "the switch-off section did not die"
    );
    assert!(
        section.says().is_empty(),
        "the switch-off section said something"
    );
}

/// The two writes the owner line admitted, and the one bool between them.
///
/// `write-owner-off` passes `osSetRegionSunSettings(0, 0, 6.0)` and the model's
/// estate-sun flag goes from the pin's `true` initializer to `false`;
/// `write-owner-wrap` passes `(1, 1, 30.0)` and it stays `true`. In both,
/// `fixed-sun` stays `false` and `sun-position` stays `0`, which is the finding
/// this row records: `rs.FixedSun` and `rs.SunPosition` are constant getters
/// over empty setters (`LSLSystemAPI.cs` 13547-13548), so the second argument
/// and the third are computed, passed and thrown away. The recording witnesses
/// all three words on both sides of both writes and this replay is required to
/// agree with all six, and with the one the engine's own model moved.
#[test]
fn the_admitted_write_moved_the_bool_and_nothing_else() {
    let recording = sun_recording();
    for (name, args, estate) in [
        ("write-owner-off", region_args(0, 0, 6.0), false),
        ("write-owner-wrap", region_args(1, 1, 30.0), true),
    ] {
        let section = recording.section(name);
        let (before_estate, before_fixed, before_position) = section.settings_words("before");
        let (after_estate, after_fixed, after_position) = section.settings_words("after");
        assert!(
            before_estate,
            "the {name} section's region did not start on the pin's true initializer"
        );
        assert_eq!(
            after_estate, estate,
            "the {name} section's recorded bool is not the first argument its script passed"
        );
        assert_eq!(
            (after_fixed, after_position),
            (before_fixed, before_position),
            "the {name} section moved a word the pin's setters cannot move"
        );
        assert!(
            !after_fixed && after_position == 0.0,
            "the {name} section's fixed-sun or sun-position is not the pin's constant"
        );
        assert_eq!(
            section.deaths(),
            (0, None),
            "the {name} section lost a script"
        );
        assert_eq!(
            section.field("state"),
            "Waiting",
            "the {name} section did not finish"
        );

        let frame = sun_parts_frame(
            None,
            &sun_owner_ini(&["osSetRegionSunSettings"]),
            vec![sun_owned_part(SUN_SETTINGS_OWNED_PART, SUN_SETTINGS_OWNER)],
        );
        sun_recorded_settings(&frame, section, "before");
        want_void(
            &sun_answer(
                &frame,
                SCENE_SET_REGION_SUN_SETTINGS,
                SUN_SETTINGS_OWNED_PART,
                args,
            ),
            name,
        );
        sun_recorded_settings(&frame, section, "after");
        assert_eq!(
            use_estate_sun(&frame),
            after_estate,
            "the {name} section's model moved"
        );
    }
}
