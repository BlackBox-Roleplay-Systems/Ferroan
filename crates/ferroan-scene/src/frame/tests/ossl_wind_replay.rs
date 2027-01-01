// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `ossl-wind` (Q534, P4.G18.5) replayed against the pin.
//!
//! The recording is `fixtures/script-oracle/ossl-wind.txt`, written by
//! `tools/script-oracle/Sets/OsslWind.cs` at Pin10 over eleven sections and
//! eleven `.lsl` inputs, and this file is its replay: every section runs the
//! script the pin ran, on the gate the pin ran, against the wind module the
//! section's own ini builds, and every line the pin recorded is compared —
//! the says byte for byte, the run state, the three gates' kill texts, and
//! the module's own name and strength, which the set reads from C# after the
//! run (`OsslWind.cs` 369-376) and this file reads from the scene. What the
//! recording cannot carry — the non-finite write, the missing-argument
//! shapes and the module's own `Err` texts — the unit proof in
//! [`super::ossl_wind`] carries beside it.
//!
//! # The rig is a raw `Scene`, and that is a choice with three reasons
//!
//! The three handlers are `Scene` methods, so the rig is the raw [`Scene`]
//! [`super::ossl_health_replay`] builds and not a live [`TerrainFrame`].
//!
//! * **A live frame would run the wind loop the pin's harness does not run.**
//!   The frame's wind update regenerates the region's wind matrix on the
//!   module's rate and sends the packet to every open viewer; the pin's
//!   harness pumps the script engine and nothing else, and this recording
//!   carries no `send` line — none of the three calls answers a client. The
//!   strength the recording witnesses is a stored parameter, which the
//!   update does not move, but the raw scene keeps everything between the
//!   write and the read still.
//! * **A raw scene has no frame to route a call to**, so the script thread
//!   gets this file's [`OwBridge`] instead of the frame's `FrameBridge`
//!   (`frame/scene_state.rs` 1258). The bridge hands the call to the thread
//!   that owns the scene over a channel and waits for the answer, which is
//!   the shape the pin's own harness has — the script thread blocks in the
//!   shim and the region answers — and it keeps the scene out of the bridge,
//!   so no `Arc` cycle runs scene, thread, bridge, scene.
//! * **No presence is seated.** None of the three handlers reads an avatar,
//!   and the pin's `m_host` — the part the gate and the weather's door read —
//!   is this rig's one part, under the owner the estate rules key on.
//!
//! # The estate stance, mirrored
//!
//! The pin carries two estate stances, and the recording prints both as four
//! lines: `estate manager` and `estate god` for the handlers and `estate-list`
//! for the seat. A third fact rides beside them and the recording prints
//! nowhere — the rezzed script item's own owner, which the gate reads at
//! `OsslGate.cs` 216 and `AddScript` leaves at `UUID.Zero`. [`ow_scene`] gives
//! the row the part's owner for every section, as the pin's driver does at
//! `OsslWind.cs` 340.
//!
//! **One section's lines turn on it, and it is `estate-manager`.** The gate
//! reads the owner at `ossl_gate.rs` 578-582 and no branch before that line
//! consults it, so nine of the eleven sections never reach it: `master-off`
//! because the master switch answers before `test` is called (`ossl_gate.rs`
//! 533-538), and the other eight because they name no `Allow_osSetWindParam`,
//! which leaves `parse_perms` at `THREATLEVEL` (684-687) and `decide` at the
//! threat branch (557-567) — and `no-wind-module` is one of the eight, its
//! script calling the write and its null module being what the section is about,
//! not a way of skipping the gate.
//!
//! The two that do reach it name `ESTATE_MANAGER,ESTATE_OWNER`. `estate-line`
//! seats nobody, so `is_estate_manager_or_owner` answers false for the part's
//! owner and for `UUID.Zero` alike and its lines are the refusal's either way;
//! `estate-manager` seats the caller, which is what that call reads, so a
//! `UUID.Zero` row reads an unseated caller and is refused where the pin admits.
//!
//! Both counts are measurements and not arguments. [`ow_scene`]'s own row set to
//! nil and the eleven sections' tests re-run: **11 passed, 1 failed**, and the
//! one that failed is
//! `the_estate_manager_section_admits_through_the_seated_manager`. `estate-line`
//! and `god` are the two a claim about the owner would most easily have swept in
//! beside it, and both stay green — the first refused for want of a seat, the
//! second admitted by the weather's door, which reads the caller and not the
//! gate's owner.
//!
//! The **handlers**: `OsslWindEstate` subscribes the two `Scene.Permissions`
//! handlers the pin's own wind tests subscribe, keyed on `h.Prim.OwnerID` — a
//! random UUID per harness — and `estate-handlers` records whether it ran at
//! all. The rig installs the frame's two rules for the same caller, the part's
//! owner constant: the `god && agent == owner` closure for `estate god true`
//! (the pin's `OnIsAdministrator` handler, folded through
//! [`Scene::is_god`]), and the estate owner a fixed non-caller constant,
//! mirroring the harness's `UUID.Random()` estate owner, which matches no
//! caller. Where `estate-handlers` is false the pin subscribed nothing, both
//! facades answer true (`Scene.Permissions.cs` 878 and 894) and the rig sets
//! [`PermissionMode::NoModule`] — the frame's region with no permissions
//! module, under which [`Scene::is_god`] answers true for every caller without
//! reading the rule above. That is the `unsubscribed` section, and it is the
//! arm [`Scene::may_change_wind`] reads [`Scene::is_god`] for rather than
//! `permissions_is_god`, which keeps `NoModule` on the folded rule as Q386
//! records.
//!
//! The **seat**: `estate-list` records whether the pin seated the caller in the
//! region's own estate settings (`EstateSettings.AddEstateManager`), which is
//! what the gate's two estate tokens read at `OsslGate.cs` 229-232 and what no
//! handler stands in for. The rig's one seat is `ParcelMap::is_estate_staff`,
//! which both the gate's `scene_ossl_wind::WindEstateWorld` and the door read,
//! so the caller is seated for `estate manager true` (the pin's
//! `OnIssueEstateCommand` handler answers `manager && user == owner`) or for
//! `estate-list true`, whichever the section carries.
//!
//! The sections whose script the gate stops before the door — `estate-line`,
//! `master-off`, `threat-none` and `get-threat` — install the same rules,
//! because the pin's helper runs for every section with a `[Wind]` section;
//! `no-wind-module` installs none, mirroring the pin subscribing none there,
//! where its null module returns before the door.
//!
//! # The asset keys
//!
//! The pin's script cache is keyed by asset id and scoped to one process, so
//! every harness in one generate run shares it, and each section rezzes on
//! its own key — the 534 block, one per section in `Record`'s order
//! (`OsslWind.cs` 147-157). The recording prints no `asset` line, and the
//! key is one field of the kill shout that differs between the sections, so
//! the rig reads the key back out of the pin's own shout
//! ([`ow_recorded_asset`]), compares it with the section's constant and hands
//! the same key to `region_start`, which is what lets the shouts be compared
//! byte for byte.
//!
//! The pin is `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (REFERENCES.md,
//! `OpenSim-Tranquillity`), and every C# line number above was read in the
//! clean pinned checkout REFERENCES.md names.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneBridge, StartRouting};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const OW_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a session to settle or a call to be
/// answered. The pin's own settle is a bound pump plus a fixed 500 ms window
/// (`OsslWind.cs` 345-367); this is the ceiling on the whole of one section.
const OW_WAIT: Duration = Duration::from_secs(60);

/// The region clock the drive starts at, as Q532's drive does.
const OW_BASE_MS: u64 = 5_000;

/// The part and the item the rig rezzes on. The pin gives each harness its
/// own prim and the harness picks the item's, and the recording prints
/// neither, so one pair serves every section here — each section gets a
/// fresh scene. The values take the shape the repo's rig ids take: the high
/// bits name the row and the low bits the role, as Q532's do
/// (`ossl_health_replay.rs` 109-115). What they print is not the pin's key
/// and is not meant to be.
const OW_PART: u128 = 0x534_0000_0000_0000_0023;
const OW_ITEM: u128 = 0x534_0000_0000_0000_0130;

/// The owner the pin's part carries — the caller both sides' gate and weather
/// door read, as the pin's `m_host.OwnerID` and the estate helper's
/// `h.Prim.OwnerID` are one UUID. The estate rules key on it.
const OW_OWNER: u128 = 0x534_0000_0000_0000_0020;

