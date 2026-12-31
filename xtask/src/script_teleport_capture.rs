// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The three server-initiated legs of `script-teleport` (Q482c).
//!
//! The C# side fires the legs from the capture patch's probe module
//! (`[ScriptTeleportProbe] Mode = home|away`), which mirrors the pin's LSL
//! bodies: `llTeleportAgentHome` (`LSLSystemAPI.cs` 4452-4473 at Pin10
//! `7dbaf74dd6`) for the home leg, the empty-landmark leg of `llTeleportAgent`
//! (4599-4611) for the within leg, and `llTeleportAgentGlobalCoords`
//! (4638-4652) for the cross-back leg. The Ferroan side's home leg comes from
//! the region console's `teleport home` command over the frame's internal
//! rule; the within and cross-back legs fire from the same C# neighbour probe
//! on both sides, so their packets are the C# reference for the Ferroan run
//! too.
//!
//! The fixture (`fixtures/script-teleport/`) keeps the whitelisted sim->viewer
//! datagrams of the run's legs with the owner agent and the session ids
//! replaced by this module family's aliases. The home capture's home leg
//! carries the LSL bodies' `DisableCancel` pre-start; the Ferroan internal
//! call does not send it until Q482b binds the bodies, and the compare
//! documents that difference.
//!
//! The GridUser home reads are not captured: they reach the grid Robust's
//! in-process GridUserService, not a region proxy. `fixtures/griduser/` and
//! the ferroan-region grid unit tests cover that side.

use std::{fs, path::Path};

use ferroan_capture::{Kind, Record, read_capture, write_capture};
use ferroan_protocol::msgs::{
    AgentMovementComplete, RegionHandshake, TeleportFailed, TeleportLocal, TeleportStart,
};
use ferroan_protocol::{Msg, PacketFlags, field_str, parse_packet};
use uuid::Uuid;

use super::{MAX_CAPTURE, bounded};
use crate::live::ESTATE_OWNER;

/// `TeleportFlags.DisableCancel`, the LSL bodies' pre-start.
const DISABLE_CANCEL: u32 = 1 << 11;
/// `TeleportFlags.SetLastToTarget | TeleportFlags.ViaHome`, what the pin's
/// `EntityTransferModule.TeleportHome` passes to its final `Teleport` call
/// (`EntityTransferModule.cs` 1753-1754 at Pin10, within 1679-1757).
const HOME_LEG_FLAGS: u32 = (1 << 1) | (1 << 5);
/// `TeleportFlags.ViaLocation`, the empty-landmark request's flag.
const VIA_LOCATION: u32 = 1 << 4;
/// The within leg's location id.
const LOCATION_ID: u32 = 2;

/// The seeded home the cross arrivals keep: the neighbour's leg-1 arrival
/// and the Q18a landing. The default neighbour terrain peaks at 25 m, below
/// the 30 m request, so the pin's ground clamp never moves the leg target.
const HOME_LANDING: [f32; 3] = [128.0, 128.0, 30.0];
/// The neighbour's default island ground under the seeded home, derived from
/// the C# terrain row rather than transcribed from prose:
/// `fixtures/walk/terrain.bin` is the `terrain` row the pin stored for a
/// fresh 256 m region — the default `pinhead-island` `Scene.MakeInitialTerrain`
/// builds for a harness store with no terrain row (`Scene.cs` 2386-2395,
/// `TerrainChannel.cs` 553-574), and the script-teleport neighbour runs that
/// same generation: its register row sets no `neighbour_terrain`, so nothing
/// seeds a floor over it. The stored cell under the seeded home (128, 128)
/// is the floor the measured loaded-host rest (27.1) sits 2.1 m above with
/// the child's capsule, and [docs/found/Q457.md](../../docs/found/Q457.md)
/// records the generator's 25 at that cell.
fn neighbour_ground() -> Result<f32, String> {
    let path = crate::repo_root().join("fixtures/walk/terrain.bin");
    let blob = bounded(&path, MAX_CAPTURE)?;
    let map = ferroan_scene::Heightmap::from_blob(23, &blob, 256, 256)
        .map_err(|error| format!("the C# terrain row {}: {error}", path.display()))?;
    // The stored row's index is `y * width + x` (`Heightmap`'s own rule).
    Ok(map.cells()[128 * 256 + 128])
}
/// The slack under that ground the leg-1 arrival allows for sample jitter.
const GROUND_SLACK: f32 = 0.1;
/// The login spawn's landing: the committed home store's ground snap at
/// (128, 128), measured off the capture as the f32 `0x41CFAE15`
/// (25.960000991821289), the same value `grid_capture`'s login-set-position
/// check keeps as 25.960001. One ULP above the decimal 25.96 — whose literal
/// rounds to the lower neighbour — so the comparison carries the measured
/// bits and `{:.1}` prints the value as 26.0. The cross arrivals keep their
/// requested positions, so only the spawn carries this value.
const SPAWN: [f32; 3] = [128.0, 128.0, 25.960001];
/// The Ferroan run's spawn arrival on the characters: the centre of the Jolt
/// character's capsule, which is what a Ferroan region answers for the shipped
/// default and for `--physics jolt`, and for a reason the run's own flag does
/// not show on the shipped one. That selection writes no `physics` key, so the
/// region inherits `physics = ubODE` from the pin's shipped ini master
/// (`RegionServerDefaults.ini` 313) and Q924 put that name among the engines
/// whose `AddAvatar` builds a character body. Ferroan has no ubODE and runs the
/// Jolt characters in its place (D110), so the spawn is the centre
/// [fixtures/arrival-centre/](../../fixtures/arrival-centre/README.md) commits
/// and not the stand-in's seat.
///
/// [`FERROAN_SPAWN_STAND_IN`] is the other arm and [`expected_ferroan_spawn`]
/// the choice between them, which is the same decision `expected_pose_owner`
/// makes for the same three selections. The Q82 gap this constant used to carry
/// — `movement_z` (crates/ferroan-scene/src/height.rs) lifting with the
/// no-appearance half height 25 + 0.01 + 0.8 where the pin's `MakeRootAgent`
/// (`ScenePresence.cs` 1544-1546) uses `0.5 * Appearance.AvatarHeight`, so
/// 25 + 0.01 + 0.95 — is the gap a *stand-in* Ferroan region answers, and it is
/// why a `--physics basicphysics` leg, which writes that key and so keeps the
/// stand-in, is not answered by the value above. A shipped Ferroan region no
/// longer answers it.
// The seventeen digits are the text the arrival-centre fixture and the Q924
// note carry for this centre, and `clippy::excessive_precision` asks for the
// shortest round-trip spelling, `26.06`. Both name the same `f32`, and the
// constant keeps the fixture's spelling because that is the text a reader
// meets beside it and in the report line this module writes.
#[allow(clippy::excessive_precision)]
const FERROAN_SPAWN: [f32; 3] = [128.0, 128.0, 26.059999465942383];
/// The spawn arrival D38's walking stand-in answers: the seat `FERROAN_SPAWN`
/// carried before Q924 moved the characters arm, 25 + 0.01 + 0.8, the
/// no-appearance half height.
const FERROAN_SPAWN_STAND_IN: [f32; 3] = [128.0, 128.0, 25.81];

