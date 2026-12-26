// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q462's three environment names against the pin's **order**, driven through
//! the frame's own request channel so the dispatch arms in `frame.rs` are
//! exercised and not only the handlers in [`crate::frame::scene_environment_calls`].
//!
//! The row's recording is `fixtures/script-oracle/environment.txt`, taken on the
//! pin's own `LSLSystemAPI` over a harness scene that carries the pin's
//! `DefaultPermissionsModule` and a two-band land channel — the shape
//! `tools/script-oracle/Sets/ParcelMediaMusic.cs` 1006-1034 established for Q491,
//! because the handler-less `Scene.Permissions` facade answers `true` for every
//! caller (`Scene.Permissions.cs` 953) and a rig without the module cannot reach
//! the refusal the row asks for. What is pinned here is the half the recording
//! cannot carry: the frame's own states — no module, no parcel map, no environment
//! in the module, a gone host, a position the land list does not cover — the two
//! arguments the pin reads differently in the getter and in the setters, and the
//! conversion `Convert.ToInt32` makes of an `LSLList` element where the engine's
//! own getter makes a different one. [docs/found/Q462.md] records the measurements
//! behind all of it.
//!
//! The module's own arithmetic is not re-pinned here. Every value below that comes
//! out of an [`EnvironmentModule`] getter — the sun and moon rotations and
//! directions — was compared against the pin by
//! `tests/environment_module_recording.rs` and by Q461's
//! `tests/sun_moon_day_recording.rs`, and these assertions are about which getter
//! the frame reaches, with which position, and what the frame answers when the pin
//! would have thrown.
//!
//! [docs/found/Q462.md]: ../../../../../docs/found/Q462.md

use super::*;
use ferroan_scripting::{SceneArgs, SessionId};

use crate::environment_module::EnvironmentModule;

/// The longest the replay waits for the frame's answer. The frame answers on its
/// own thread and most of these calls read no store, so this is a stall bound and
/// not a work bound.
const ENV_WAIT: Duration = Duration::from_secs(30);

/// The calling parts and the region. `0x4620` is Q462's block and no other row's:
/// [`ENV_ROOT`] and [`ENV_STRANGER`] both stand on the parcel they are tested
/// against, [`ENV_OUTSIDE`] stands on a cell the land list does not mark, and
/// [`ENV_GONE`] is a uuid no part holds.
const ENV_ROOT: u128 = 0x4620_0001;
const ENV_STRANGER: u128 = 0x4620_0002;
const ENV_OUTSIDE: u128 = 0x4620_0003;
const ENV_GONE: u128 = 0x4620_0004;

/// The parcel's owner and the stranger beside it. The two are not the parts'
/// uuids: the gate asks about `m_host.OwnerID` (20903, 20963), which for a rezzed
/// object is the avatar or the group that owns it and not the part.
const ENV_OWNER: Uuid = Uuid::from_u128(0x4620_0010);
const ENV_OTHER: Uuid = Uuid::from_u128(0x4620_0011);
const ENV_REGION: Uuid = Uuid::from_u128(0x4620_0012);

/// The root part's placement, in the **west** band of a two-band region and on
/// marked ground of a one-parcel cover, so the same constant works for both. The
/// offset is zero and the rotation the identity, so [`PartPose::world_position`] —
/// the pin's `GetWorldPosition()` (`SceneObjectPart.cs` 2747-2753) term for term —
/// is the group position and the altitude the position forms read is 30.0.
const ENV_AT: [f32; 3] = [64.0, 64.0, 30.0];
/// The **east** band of a two-band region, and an unmarked cell of
/// `ParcelMap::test_west_only`. Both are what the pin's `GetLandObject` answers
/// null for, which the getter falls through past and the setter's gate throws on.
const ENV_EAST: [f32; 3] = [192.0, 192.0, 30.0];
const ENV_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The flat ground under the parts. No call in this row samples it; the frame wants
/// a terrain like any other.
const ENV_GROUND: f32 = 20.0;

/// One instant of the day the sun and moon forms are read at, so their rotations
/// and directions are the module's and not the run's clock. The pin reads
/// `Util.UnixTimeSinceEpochSecs` inside `GetDayFractionTime`
/// (`EnvironmentModule.cs` 1016) and has no seam, as Q461's four instants record;
/// this is Q462's one.
const ENV_NOON: i64 = 1_780_315_200;

/// The two parameter numbers the pin declares privately at `LSLSystemAPI.cs`
/// 20804-20805 and the handler copies privately beside its own arms:
/// `ENV_DAY_LENGTH` and `ENV_DAY_OFFSET`. The handler's are private to it, so this
/// names the numbers and not the names.
const DAY_LENGTH_PARAM: i32 = 200;
const DAY_OFFSET_PARAM: i32 = 201;

/// The pin's two field initialisers, which a loaded module with no store and no
/// asset answers (`ViewerEnvironment.cs` 79-80) and which is therefore the region
/// environment every test below starts from.
const PIN_DAY_LENGTH: i32 = 14_400;
const PIN_DAY_OFFSET: i32 = 57_600;

/// The window `llSetEnvironment`'s day-length write is inside (20926), and the two
/// values either side of it.
const WINDOW_LOW: i32 = 14_400;
const WINDOW_HIGH: i32 = 604_800;

/// A day cell whose two words are neither of the pin's, so a read that came from
/// the parcel and one that came from the region cannot be confused.
const CELL_PARCEL: &str = r#"{"day_length":3600,"day_offset":7200}"#;
const CELL_PARCEL_LENGTH: i32 = 3600;
const CELL_PARCEL_OFFSET: i32 = 7200;

/// The pin's three throws, in Q461's words word for word, so a readout names the
/// same thing whichever row reached it.
///
/// The null host: both setters read `m_host.OwnerID` and `m_host.AbsolutePosition`
/// (20903-20904, 20963-20964) with no check.
const THROWN_HOST: &str = "the calling part is gone";
/// The null land channel: `m_landChannel.GetLandObject` at `EnvironmentModule.cs`
/// 989 with no null check, and `World.LandChannel.GetLandObject` at 20904 and
/// 20964 with none either.
const THROWN_LAND: &str = "the region holds no land channel";
/// The null environment: `GetEnvironment(pos)` answers
/// `m_scene.RegionEnvironment ?? m_DefaultEnv` (993) and the caller dereferences
/// it at `GetDayLength(pos)` (1099-1102).
const THROWN_MODULE: &str = "the environment module holds no environment";

/// One stored part: a blank part with the given uuid at `at` under the identity,
/// owned by `owner`, and no item — no call here runs a script.
fn env_part(uuid: u128, owner: Uuid, at: [f32; 3]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = owner;
    part.group_position = at;
    part.rotation = ENV_IDENTITY;
    part.offset = [0.0; 3];
    part
}