/// The estate owner the rig installs for the manager sections: a fixed
/// non-caller, mirroring the harness's `UUID.Random()` estate owner, which
/// matches no caller — the pin's `EstateSettings.EstateOwner` reads and the
/// rig's `is_estate_staff` owner branch both answer false for it.
const OW_ESTATE: u128 = 0x534_0000_0000_0000_0021;

/// The eleven asset keys the set rezzes on, one per section in `Record`'s
/// order (`OsslWind.cs` 147-157), in the 534 block this item's bindings and
/// this file's ids share. The kill shouts name four of them; every section
/// rezzes on its own key, because the pin's bytecode cache is keyed by asset
/// id and every harness in one generate run shares it.
const OW_ASSET_PARAMS: &str = "00000000-0000-0000-0000-000000005341";
const OW_ASSET_WEATHER_OFF: &str = "00000000-0000-0000-0000-000000005342";
const OW_ASSET_REFUSED: &str = "00000000-0000-0000-0000-000000005343";
const OW_ASSET_GOD: &str = "00000000-0000-0000-0000-000000005344";
const OW_ASSET_ESTATE_LINE: &str = "00000000-0000-0000-0000-000000005345";
const OW_ASSET_MASTER_OFF: &str = "00000000-0000-0000-0000-000000005346";
const OW_ASSET_THREAT_NONE: &str = "00000000-0000-0000-0000-000000005347";
const OW_ASSET_GET_THREAT: &str = "00000000-0000-0000-0000-000000005348";
const OW_ASSET_NO_WIND_MODULE: &str = "00000000-0000-0000-0000-000000005349";
const OW_ASSET_ESTATE_MANAGER: &str = "00000000-0000-0000-0000-00000000534a";
const OW_ASSET_UNSUBSCRIBED: &str = "00000000-0000-0000-0000-00000000534b";

/// The eleven LSL sources the set writes, in `Inputs`' order. The section's
/// name and its source's stem are one word, which is what lets [`ow_lsl`]
/// and [`ow_asset`] take the section name alone; the file per source is what
/// ties a recorded `script` line to the bytes a section ran, so an empty file
/// would hash to something and still prove nothing.
const OW_ROLES: [&str; 11] = [
    "params",
    "weather-off",
    "refused",
    "god",
    "unsubscribed",
    "estate-line",
    "estate-manager",
    "master-off",
    "threat-none",
    "get-threat",
    "no-wind-module",
];

/// One recorded section. The stances the set writes as lines — the two
/// config sections, the two estate directions and the `[OSSL]` keys — are
/// fields, and the witnesses the module answers after the run are fields
/// beside them.
struct OwSection {
    name: String,
    engine: String,
    /// `Some` where the section's ini carries a `[Wind]` section, which is
    /// every section but `no-wind-module`, where its absence is the section's
    /// whole point.
    wind: Option<bool>,
    weather: Option<bool>,
    manager: Option<bool>,
    god: Option<bool>,
    /// `estate-list`: whether the pin seated the harness prim's owner in the
    /// region's own estate settings (`EstateSettings.AddEstateManager`), which
    /// is what the gate's two estate tokens read and no handler stands in for.
    estate_list: Option<bool>,
    /// `estate-handlers`: whether the pin subscribed the two `Scene.Permissions`
    /// handlers at all. False is the handler-less arm both facades answer true
    /// for (`Scene.Permissions.cs` 878 and 894), and the rig mirrors it with
    /// [`PermissionMode::NoModule`].
    handlers: Option<bool>,
    /// The section's `[OSSL]` keys as `Name Value`, in the order they were set.
    ossl: Vec<String>,
    scripts: Vec<String>,
    says: Vec<(i32, Vec<u8>)>,
    states: Vec<String>,
    statuses: Vec<String>,
    /// The `name` witness: the module's own answer read from C# after the run,
    /// present exactly where the module is.
    plugin_name: Option<String>,
    /// The `param strength` witness: the stored strength, read from C# after
    /// the run, the exact float the script's integer casts stand beside.
    strength: Option<f32>,
    /// The `wind-module absent true` witness of `no-wind-module`.
    absent: bool,
}

/// The parsed recording: the pin, the engine and the eleven sections in
/// `Record`'s order.
struct OwRecording {
    pin: String,
    engine: String,
    sections: Vec<OwSection>,
}

impl OwRecording {
    /// One section by name.
    fn section(&self, name: &str) -> &OwSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("ossl-wind.txt holds no {name} section"))
    }
}

/// The LSL source one section names.
fn ow_lsl(role: &str) -> &'static str {
    match role {
        "params" => include_str!("../../../../../fixtures/script-oracle/ossl-wind-params.lsl"),
        "weather-off" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-weather-off.lsl")
        }
        "refused" => include_str!("../../../../../fixtures/script-oracle/ossl-wind-refused.lsl"),
        "god" => include_str!("../../../../../fixtures/script-oracle/ossl-wind-god.lsl"),
        "unsubscribed" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-unsubscribed.lsl")
        }
        "estate-line" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-estate-line.lsl")
        }
        "estate-manager" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-estate-manager.lsl")
        }
        "master-off" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-master-off.lsl")
        }
        "threat-none" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-threat-none.lsl")
        }
        "get-threat" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-get-threat.lsl")
        }
        "no-wind-module" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-wind-no-wind-module.lsl")
        }
        other => panic!("the recording holds a {other} source this replay does not know"),
    }
}

/// The asset key one section rezzes on.
fn ow_asset(section: &str) -> Uuid {
    let key = match section {
        "params" => OW_ASSET_PARAMS,
        "weather-off" => OW_ASSET_WEATHER_OFF,
        "refused" => OW_ASSET_REFUSED,
        "god" => OW_ASSET_GOD,
        "unsubscribed" => OW_ASSET_UNSUBSCRIBED,
        "estate-line" => OW_ASSET_ESTATE_LINE,
        "estate-manager" => OW_ASSET_ESTATE_MANAGER,
        "master-off" => OW_ASSET_MASTER_OFF,
        "threat-none" => OW_ASSET_THREAT_NONE,
        "get-threat" => OW_ASSET_GET_THREAT,
        "no-wind-module" => OW_ASSET_NO_WIND_MODULE,
        other => panic!("ossl-wind.txt holds a {other} section this replay does not rezz"),
    };
    try_parse_uuid(key).expect("the section's asset key parses")
}