/// Which of the two spawn arrivals a Ferroan home answers, by the run's
/// selection.
///
/// The pose owner follows the selection and so does the arrival height:
/// `expected_pose_owner` maps the same three names to the same two owners, and
/// `Physics::ferroan_startup_lines` is what decides which of them the region
/// resolves to. A `match` and not a predicate, for the reason `expected_pose_owner`
/// is one: a fourth arm reddens here rather than resolving by falling into an
/// arm written for three.
fn expected_ferroan_spawn(physics: crate::live_args::Physics) -> [f32; 3] {
    match physics {
        crate::live_args::Physics::Basic => FERROAN_SPAWN_STAND_IN,
        crate::live_args::Physics::Jolt | crate::live_args::Physics::Shipped => FERROAN_SPAWN,
    }
}

const LEG_TARGET: [f32; 3] = [40.0, 200.0, 30.0];
const LOOK: [f32; 3] = [1.0, 0.0, 0.0];

fn read(path: &Path) -> Result<Vec<Record>, String> {
    read_capture(&bounded(path, MAX_CAPTURE)?).map_err(|error| error.to_string())
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(path, data).map_err(|error| format!("{}: {error}", path.display()))
}

fn agent_alias() -> Result<Uuid, String> {
    Uuid::parse_str(super::AGENT).map_err(|_| "the agent alias is not a uuid".to_string())
}

fn session_alias() -> Result<Uuid, String> {
    Uuid::parse_str(super::SESSION).map_err(|_| "the session alias is not a uuid".to_string())
}

/// What the records must carry: the agent they name (the harness owner in a
/// live run, the alias in the committed fixture), the session the arrivals
/// carry (a real one live, the alias in the fixture), whether the home region
/// is the C# build, and which arrival height that home answers. The neighbour
/// is the C# build on both sides, so its legs and its arrivals' channel are the
/// pinned C# ones everywhere, and so is its spawn.
struct Expect {
    agent: Uuid,
    session: Option<Uuid>,
    csharp_home: bool,
    /// The home spawn arrival, used only when `csharp_home` is false. Both
    /// constructors default it to the characters' centre, which is the arm a
    /// Ferroan home answers unless the run wrote a key: [`compare`] overrides
    /// it from [`expected_ferroan_spawn`] on the run's own selection.
    ferroan_spawn: [f32; 3],
}

impl Expect {
    fn live(agent: Uuid, csharp_home: bool) -> Self {
        Self {
            agent,
            session: None,
            csharp_home,
            ferroan_spawn: FERROAN_SPAWN,
        }
    }

    fn fixture(agent: Uuid, session: Uuid) -> Self {
        Self {
            agent,
            session: Some(session),
            csharp_home: true,
            ferroan_spawn: FERROAN_SPAWN,
        }
    }
}

#[derive(Debug)]
struct Start {
    index: usize,
    flags: u32,
}

#[derive(Debug)]
struct Local {
    index: usize,
    location_id: u32,
    position: [f32; 3],
    look_at: [f32; 3],
    flags: u32,
}

#[derive(Debug)]
struct Arrival {
    index: usize,
    position: [f32; 3],
    channel: Vec<u8>,
}

#[derive(Debug)]
struct Hits {
    starts: Vec<Start>,
    locals: Vec<Local>,
    arrivals: Vec<Arrival>,
    handshakes: Vec<usize>,
}