/// One group per part, and that is the fixture's shape rather than a detail: a
/// group's root is `parts.first()` (`stored_scene.rs` 4283-4288), so a part that is
/// not first reports the **root's** group position plus its own turned offset, and
/// three parts in one group would all stand where the first stands. The part this
/// row needs outside the land list is `ENV_OUTSIDE`, so it needs a group of its own
/// to be where it says it is.
///
/// A frame holding the three parts over the flat terrain and the given parcels.
/// `None` is the startup window the pin's `World.LandChannel` null stands in for:
/// the frame holds no parcel map until the region joins one.
fn env_frame(parcels: Option<crate::parcels::ParcelMap>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![ENV_GROUND; 256 * 256]);
    let groups = |parts: Vec<ObjectPart>| ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    };
    TerrainFrame::with_object_settings(
        Some(map),
        parcels,
        Arc::new(vec![
            groups(vec![env_part(ENV_ROOT, ENV_OWNER, ENV_AT)]),
            groups(vec![env_part(ENV_STRANGER, ENV_OTHER, ENV_AT)]),
            groups(vec![env_part(ENV_OUTSIDE, ENV_OWNER, ENV_EAST)]),
        ]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The one-parcel cover the root part stands on, with no environment of its own.
fn env_parcels() -> crate::parcels::ParcelMap {
    crate::parcels::ParcelMap::test_cover(ENV_OWNER, 0)
}

/// The two-band cover of a 256 m region with the east band's owner changed, and
/// **no** cell on either band. The bands are how the row's "a parcel the owner owns
/// and one it does not" is read on the frame side: west belongs to [`ENV_OWNER`]
/// and east to [`ENV_OTHER`], so the gate refuses one part and admits the other on
/// the same parcel — and because neither band carries an environment, a getter read
/// over either falls through to the region and a setter's write is visible through
/// it.
fn env_two_bands() -> crate::parcels::ParcelMap {
    let map = crate::parcels::ParcelMap::test_east_west(ENV_OWNER, 0);
    let mut east = map.by_local_id(2).cloned().expect("the east band");
    east.owner = ENV_OTHER;
    map.replaced(2, east).expect("the east replacement")
}

/// The two-band cover with an environment cell on the **west** band only, so a read
/// at [`ENV_AT`] answers the cell's and a read at [`ENV_EAST`] falls through to the
/// region's. This is the one fixture that tells the argument's position and the
/// host's apart, because [`test_cover`](crate::parcels::ParcelMap::test_cover) is a
/// single parcel and would answer the same cell for both.
fn env_cellled_band() -> crate::parcels::ParcelMap {
    let map = env_two_bands();
    let mut west = map.by_local_id(1).cloned().expect("the west band");
    west.environment = Some(CELL_PARCEL.to_owned());
    map.replaced(1, west).expect("the west replacement")
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — with the arguments the trampoline marshals.
fn env_call(func: i32, owner: u128, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(owner)),
        item: None,
        args,
    }
}

fn env_ask(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(ENV_WAIT).expect("the frame did not answer")
}

/// `llGetEnvironment(pos, tracks)` — `args=vl`.
fn env_get(frame: &TerrainFrame, owner: u128, at: [f32; 3], tracks: Vec<i32>) -> SceneAnswer {
    env_ask(
        frame,
        env_call(
            SCENE_GET_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![at],
                lists: vec![tracks.into_iter().map(ListValue::Int).collect()],
                ..SceneArgs::default()
            },
        ),
    )
}

/// `llSetEnvironment(pos, pairs)` — `args=vl`, the pairs flattened into one list
/// the way the trampoline's list slot leaves them.
fn env_set(frame: &TerrainFrame, owner: u128, entries: Vec<ListValue>) -> SceneAnswer {
    env_ask(
        frame,
        env_call(
            SCENE_SET_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![ENV_AT],
                lists: vec![entries],
                ..SceneArgs::default()
            },
        ),
    )
}

/// `llReplaceEnvironment(pos, environment, track, day_length, day_offset)` —
/// `args=vsiii`, whose three integers are counted per kind and not per argument, so
/// slot 0 is `track` and slot 2 is `day_offset` (20957).
fn env_replace(
    frame: &TerrainFrame,
    owner: u128,
    asset: &str,
    track: i32,
    day_length: i32,
    day_offset: i32,
) -> SceneAnswer {
    env_ask(
        frame,
        env_call(
            SCENE_REPLACE_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![ENV_AT],
                texts: vec![asset.to_owned().into_bytes()],
                ints: vec![track, day_length, day_offset],
                ..SceneArgs::default()
            },
        ),
    )
}

/// One key/value pair as the trampoline's list leaves it.
fn pair(key: i32, value: i32) -> Vec<ListValue> {
    vec![ListValue::Int(key), ListValue::Int(value)]
}

/// Freeze the frame's wall clock at one instant, so the sun and moon forms read a
/// fixed day fraction the way Q461's four instants do.
fn freeze(frame: &TerrainFrame, secs: i64) {
    frame.set_wallclock_override(Some(secs * 1_000_000_000));
}

/// An enabled module that has run nothing else: `Initialise` on the stock config's
/// cap value and no `RegionLoaded`, so both `region_env` and `default_env` are
/// still null and every environment lookup answers `None`. This is the pin's
/// pre-`RegionLoaded` state and the rig that reaches it.
fn bare_module() -> EnvironmentModule {
    let mut module = EnvironmentModule::new(ENV_REGION, "Q462 environment".to_owned());
    module.initialise(Some("localhost"));
    assert!(module.enabled(), "the cap gate enables on localhost");
    module
}

/// The same module after `RegionLoaded` (`EnvironmentModule.cs` 118-210) with no
/// store and no asset: the default resolves through the null-asset branch to the
/// fresh environment at 170, so `get_region_environment` answers the pin's field
/// initialisers and the region forms answer instead of refusing.
///
/// The load is async and the frame's answer is not: the runtime is built, driven and
/// dropped before the module is installed, because [`Pending::blocking_wait`]
/// panics on a tokio worker.
fn loaded_module() -> EnvironmentModule {
    let mut module = bare_module();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the load");
    runtime
        .block_on(module.region_loaded(None, |_id: Uuid| std::future::ready(None::<Vec<u8>>)))
        .expect("the load");
    drop(runtime);
    module
}

/// Install a module through the region's own door, the way startup does, and wait
/// for the frame to take it.
fn install(frame: &TerrainFrame, module: EnvironmentModule) {
    frame
        .set_environment_module(Arc::new(tokio::sync::Mutex::new(module)))
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers");
}

/// The answer's value, or a panic naming the call.
fn want_value<'a>(answer: &'a SceneAnswer, name: &str) -> &'a SceneValue {
    match answer {
        SceneAnswer::Value(value) => value,
        SceneAnswer::ValueDelayed { value, .. } => value,
        other => panic!("{name} did not answer a value: {other:?}"),
    }
}

fn want_int(answer: &SceneAnswer, name: &str) -> i32 {
    match want_value(answer, name) {
        SceneValue::Int(value) => *value,
        other => panic!("{name} is not an int: {other:?}"),
    }
}

fn want_list<'a>(answer: &'a SceneAnswer, name: &str) -> &'a [ListValue] {
    match want_value(answer, name) {
        SceneValue::List(values) => values.as_slice(),
        other => panic!("{name} is not a list: {other:?}"),
    }
}