/// The SHA-256 the set writes for one source, over its bytes and not over its
/// text: `OsslWindScriptHash` hashes the script's UTF-8 bytes, which are the
/// same bytes the `.lsl` file holds.
fn ow_script_hash(source: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(source.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording, its digest and its nine sources, every tie checked: the
/// digest over the recording's own bytes, the pin, the engine, the nine
/// sections in `Record`'s order, each section's engine, every `script` line
/// against the SHA-256 of the source the section's name picks, the stance
/// lines' presence, the witness lines' shape and pairing, and every `status`
/// record's shape with its `RunState=` field against the section's `state`
/// line. The kill shout's tie to its status and to its section's asset key is
/// checked here too, so the sections below compare one fact at a time.
fn ow_recording() -> OwRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/ossl-wind.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ossl-wind.sha256");
    assert_eq!(
        ow_sha256(bytes),
        digest.trim(),
        "ossl-wind.sha256 does not cover the recording"
    );

    for role in OW_ROLES {
        assert!(
            !ow_lsl(role).is_empty(),
            "the set's {role} source is empty, so its hash proves nothing"
        );
    }

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut sections: Vec<OwSection> = Vec::new();

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        // The two header lines come before any section, so the section the line
        // belongs to is read inside the arms that have one and not before the
        // match.
        let (key, rest) = match words.split_first() {
            Some((first, rest)) => (*first, rest),
            None => ("", &[] as &[&str]),
        };
        match key {
            "pin" => {
                assert_eq!(rest.len(), 1, "a pin line has extra words: {line}");
                pin = rest[0].to_owned();
            }
            "engine" => {
                assert_eq!(rest.len(), 1, "an engine line has extra words: {line}");
                if sections.is_empty() {
                    engine = rest[0].to_owned();
                } else {
                    ow_current(&mut sections, line).engine = rest[0].to_owned();
                }
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line has extra words: {line}");
                sections.push(OwSection {
                    name: rest[0].to_owned(),
                    engine: String::new(),
                    wind: None,
                    weather: None,
                    manager: None,
                    god: None,
                    estate_list: None,
                    handlers: None,
                    ossl: Vec::new(),
                    scripts: Vec::new(),
                    says: Vec::new(),
                    states: Vec::new(),
                    statuses: Vec::new(),
                    plugin_name: None,
                    strength: None,
                    absent: false,
                });
            }
            // The two config stances, as the harness set them: `wind enabled`
            // only where the section's ini carries a `[Wind]` section, and
            // `weather enabled` in every section.
            "wind" => {
                assert_eq!(rest.len(), 2, "a wind line has extra words: {line}");
                assert_eq!(
                    rest[0], "enabled",
                    "a wind line is not the enabled stance: {line}"
                );
                let value = ow_bool(&rest[1..], "wind", line);
                ow_current(&mut sections, line).wind = Some(value);
            }
            "weather" => {
                assert_eq!(rest.len(), 2, "a weather line has extra words: {line}");
                let value = ow_bool(&rest[1..], "weather", line);
                ow_current(&mut sections, line).weather = Some(value);
            }
            "estate" => {
                assert_eq!(rest.len(), 2, "an estate line has extra words: {line}");
                let value = ow_bool(&rest[1..], "estate", line);
                let section = ow_current(&mut sections, line);
                match rest[0] {
                    "manager" => section.manager = Some(value),
                    "god" => section.god = Some(value),
                    other => panic!("an estate line names {other:?}, not manager or god: {line}"),
                }
            }
            // The two estate stances the handlers do not stand in for: the seat
            // in the region's own estate settings, and whether the pin
            // subscribed the two permission handlers at all. Both are written
            // in every section, as the two config stances above are.
            "estate-list" => {
                let value = ow_bool(rest, "estate-list", line);
                ow_current(&mut sections, line).estate_list = Some(value);
            }
            "estate-handlers" => {
                let value = ow_bool(rest, "estate-handlers", line);
                ow_current(&mut sections, line).handlers = Some(value);
            }
            // `ossl Name Value`, the section's own `[OSSL]` keys as the pin set
            // them, written beside the config the harness runs with
            // (`OsslWind.cs` 310-316 and 405-412). A name with a space in it would not
            // survive `split_whitespace`, and no OSSL key has one.
            "ossl" => {
                assert_eq!(rest.len(), 2, "an ossl line has extra words: {line}");
                ow_current(&mut sections, line)
                    .ossl
                    .push(format!("{} = {}", rest[0], rest[1]));
            }
            "script" => {
                assert_eq!(rest.len(), 1, "a script line has extra words: {line}");
                ow_current(&mut sections, line)
                    .scripts
                    .push(rest[0].to_owned());
            }
            "said" => {
                assert_eq!(rest.len(), 2, "a said line has extra words: {line}");
                let channel: i32 = rest[0]
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                ow_current(&mut sections, line)
                    .says
                    .push((channel, ow_hex_decode(rest[1])));
            }
            "state" => {
                assert_eq!(rest.len(), 1, "a state line has extra words: {line}");
                ow_current(&mut sections, line)
                    .states
                    .push(rest[0].to_owned());
            }
            "status" => {
                // The record is taken whole and not counted here: its last
                // field, `terminated=`, carries the pin's own refusal text and
                // the spaces in it, so a killed script's status line is many
                // words. It is read off the line's own tail and not off `rest`,
                // which `split_whitespace` above built: the threat section's
                // text carries two spaces after "denied." and folding them
                // into one would break the tie that section draws between this
                // record and its hex-decoded kill shout, which keeps both.
                assert!(!rest.is_empty(), "a status line has no record: {line}");
                let record = line.split_once(' ').map_or(line, |(_, tail)| tail);
                ow_current(&mut sections, line)
                    .statuses
                    .push(record.to_owned());
            }
            // The module's own answers, read from C# after the run
            // (`OsslWind.cs` 369-376): the name the discovery answered, and the
            // stored strength. Both are present exactly where the module is.
            "name" => {
                assert_eq!(rest.len(), 1, "a name line has extra words: {line}");
                ow_current(&mut sections, line).plugin_name = Some(rest[0].to_owned());
            }
            "param" => {
                assert_eq!(rest.len(), 2, "a param line has extra words: {line}");
                assert_eq!(
                    rest[0], "strength",
                    "a param line is not the strength: {line}"
                );
                let value = ow_float(&rest[1..], "param", line);
                ow_current(&mut sections, line).strength = Some(value);
            }
            "wind-module" => {
                assert_eq!(rest.len(), 2, "a wind-module line has extra words: {line}");
                assert_eq!(
                    rest[0], "absent",
                    "a wind-module line is not the absence: {line}"
                );
                assert!(
                    ow_bool(&rest[1..], "wind-module", line),
                    "the absence witness is false: {line}"
                );
                ow_current(&mut sections, line).absent = true;
            }
            other => panic!("unknown line in ossl-wind.txt: {other:?}"),
        }
    }

    assert_eq!(pin, OW_PIN, "ossl-wind.txt is not the recording at the pin");
    assert_eq!(engine, "InWorldz.Phlox", "the recording ran on {engine}");
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        OW_ROLES,
        "ossl-wind.txt's sections are not the set's eleven in Record's order"
    );
    for section in &sections {
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {} section ran on {}",
            section.name, section.engine
        );
        // The stances every section records.
        assert!(
            section.weather.is_some(),
            "the {} section records no weather stance",
            section.name
        );
        assert!(
            section.manager.is_some() && section.god.is_some(),
            "the {} section records no estate stance",
            section.name
        );
        assert!(
            section.estate_list.is_some() && section.handlers.is_some(),
            "the {} section records no seat or handler stance",
            section.name
        );
        // The handler stance and the `[Wind]` stance meet in two sections and
        // only two: `unsubscribed`, which has the module and subscribes neither
        // handler — the handler-less door — and `no-wind-module`, which has no
        // module and so never ran the pin's helper. Every other section with a
        // `[Wind]` section subscribes the pin's two.
        assert!(
            section.handlers.unwrap_or(false)
                || section.name == "unsubscribed"
                || section.wind.is_none(),
            "the {} section subscribes no handler and is neither of the two",
            section.name
        );
        assert!(
            !section.handlers.unwrap_or(false) || section.wind.is_some(),
            "the {} section subscribes a handler in a region with no wind module",
            section.name
        );
        assert!(
            section.wind.is_some() || !section.estate_list.unwrap_or(false),
            "the {} section seats the caller in a region with no wind module",
            section.name
        );
        // A section that seats the caller in the estate settings answers the
        // estate command handler for that caller as well. The rig's one seat is
        // driven by the pair — [`Scene::may_change_wind`] reads
        // `is_estate_staff`, which is the seat, where the pin's handler answers
        // the same question from the subscription — so a section carrying the
        // seat alone would record a stance the rig cannot mirror.
        assert!(
            !section.estate_list.unwrap_or(false) || section.manager.unwrap_or(false),
            "the {} section seats the caller its handler refuses",
            section.name
        );
        // The one script, against the source the section's name picks.
        assert_eq!(
            section.scripts,
            vec![ow_script_hash(ow_lsl(&section.name))],
            "the {} section is not the recording of its source",
            section.name
        );
        // The state, and the status beside it: one state line, one status for
        // the killed sections and none for the rest, the record the pin's
        // seven fields and no fewer, and its `RunState=` the state itself.
        assert_eq!(
            section.states.len(),
            1,
            "the {} section states twice",
            section.name
        );
        let killed = section.states[0] == "Killed";
        assert!(
            killed || section.states[0] == "Waiting",
            "the {} section states {:?}",
            section.name,
            section.states[0]
        );
        assert_eq!(
            section.statuses.len(),
            usize::from(killed),
            "the {} section's status lines do not match its state",
            section.name
        );
        if killed {
            let fields: Vec<&str> = section.statuses[0].split(' ').collect();
            assert!(
                fields.len() >= 7,
                "the {} section's status is not the pin's seven-field record: {}",
                section.name,
                section.statuses[0]
            );
            for (field, expected) in fields.iter().zip([
                "Found=",
                "RunState=",
                "Enabled=",
                "GeneralEnable=",
                "LocalDisable=",
                "queued=",
                "terminated=",
            ]) {
                assert!(
                    field.starts_with(expected),
                    "the {} section's status field {field:?} is not {expected:?}",
                    section.name
                );
            }
            let recorded = fields[1]
                .strip_prefix("RunState=")
                .unwrap_or_else(|| panic!("the status record has no RunState field"));
            assert_eq!(
                recorded, "Killed",
                "the {} section's status states otherwise",
                section.name
            );
            // The shout and the record are two lines of one refusal, and they
            // agree with each other before either is compared with Ferroan's:
            // one shout, on the debug channel and last, naming the section's
            // own asset key and ending in the record's `terminated=` text.
            let shout = section.says.last().unwrap_or_else(|| {
                panic!("the {} section recorded a kill and no shout", section.name)
            });
            assert_eq!(
                shout.0, DEBUG_CHANNEL,
                "the {} section's kill shout was not on DEBUG_CHANNEL",
                section.name
            );
            assert_eq!(
                section
                    .says
                    .iter()
                    .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
                    .count(),
                1,
                "the {} section recorded more than one kill shout",
                section.name
            );
            let text = String::from_utf8_lossy(&shout.1).into_owned();
            assert!(
                text.starts_with("Script error: Script "),
                "the {} section's shout is not the pin's: {text}",
                section.name
            );
            let tail = format!(": {}", ow_terminated(&section.statuses[0]));
            assert!(
                text.ends_with(&tail),
                "the {} section's shout {text:?} does not end in its record's reason {tail:?}",
                section.name
            );
            assert_eq!(
                ow_recorded_asset(&section.says),
                Some(ow_asset(&section.name)),
                "the {} section's shout names an asset key the set does not rezz it on",
                section.name
            );
        } else {
            assert!(
                !section
                    .says
                    .iter()
                    .any(|(channel, _)| *channel == DEBUG_CHANNEL),
                "the {} section recorded a kill shout for a script that ran on",
                section.name
            );
        }
        // The witness lines' pairing: the module answered its name and its
        // strength in every section but `no-wind-module`, which records the
        // absence instead.
        assert_eq!(
            section.wind.is_some(),
            section.plugin_name.is_some(),
            "the {} section's [Wind] stance and its name witness disagree",
            section.name
        );
        assert_eq!(
            section.wind.is_some(),
            section.strength.is_some(),
            "the {} section's [Wind] stance and its strength witness disagree",
            section.name
        );
        assert_eq!(
            section.wind.is_none(),
            section.absent,
            "the {} section's absence witness and its [Wind] stance disagree",
            section.name
        );
    }
    OwRecording {
        pin,
        engine,
        sections,
    }
}