/// Collects the whitelisted outgoing messages. A `TeleportFailed`, another
/// agent's packet or a missing session fails here: the legs must have run
/// clean for exactly the harness owner.
fn scan(records: &[Record], expect: &Expect, label: &str) -> Result<Hits, String> {
    let mut hits = Hits {
        starts: Vec::new(),
        locals: Vec::new(),
        arrivals: Vec::new(),
        handshakes: Vec::new(),
    };
    for (index, record) in records.iter().enumerate() {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let packet =
            parse_packet(&record.bytes).map_err(|_| format!("{label} has an invalid datagram"))?;
        // The circuit redelivers a datagram the viewer has not acked yet;
        // the redelivery carries the same bytes, so the leg's shape counts
        // each packet once and the RESENT copy never joins a collection.
        if packet.flags & PacketFlags::RESENT != 0 {
            continue;
        }
        match packet.id {
            TeleportStart::ID => {
                let start = packet
                    .decode::<TeleportStart>()
                    .map_err(|_| format!("{label} TeleportStart did not decode"))?;
                hits.starts.push(Start {
                    index,
                    flags: start.info.teleport_flags,
                });
            }
            TeleportLocal::ID => {
                let local = packet
                    .decode::<TeleportLocal>()
                    .map_err(|_| format!("{label} TeleportLocal did not decode"))?;
                if local.info.agent_id != expect.agent {
                    return Err(format!("{label} TeleportLocal names another agent"));
                }
                hits.locals.push(Local {
                    index,
                    location_id: local.info.location_id,
                    position: local.info.position.to_array(),
                    look_at: local.info.look_at.to_array(),
                    flags: local.info.teleport_flags,
                });
            }
            TeleportFailed::ID => {
                let failed = packet
                    .decode::<TeleportFailed>()
                    .map_err(|_| format!("{label} TeleportFailed did not decode"))?;
                return Err(format!(
                    "{label} carries a teleport failure: {}",
                    field_str(&failed.info.reason)
                ));
            }
            RegionHandshake::ID => hits.handshakes.push(index),
            AgentMovementComplete::ID => {
                let arrival = packet
                    .decode::<AgentMovementComplete>()
                    .map_err(|_| format!("{label} AgentMovementComplete did not decode"))?;
                if arrival.agent_data.agent_id != expect.agent {
                    return Err(format!("{label} AgentMovementComplete names another agent"));
                }
                match expect.session {
                    Some(alias) if arrival.agent_data.session_id != alias => {
                        return Err(format!("{label} arrival carries another session"));
                    }
                    None if arrival.agent_data.session_id.is_nil() => {
                        return Err(format!("{label} arrival carries no session"));
                    }
                    _ => {}
                }
                hits.arrivals.push(Arrival {
                    index,
                    position: arrival.data.position.to_array(),
                    channel: arrival.sim_data.channel_version,
                });
            }
            _ => {}
        }
    }
    Ok(hits)
}

/// The arrivals name their build: the pinned C# channel on the C# side, the
/// Ferroan server identity on the Ferroan home.
fn check_channel(channel: &[u8], pinned: bool, label: &str) -> Result<(), String> {
    if pinned {
        crate::arrival_fixtures::pinned_channel(
            channel,
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
        )
        .map_err(|error| format!("{label}: {error}"))?;
        Ok(())
    } else if String::from_utf8_lossy(channel).starts_with("Ferroan ") {
        Ok(())
    } else {
        Err(format!(
            "{label} does not name the Ferroan build: {:?}",
            String::from_utf8_lossy(channel)
        ))
    }
}

fn fmt_position(position: [f32; 3]) -> String {
    format!("({:.1},{:.1},{:.1})", position[0], position[1], position[2])
}