/// The region environment's two day words, read back **through the frame's own
/// getter** and not through the module: the door is the same `Arc<Mutex>` the setter
/// wrote under the frame thread's guard, so a read that comes back changed proves
/// the write reached the module the frame holds and not a copy of it. The read is at
/// `at`, whose parcel carries no cell in every frame a setter test builds, so the
/// answer is the region's and not a stored one.
fn env_day_words(frame: &TerrainFrame, owner: u128, at: [f32; 3]) -> (i32, i32) {
    let answer = env_get(frame, owner, at, vec![DAY_LENGTH_PARAM, DAY_OFFSET_PARAM]);
    let list = want_list(&answer, "llGetEnvironment");
    assert_eq!(list.len(), 2, "the two day words did not both answer");
    let (ListValue::Int(length), ListValue::Int(offset)) = (&list[0], &list[1]) else {
        panic!("the day words are not ints: {list:?}");
    };
    (*length, *offset)
}

/// The answer carries a shout, and it is the one named. The pin's `ShoutError`
/// (658-663) prefixes every line with `"Script error: "` and cuts it to the chat's
/// 1024 bytes, so the whole line is compared and not a fragment.
fn want_shout(answer: &SceneAnswer, name: &str, line: &str) {
    match answer {
        SceneAnswer::ValueDelayed { shout, .. } => assert_eq!(
            shout.as_deref(),
            Some(line),
            "{name} shouted the wrong line"
        ),
        SceneAnswer::Value(_) => panic!("{name} answered without a shout"),
        other => panic!("{name} did not answer: {other:?}"),
    }
}

/// The answer carries no shout at all. Two of the row's return paths are silent —
/// no module at 20901 and no environment at 20911 — and a port that shouted on
/// either would say something the pin does not say.
fn want_silent(answer: &SceneAnswer, name: &str) {
    match answer {
        SceneAnswer::ValueDelayed { shout, .. } => {
            panic!("{name} shouted when the pin is silent: {shout:?}")
        }
        SceneAnswer::Value(_) => {}
        other => panic!("{name} did not answer a value: {other:?}"),
    }
}

/// The answer is one of the pin's three throws, and it is the one named.
fn want_refusal(answer: &SceneAnswer, name: &str, reason: &str) {
    match answer {
        SceneAnswer::Failed(text) => assert!(
            text.starts_with(name) && text.contains(reason),
            "{name} refused with the wrong words: {text}"
        ),
        other => panic!("{name} did not refuse: {other:?}"),
    }
}

/// How many stores the queue is holding, and none of them answered.
/// `tokio::sync::mpsc::Receiver` has no `try_iter`, so this drains it; every job a
/// frame handler admits carries `done: None`, so dropping them is the whole cost,
/// and a caller that has stopped listening would drop them the same way.
fn drain_inbox(inbox: &mut crate::EnvironmentStoreInbox) -> usize {
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    queued
}

/// The process-wide count `ferroan-diag` holds for one limit id, summed over its
/// actions. The counter is process-global and every test in this binary shares it,
/// so this is read before and after rather than asserted as an absolute: a test
/// that read only the "after" would pass on another test's refusal.
fn limit_hits(limit: &str) -> u64 {
    let key = format!("{{limit=\"{limit}\",");
    ferroan_diag::metrics()
        .lines()
        .filter(|line| line.starts_with("ferroan_limit_hits_total") && line.contains(&key))
        .filter_map(|line| line.rsplit(' ').next()?.parse::<u64>().ok())
        .sum()
}

// ---------------------------------------------------------------------------
// llGetEnvironment (20807-20895)
// ---------------------------------------------------------------------------

/// 20809-20810: no module answers `new LSLList()`, which is the empty list and not
/// a refusal. This is the one branch of the three that answers without one.
#[test]
fn get_environment_without_a_module_answers_the_empty_list() {
    let frame = env_frame(Some(env_parcels()));
    let answer = env_get(&frame, ENV_ROOT, ENV_AT, vec![DAY_LENGTH_PARAM]);
    let list = want_list(&answer, "llGetEnvironment");
    assert!(list.is_empty(), "no module answered something: {list:?}");
}

/// The seven wholly literal arms (20860-20887), in the order the body carries them
/// and at the body's own values. A viewer reads the positions in the list and not
/// the names, so the order is the behaviour and not a detail: nineteen elements, and
/// `SKY_MOON`'s five are not in the order its two locals were computed.
#[test]
fn get_environment_answers_the_seven_literal_parameters() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let answer = env_get(
        &frame,
        ENV_ROOT,
        ENV_AT,
        vec![15, 0, 5, 6, 13, 4, 2], // tracks, ambient, gamma, glow, stars, dome, clouds
    );
    want_silent(&answer, "llGetEnvironment");
    let list = want_list(&answer, "llGetEnvironment");
    assert_eq!(
        list.len(),
        19,
        "the seven literal arms carry nineteen words"
    );
    // 20855-20857: the three sky-track altitudes. Track 1 is ground level and is
    // not in the list.
    assert_eq!(
        &list[0..3],
        &[1000.0f32, 2000.0, 3000.0].map(ListValue::Float)
    );
    // 20861: the default ambient.
    assert_eq!(list[3], ListValue::Vector([0.25, 0.25, 0.26]));
    // 20864: the default gamma.
    assert_eq!(list[4], ListValue::Float(1.0));
    // 20867-20868: the glow's size and then its focus.
    assert_eq!(&list[5..7], &[0.5f32, 0.1].map(ListValue::Float));
    // 20871: the default star brightness.
    assert_eq!(list[7], ListValue::Float(256.0));
    // 20874-20876: the dome's offset, radius and maximum altitude.
    assert_eq!(
        &list[8..11],
        &[0.96f32, 15000.0, 1605.0].map(ListValue::Float)
    );
    // 20879-20886: the colour, coverage, scale, variance, scroll, density, detail
    // and the default word — the last an int, as the body's `1` is.
    let clouds = [
        ListValue::Vector([0.41, 0.41, 0.41]),
        ListValue::Float(0.27),
        ListValue::Float(0.42),
        ListValue::Float(0.0),
        ListValue::Vector([0.01, 0.01, 0.0]),
        ListValue::Vector([1.0, 0.53, 1.0]),
        ListValue::Vector([1.0, 0.52, 1.0]),
        ListValue::Int(1),
    ];
    assert_eq!(&list[11..19], &clouds);
}

/// 20826-20831: the two day words are the module's position forms, and over a
/// loaded module with no store and no asset they answer the pin's field
/// initialisers (`ViewerEnvironment.cs` 79-80) and not zeros.
#[test]
fn get_environment_answers_the_day_words_from_the_region_environment() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET)
    );
}

/// 990-991 with 20826-20831: a parcel that carries an environment of its own
/// answers that parcel's and not the region's.
#[test]
fn get_environment_answers_the_day_words_from_the_parcel_cell() {
    let frame = env_frame(Some(env_cellled_band()));
    install(&frame, loaded_module());
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (CELL_PARCEL_LENGTH, CELL_PARCEL_OFFSET)
    );
}