/// The section the parse is filling. Every line but the two header ones belongs
/// to the section above it.
fn ow_current<'a>(sections: &'a mut [OwSection], line: &str) -> &'a mut OwSection {
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a ossl-wind.txt line before any section: {line}"))
}

/// The one value a two-word line holds, as a bool.
fn ow_bool(rest: &[&str], key: &str, line: &str) -> bool {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    match rest[0] {
        "true" => true,
        "false" => false,
        other => panic!("a {key} line holds {other:?}, not a bool"),
    }
}

/// The one value a two-word line holds, as the `F` round-trip float the set
/// writes every strength with (`tools/script-oracle/Program.cs` 499's
/// `ToString("R")`).
fn ow_float(rest: &[&str], key: &str, line: &str) -> f32 {
    assert_eq!(rest.len(), 1, "a {key} value is not a number: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} value is not a number: {error}"))
}

/// One recorded `said` line's hex, decoded over the **bytes** and not over
/// string offsets.
fn ow_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn ow_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// The scene bridge a raw scene's script thread runs under. The frame installs
/// `FrameBridge`, which routes every call to the frame thread; a raw scene has
/// no frame, and the three handlers are `Scene` methods, so this hands the call
/// to the thread that owns the scene and waits for the answer.
struct OwBridge {
    calls: mpsc::Sender<(SceneCall, mpsc::Sender<SceneAnswer>)>,
}

impl SceneBridge for OwBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let (reply, answered) = mpsc::channel();
        self.calls
            .send((call, reply))
            .unwrap_or_else(|error| panic!("the replay's scene side is gone: {error}"));
        answered
            .recv()
            .unwrap_or_else(|error| panic!("the replay's scene side dropped the call: {error}"))
    }
}

/// The says one drive handed over, shared between the drive and the comparing
/// thread as Q532's sink log is.
type OwSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// The kill a drive ended on, if it ended on one. A gate refusal stops the
/// script (D181), so the four kill sections expect one and the other seven must
/// not produce one.
type OwKilled = Arc<Mutex<Option<String>>>;

/// A scene holding the pin's part with one LSL item aboard, the gate and the
/// wind module the section's own lines build, and the two estate rules the
/// pin's handlers subscribe for the sections with a `[Wind]` section.
fn ow_scene(section: &OwSection) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(OW_PART);
    part.owner_id = Uuid::from_u128(OW_OWNER);
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.scale = [1.0, 1.0, 1.0];
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(OW_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.running = true;
    // The rezzed script item's own owner, which the pin's driver now gives the
    // harness prim's owner after the rez and before the pump
    // (`OsslWind.cs` 340, mirroring `DroppedChecksTests.RezAsCreator`): the
    // gate reads `item?.OwnerID ?? host.OwnerID` (`OsslGate.cs` 216), and a row
    // the pin's own `AddScript` helper leaves at `UUID.Zero`
    // (`TaskInventoryHelpers.cs` 146-150) is a zero owner `AddEstateManager`
    // refuses to seat (`EstateSettings.cs` 363-365). Every section carries it,
    // because the pin's assignment is unconditional. `estate-manager` is the one
    // section whose lines turn on it: its grant reads the seat through the item
    // owner, and a zero row reads an unseated caller and is refused where the
    // pin admits. The other ten match either way — nine never reach the gate's
    // owner read at all, and `estate-line` reaches it and is refused for want of
    // a seat — and the module doc above carries the measurement.
    row.owner_id = Uuid::from_u128(OW_OWNER);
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
    let ini = ow_ini(section);
    let config = Config::parse(&ini).expect("the section's config parses");
    scene.ossl = Arc::new(OsslGate::new(&config).expect("the section's gate reads"));
    // The wind module the section's ini builds: a `[Wind]` section takes the
    // region with the module's default plugin, and no section leaves the
    // module disabled — the disabled module's empty plugin map is what
    // converges on the pin's null module's three answers.
    scene.wind = crate::wind::WindModule::new(&config, "Test Region", None);
    // The two rules the pin's estate handler subscribes (`OsslWind.cs`
    // 429-434), keyed on the part's owner — the caller the pin's `m_host`
    // carries and this frame's door and gate resolve. The sections without a
    // `[Wind]` section install none, mirroring the pin subscribing none
    // there, and the rules they install answer false for the caller wherever
    // the section's lines say so.
    if section.wind.is_some() {
        let parcels =
            Arc::new(crate::parcels::ParcelMap::empty([256, 256]).expect("the region map"));
        let caller = Uuid::from_u128(OW_OWNER);
        // The seat. The pin carries two stances that answer one question —
        // `estate-list`, the manager list the gate's tokens read
        // (`OsslGate.cs` 231-232), and `estate manager`, the handler's
        // estate-command answer the door reads — and this frame carries one,
        // `is_estate_staff`, which both the gate's world and the door read. The
        // caller is seated for either, which is what both sections that install
        // one of the two need and no section contradicts.
        let seated = section.estate_list.unwrap_or(false) || section.manager.unwrap_or(false);
        parcels.set_estate(
            Some(Uuid::from_u128(OW_ESTATE)),
            if seated { vec![caller] } else { Vec::new() },
            false,
        );
        let god = section.god.unwrap_or(false);
        parcels.set_administrator(Arc::new(move |agent| god && agent == caller));
        scene.parcels = Some(parcels);
        // `estate-handlers false` is the pin subscribing neither handler, and
        // both facades then answer true for every caller
        // (`Scene.Permissions.cs` 878 and 894). The frame's state for a region
        // with no permissions module is [`PermissionMode::NoModule`], under
        // which [`Scene::is_god`] — the facade the weather's door reads —
        // answers true without consulting the administrator rule above. That is
        // the `unsubscribed` section, and FIX 2's refusal was reading
        // `permissions_is_god` there instead.
        if !section.handlers.unwrap_or(false) {
            scene.permission_mode = PermissionMode::NoModule;
        }
    }
    scene
}

