// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q520's seven sun names through the frame's own request channel, so the
//! dispatch arms in `frame.rs` are exercised and not only the handlers in
//! [`crate::frame::scene_sun_settings`].
//!
//! What is pinned here is the wiring, the gate's stances and the one write, and
//! not the arithmetic: the day fraction is
//! [`EnvironmentModule::get_day_fraction_time`] and its own unit tests fix it
//! at the C# types, and no recording of the pin's answers stands here yet.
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
//!   pin's has no bound at all, so the two tests at the end of this file carry
//!   both halves of that: one call admits one job carrying that call's own bool,
//!   and the call past the bound is refused with the model put back where it
//!   was. The refusal is Ferroan's and not the pin's, and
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