/// **A position the land list cannot answer for is not a refusal.**
/// `GetEnvironment(pos)` asks the land channel and answers that parcel's environment
/// only when the parcel, its `LandData` and its `Environment` are all non-null
/// (990-991); anything else falls through to `m_scene.RegionEnvironment ??
/// m_DefaultEnv` at 993. Here the east cells of a `test_west_only` map are
/// unmarked, so `GetLandObject` answers null and the read falls through to the
/// region — where a port that answered "no parcel" as a failure would turn a
/// region-wide read into an error on every parcel that has never had one of its own,
/// which is most of them.
#[test]
fn get_environment_falls_through_when_the_land_list_cannot_answer() {
    let frame = env_frame(Some(crate::parcels::ParcelMap::test_west_only(ENV_OWNER)));
    install(&frame, loaded_module());
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_EAST),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
        "an unmarked cell refused instead of falling through to the region"
    );
    // The west band of the same map is marked and carries no cell either.
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET)
    );
}

/// 20832-20851: the sun's three words and the moon's five, each read at the
/// argument's position and the frame's frozen instant. The rotations and the
/// directions are the module's own arithmetic and pinned by the recording, so what
/// is asserted here is the shape — how many words, of which kind, in which order —
/// and that the frame reached the module at all rather than refusing.
#[test]
fn get_environment_answers_the_sun_and_moon_in_the_pins_own_order() {
    let frame = env_frame(Some(env_cellled_band()));
    install(&frame, loaded_module());
    freeze(&frame, ENV_NOON);
    let sun_answer = env_get(&frame, ENV_ROOT, ENV_AT, vec![14]);
    let sun = want_list(&sun_answer, "llGetEnvironment");
    // 20836-20838: the rotation, then the scale, then the direction.
    assert_eq!(sun.len(), 3, "SKY_SUN carries three words");
    assert!(
        matches!(sun[0], ListValue::Rotation(_)),
        "the sun's rotation"
    );
    assert_eq!(sun[1], ListValue::Float(1.0), "the sun's scale");
    assert!(
        matches!(sun[2], ListValue::Vector(_)),
        "the sun's direction"
    );

    let moon_answer = env_get(&frame, ENV_ROOT, ENV_AT, vec![9]);
    let moon = want_list(&moon_answer, "llGetEnvironment");
    // 20845-20849: rotation, scale, brightness, the default-texture word, then the
    // direction — five, and the direction is last though the pin computed it
    // second.
    assert_eq!(moon.len(), 5, "SKY_MOON carries five words");
    assert!(
        matches!(moon[0], ListValue::Rotation(_)),
        "the moon's rotation"
    );
    assert_eq!(moon[1], ListValue::Float(0.5), "the moon's scale");
    assert_eq!(moon[2], ListValue::Float(1.0), "the moon's brightness");
    assert_eq!(
        moon[3],
        ListValue::Int(1),
        "the moon's default-texture word"
    );
    assert!(
        matches!(moon[4], ListValue::Vector(_)),
        "the moon's direction"
    );
}

/// 20820-20822: `Convert.ToInt32` over an element the conversion cannot take throws
/// and the `catch { continue; }` skips it, so a vector, a rotation and a nested list
/// in the parameter list are not parameters at all and cost no shout. The engine's
/// own list-element getter answers them differently — `GetLSLIntegerItem`
/// (`LSLList.cs` 414-435) returns 0 for any other kind — and the two part company
/// exactly here, which is why the port carries its own conversion.
///
/// The nested list is the one of the three this row's recording **cannot** carry.
/// The pin's compiler refuses a list literal whose element is a list — "A list can
/// not contain another list", `TypesVisitor.cs` 852-853, which types every element
/// expression and so refuses a list-typed variable as readily as a nested literal
/// — so no script on the pin can put one in, and the oracle set drops the case
/// (`tools/script-oracle/Sets/Environment.cs`). The arm is therefore code parity
/// alone, witnessed here and only here, because the bridge hands the frame a
/// `ListValue::List` that no LSL could have produced.
#[test]
fn get_environment_skips_a_parameter_the_conversion_cannot_take() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let answer = env_ask(
        &frame,
        env_call(
            SCENE_GET_ENVIRONMENT,
            ENV_ROOT,
            SceneArgs {
                vectors: vec![ENV_AT],
                lists: vec![vec![
                    ListValue::Int(DAY_LENGTH_PARAM),
                    ListValue::Vector([1.0, 2.0, 3.0]),
                    ListValue::Rotation(ENV_IDENTITY),
                    ListValue::List(vec![ListValue::Int(DAY_OFFSET_PARAM)]),
                    ListValue::Int(DAY_OFFSET_PARAM),
                ]],
                ..SceneArgs::default()
            },
        ),
    );
    want_silent(&answer, "llGetEnvironment");
    assert_eq!(
        want_list(&answer, "llGetEnvironment"),
        &[
            ListValue::Int(PIN_DAY_LENGTH),
            ListValue::Int(PIN_DAY_OFFSET)
        ],
        "the three unconvertible elements were not skipped"
    );
}

/// A `null` element is `0`, the CLR's own answer for a null argument
/// (`Convert.ToInt32(null)`), and 0 is `SKY_AMBIENT` — so the null is a parameter
/// and not a skip, and the ambient comes back. The `0.4` beside it converts to 0
/// too, which is the same parameter a second time: two elements, one answer each.
#[test]
fn get_environment_reads_a_null_element_as_zero() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let answer = env_ask(
        &frame,
        env_call(
            SCENE_GET_ENVIRONMENT,
            ENV_ROOT,
            SceneArgs {
                vectors: vec![ENV_AT],
                lists: vec![vec![ListValue::Null, ListValue::Float(0.4)]],
                ..SceneArgs::default()
            },
        ),
    );
    want_silent(&answer, "llGetEnvironment");
    assert_eq!(
        want_list(&answer, "llGetEnvironment"),
        &[
            ListValue::Vector([0.25, 0.25, 0.26]),
            ListValue::Vector([0.25, 0.25, 0.26])
        ]
    );
}