/// The region ini one section's lines build, so the gate, the wind module and
/// the weather store Ferroan runs are the ones the pin ran and the two cannot
/// drift. An empty `ossl` list is the shipped stance, which is what a config
/// with no `[OSSL]` key reads.
fn ow_ini(section: &OwSection) -> String {
    let mut out = String::from("[Startup]\nphysics = Jolt\n");
    if let Some(wind) = section.wind {
        out.push_str("[Wind]\nenabled = ");
        out.push_str(if wind { "true" } else { "false" });
        out.push('\n');
    }
    out.push_str("[Weather]\nenabled = ");
    out.push_str(if section.weather.unwrap_or(false) {
        "true"
    } else {
        "false"
    });
    out.push('\n');
    if !section.ossl.is_empty() {
        out.push_str("[OSSL]\n");
        for line in &section.ossl {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The run one section's script makes, and what it handed over: its says in
/// order, the kill it ended on if any, and the two witnesses the module
/// answers after the run.
///
/// The script runs on the thread's own region start, the entry the frame's
/// request runs, while a driver pump stands in for the pin's harness pump and
/// the calling thread answers the scene calls the script makes. That is the
/// pin's shape: `OsslWindSection` pumps until the session reads `Killed` or
/// every said line has been spoken with the state `Waiting`, then holds a
/// fixed window (`OsslWind.cs` 345-367), and the drive here runs to the same
/// two states.
///
/// `refused` is what the recording says of this section's own `state` line, and
/// it is the only input that lets the start's answer be an error: a section the
/// pin ran must start here too.
#[allow(clippy::too_many_arguments)]
fn ow_run(
    scene: &mut Scene,
    thread: &Arc<ScriptThread>,
    source: &str,
    asset: Uuid,
    what: &str,
    refused: bool,
    says: &OwSays,
    killed: &OwKilled,
) {
    let (tx, calls) = mpsc::channel();
    thread
        .set_scene_bridge(Arc::new(OwBridge { calls: tx }) as Arc<dyn SceneBridge>)
        .expect("the scene bridge installed");
    // The gate goes on the thread as well as on the scene, and before the first
    // start, because that is where production puts it (`frame/run.rs` 346-349,
    // as Q532's replay records). The scene's copy answers the handler's
    // per-function level; the thread's copy is what the generated gate arm and
    // the engine's own denial placeholders read, so without it the master-switch
    // section would refuse a layer late or not at all.
    thread
        .set_ossl_gate(Arc::clone(&scene.ossl))
        .expect("the section's gate went on the thread");

    let log = Arc::clone(says);
    let kill = Arc::clone(killed);
    let sink: RegionSink = Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        RegionNote::Ran(_) => {}
        RegionNote::Fault(text) => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(format!("fault: {text}"));
        }
        RegionNote::Killed { message } => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(message);
        }
    });

    let routing = StartRouting {
        object: Uuid::from_u128(OW_PART),
        flags: 0,
        layout: shipped_layout(),
    };
    // The start is **submitted**, not waited on, and the reason is the deadlock
    // Q532's replay shipped once: `region_start` ends in a `recv` that cannot
    // fire while the script is inside the bridge above, because the bridge
    // blocks on a reply from *this* thread. Submitting and answering from two
    // threads is the shape the region frame itself uses, and the answer is read
    // at the end of the run.
    let (start_tx, start_rx) = mpsc::channel();
    let answered = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&answered);
    thread
        .region_start_async(
            Uuid::from_u128(OW_ITEM),
            asset,
            source.as_bytes(),
            REGION_START_ARRIVAL.change,
            // The four the synchronous form passes for them: a region start
            // posts no `on_rez` and carries no start parameter.
            false,
            0,
            true,
            false,
            sink,
            routing,
            None,
            None,
            None,
            Box::new(move |result| {
                flag.store(true, Ordering::Release);
                let _ = start_tx.send(result);
            }),
        )
        .expect("the section's start was submitted");

    // The driver: one thread raising the region clock while this one answers
    // the calls, as the pin's harness pumps the engine while it waits.
    let stop = Arc::new(AtomicBool::new(false));
    let clock = Arc::new(AtomicU64::new(OW_BASE_MS));
    let driver = {
        let thread = Arc::clone(thread);
        let stop = Arc::clone(&stop);
        let clock = Arc::clone(&clock);
        std::thread::spawn(move || {
            let deadline = Instant::now() + OW_WAIT;
            while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                let now = clock.fetch_add(25, Ordering::Relaxed);
                let _ = thread.set_region_clock(Some(now));
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };

    let deadline = Instant::now() + OW_WAIT;
    loop {
        match calls.recv_timeout(Duration::from_millis(5)) {
            Ok((call, reply)) => {
                let answer = scene.scene_call(&call, None, None);
                let _ = reply.send(answer);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // The start's answer gates the settle test, as Q532's drive
                // records: a session can read `Waiting` before the script has
                // been driven once, and trusting an unstarted session would
                // break the drive before the script's first call.
                if (answered.load(Ordering::Acquire) && ow_settled(thread))
                    || killed.lock().unwrap_or_else(|e| e.into_inner()).is_some()
                {
                    // One quiet window for a post the settling state follows,
                    // then the drive is done.
                    match calls.recv_timeout(Duration::from_millis(250)) {
                        Ok((call, reply)) => {
                            let answer = scene.scene_call(&call, None, None);
                            let _ = reply.send(answer);
                        }
                        Err(_) => break,
                    }
                } else if Instant::now() >= deadline {
                    panic!(
                        "the {what} script never settled: run state {:?}, no kill",
                        ow_runstate(thread)
                    );
                }
            }
        }
    }

    stop.store(true, Ordering::Release);
    let _ = driver.join();
    let now = clock.fetch_add(25, Ordering::Relaxed) + 1_000;
    let report = thread
        .set_region_clock(Some(now))
        .expect("the settling drive ran");
    assert!(
        !report.capped,
        "the settling drive hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    // The start's own answer, read last because the drive is what makes it
    // arrive. It is the one fact the loop cannot answer for itself, and a
    // refusal is expected only where the recording says the pin stopped the
    // script; there the kill the test compares is the sink's and not this.
    let start = start_rx
        .recv_timeout(OW_WAIT)
        .unwrap_or_else(|error| panic!("the {what} start never answered: {error}"));
    match start {
        Ok(start) => assert!(
            start.queued_state_entry,
            "the {what} start queued no state_entry"
        ),
        Err(error) => {
            assert!(
                refused,
                "the {what} start was refused — {error} — and its recorded section ran"
            );
            assert!(
                killed.lock().unwrap_or_else(|e| e.into_inner()).is_some(),
                "the {what} start refused with {error} and the sink carried no kill beside it"
            );
        }
    }
}

/// The run state the section's session reads, as the pin spells it
/// (`RunState.name`), or `None` where the thread holds no session.
fn ow_runstate(thread: &ScriptThread) -> Option<String> {
    thread
        .session_state(Uuid::from_u128(OW_ITEM))
        .unwrap_or_else(|error| panic!("the section's session could not be read: {error}"))
        .map(|state| state.runstate.name().to_owned())
}

/// Whether the session has reached a state the pin's settle waits for: `Waiting`
/// after a script that ran to its end. A refusal is not a state here — the
/// session is closed off the thread before the kill is handed over, as
/// [`super::ossl_health_replay`]'s `oh_settled` records — so a stopped script
/// reads `None` and the drive's own `killed` cell is what says it stopped.
fn ow_settled(thread: &ScriptThread) -> bool {
    matches!(ow_runstate(thread).as_deref(), Some("Waiting"))
}

/// The says a run handed over.
fn ow_says(log: &OwSays) -> Vec<(i32, Vec<u8>)> {
    log.lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// The kill a run ended on.
fn ow_kill(killed: &OwKilled) -> Option<String> {
    killed
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// The `terminated=` field of one status record, taken to the end of the line
/// because it is the record's last field and carries the pin's refusal text and
/// the spaces in it (`SchedulerHarness.cs` 350 at Pin10, the same field Q532's
/// and Q519's replays read the same way).
fn ow_terminated(status: &str) -> &str {
    status
        .split_once("terminated=")
        .unwrap_or_else(|| panic!("the status record has no reason: {status}"))
        .1
}

/// The asset key a section's kill shout names, or `None` where the section
/// recorded no shout on [`DEBUG_CHANNEL`].
///
/// The pin's kill shout spells
/// `Script error: Script {asset} encountered a problem and was stopped: {message}`,
/// and `kill_shout` (`ferroan-scripting` `thread.rs` 2726-2734) spells the same
/// text off the session's asset. This set records no `asset` line, so the shout
/// is the only place the key is written down, and the rig hands the key it
/// decodes here to `region_start` so that the two shouts can be compared byte
/// for byte instead of one field apart.
fn ow_recorded_asset(says: &[(i32, Vec<u8>)]) -> Option<Uuid> {
    const PREFIX: &str = "Script error: Script ";
    const SUFFIX: &str = " encountered a problem and was stopped: ";
    let shout = says.iter().find(|(channel, _)| *channel == DEBUG_CHANNEL)?;
    let text = std::str::from_utf8(&shout.1).ok()?;
    let (_, rest) = text.split_once(PREFIX)?;
    let (asset, _) = rest.split_once(SUFFIX)?;
    Uuid::parse_str(asset).ok()
}

/// Compare a run's says with the recording's, line for line.
fn ow_compare(what: &str, got: &[(i32, Vec<u8>)], want: &[(i32, Vec<u8>)]) {
    let render = |lines: &[(i32, Vec<u8>)]| {
        lines
            .iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} section said {} lines, the pin recorded {}. Ferroan said [{}], the pin recorded [{}]",
        got.len(),
        want.len(),
        render(got),
        render(want)
    );
    for (index, (recorded, said)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            said.0, recorded.0,
            "the {what} says line {index} was on channel {}, the pin recorded {}",
            said.0, recorded.0
        );
        assert_eq!(
            &said.1,
            &recorded.1,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&said.1),
            String::from_utf8_lossy(&recorded.1)
        );
    }
}

/// The one script a section runs and everything the section records: its says,
/// its run state, the kill it ended on, and the two witnesses the module
/// answers after the run — the name and the stored strength, read from the
/// scene the way the set reads them from C# (`OsslWind.cs` 369-376). The
/// section's own lines build the scene, and its `script` line is checked
/// against the SHA-256 of the source the section ran.
struct OwRun {
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    kill: Option<String>,
    plugin: String,
    strength: Result<f32, String>,
}

fn ow_run_section(recording: &OwRecording, section_name: &str) -> OwRun {
    let section = recording.section(section_name);
    let source = ow_lsl(section_name);
    assert_eq!(
        section.scripts,
        vec![ow_script_hash(source)],
        "the {section_name} section is not the recording of its source"
    );
    let asset = ow_asset(section_name);
    let mut scene = ow_scene(section);
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    let says: OwSays = Arc::new(Mutex::new(Vec::new()));
    let killed: OwKilled = Arc::new(Mutex::new(None));
    // Whether the pin stopped this section's script, read off the section's own
    // `state` line and not named by the caller, so no section can be handed a
    // refusal it did not record.
    let refused = section.states.first().map(String::as_str) == Some("Killed");
    ow_run(
        &mut scene,
        &thread,
        source,
        asset,
        section_name,
        refused,
        &says,
        &killed,
    );
    OwRun {
        says: ow_says(&says),
        state: ow_runstate(&thread),
        kill: ow_kill(&killed),
        plugin: scene.wind.wind_active_model_plugin_name().to_owned(),
        strength: scene.wind.wind_param_get("SimpleRandomWind", "strength"),
    }
}

/// The run's says as text, for the sections whose lines carry meaning a hex
/// comparison does not spell.
fn ow_texts(run: &OwRun) -> Vec<String> {
    run.says
        .iter()
        .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
        .collect()
}

// ── The eleven sections ─────────────────────────────────────────────────────

/// The recording and its ties, on its own: the digest, the pin, the engine, the
/// eleven sections in order, every `script` line against the source it names,
/// the stances' presence, the witnesses' pairing and every `status` record
/// against its `state` line and its kill shout. [`ow_recording`] asserts all
/// of it; this test is the one that names it, so a failure reads as the
/// recording's and not as a section's.
#[test]
fn the_recording_is_the_pins_and_every_tie_in_it_holds() {
    let recording = ow_recording();
    assert_eq!(recording.pin, OW_PIN);
    assert_eq!(recording.engine, "InWorldz.Phlox");
    assert_eq!(recording.sections.len(), 11, "the set's eleven sections");
    for section in &recording.sections {
        assert_eq!(section.states.len(), 1);
        assert!(
            !section.says.is_empty(),
            "the {} section recorded no said line",
            section.name
        );
    }
    // The four kill sections and their five: the split the drives below run.
    let killed: Vec<&str> = recording
        .sections
        .iter()
        .filter(|section| section.states[0] == "Killed")
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        killed,
        ["estate-line", "master-off", "threat-none", "get-threat"],
        "the set's kill sections are not the four the gate stops"
    );
}