/// The three legs, asserted on the raw captures of a run or on the committed
/// fixture. Returns the one-line summary the report carries.
fn assert_legs(
    home_records: &[Record],
    neighbour_records: &[Record],
    expect: &Expect,
) -> Result<String, String> {
    let home = scan(home_records, expect, "home capture")?;
    let neighbour = scan(neighbour_records, expect, "neighbour capture")?;

    // The home capture: the spawn arrival, the home leg's starts, the
    // cross-back arrival and its circuit handshake.
    let spawn = home
        .arrivals
        .first()
        .ok_or("home capture has no AgentMovementComplete")?;
    let spawn_expected = if expect.csharp_home {
        SPAWN
    } else {
        expect.ferroan_spawn
    };
    if spawn.position != spawn_expected {
        return Err(format!(
            "the home spawn arrival is at {}, expected {spawn_expected:?}",
            fmt_position(spawn.position)
        ));
    }
    check_channel(&spawn.channel, expect.csharp_home, "the home spawn arrival")?;
    let first_start = home
        .starts
        .first()
        .ok_or("home capture has no TeleportStart for the home leg")?;
    if first_start.index <= spawn.index {
        return Err("the home leg started before the spawn arrival".to_string());
    }
    let leg = if expect.csharp_home {
        if home.starts.len() != 2
            || home.starts[0].flags != DISABLE_CANCEL
            || home.starts[1].flags != HOME_LEG_FLAGS
        {
            return Err(format!(
                "the C# home leg carries {} TeleportStart(s) {}, expected the DisableCancel pre-start then flags {HOME_LEG_FLAGS}",
                home.starts.len(),
                home.starts
                    .iter()
                    .map(|start| start.flags.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        format!("{DISABLE_CANCEL} then {HOME_LEG_FLAGS}")
    } else if home.starts.len() != 1 || home.starts[0].flags != HOME_LEG_FLAGS {
        return Err(format!(
            "the Ferroan home leg carries {} TeleportStart(s), expected exactly one with flags {HOME_LEG_FLAGS} and no pre-start",
            home.starts.len()
        ));
    } else {
        format!("{HOME_LEG_FLAGS} with no pre-start")
    };
    let last_start = home.starts[home.starts.len() - 1].index;
    let back = home
        .arrivals
        .iter()
        .find(|arrival| arrival.index > last_start && arrival.position == LEG_TARGET)
        .ok_or("home capture has no cross-back arrival at (40.0,200.0,30.0)")?;
    check_channel(
        &back.channel,
        expect.csharp_home,
        "the home cross-back arrival",
    )?;
    if !home.handshakes.iter().any(|&index| index > last_start) {
        return Err("home capture has no RegionHandshake for the cross-back circuit".to_string());
    }
    if !home.locals.is_empty() {
        return Err("home capture carries a within-region TeleportLocal".to_string());
    }

    // The neighbour capture: the home leg's arrival at the seeded home, the
    // within leg's pair, and the cross leg's pre-start plus request. The
    // probe fires the within and cross legs on both sides, so these hold for
    // the fixture and the Ferroan run alike.
    let away = neighbour
        .arrivals
        .first()
        .ok_or("neighbour capture has no AgentMovementComplete")?;
    // The C# region samples `AbsolutePosition` after `MakeRootAgent` added
    // the physics actor, so the arriving child falls under ubODE's gravity
    // for the wall time of the two synchronous Robust calls in between —
    // the window `CSHARP_LANDING_FALL` documents for Q18a. Measured: 30 on
    // the fast sample (the fixture and the first Ferroan run), 27.1 on the
    // loaded host (about 0.77 s of fall to the capsule's rest on the 25 m
    // island ground). Z never rises: 2.9 m of air under the capsule rules
    // out ground contact. The row deliberately does not seed the
    // neighbour's landing floor the way Q18a's does: that floor (28.9) is
    // tuned for the 1.9 m viewer avatar's capsule half height (1.05), while
    // the child's capsule rests at ground + 2.1 — measured 27.1 on the
    // unseeded island and 31.0 when the seeded floor pushed it up — so the
    // seed would move the arrival above the landing.
    let ground = neighbour_ground()?;
    if away.position[0] != HOME_LANDING[0]
        || away.position[1] != HOME_LANDING[1]
        || away.position[2] > HOME_LANDING[2]
        || away.position[2] < ground - GROUND_SLACK
    {
        return Err(format!(
            "the home leg landed in the neighbour at {}, expected {} in X and Y, never above the landing and never below the {} m island ground",
            fmt_position(away.position),
            fmt_position(HOME_LANDING),
            ground
        ));
    }
    check_channel(&away.channel, true, "the neighbour arrival")?;
    let within_start = neighbour
        .starts
        .iter()
        .find(|start| start.index > away.index)
        .ok_or("neighbour capture has no TeleportStart for the within leg")?;
    if within_start.flags != VIA_LOCATION {
        return Err(format!(
            "the within leg's TeleportStart carries flags {}, expected {VIA_LOCATION}",
            within_start.flags
        ));
    }
    let local = neighbour
        .locals
        .iter()
        .find(|local| local.index > within_start.index)
        .ok_or("neighbour capture has no TeleportLocal for the within leg")?;
    if local.location_id != LOCATION_ID
        || local.position != LEG_TARGET
        || local.look_at != LOOK
        || local.flags != VIA_LOCATION
    {
        return Err(format!(
            "the within leg landed at {} look {} location {} flags {}, expected (40.0,200.0,30.0) look (1.0,0.0,0.0) location {LOCATION_ID} flags {VIA_LOCATION}",
            fmt_position(local.position),
            fmt_position(local.look_at),
            local.location_id,
            local.flags
        ));
    }
    if neighbour.locals.len() != 1 {
        return Err(
            "neighbour capture carries more than one within-region TeleportLocal".to_string(),
        );
    }
    let cross: Vec<&Start> = neighbour
        .starts
        .iter()
        .filter(|start| start.index > local.index)
        .collect();
    if cross.len() != 2 || cross[0].flags != DISABLE_CANCEL || cross[1].flags != VIA_LOCATION {
        return Err(format!(
            "the cross leg carries {} TeleportStart(s) {}, expected the DisableCancel pre-start then flags {VIA_LOCATION}",
            cross.len(),
            cross
                .iter()
                .map(|start| start.flags.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if neighbour.handshakes.is_empty() {
        return Err("neighbour capture has no RegionHandshake for the arrival circuit".to_string());
    }

    let spawn_note = if expect.csharp_home {
        "spawn arrival (128.0,128.0,25.960001)".to_string()
    } else {
        // Written from the constant this leg asserted on and not by hand: a
        // report line naming a number the leg did not answer is the same defect
        // as a constant answering the wrong regime. Widened and printed as f64
        // so the digits are the ones the constants, the fixtures and the docs
        // carry; an f32's own Debug form is the shortest round-trip and would
        // round 26.059999465942383 to 26.06, and `fmt_position` rounds to a
        // tenth and is for a measured arrival.
        let [x, y, z] = expect.ferroan_spawn;
        let lift = if expect.ferroan_spawn == FERROAN_SPAWN_STAND_IN {
            "D38's stand-in seat, the no-appearance half height"
        } else {
            "Ferroan's login lift, the Jolt character's centre"
        };
        format!(
            "spawn arrival ({},{},{}), {lift}",
            f64::from(x),
            f64::from(y),
            f64::from(z)
        )
    };
    Ok(format!(
        "{spawn_note}; home leg TeleportStart {leg}; within pair flags {VIA_LOCATION} location {LOCATION_ID} at (40.0,200.0,30.0) look (1.0,0.0,0.0); cross leg {DISABLE_CANCEL} then {VIA_LOCATION} on the C# neighbour; cross-back arrival (40.0,200.0,30.0)"
    ))
}

/// The fixture files: the whitelisted outgoing datagrams with the owner agent
/// and the session ids replaced by the aliases. Every re-encoded packet goes
/// through the strict re-encode, so a byte the pin's encoder would not write
/// fails here.
fn redact(
    records: &[Record],
    owner: Uuid,
    agent: Uuid,
    session: Uuid,
) -> Result<Vec<Record>, String> {
    let mut selected = Vec::new();
    for record in records {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let packet = parse_packet(&record.bytes)
            .map_err(|_| "an outgoing datagram in the teleport capture is invalid".to_string())?;
        let bytes = match packet.id {
            // These carry no agent or session: the region's own info and the
            // flags word.
            TeleportStart::ID | RegionHandshake::ID => record.bytes.clone(),
            TeleportLocal::ID => {
                let mut local =
                    super::object_cross::decode_original::<TeleportLocal>(&packet, &record.bytes)?;
                if local.info.agent_id != owner {
                    return Err("the within leg names another agent".to_string());
                }
                local.info.agent_id = agent;
                super::object_cross::project(&packet, &local)
            }
            AgentMovementComplete::ID => {
                let mut arrival = super::object_cross::decode_original::<AgentMovementComplete>(
                    &packet,
                    &record.bytes,
                )?;
                if arrival.agent_data.agent_id != owner {
                    return Err("an arrival names another agent".to_string());
                }
                if arrival.agent_data.session_id.is_nil() {
                    return Err("an arrival carries no session".to_string());
                }
                arrival.agent_data.agent_id = agent;
                arrival.agent_data.session_id = session;
                super::object_cross::project(&packet, &arrival)
            }
            TeleportFailed::ID => {
                let mut failed =
                    super::object_cross::decode_original::<TeleportFailed>(&packet, &record.bytes)?;
                if failed.info.agent_id != owner {
                    return Err("the failure names another agent".to_string());
                }
                failed.info.agent_id = agent;
                super::object_cross::project(&packet, &failed)
            }
            _ => continue,
        };
        selected.push(Record {
            kind: record.kind,
            time_ms: record.time_ms,
            bytes,
        });
    }
    if selected.is_empty() {
        return Err("the teleport capture carries none of the five messages".to_string());
    }
    Ok(selected)
}

/// Every fixture datagram re-encodes byte for byte through the pin's
/// messages: the committed files are what the C# encoder wrote.
fn verify(label: &str, records: &[Record]) -> Result<(), String> {
    for record in records {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let packet =
            parse_packet(&record.bytes).map_err(|_| format!("{label} has an invalid datagram"))?;
        match packet.id {
            TeleportStart::ID => {
                let _ =
                    super::object_cross::decode_original::<TeleportStart>(&packet, &record.bytes)?;
            }
            RegionHandshake::ID => {
                let _ = super::object_cross::decode_original::<RegionHandshake>(
                    &packet,
                    &record.bytes,
                )?;
            }
            TeleportLocal::ID => {
                let _ =
                    super::object_cross::decode_original::<TeleportLocal>(&packet, &record.bytes)?;
            }
            AgentMovementComplete::ID => {
                let _ = super::object_cross::decode_original::<AgentMovementComplete>(
                    &packet,
                    &record.bytes,
                )?;
            }
            TeleportFailed::ID => {
                let _ =
                    super::object_cross::decode_original::<TeleportFailed>(&packet, &record.bytes)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Reads the fixture files back and re-runs every check on them: the strict
/// re-encode and the leg assertions with the alias identities.
fn replay(dir: &Path) -> Result<String, String> {
    let home = read(&dir.join("home.cap"))?;
    let neighbour = read(&dir.join("neighbour.cap"))?;
    verify("home fixture", &home)?;
    verify("neighbour fixture", &neighbour)?;
    assert_legs(
        &home,
        &neighbour,
        &Expect::fixture(agent_alias()?, session_alias()?),
    )
}

/// `cargo xtask live run script-teleport grid --physics basicphysics` and
/// `cargo xtask live script-teleport-fixtures <run-dir>`: the C# side's run.
/// The raw captures assert first, then the redacted fixture is written beside
/// them and replayed.
pub(in crate::grid) fn extract(run: &Path) -> Result<String, String> {
    let home = read(&run.join("capture-udp.cap"))?;
    let neighbour = read(&run.join("capture-udp-neighbour.cap"))?;
    let owner: Uuid = ESTATE_OWNER
        .parse()
        .map_err(|_| "the harness owner is not a uuid".to_string())?;
    assert_legs(&home, &neighbour, &Expect::live(owner, true))?;
    let agent = agent_alias()?;
    let session = session_alias()?;
    let dir = run.join("script-teleport");
    fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    write(
        &dir.join("home.cap"),
        &write_capture(&redact(&home, owner, agent, session)?)
            .map_err(|error| error.to_string())?,
    )?;
    write(
        &dir.join("neighbour.cap"),
        &write_capture(&redact(&neighbour, owner, agent, session)?)
            .map_err(|error| error.to_string())?,
    )?;
    let summary = replay(&dir)?;
    Ok(format!(
        "script teleport: {summary}; the fixture in {} replays",
        dir.display()
    ))
}

/// `cargo xtask live run script-teleport grid --region ferroan`: the
/// Ferroan side's run. The home leg comes from the region console over the
/// frame's internal rule; the within and cross legs fire from the same C#
/// neighbour probe the fixture was captured with.
///
/// `physics` is the run's own selection and not the region's regime, because
/// only the harness knows which `[Startup]` key it wrote: the shipped selection
/// writes none, so the region inherits the pin's shipped ini master and answers
/// the characters, while `--physics basicphysics` writes that key and keeps
/// D38's stand-in. [`expected_ferroan_spawn`] makes the same split the pose
/// owner makes, and a mismatch between the two is the failure this leg reports.
pub(in crate::grid) fn compare(
    run: &Path,
    physics: crate::live_args::Physics,
) -> Result<String, String> {
    let home = read(&run.join("capture-udp.cap"))?;
    let neighbour = read(&run.join("capture-udp-neighbour.cap"))?;
    let owner: Uuid = ESTATE_OWNER
        .parse()
        .map_err(|_| "the harness owner is not a uuid".to_string())?;
    let summary = assert_legs(
        &home,
        &neighbour,
        &Expect {
            ferroan_spawn: expected_ferroan_spawn(physics),
            ..Expect::live(owner, false)
        },
    )?;
    Ok(format!(
        "script teleport bytes: {summary}; the Ferroan home leg carries no DisableCancel pre-start until Q482b binds the LSL bodies, and the GridUser home reads are not captured (they bypass the region proxies)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::{Writer, packet::build_raw};
    use sha2::{Digest, Sha256};

    /// A synthetic datagram: the message encoded and packed the way the
    /// region's writer packs it.
    fn datagram<M: Msg>(msg: &M) -> Record {
        let mut body = Writer::new();
        M::ID.encode(&mut body.buf);
        msg.encode_body(&mut body);
        let mut bytes = Vec::new();
        build_raw(&body.buf, false, 0, true, false, &[], &mut bytes);
        Record {
            kind: Kind::UdpOut,
            time_ms: 0,
            bytes,
        }
    }

    /// The pin's channel form, as `VersionInfo.GetVersionString` writes it:
    /// version, `+`, the revision's first ten characters, platform.
    fn csharp_channel() -> Vec<u8> {
        let mut channel = format!(
            "OpenSim-NGC Tranquillity Release 0.0.0+{} (X64/Unix/DotNet)",
            &ferroan_http::REFERENCE_TRANQUILLITY_REVISION[..10]
        )
        .into_bytes();
        channel.push(0);
        channel
    }

    fn ferroan_channel() -> Vec<u8> {
        let mut channel = b"Ferroan 0.0.0".to_vec();
        channel.push(0);
        channel
    }

    fn arrival(agent: Uuid, session: Uuid, position: [f32; 3], channel: Vec<u8>) -> Record {
        let mut msg = AgentMovementComplete::default();
        msg.agent_data.agent_id = agent;
        msg.agent_data.session_id = session;
        msg.data.position = position.into();
        msg.data.look_at = LOOK.into();
        msg.data.region_handle = 0;
        msg.data.timestamp = 0;
        msg.sim_data.channel_version = channel;
        datagram(&msg)
    }

    fn start(flags: u32) -> Record {
        let mut msg = TeleportStart::default();
        msg.info.teleport_flags = flags;
        datagram(&msg)
    }

    fn local(agent: Uuid) -> Record {
        let mut msg = TeleportLocal::default();
        msg.info.agent_id = agent;
        msg.info.location_id = LOCATION_ID;
        msg.info.position = LEG_TARGET.into();
        msg.info.look_at = LOOK.into();
        msg.info.teleport_flags = VIA_LOCATION;
        datagram(&msg)
    }

    fn handshake() -> Record {
        datagram(&RegionHandshake::default())
    }

    /// A synthetic C# run: the spawn arrival, the pre-start plus home leg,
    /// the neighbour's arrival, the within pair and the cross pair, and the
    /// cross-back arrival.
    fn csharp_run(owner: Uuid, session: Uuid) -> (Vec<Record>, Vec<Record>) {
        let home = vec![
            handshake(),
            arrival(owner, session, SPAWN, csharp_channel()),
            start(DISABLE_CANCEL),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, session, LEG_TARGET, csharp_channel()),
        ];
        let neighbour = vec![
            handshake(),
            arrival(owner, session, HOME_LANDING, csharp_channel()),
            start(VIA_LOCATION),
            local(owner),
            start(DISABLE_CANCEL),
            start(VIA_LOCATION),
        ];
        (home, neighbour)
    }

    #[test]
    fn a_synthetic_csharp_run_passes_the_leg_assertions() {
        let owner = Uuid::from_u128(7);
        let (home, neighbour) = csharp_run(owner, Uuid::from_u128(8));
        let summary = assert_legs(&home, &neighbour, &Expect::live(owner, true)).unwrap();
        assert!(summary.contains("within pair"), "{summary}");
    }

    #[test]
    fn the_home_leg_branches_reject_each_other_s_shapes() {
        let owner = Uuid::from_u128(7);
        let session = Uuid::from_u128(8);
        let (_, neighbour) = csharp_run(owner, session);
        // The C# run without its pre-start fails the C# assertion.
        let no_prestart = vec![
            handshake(),
            arrival(owner, session, SPAWN, csharp_channel()),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, session, LEG_TARGET, csharp_channel()),
        ];
        let error = assert_legs(&no_prestart, &neighbour, &Expect::live(owner, true)).unwrap_err();
        assert!(error.contains("DisableCancel"), "{error}");
        // The pre-start on the Ferroan home fails the Ferroan assertion.
        let prestart = vec![
            handshake(),
            arrival(owner, session, FERROAN_SPAWN, ferroan_channel()),
            start(DISABLE_CANCEL),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, Uuid::from_u128(9), LEG_TARGET, ferroan_channel()),
        ];
        let error = assert_legs(&prestart, &neighbour, &Expect::live(owner, false)).unwrap_err();
        assert!(error.contains("no pre-start"), "{error}");
        // The Ferroan shape passes the Ferroan assertion, and its summary
        // carries the run's own spawn lift.
        let ferroan_home = vec![
            handshake(),
            arrival(owner, session, FERROAN_SPAWN, ferroan_channel()),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, Uuid::from_u128(9), LEG_TARGET, ferroan_channel()),
        ];
        let summary = assert_legs(&ferroan_home, &neighbour, &Expect::live(owner, false)).unwrap();
        assert!(summary.contains("26.059999465942383"), "{summary}");
        // The C# spawn's lift on the Ferroan home fails that assertion.
        let csharp_lift = vec![
            handshake(),
            arrival(owner, session, SPAWN, ferroan_channel()),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, Uuid::from_u128(9), LEG_TARGET, ferroan_channel()),
        ];
        let error = assert_legs(&csharp_lift, &neighbour, &Expect::live(owner, false)).unwrap_err();
        assert!(error.contains("spawn arrival"), "{error}");
    }

    /// Q924: the Ferroan home's arrival height follows the run's selection the
    /// way its pose owner does. `--physics basicphysics` writes the key, keeps
    /// D38's stand-in and answers the seat; the shipped default writes none,
    /// inherits the pin's shipped master `physics = ubODE`, and answers the
    /// character's centre.
    #[test]
    fn the_ferroan_spawn_follows_the_selection() {
        use crate::live_args::Physics;
        assert_eq!(
            expected_ferroan_spawn(Physics::Basic),
            FERROAN_SPAWN_STAND_IN
        );
        assert_eq!(expected_ferroan_spawn(Physics::Jolt), FERROAN_SPAWN);
        assert_eq!(expected_ferroan_spawn(Physics::Shipped), FERROAN_SPAWN);
        assert_ne!(FERROAN_SPAWN, FERROAN_SPAWN_STAND_IN);

        let owner = Uuid::from_u128(7);
        let (_, neighbour) = csharp_run(owner, Uuid::from_u128(8));
        let stand_in_home = vec![
            handshake(),
            arrival(
                owner,
                Uuid::from_u128(8),
                FERROAN_SPAWN_STAND_IN,
                ferroan_channel(),
            ),
            start(HOME_LEG_FLAGS),
            handshake(),
            arrival(owner, Uuid::from_u128(9), LEG_TARGET, ferroan_channel()),
        ];
        let summary = assert_legs(
            &stand_in_home,
            &neighbour,
            &Expect {
                ferroan_spawn: expected_ferroan_spawn(Physics::Basic),
                ..Expect::live(owner, false)
            },
        )
        .unwrap();
        assert!(summary.contains("25.809999465942383"), "{summary}");
        // The same capture read as a characters run fails on the spawn: that is
        // what this leg would have answered for a Basic selection before the
        // selection reached the constant.
        let error =
            assert_legs(&stand_in_home, &neighbour, &Expect::live(owner, false)).unwrap_err();
        assert!(error.contains("spawn arrival"), "{error}");
    }

    /// A synthetic RESENT redelivery: the same message with the RESENT
    /// packet flag set, as the circuit writes it for a datagram the viewer
    /// has not acked yet.
    fn datagram_resent<M: Msg>(msg: &M) -> Record {
        let mut body = Writer::new();
        M::ID.encode(&mut body.buf);
        msg.encode_body(&mut body);
        let mut bytes = Vec::new();
        build_raw(&body.buf, false, 0, true, true, &[], &mut bytes);
        Record {
            kind: Kind::UdpOut,
            time_ms: 0,
            bytes,
        }
    }

    #[test]
    fn redelivered_starts_do_not_change_the_leg_shape() {
        let owner = Uuid::from_u128(7);
        let session = Uuid::from_u128(8);
        let (home, _) = csharp_run(owner, session);
        let mut neighbour = vec![
            handshake(),
            arrival(owner, session, HOME_LANDING, csharp_channel()),
            start(VIA_LOCATION),
            local(owner),
            start(DISABLE_CANCEL),
            start(VIA_LOCATION),
        ];
        // The circuit redelivered the unacked cross pair while the bot was
        // in transit; the leg's shape counts each packet once.
        let mut prestart = TeleportStart::default();
        prestart.info.teleport_flags = DISABLE_CANCEL;
        neighbour.push(datagram_resent(&prestart));
        let mut request = TeleportStart::default();
        request.info.teleport_flags = VIA_LOCATION;
        neighbour.push(datagram_resent(&request));
        let summary = assert_legs(&home, &neighbour, &Expect::live(owner, true)).unwrap();
        assert!(summary.contains("within pair"), "{summary}");
    }

    #[test]
    fn a_body_the_pins_encoder_would_not_write_fails_the_verify() {
        let mut msg = TeleportStart::default();
        msg.info.teleport_flags = VIA_LOCATION;
        let mut body = Writer::new();
        TeleportStart::ID.encode(&mut body.buf);
        msg.encode_body(&mut body);
        // A trailing byte the pin's encoder never writes: the decode reads
        // the flags and the re-encode comes up one byte short.
        body.buf.push(0);
        let mut bytes = Vec::new();
        build_raw(&body.buf, false, 0, true, false, &[], &mut bytes);
        let record = Record {
            kind: Kind::UdpOut,
            time_ms: 0,
            bytes,
        };
        let error = verify("home capture", &[record]).unwrap_err();
        assert!(error.contains("does not re-encode"), "{error}");
    }

    /// The leg-1 floor is the C# terrain row's own cell, not a transcription:
    /// the stored `pinhead-island` row under the seeded home (128, 128) is
    /// the 25 the generator's recorded reading gives
    /// ([docs/found/Q457.md](../../../docs/found/Q457.md): `max(25 *
    /// SphericalFactor(d, 50), 10 * SphericalFactor(d, 100))` about the
    /// centre is 25 at (128, 128)), and the scan's floor follows the row.
    #[test]
    fn the_leg_one_ground_is_the_csharp_terrain_rows_cell() {
        let ground = neighbour_ground().unwrap();
        assert_eq!(ground.to_bits(), 25.0f32.to_bits());
    }

    #[test]
    fn the_neighbour_arrival_stays_between_the_ground_and_the_landing() {
        let owner = Uuid::from_u128(7);
        let session = Uuid::from_u128(8);
        let (home, _) = csharp_run(owner, session);
        let neighbour_at = |position: [f32; 3]| {
            vec![
                handshake(),
                arrival(owner, session, position, csharp_channel()),
                start(VIA_LOCATION),
                local(owner),
                start(DISABLE_CANCEL),
                start(VIA_LOCATION),
            ]
        };
        // The landing itself, half a metre of fall, and the loaded host's
        // measured 27.1 rest all pass...
        for z in [30.0, 29.5, 27.1] {
            assert_legs(
                &home,
                &neighbour_at([128.0, 128.0, z]),
                &Expect::live(owner, true),
            )
            .unwrap();
        }
        // ...a rise above the landing, a rest below the island ground and a
        // moved X all fail.
        for position in [
            [128.0, 128.0, 30.5],
            [128.0, 128.0, 24.8],
            [129.0, 128.0, 30.0],
        ] {
            let error = assert_legs(&home, &neighbour_at(position), &Expect::live(owner, true))
                .unwrap_err();
            assert!(error.contains("island ground"), "{error}");
        }
    }

    #[test]
    fn a_moved_arrival_or_a_failure_packet_fails_the_scan() {
        let owner = Uuid::from_u128(7);
        let (mut home, neighbour) = csharp_run(owner, Uuid::from_u128(8));
        // The cross-back arrival moves off the probe's target.
        let last = home.len() - 1;
        home[last] = arrival(owner, Uuid::from_u128(9), [1.0, 2.0, 3.0], csharp_channel());
        let error = assert_legs(&home, &neighbour, &Expect::live(owner, true)).unwrap_err();
        assert!(error.contains("cross-back arrival"), "{error}");
        // A failure packet fails the scan with its reason.
        let failed = TeleportFailed::default();
        let mut capture = vec![
            handshake(),
            arrival(owner, Uuid::from_u128(8), SPAWN, csharp_channel()),
        ];
        capture.push(datagram(&failed));
        let error = scan(&capture, &Expect::live(owner, true), "home capture").unwrap_err();
        assert!(error.contains("teleport failure"), "{error}");
    }

    #[test]
    fn a_redacted_fixture_replays_through_the_written_files() {
        let owner = Uuid::from_u128(7);
        let (home, neighbour) = csharp_run(owner, Uuid::from_u128(8));
        let agent = agent_alias().unwrap();
        let session = session_alias().unwrap();
        let dir =
            std::env::temp_dir().join(format!("script-teleport-replay-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        write(
            &dir.join("home.cap"),
            &write_capture(&redact(&home, owner, agent, session).unwrap()).unwrap(),
        )
        .unwrap();
        write(
            &dir.join("neighbour.cap"),
            &write_capture(&redact(&neighbour, owner, agent, session).unwrap()).unwrap(),
        )
        .unwrap();
        let summary = replay(&dir).unwrap();
        assert!(summary.contains("within pair"), "{summary}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_empty_capture_fails_the_leg_assertions() {
        let expect = Expect::live(Uuid::from_u128(7), false);
        let error = assert_legs(&[], &[], &expect).unwrap_err();
        assert!(
            error.contains("home capture has no AgentMovementComplete"),
            "{error}"
        );
    }

    /// The committed fixture replays when it is installed: the same leg
    /// assertions run on the files a maintainer installs from a C# run, and
    /// the sums pin them.
    #[test]
    fn replay_pin10_script_teleport_legs() {
        let dir = crate::repo_root().join("fixtures/script-teleport");
        if !dir.join("SHA256SUMS").is_file() {
            // The fixture installs from the C# capture run.
            return;
        }
        let summary = replay(&dir).unwrap();
        assert!(summary.contains("within pair"), "{summary}");
        let mut hashes = String::new();
        for name in ["home.cap", "neighbour.cap"] {
            let bytes = bounded(&dir.join(name), MAX_CAPTURE).unwrap();
            hashes.push_str(&format!("{:x}  {name}\n", Sha256::digest(&bytes)));
        }
        let expected = fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
        assert_eq!(hashes, expected.replace("\r\n", "\n"));
    }
}