/// `Convert.ToInt32(string)` trims `NumberStyles.Integer`'s white space, and
/// that set is **six** code points — U+0009 through U+000D and U+0020. It is not
/// the five Rust's `char::is_ascii_whitespace` carries, which drops U+000B and
/// so refuses a string the pin parses, and it is not the whole Unicode set
/// `char::is_whitespace` takes, which is **twenty-five** code points and so
/// accepts the **nineteen** the pin throws `FormatException` on. Those
/// twenty-five are the whole of the predicate and not a sample of it: a `rustc`
/// walk of `0..=0x10FFFF` answers `is_whitespace` for nothing else, so the sweep
/// below is exhaustive over every code point on which the two readings of
/// "whitespace" could part company. All twenty-five were measured on the
/// toolchain's own runtime (SDK 10.0.114, runtime 10.0.15, en-US) by calling
/// `Convert.ToInt32` itself: the six answer `200` padded either side, and each
/// of the nineteen throws, which 20822's `catch { continue; }` turns into a
/// skipped element and no shout.
///
/// **Where these expectations come from, and what the recording carries.** A
/// compiled .NET probe of `Convert.ToInt32`, not an oracle under `tools/`. The
/// recording carries three of the twenty-five — `conv-string-vertical-tab`,
/// `conv-string-vertical-tab-trail` and `conv-string-nel` in `convert-shapes`,
/// reached through `llBase64ToString` because `LSL.g4`'s `ESC_SEQ` (267-270)
/// offers no escape for a vertical tab — and those three are the pin's answers
/// and the row's pass criterion. The sweep runs all twenty-five, so that a
/// predicate widened to `char::is_whitespace` reddens here on all nineteen
/// refused code points and not only on the one the recording reaches.
/// docs/found/Q462.md bullet 17 carries the sweep as measured, and `frame.rs`'s
/// `parse_detail_int` (Q496) and `xmlrpc.rs`'s `trim_pin_whitespace` (Q568) are
/// the two in-repo precedents: Q568's five-point set is right for the
/// XML-RPC deserializer's own route, which throws on U+000B, and wrong for this
/// one, which does not.
#[test]
fn the_conversion_trims_the_pins_six_and_no_more() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    // The six the pin trims: U+0009 through U+000D, then U+0020.
    let trimmed = [0x09u32, 0x0A, 0x0B, 0x0C, 0x0D, 0x20];
    // The other nineteen, which is every code point beyond the six that
    // `char::is_whitespace` answers true for — the whole of what the `rustc`
    // walk in the doc above found, and not a sample of it.
    let refused = [
        0x85, 0xA0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008,
        0x2009, 0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000,
    ];
    // The gap this round's self-review found was a hand-typed subset of a
    // contiguous run standing in for the whole of it — U+2000, U+2007 and
    // U+200A carried, the eight between them not — so the run is asserted and
    // not typed. Asserting the run and not the whole predicate keeps this test
    // off a toolchain upgrade that widens Unicode, which would redden it for a
    // reason that is not this file's.
    for code in 0x2000u32..=0x200A {
        assert!(
            refused.contains(&code),
            "U+{code:04X} is a Unicode space and the sweep must carry it"
        );
    }
    let sweep = trimmed
        .iter()
        .map(|code| (*code, true))
        .chain(refused.iter().map(|code| (*code, false)));
    for (code, taken) in sweep {
        let pad = char::from_u32(code).expect("a code point in this file's own table");
        let text: String = format!("{pad}200{pad}");
        let answer = env_ask(
            &frame,
            env_call(
                SCENE_GET_ENVIRONMENT,
                ENV_ROOT,
                SceneArgs {
                    vectors: vec![ENV_AT],
                    lists: vec![vec![ListValue::Text(text.into_bytes())]],
                    ..SceneArgs::default()
                },
            ),
        );
        // Neither arm shouts: 200 is a parameter the switch answers, and a
        // skipped element never reaches the `default` at 20890.
        want_silent(&answer, "llGetEnvironment");
        let expected: Vec<ListValue> = if taken {
            vec![ListValue::Int(PIN_DAY_LENGTH)]
        } else {
            Vec::new()
        };
        assert_eq!(
            want_list(&answer, "llGetEnvironment"),
            expected.as_slice(),
            "U+{code:04X} padded either side of 200 is {}the pin's white space",
            if taken { "" } else { "not " }
        );
    }
}

/// 20888-20891: the unknown parameter shouts and adds nothing, and the shout names
/// the parameter the walk met. Two unknowns in one list answer **one** shout and not
/// two, because [`SceneAnswer::ValueDelayed`] carries one `shout` and no more — the
/// divergence [docs/found/Q462.md] records as Q491's gap.
#[test]
fn get_environment_shouts_once_for_the_first_unknown_parameter() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let answer = env_get(&frame, ENV_ROOT, ENV_AT, vec![99, DAY_LENGTH_PARAM, 98]);
    want_shout(
        &answer,
        "llGetEnvironment",
        "Script error: llGetEnvironment: unknown parameter 99",
    );
    assert_eq!(
        want_list(&answer, "llGetEnvironment"),
        &[ListValue::Int(PIN_DAY_LENGTH)],
        "the known parameter after the unknown still answered"
    );
}

/// The argument's `pos` is what the position forms read and the host's position is
/// not. The host stands in the west band and the call asks at the east one, which
/// carries no cell, so the second answer is the region's and not the cell's:
/// [`EnvironmentModule::get_environment_at`] takes the argument and never the host,
/// as 20827, 20829 and the four forms after them do.
#[test]
fn get_environment_reads_the_argument_and_not_the_host_position() {
    let frame = env_frame(Some(env_cellled_band()));
    install(&frame, loaded_module());
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (CELL_PARCEL_LENGTH, CELL_PARCEL_OFFSET),
        "the argument's own band did not answer its cell"
    );
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_EAST),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
        "the getter gated on the host's parcel instead of the argument's"
    );
}

/// The first arm of the getter's two refusals: no parcel map at all, which the pin
/// meets as `World.LandChannel` being null before `RegionLoaded` assigned it
/// (`EnvironmentModule.cs` 144-149) and throws on `m_landChannel.GetLandObject` at
/// 989. The list built so far is lost with it, as the pin's throw loses it.
#[test]
fn get_environment_refuses_without_a_parcel_map() {
    let frame = env_frame(None);
    install(&frame, loaded_module());
    want_refusal(
        &env_get(
            &frame,
            ENV_ROOT,
            ENV_AT,
            vec![0, DAY_LENGTH_PARAM, DAY_OFFSET_PARAM],
        ),
        "llGetEnvironment",
        THROWN_LAND,
    );
    // The two sun and moon forms reach the same read.
    want_refusal(
        &env_get(&frame, ENV_ROOT, ENV_AT, vec![14]),
        "llGetEnvironment",
        THROWN_LAND,
    );
    want_refusal(
        &env_get(&frame, ENV_ROOT, ENV_AT, vec![9]),
        "llGetEnvironment",
        THROWN_LAND,
    );
}

/// The second arm: the module installed and holding no environment, which the pin
/// answers null at 993 and the caller dereferences at `GetDayLength(pos)`
/// (1099-1102). The seven literal arms read no module and still answer over it,
/// which is the difference between the two arms and the reason this is a whole-call
/// refusal and not a per-parameter one.
#[test]
fn get_environment_refuses_when_the_module_holds_no_environment() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, bare_module());
    for tracks in [
        vec![DAY_LENGTH_PARAM],
        vec![DAY_OFFSET_PARAM],
        vec![14],
        vec![9],
    ] {
        want_refusal(
            &env_get(&frame, ENV_ROOT, ENV_AT, tracks.clone()),
            "llGetEnvironment",
            THROWN_MODULE,
        );
    }
    let answer = env_get(&frame, ENV_ROOT, ENV_AT, vec![15, 0, 5, 6, 13, 4, 2]);
    assert_eq!(want_list(&answer, "llGetEnvironment").len(), 19);
}

// ---------------------------------------------------------------------------
// llSetEnvironment (20897-20955)
// ---------------------------------------------------------------------------