/// The `params` section: the default model's name, the one parameter through
/// its write and read, and every unresolved read the module answers — the
/// unknown parameter, the wrong case, the unknown model and the two empties —
/// with no `[OSSL]` line at all, the shipped stance: the constructor's default
/// `THREATLEVEL` control (`OsslGate.cs` 142) admits the `TlNone` name and the
/// two `TlVeryLow` calls at the shipped ceiling (210's admit).
#[test]
fn the_params_section_runs_the_default_model_and_its_one_parameter() {
    let recording = ow_recording();
    let section = recording.section("params");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(true),
        "the section's [Weather] stance"
    );
    assert_eq!(
        section.manager,
        Some(true),
        "the estate manager the door reads"
    );
    assert_eq!(section.god, Some(false), "the section is not the god's");
    assert!(
        section.ossl.is_empty(),
        "the params section runs the shipped stance"
    );
    let run = ow_run_section(&recording, "params");
    ow_compare("params", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the params script was stopped");
    assert_eq!(
        run.plugin,
        section.plugin_name.clone().expect("the witness"),
        "the module's name is not the witness"
    );
    assert_eq!(
        run.plugin, "SimpleRandomWind",
        "the discovery answered another model"
    );
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(
        run.strength,
        Ok(3.5),
        "the stored strength is not the one the script wrote"
    );
    // The thirteen says, each a line the sequence proves: the name; the
    // default read at 1; the write of 3.5 read back truncated at 3; the
    // unknown parameter's write a no-op and its read the zero the module's
    // `Unknown {0} parameter {1}` throw folds to; the wrong case the zero the
    // model's own `==` comparison answers; the unknown model — a name real
    // plugins do not carry, so the pin's discovery cannot answer a value at
    // it and nothing — both reads and writes the zero and the no-op; the two
    // empties the same; and the name and strength beside the last line.
    assert_eq!(
        ow_texts(&run),
        vec![
            "name SimpleRandomWind".to_owned(),
            "get strength 1".to_owned(),
            "get strength 3".to_owned(),
            "get strength 3".to_owned(),
            "get unknown-param 0".to_owned(),
            "get case 0".to_owned(),
            "get unknown-model 0".to_owned(),
            "get strength 3".to_owned(),
            "get empty-plugin 0".to_owned(),
            "get empty-param 0".to_owned(),
            "name SimpleRandomWind".to_owned(),
            "get strength 3".to_owned(),
            "params-done".to_owned(),
        ],
        "the thirteen reads are not the sequence above"
    );
}

/// The `weather-off` section: with `[Weather]` off the door is skipped and the
/// write lands for a caller holding no estate role — `7.5`, read back at 7.
#[test]
fn the_weather_off_section_skips_the_door() {
    let recording = ow_recording();
    let section = recording.section("weather-off");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(false),
        "the section's [Weather] stance"
    );
    assert_eq!(section.manager, Some(false), "the caller holds no role");
    assert_eq!(section.god, Some(false), "the caller is not a god");
    assert!(
        section.ossl.is_empty(),
        "the weather-off section runs the shipped stance"
    );
    let run = ow_run_section(&recording, "weather-off");
    ow_compare("weather-off", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the weather-off script was stopped");
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(
        run.strength,
        Ok(7.5),
        "the write did not land with the store off"
    );
    assert_eq!(
        ow_texts(&run),
        vec!["weather-off-set".to_owned(), "get strength 7".to_owned()],
        "the two lines are not the write's own"
    );
}

/// The `refused` section: with `[Weather]` on and no role, the door refuses
/// the write silently — the script goes on, the strength stays at the default
/// 1 and the read answers it.
#[test]
fn the_refused_section_leaves_the_default_unwritten() {
    let recording = ow_recording();
    let section = recording.section("refused");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(true),
        "the section's [Weather] stance"
    );
    assert_eq!(section.manager, Some(false), "the caller holds no role");
    assert_eq!(section.god, Some(false), "the caller is not a god");
    assert!(
        section.ossl.is_empty(),
        "the refused section runs the shipped stance"
    );
    let run = ow_run_section(&recording, "refused");
    ow_compare("refused", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(
        run.kill, None,
        "the door's refusal is silent, as the pin's is"
    );
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(1.0), "the refused write landed");
    assert_eq!(
        ow_texts(&run),
        vec!["set-refused".to_owned(), "get strength 1".to_owned()],
        "the two lines are not the refusal's own"
    );
}