/// 20903-20908: a part whose owner does not own the parcel is refused, shouts and
/// answers -1. The gate reads `m_host.OwnerID` and the host's own absolute position,
/// so the stranger part stands on the same parcel as the root part and is refused by
/// its owner alone.
#[test]
fn set_environment_refuses_a_stranger_and_shouts() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_set(
        &frame,
        ENV_STRANGER,
        pair(DAY_LENGTH_PARAM, CELL_PARCEL_LENGTH),
    );
    assert_eq!(want_int(&answer, "llSetEnvironment"), -1);
    want_shout(
        &answer,
        "llSetEnvironment",
        "Script error: llSetEnvironment: insufficient permissions",
    );
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
        "a refused set wrote the environment"
    );
    assert!(
        inbox.try_recv().is_err(),
        "a refused set admitted a store the pin would not have made"
    );
}

/// 20922-20933: the owner's own part writes the day length inside the window, marks
/// the change and admits the store. The write reaches the module behind the door, so
/// every later read on the frame thread sees it.
#[test]
fn set_environment_admits_the_owner_and_writes_the_day_length() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_set(&frame, ENV_ROOT, pair(DAY_LENGTH_PARAM, 28_800));
    assert_eq!(want_int(&answer, "llSetEnvironment"), 1, "ENV_OK");
    want_silent(&answer, "llSetEnvironment");
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (28_800, PIN_DAY_OFFSET)
    );
    let job = inbox.try_recv().expect("the change admitted a store");
    assert!(
        job.done.is_none(),
        "the frame's store job carries no answer"
    );
}

/// 20926: `dayLen >= 14400 && dayLen <= 604800` and the write is inside it, so a
/// value either side of the window changes nothing, marks no change and admits no
/// store. The answer is still `ENV_OK`, because 20954 answers it on every path that
/// reached the end and the window is not one of them.
#[test]
fn set_environment_leaves_the_day_length_outside_the_window() {
    for value in [WINDOW_LOW - 1, WINDOW_HIGH + 1, 0, -1, i32::MAX] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_set(&frame, ENV_ROOT, pair(DAY_LENGTH_PARAM, value));
        assert_eq!(
            want_int(&answer, "llSetEnvironment"),
            1,
            "ENV_OK for {value}"
        );
        want_silent(&answer, "llSetEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT),
            (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
            "{value} is outside the window and was written"
        );
        assert!(
            inbox.try_recv().is_err(),
            "{value} is outside the window and admitted a store"
        );
    }
    // Both ends of the window are inside it.
    for value in [WINDOW_LOW, WINDOW_HIGH] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        assert_eq!(
            want_int(
                &env_set(&frame, ENV_ROOT, pair(DAY_LENGTH_PARAM, value)),
                "llSetEnvironment"
            ),
            1
        );
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT).0,
            value,
            "{value} did not land"
        );
        assert!(inbox.try_recv().is_ok(), "{value} admitted no store");
    }
}

/// 20934-20941: the day offset is written for every value and inside no window,
/// which is the one asymmetry between the two fields and the one a port is most
/// likely to "fix". A negative and a value past a day both land.
#[test]
fn set_environment_writes_the_day_offset_unconditionally() {
    for value in [-86_400, 0, PIN_DAY_OFFSET, 900_000, i32::MIN, i32::MAX] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_set(&frame, ENV_ROOT, pair(DAY_OFFSET_PARAM, value));
        assert_eq!(
            want_int(&answer, "llSetEnvironment"),
            1,
            "ENV_OK for {value}"
        );
        want_silent(&answer, "llSetEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT).1,
            value,
            "{value} did not land"
        );
        assert!(inbox.try_recv().is_ok(), "{value} admitted no store");
    }
}

/// 20914: `i < paramList.Length - 1`, so the walk stops one short of an odd list and
/// the trailing element is never read as a key. A list of three writes its first pair
/// and nothing else; a list of one writes nothing at all, where `entries.len() - 1`
/// would underflow.
#[test]
fn set_environment_stops_one_short_of_an_odd_list() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let mut entries = pair(DAY_LENGTH_PARAM, 28_800);
    entries.push(ListValue::Int(DAY_OFFSET_PARAM));
    assert_eq!(
        want_int(&env_set(&frame, ENV_ROOT, entries), "llSetEnvironment"),
        1
    );
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (28_800, PIN_DAY_OFFSET),
        "the odd trailing element was read as a key"
    );
    assert!(inbox.try_recv().is_ok(), "the first pair admitted no store");

    for entries in [vec![], vec![ListValue::Int(DAY_LENGTH_PARAM)]] {
        let length = entries.len();
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        assert_eq!(
            want_int(&env_set(&frame, ENV_ROOT, entries), "llSetEnvironment"),
            1
        );
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT),
            (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
            "a list of {length} element(s) wrote something"
        );
        assert!(
            inbox.try_recv().is_err(),
            "a list of {length} element(s) admitted a store"
        );
    }
}

/// `Convert.ToInt32` over a float rounds half to **even** and not toward zero, which
/// is where this conversion parts company with the engine's own
/// `GetLSLIntegerItem` (`LSLList.cs` 425-428) that Ferroan's particle casts use:
/// 14400.5 answers 14400 and 14401.5 answers 14402, where truncation would answer
/// 14400 and 14401. All three land inside the window, so all three are written and
/// the difference is observable.
#[test]
fn set_environment_rounds_half_to_even_and_not_toward_zero() {
    for (value, want) in [
        (14_400.5f32, 14_400),
        (14_401.5, 14_402),
        (28_799.5, 28_800),
    ] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        env_set(
            &frame,
            ENV_ROOT,
            vec![ListValue::Int(DAY_LENGTH_PARAM), ListValue::Float(value)],
        );
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT).0,
            want,
            "{value} did not round half to even"
        );
        assert!(inbox.try_recv().is_ok(), "{value} admitted no store");
    }
}

/// A float the checked conversion cannot hold throws, and the body's `catch` at
/// 20923-20932 takes it: the element is skipped, nothing is written, no store is
/// admitted and the answer is still `ENV_OK`. The engine's own getter would answer
/// `i32::MIN` here and the write would land, so this is one of the shapes
/// [docs/found/Q462.md] names for the recording to confirm.
#[test]
fn set_environment_skips_a_value_the_conversion_cannot_hold() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 3.0e18] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_set(
            &frame,
            ENV_ROOT,
            vec![ListValue::Int(DAY_LENGTH_PARAM), ListValue::Float(value)],
        );
        assert_eq!(
            want_int(&answer, "llSetEnvironment"),
            1,
            "ENV_OK for {value:?}"
        );
        want_silent(&answer, "llSetEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT),
            (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
            "{value:?} was written"
        );
        assert!(
            inbox.try_recv().is_err(),
            "{value:?} admitted a store with nothing written"
        );
    }
}

/// A string key and a string value are read as `Convert.ToInt32` reads them: `"200"`
/// is the day length and `"28800"` its value, while text that is not a number — the
/// empty string included — throws and the element is skipped without a shout. The
/// value sits inside 20926's window on purpose: this test is about the conversion,
/// and a value outside the window is skipped by the window and not by the `catch`,
/// which is `set_environment_leaves_the_day_length_outside_the_window`'s case.
#[test]
fn set_environment_reads_a_numeric_string_and_skips_text_that_is_not() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_set(
        &frame,
        ENV_ROOT,
        vec![
            ListValue::Text(b"200".to_vec()),
            ListValue::Text(b"28800".to_vec()),
        ],
    );
    assert_eq!(want_int(&answer, "llSetEnvironment"), 1);
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (28_800, PIN_DAY_OFFSET),
        "the string value was not the one written"
    );
    assert!(inbox.try_recv().is_ok());

    for text in ["", "  ", "not a number", "3600.5"] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_set(
            &frame,
            ENV_ROOT,
            vec![
                ListValue::Int(DAY_LENGTH_PARAM),
                ListValue::Text(text.to_owned().into_bytes()),
            ],
        );
        assert_eq!(want_int(&answer, "llSetEnvironment"), 1);
        want_silent(&answer, "llSetEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT),
            (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
            "{text:?} was written"
        );
        assert!(inbox.try_recv().is_err(), "{text:?} admitted a store");
    }
}

/// 20943-20945: an unknown parameter shouts "not yet supported for setting", changes
/// nothing and still answers `ENV_OK` — the pin's `break` leaves `changed` false, so
/// no store is admitted and the walk goes on.
#[test]
fn set_environment_shouts_for_an_unknown_parameter_and_changes_nothing() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_set(&frame, ENV_ROOT, pair(7, 1));
    assert_eq!(want_int(&answer, "llSetEnvironment"), 1);
    want_shout(
        &answer,
        "llSetEnvironment",
        "Script error: llSetEnvironment: parameter 7 not yet supported for setting",
    );
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET)
    );
    assert!(
        inbox.try_recv().is_err(),
        "an unknown parameter admitted a store"
    );
}

/// One shout and not one per unknown parameter, the first in the order the walk meets
/// them, for the reason [docs/found/Q462.md] gives: the bridge carries one and the
/// pin's second shout has nowhere to go.
#[test]
fn set_environment_shouts_once_for_two_unknown_parameters() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let answer = env_set(
        &frame,
        ENV_ROOT,
        vec![
            ListValue::Int(7),
            ListValue::Int(1),
            ListValue::Int(8),
            ListValue::Int(2),
        ],
    );
    want_shout(
        &answer,
        "llSetEnvironment",
        "Script error: llSetEnvironment: parameter 7 not yet supported for setting",
    );
}

/// 20900-20901: no module answers -1 with no shout and admits no store. The module is
/// asked for first, before the gate, so a stranger with no module gets this and not
/// the refusal.
#[test]
fn set_environment_answers_minus_one_with_no_module() {
    let frame = env_frame(Some(env_parcels()));
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    for owner in [ENV_ROOT, ENV_STRANGER] {
        let answer = env_set(&frame, owner, pair(DAY_LENGTH_PARAM, 28_800));
        assert_eq!(want_int(&answer, "llSetEnvironment"), -1);
        want_silent(&answer, "llSetEnvironment");
    }
    assert!(inbox.try_recv().is_err());
}

/// 20910-20911: the module installed and holding no environment answers -1 silently,
/// after the gate. A stranger reaches the refusal first, because the pin asks the
/// module at 20900 and the gate at 20903 and the environment at 20910, and the order
/// is the pin's.
#[test]
fn set_environment_answers_minus_one_silently_with_no_environment() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, bare_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_set(&frame, ENV_ROOT, pair(DAY_LENGTH_PARAM, 28_800));
    assert_eq!(want_int(&answer, "llSetEnvironment"), -1);
    want_silent(&answer, "llSetEnvironment");
    assert!(inbox.try_recv().is_err());
}

/// The setter's first refusal is the gone host: `m_host.OwnerID` and
/// `m_host.AbsolutePosition` (20903-20904) are read with no check, so the engine
/// stops the script and the answer carries no value a script can see.
#[test]
fn set_environment_refuses_a_gone_host() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    want_refusal(
        &env_set(&frame, ENV_GONE, pair(DAY_LENGTH_PARAM, 28_800)),
        "llSetEnvironment",
        THROWN_HOST,
    );
}

/// The setter's second refusal is a position the land list does not cover:
/// `World.LandChannel.GetLandObject` answers null and the pin's handler reads
/// `parcel.LandData.OwnerID` off it at `PermissionsModule.cs` 1140 with no test of
/// its own. The part stands on an unmarked cell of a `test_west_only` map, so the
/// read the gate makes is the one that throws.
#[test]
fn set_environment_refuses_a_position_outside_the_land_list() {
    let frame = env_frame(Some(crate::parcels::ParcelMap::test_west_only(ENV_OWNER)));
    install(&frame, loaded_module());
    want_refusal(
        &env_set(&frame, ENV_OUTSIDE, pair(DAY_LENGTH_PARAM, 28_800)),
        "llSetEnvironment",
        THROWN_LAND,
    );
}

/// The gate reads the **host's** position and not the `pos` argument, which the
/// setter's body never reads: a part the owner owns is admitted whatever the argument
/// points at, and here the argument points at the stranger's band. The pin's gate
/// hands `GetLandObject` `m_host.AbsolutePosition` (20904), so a port that
/// "helpfully" gated on the argument would change which parcel the permission answer
/// comes from.
#[test]
fn set_environment_gates_on_the_host_and_not_on_the_argument() {
    let frame = env_frame(Some(env_two_bands()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    // The root part stands in the west band, which it owns; the argument asks about
    // the east band, which belongs to the stranger.
    let answer = env_ask(
        &frame,
        env_call(
            SCENE_SET_ENVIRONMENT,
            ENV_ROOT,
            SceneArgs {
                vectors: vec![ENV_EAST],
                lists: vec![pair(DAY_LENGTH_PARAM, 28_800)],
                ..SceneArgs::default()
            },
        ),
    );
    assert_eq!(want_int(&answer, "llSetEnvironment"), 1, "ENV_OK");
    want_silent(&answer, "llSetEnvironment");
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT).0,
        28_800,
        "the write missed"
    );
    assert!(inbox.try_recv().is_ok(), "the admitted set stored nothing");

    // The stranger part, on the west band, is refused: the gate reads its own host's
    // owner and not the argument's parcel.
    let refused = env_set(&frame, ENV_STRANGER, pair(DAY_LENGTH_PARAM, 28_800));
    assert_eq!(want_int(&refused, "llSetEnvironment"), -1);
}