/// The `god` section: the administrator rule admits the write the door reads,
/// `5.25` landing where the refused section's 9.0 did not.
#[test]
fn the_god_section_admits_through_the_administrator_rule() {
    let recording = ow_recording();
    let section = recording.section("god");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(true),
        "the section's [Weather] stance"
    );
    assert_eq!(
        section.manager,
        Some(false),
        "the section is not the manager's"
    );
    assert_eq!(section.god, Some(true), "the god the door reads");
    assert!(
        section.ossl.is_empty(),
        "the god section runs the shipped stance"
    );
    let run = ow_run_section(&recording, "god");
    ow_compare("god", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the god's write was stopped");
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(5.25), "the god's write did not land");
    assert_eq!(
        ow_texts(&run),
        vec!["god-set".to_owned(), "get strength 5".to_owned()],
        "the two lines are not the god's write's own"
    );
}

/// The `unsubscribed` section: the weather's door with neither permission
/// handler subscribed and the caller holding no estate role. Both facades the
/// pin's `MayChangeWind` reads answer true when their event has no subscriber
/// (`Scene.Permissions.cs` 878 and 894), so the 9.0 write lands where the
/// `refused` section's — the same value from handlers that answer false — did
/// not. The frame's state for a region with no permissions module is
/// [`PermissionMode::NoModule`], under which [`Scene::is_god`] answers true;
/// reading `permissions_is_god` there kept the folded rule and refused the
/// write the pin stored, which is `docs/found/Q534.md`'s FIX 2.
#[test]
fn the_unsubscribed_section_admits_through_the_handler_less_door() {
    let recording = ow_recording();
    let section = recording.section("unsubscribed");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(true),
        "the door is read only with the store on"
    );
    assert_eq!(
        section.handlers,
        Some(false),
        "the section subscribes neither handler"
    );
    assert_eq!(
        section.estate_list,
        Some(false),
        "the caller holds no estate role"
    );
    assert_eq!(section.manager, Some(false), "the caller holds no role");
    assert_eq!(section.god, Some(false), "the caller is not a god");
    assert!(
        section.ossl.is_empty(),
        "the section runs the shipped stance, whose default control admits"
    );
    let run = ow_run_section(&recording, "unsubscribed");
    ow_compare("unsubscribed", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the handler-less door stopped the script");
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(9.0), "the handler-less write did not land");
    assert_eq!(
        ow_texts(&run),
        vec![
            "unsubscribed-before".to_owned(),
            "unsubscribed-set".to_owned(),
            "get strength 9".to_owned(),
            "unsubscribed-done".to_owned(),
        ],
        "the four lines are not the handler-less write's own"
    );
}

/// The `estate-line` section: the role-token grant line the shipped ini
/// carries for the write, witnessed from both sides. The name call carries no
/// grant line at all, so the constructor's default control admits it at the
/// shipped ceiling (`OsslGate.cs` 142's `THREATLEVEL` read by 210's admit);
/// the boolean `Allow_osGetWindParam = true` admits the read — the script
/// says its strength — and `Allow_osSetWindParam = ESTATE_MANAGER,ESTATE_OWNER`
/// refuses the write, because the pin's estate owner is a random UUID matching
/// no caller and its managers list is empty, and the frame's estate rule is
/// the same two reads. The refusal is the gate's bare token text, and the
/// script stops with it.
#[test]
fn the_estate_line_section_is_refused_by_the_role_tokens() {
    let recording = ow_recording();
    let section = recording.section("estate-line");
    assert_eq!(
        section.ossl,
        vec![
            "Allow_osGetWindParam = true".to_owned(),
            "Allow_osSetWindParam = ESTATE_MANAGER,ESTATE_OWNER".to_owned(),
        ],
        "the section's gate is not the shipped role-token stance"
    );
    let run = ow_run_section(&recording, "estate-line");
    // The pin stopped the script, so Ferroan must have: the session is gone
    // from the thread and the kill carries the gate's text.
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    let refusal = run.kill.as_deref().unwrap_or_else(|| {
        panic!("the estate-line section did not stop the script, so there is no refusal to read")
    });
    // The shout and the status record are two lines of one refusal, and they
    // agree with each other before either is compared with Ferroan's.
    let tail = format!(": {}", ow_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says.last().expect("the shout").1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    // `OsslGate.cs` 240-241's token refusal: the role tokens the grant names
    // are unmet — 229-232's estate reads find no matching caller, the estate
    // owner a random UUID and the managers list empty on both sides — and the
    // grant carries no `CREATORUUID`, so the gate answers the bare denial and
    // `Check` prefixes it (127).
    assert_eq!(
        refusal, "OSSL Permission Error: osSetWindParam permission denied",
        "the refusal is not the pin's token text"
    );
    assert_eq!(
        ow_terminated(&section.statuses[0]),
        refusal,
        "the recording's status record does not carry the reason the script stopped on"
    );
    // The key the pin rezzed on, read back out of the pin's own shout and
    // held against the section's constant; `ow_run_section` hands the same key
    // to `region_start`, which is what lets `ow_compare` below put Ferroan's
    // shout beside the pin's byte for byte.
    assert_eq!(
        ow_recorded_asset(&section.says),
        Some(ow_asset("estate-line")),
        "the shout names an asset key this section does not rezz on"
    );
    ow_compare("estate-line", &run.says, &section.says);
    // The strength the section recorded is the default: the refused write
    // never reached the module.
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(1.0), "the refused write landed");
    // The three says before the shout are the script's own: the default
    // control admitted the name, the boolean line admitted the read, and the
    // write is where the script stopped, so `estate-line-never` was never
    // spoken.
    let texts = ow_texts(&run);
    assert_eq!(
        texts.len(),
        4,
        "the estate-line section said more than its three lines and the shout"
    );
    assert_eq!(
        &texts[..3],
        [
            "estate-line-before".to_owned(),
            "name SimpleRandomWind".to_owned(),
            "get strength 1".to_owned(),
        ],
        "the three lines are not the two admitted reads"
    );
    assert_eq!(texts[3], shout, "the last line is not the kill shout");
}