/// `region.environment-stores` bounds the queue at four, and the fifth store leaves a
/// readout through `ferroan-diag` and still answers `ENV_OK`, because 20954 answers it
/// whatever the store did. The bound is what stops a script loop from growing the
/// queue without limit.
#[test]
fn the_store_queue_holds_four_and_refuses_the_fifth() {
    assert_eq!(
        crate::ENVIRONMENT_STORE_JOBS,
        4,
        "docs/limits/region.environment-stores.md documents four queued stores"
    );
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let before = limit_hits(ferroan_diag::REGION_ENVIRONMENT_STORES);
    for index in 0..5 {
        let answer = env_set(
            &frame,
            ENV_ROOT,
            pair(DAY_OFFSET_PARAM, PIN_DAY_OFFSET + index),
        );
        assert_eq!(
            want_int(&answer, "llSetEnvironment"),
            1,
            "ENV_OK for store {index}"
        );
    }
    let queued = drain_inbox(&mut inbox);
    assert_eq!(
        queued,
        crate::ENVIRONMENT_STORE_JOBS,
        "the queue held {queued} stores and not the bound"
    );
    assert_eq!(
        limit_hits(ferroan_diag::REGION_ENVIRONMENT_STORES) - before,
        1,
        "the fifth store left not one readout"
    );
}

// ---------------------------------------------------------------------------
// llReplaceEnvironment (20957-21001)
// ---------------------------------------------------------------------------

/// 20975-20984: the day length is written only when it is greater than zero and is
/// then clamped into the window, and the day offset is written for every value but
/// `-1`. Both are silent: this body has no `ShoutError` of its own beyond the gate's.
/// The `changed` mark rides on either write and not on whether the value moved, so a
/// replace that lands the pin's own initialisers still admits a store.
#[test]
fn replace_environment_clamps_the_day_length_and_skips_minus_one_offset() {
    for (day_length, want) in [
        (0, PIN_DAY_LENGTH),
        (-1, PIN_DAY_LENGTH),
        (1, WINDOW_LOW),
        (100_000_000, WINDOW_HIGH),
        (28_800, 28_800),
    ] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_replace(&frame, ENV_ROOT, "", 0, day_length, -1);
        assert_eq!(
            want_int(&answer, "llReplaceEnvironment"),
            1,
            "ENV_OK for {day_length}"
        );
        want_silent(&answer, "llReplaceEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT),
            (want, PIN_DAY_OFFSET),
            "day_length {day_length} landed wrong with day_offset -1"
        );
        assert_eq!(
            inbox.try_recv().is_ok(),
            day_length > 0,
            "day_length {day_length} changed the wrong way"
        );
    }

    for day_offset in [0, -86_400, PIN_DAY_OFFSET, 900_000] {
        let frame = env_frame(Some(env_parcels()));
        install(&frame, loaded_module());
        let mut inbox = frame.environment_store_inbox().expect("the queue");
        let answer = env_replace(&frame, ENV_ROOT, "", 0, 0, day_offset);
        assert_eq!(want_int(&answer, "llReplaceEnvironment"), 1);
        want_silent(&answer, "llReplaceEnvironment");
        assert_eq!(
            env_day_words(&frame, ENV_ROOT, ENV_AT).1,
            day_offset,
            "the offset {day_offset} missed"
        );
        assert!(
            inbox.try_recv().is_ok(),
            "the offset {day_offset} stored nothing"
        );
    }
}

/// 20986-20989: both arguments at their skip values change nothing, mark no change and
/// admit no store, and the answer is still `ENV_OK`.
#[test]
fn replace_environment_writes_nothing_when_both_arguments_are_skipped() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_replace(&frame, ENV_ROOT, "", 0, 0, -1);
    assert_eq!(want_int(&answer, "llReplaceEnvironment"), 1);
    want_silent(&answer, "llReplaceEnvironment");
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET)
    );
    assert!(inbox.try_recv().is_err());
}

/// **The asset string is logged and fetched by nothing.** 20992-20998 is the pin's own
/// comment and its `m_log.LogInformation`, under "Full asset loading is not
/// implemented yet"; there is no `AssetService.Get` and no `AssetType.Settings` test
/// on this path, and the row's "an asset that is not a setting" clause describes
/// `llReplaceAgentEnvironment` at 21087-21088, which is Q463's. A non-empty name
/// therefore answers `ENV_OK`, writes the two day fields and leaves no asset state
/// anywhere, and the log line is not a shout.
#[test]
fn replace_environment_answers_env_ok_for_an_asset_name_and_fetches_nothing() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_replace(
        &frame,
        ENV_ROOT,
        "01234567-89ab-cdef-0123-456789abcdef",
        3,
        28_800,
        43_200,
    );
    assert_eq!(want_int(&answer, "llReplaceEnvironment"), 1, "ENV_OK");
    want_silent(&answer, "llReplaceEnvironment");
    assert_eq!(env_day_words(&frame, ENV_ROOT, ENV_AT), (28_800, 43_200));
    assert!(inbox.try_recv().is_ok());
    // The `track` argument (20957) appears in no statement of the body, so the 3
    // above changes nothing beside the two fields.
}

/// 20963-20968: the same gate and the same refusal as `llSetEnvironment`'s, with the
/// name the body shouts, and the same gone host.
#[test]
fn replace_environment_refuses_a_stranger_and_a_gone_host() {
    let frame = env_frame(Some(env_parcels()));
    install(&frame, loaded_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_replace(&frame, ENV_STRANGER, "", 0, 28_800, 43_200);
    assert_eq!(want_int(&answer, "llReplaceEnvironment"), -1);
    want_shout(
        &answer,
        "llReplaceEnvironment",
        "Script error: llReplaceEnvironment: insufficient permissions",
    );
    assert_eq!(
        env_day_words(&frame, ENV_ROOT, ENV_AT),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET)
    );
    assert!(inbox.try_recv().is_err());

    want_refusal(
        &env_replace(&frame, ENV_GONE, "", 0, 28_800, 43_200),
        "llReplaceEnvironment",
        THROWN_HOST,
    );
}

/// 20960-20961 and 20970-20971: no module answers -1, and the module installed but
/// holding none answers -1 after the gate. Both are silent.
#[test]
fn replace_environment_answers_minus_one_with_no_module_and_no_environment() {
    let frame = env_frame(Some(env_parcels()));
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_replace(&frame, ENV_ROOT, "", 0, 28_800, 0);
    assert_eq!(want_int(&answer, "llReplaceEnvironment"), -1);
    want_silent(&answer, "llReplaceEnvironment");
    assert!(inbox.try_recv().is_err());

    let frame = env_frame(Some(env_parcels()));
    install(&frame, bare_module());
    let mut inbox = frame.environment_store_inbox().expect("the queue");
    let answer = env_replace(&frame, ENV_ROOT, "", 0, 28_800, 0);
    assert_eq!(want_int(&answer, "llReplaceEnvironment"), -1);
    want_silent(&answer, "llReplaceEnvironment");
    assert!(inbox.try_recv().is_err());
}

/// The `pos` argument of the replace is read by nothing either, as the setter's is:
/// the gate takes the host's position and the two fields are the whole body. A part
/// standing on an unmarked cell is therefore refused whatever the argument says.
#[test]
fn replace_environment_reads_the_host_and_not_the_argument_position() {
    let frame = env_frame(Some(crate::parcels::ParcelMap::test_west_only(ENV_OWNER)));
    install(&frame, loaded_module());
    want_refusal(
        &env_replace(&frame, ENV_OUTSIDE, "", 0, 28_800, 43_200),
        "llReplaceEnvironment",
        THROWN_LAND,
    );
}