/// The `estate-manager` section: the shipped role-token grant with the caller
/// seated in the region's own estate settings — `docs/found/Q534.md`'s FIX 1,
/// beside `estate-line`'s outsider. The gate reads `ESTATE_MANAGER` through
/// `IsEstateManagerOrOwner` (`OsslGate.cs` 231-232, `EstateSettings.cs`
/// 376-379), the seat is the difference from the section above and not the
/// grant lines, so the write is admitted where that one was killed; the
/// estate command handler the section also subscribes answers the weather's
/// door. The rig seats the caller in the parcel map's managers list, the one
/// read both `WindEstateWorld` and [`Scene::may_change_wind`] take.
#[test]
fn the_estate_manager_section_admits_through_the_seated_manager() {
    let recording = ow_recording();
    let section = recording.section("estate-manager");
    assert_eq!(
        section.ossl,
        vec![
            "Allow_osGetWindParam = true".to_owned(),
            "Allow_osSetWindParam = ESTATE_MANAGER,ESTATE_OWNER".to_owned(),
        ],
        "the section's gate is the shipped role-token stance"
    );
    assert_eq!(
        section.estate_list,
        Some(true),
        "the caller is not seated, so the section proves nothing"
    );
    assert_eq!(section.manager, Some(true), "the door's estate command");
    assert_eq!(section.god, Some(false), "the section is not the god's");
    assert_eq!(section.wind, Some(true), "the section's [Wind] stance");
    assert_eq!(
        section.weather,
        Some(true),
        "the section's [Weather] stance"
    );
    let run = ow_run_section(&recording, "estate-manager");
    ow_compare("estate-manager", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(
        run.kill, None,
        "the seated manager's write was stopped by the gate"
    );
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(
        run.strength,
        Ok(3.5),
        "the seated manager's write did not land"
    );
    assert_eq!(
        ow_texts(&run),
        vec![
            "estate-manager-before".to_owned(),
            "name SimpleRandomWind".to_owned(),
            "get strength 1".to_owned(),
            "estate-manager-set".to_owned(),
            "get strength 3".to_owned(),
            "estate-manager-done".to_owned(),
        ],
        "the six lines are not the seated manager's own"
    );
    // The outsider is the pair's other half and carries the same two grant
    // lines, so the seat is the only fact that moved between the two runs.
    let outsider = recording.section("estate-line");
    assert_eq!(
        outsider.ossl, section.ossl,
        "the pair does not share its gate"
    );
    assert_eq!(
        outsider.estate_list,
        Some(false),
        "the outsider is seated, so the pair proves nothing"
    );
    assert_eq!(
        outsider.states[0], "Killed",
        "the outsider was not stopped by the role tokens"
    );
}

/// The `master-off` section: `AllowOSFunctions = false` refuses every `ossl`
/// call at the generated arm, before the handler and before the module — the
/// first call in the script is the name call, and the script stops with the
/// switch's text, upstream's "funtions" spelling kept as it is.
#[test]
fn the_master_off_section_is_stopped_by_the_switch() {
    let recording = ow_recording();
    let section = recording.section("master-off");
    assert_eq!(
        section.ossl,
        vec!["AllowOSFunctions = false".to_owned()],
        "the section's gate is not the switch-off stance"
    );
    let run = ow_run_section(&recording, "master-off");
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    let refusal = run.kill.as_deref().unwrap_or_else(|| {
        panic!("the master-off section did not stop the script, so there is no refusal to read")
    });
    let tail = format!(": {}", ow_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says.last().expect("the shout").1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    // `OsslGate.cs` 123-124's text through `Check`'s 127 prefix: the switch
    // runs before 125's `Test`, so the refusal names no function and no level.
    assert_eq!(
        refusal, "OSSL Permission Error: All unsafe OSSL funtions disabled",
        "the refusal is not the master switch's text, upstream's spelling and all"
    );
    assert_eq!(
        ow_terminated(&section.statuses[0]),
        refusal,
        "the recording's status record does not carry the switch's text"
    );
    assert_eq!(
        ow_recorded_asset(&section.says),
        Some(ow_asset("master-off")),
        "the shout names an asset key this section does not rezz on"
    );
    ow_compare("master-off", &run.says, &section.says);
    // The script's one line before the call, and nothing after it: the call
    // that was refused is the name call, and `master-off-never` follows it.
    let texts = ow_texts(&run);
    assert_eq!(
        texts.len(),
        2,
        "the master-off section said more than its one line and the shout"
    );
    assert_eq!(
        texts[0], "master-off-before",
        "the line before the refused call is not the script's own"
    );
    assert_eq!(texts[1], shout, "the last line is not the kill shout");
    // The module was never asked: the strength is the default.
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(1.0), "the refused call wrote the strength");
}

/// The `threat-none` section: `OSFunctionThreatLevel = None` admits the name
/// call — `TlNone` is the level every ceiling admits, and here the ceiling is
/// None itself (210's `<=`) — and refuses the write it makes, which asks for
/// `TlVeryLow`, with the ceiling text (211). The section witnesses both
/// halves: the name's say is recorded before the kill, and the write's refusal
/// carries the two spaces upstream's string has after "denied.". The read's
/// refusal at the same ceiling is the `get-threat` section's.
#[test]
fn the_threat_none_section_admits_none_and_refuses_verylow() {
    let recording = ow_recording();
    let section = recording.section("threat-none");
    assert_eq!(
        section.ossl,
        vec!["OSFunctionThreatLevel = None".to_owned()],
        "the section's gate is not the threat-none stance"
    );
    let run = ow_run_section(&recording, "threat-none");
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    let refusal = run.kill.as_deref().unwrap_or_else(|| {
        panic!("the threat-none section did not stop the script, so there is no refusal to read")
    });
    let tail = format!(": {}", ow_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says.last().expect("the shout").1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    // `OsslGate.cs` 211's ceiling text through `Check`'s 127 prefix: the
    // function the body asks for at VeryLow, the level the section set and the
    // level the function asks for, both as the enum names read.
    assert_eq!(
        refusal,
        "OSSL Permission Error: osSetWindParam permission denied.  \
         Allowed threat level is None but function threat level is VeryLow",
        "the refusal is not the pin's threat-level text"
    );
    assert_eq!(
        ow_terminated(&section.statuses[0]),
        refusal,
        "the recording's status record does not carry the reason the script stopped on"
    );
    assert_eq!(
        ow_recorded_asset(&section.says),
        Some(ow_asset("threat-none")),
        "the shout names an asset key this section does not rezz on"
    );
    ow_compare("threat-none", &run.says, &section.says);
    // The two says before the shout are the script's own: the line before the
    // calls and the name's own answer — the `TlNone` call the ceiling admits —
    // and `threat-none-never` follows the refused write, so it was never
    // spoken.
    let texts = ow_texts(&run);
    assert_eq!(
        texts.len(),
        3,
        "the threat-none section said more than its two lines and the shout"
    );
    assert_eq!(
        &texts[..2],
        [
            "threat-none-before".to_owned(),
            "name SimpleRandomWind".to_owned()
        ],
        "the two lines are not the admitted name call's own"
    );
    assert_eq!(texts[2], shout, "the last line is not the kill shout");
    // The strength the section recorded is the default: the refused write
    // never reached the module.
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(run.strength, Ok(1.0), "the refused write landed");
}

/// The `get-threat` section: the same `None` ceiling against the read — the
/// one kill of the set whose text names `osGetWindParam`, so the read's own
/// `TlVeryLow` level (13625) is recorded and not inferred from the write's.
/// The read is killed at the gate before the module sees the request, and the
/// strength stays at its default.
#[test]
fn the_get_threat_section_refuses_the_read_at_the_ceiling() {
    let recording = ow_recording();
    let section = recording.section("get-threat");
    assert_eq!(
        section.ossl,
        vec!["OSFunctionThreatLevel = None".to_owned()],
        "the section's gate is not the threat-none stance"
    );
    let run = ow_run_section(&recording, "get-threat");
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    let refusal = run.kill.as_deref().unwrap_or_else(|| {
        panic!("the get-threat section did not stop the script, so there is no refusal to read")
    });
    let tail = format!(": {}", ow_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says.last().expect("the shout").1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    // `OsslGate.cs` 211's ceiling text through `Check`'s 127 prefix, over the
    // read's own function name: the two spaces upstream's string has after
    // "denied." are recorded here too.
    assert_eq!(
        refusal,
        "OSSL Permission Error: osGetWindParam permission denied.  \
         Allowed threat level is None but function threat level is VeryLow",
        "the refusal is not the pin's threat-level text over the read's name"
    );
    assert_eq!(
        ow_terminated(&section.statuses[0]),
        refusal,
        "the recording's status record does not carry the reason the script stopped on"
    );
    assert_eq!(
        ow_recorded_asset(&section.says),
        Some(ow_asset("get-threat")),
        "the shout names an asset key this section does not rezz on"
    );
    ow_compare("get-threat", &run.says, &section.says);
    // The script's one line before the call, and nothing after it: the refused
    // call is the read, and `get-threat-never` follows it.
    let texts = ow_texts(&run);
    assert_eq!(
        texts.len(),
        2,
        "the get-threat section said more than its one line and the shout"
    );
    assert_eq!(
        texts[0], "get-threat-before",
        "the line before the refused call is not the script's own"
    );
    assert_eq!(texts[1], shout, "the last line is not the kill shout");
    // The module was never asked: the strength is the default.
    assert_eq!(run.strength, Ok(section.strength.expect("the witness")));
    assert_eq!(
        run.strength,
        Ok(1.0),
        "the refused read's section wrote the strength"
    );
}

/// The `no-wind-module` section: an ini with no `[Wind]` section, where the
/// pin's `RequestModuleInterface<IWindModule>()` answers null — the set
/// requires it (`OsslWind.cs` 296) — and all three of the bodies' null
/// arms answer in one script: the empty name, the zero read and the write that
/// never happens. The frame owns its wind module for the region's whole life,
/// and the disabled module's empty plugin map converges on the same three
/// answers: the empty name, the `Err` the handler folds to the zero and the
/// `Err` the swallowed result drops.
#[test]
fn the_no_wind_module_section_converges_on_the_pins_null_arms() {
    let recording = ow_recording();
    let section = recording.section("no-wind-module");
    assert_eq!(
        section.wind, None,
        "the section's ini carries no [Wind] section"
    );
    assert!(section.absent, "the recording's absence witness");
    assert!(
        section.plugin_name.is_none() && section.strength.is_none(),
        "the section recorded a module witness"
    );
    assert_eq!(
        section.weather,
        Some(true),
        "the section's [Weather] stance"
    );
    assert!(
        section.ossl.is_empty(),
        "the section runs the shipped stance"
    );
    let run = ow_run_section(&recording, "no-wind-module");
    ow_compare("no-wind-module", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the null arms are answers, not refusals");
    assert_eq!(run.plugin, "", "the disabled module answered a name");
    assert_eq!(
        run.strength,
        Err("Could not find plugin SimpleRandomWind".to_owned()),
        "the disabled module's read is not the plugin's absence"
    );
    assert_eq!(
        ow_texts(&run),
        vec![
            "name ".to_owned(),
            "get strength 0".to_owned(),
            "no-wind-module-done".to_owned(),
        ],
        "the three lines are not the three null arms' own"
    );
}
