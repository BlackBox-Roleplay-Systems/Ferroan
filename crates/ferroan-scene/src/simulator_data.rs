// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1-7 and the 2015 notice at 9-37; the full Halcyon terms
// are in licenses/Halcyon.txt. This file ports two trees, both BSD-3-Clause:
// LSLSystemAPI.cs, PhloxEngine.cs, PhloxListenManager.cs and SyscallShim.cs
// carry the Halcyon grant (NOTICE.md, InWorldz Halcyon), and LSL_Api.cs,
// GridInfo.cs, Util.cs, IGridService.cs, GridService.cs, Constants.cs and
// RegionFlags.cs carry the OpenSimulator grant, whose text is in
// licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md, OpenSim Tranquillity).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llRequestSimulatorData 16844-16904, llGetEnv 16912-16954,
//      NewDataserverQuery 846-860, PostDataserverEvent 19538-19560,
//      ScriptSleep 241-251)
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//     (Shim_llRequestSimulatorData 3939-3960, the Defer call and its
//      NULL_KEY failure value)
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//     (EnvGridName 6830-6838)
//   Source/OpenSim.Framework/GridInfo.cs (the grid name reads 468-476)
//   Source/OpenSim.Framework/Util.cs
//     (GetConfigVarFromSections 2155-2173, ConvertAccessLevelToMaturity
//      2689-2697)
//   Source/OpenSim.Services.Interfaces/IGridService.cs
//     (the GridRegion kvp constructor 326-408 and the field initials
//      258-266 its missing keys fall back to)
//   Source/OpenSim.Services.GridService/GridService.cs
//     (GetRegionByName 526-533)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs (the [Chat] init reads
//      279-285, whose GetInt throw fails region startup)
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs
//     (DefaultWhisperDistance 180, DefaultSayDistance 181,
//      DefaultShoutDistance 182)
//   Source/OpenSim.Framework/Constants.cs (RegionHeight 47)
//   Source/OpenSim.Framework/RegionFlags.cs (Hyperlink 512)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: it keeps the two bodies' answers, the data-code gate
// and the config reads they make, reorganised into the config-resolved
// environment, the region geometry, the neighbour lookup and the service-lane
// body Ferroan's frame installs. The version texts are Ferroan's own in the
// pin's layout (Q435's answer 5, the pin appending its CLR runtime text), the
// local name match folds ASCII case where the pin folds Unicode, and the flags
// the POS branch reads come from the one lookup instead of the pin's second
// question; docs/found/Q460.md records those and the rest. Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q460 (P4.G7.8): the two environment functions' shared state — the
//! config-resolved environment strings [`SimulatorEnv`], the region geometry
//! [`SimulatorGeo`], the neighbour lookup [`SimulatorGrid`], and the bodies
//! of `llGetEnv` (the scene-call handler's table, [`env_answer`] and the
//! service-lane body of `llRequestSimulatorData`
//! ([`request_simulator_data`] and [`registration`])).
//!
//! The pin's `llRequestSimulatorData` (LSLSystemAPI.cs 16844-16904) runs on
//! the service lane: the shim defers it (SyscallShim.cs 3939, the pin's
//! `NeedsService` advisor answers yes for every function the region's services
//! own, LSLSystemAPI.cs 91-177), the body creates a dataserver query, reads
//! the region or the grid, posts the event, sleeps a second and returns the
//! query key. [`registration`] is the lane registration the frame installs on
//! the script thread at startup; the body runs on a lane worker and reads the
//! region's live facts through the frame's own request channel
//! (`Request::SimulatorFacts`), because the frame thread owns the scene state
//! (D39) and a worker must not hold it. The body captures nothing the region
//! owns but the channel sender: every fact crosses as owned data, and a grid
//! lookup runs on the worker through the [`SimulatorGrid`] the facts carry —
//! the pin's service threads are background threads the same way
//! (lane.rs's `LaneBody` rule), and an abandoned worker's grid client holds
//! only config text and a runtime handle, never the region.
//!
//! `llGetEnv` (LSLSystemAPI.cs 16912-16954) is a scene call: the frame thread
//! answers it from the stored scene, the config resolved at open and the
//! frame's own clock and counter ([`env_answer`]). The engine name is the
//! pin's Phlox answer and the version texts are Ferroan's own in the pin's
//! layout (Q435's answers 4 and 5, PHASE4-FUNCTIONS-STAGE2.md section 24);
//! the pin appends its CLR runtime text (`Util.RuntimeInformationStr`,
//! "X64/Unix/DotNet" on this host) to `sim_version` and `long_version`, and
//! Ferroan — no CLR to name — carries the bare "Ferroan <version>" the
//! handshake's `channel_version` already uses (docs/found/Q460.md records the
//! divergence).

use std::sync::Arc;

use uuid::Uuid;

use ferroan_config::Config;
use ferroan_scripting::{
    LaneAnswer, LaneArg, LaneEvent, LaneFault, LaneKind, LaneOutcome, LaneRegistration, single_text,
};

use crate::error::TerrainError;
use crate::frame::Request;
use crate::region_info::RegionInfoModel;

/// `UUID.Zero.ToString()` (LSLSystemAPI.cs 16846, 16850): the answer when the
/// region is gone or the data code is not one of the four, and the lane's
/// deadline failure value the pin's `Defer` shim carries (SyscallShim.cs
/// 3939-3960).
pub const ZERO_KEY: &[u8] = b"00000000-0000-0000-0000-000000000000";

/// `DATA_SIM_POS` (LSLSystemAPI.cs 16845, DefaultConstants.cs 277).
const DATA_SIM_POS: i64 = 5;
/// `DATA_SIM_STATUS` (DefaultConstants.cs 278).
const DATA_SIM_STATUS: i64 = 6;
/// `DATA_SIM_RATING` (DefaultConstants.cs 279).
const DATA_SIM_RATING: i64 = 7;
/// `DATA_SIM_RELEASE` (DefaultConstants.cs 281). The engine's `builtins.txt`
/// declares the other three but not this one, so a recording's script writes
/// the literal (docs/found/Q460.md).
const DATA_SIM_RELEASE: i64 = 128;

/// `RegionFlags.Hyperlink` (RegionFlags.cs 512): the bit whose set sends the
/// POS answer to the region secret's handle instead of the region's own
/// location (LSLSystemAPI.cs 16880-16889).
const FLAG_HYPERLINK: i32 = 1 << 9;

/// `Constants.RegionHeight` (Constants.cs 47): `region_size_z`'s answer.
const REGION_HEIGHT: i32 = 4096;

/// `GridInfo.cs` 475's stand-in name for a grid with none configured.
/// [`EnvGridName`] maps it, and the empty string, to "" (LSL_Api.cs
/// 6830-6838).
const UNCONFIGURED_GRID: &str = "Another bad configured grid";

/// The three sections `GridInfo.cs` 468 reads the grid name from, in order:
/// a later section holding the key overwrites the earlier one's value, even
/// an empty one (`Util.GetConfigVarFromSections` 2155-2173).
const GRID_NAME_SECTIONS: [&str; 3] = ["Const", "GridInfo", "SimulatorFeatures"];

/// `PhloxListenManager` 180-182's defaults, the fallbacks `PhloxEngine`
/// 279-285 and the `llGetEnv` body's `Range` helper read `[Chat]` with.
const DEFAULT_WHISPER_DISTANCE: i32 = 10;
const DEFAULT_SAY_DISTANCE: i32 = 20;
const DEFAULT_SHOUT_DISTANCE: i32 = 100;

/// The environment strings the config decides, read once at scene open
/// because the region ini does not change after it: the `[Chat]` distances
/// and the `[GridInfoService]` and grid-name texts `llGetEnv` answers them
/// with (LSLSystemAPI.cs 16912-16954).
///
/// The pin re-reads `[Chat]` per call and `[GridInfoService]` per call, and
/// resolves the grid name once at `GridInfo` construction (GridInfo.cs
/// 468-476); Nini's config source holds what the load parsed and nothing
/// writes it back, so the one read here is the per-call reads' value. A
/// `[Chat]` distance the pin's `GetInt` cannot parse throws out of
/// `PhloxEngine.Initialise` (PhloxEngine.cs 279-285) and the region does not
/// start; [`SimulatorEnv::from_config`] refuses the open the same way
/// (docs/found/Q460.md).
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatorEnv {
    /// `[Chat] whisper_distance`, default 10.
    pub whisper_distance: i32,
    /// `[Chat] say_distance`, default 20.
    pub say_distance: i32,
    /// `[Chat] shout_distance`, default 100.
    pub shout_distance: i32,
    /// `[GridInfoService] platform`, trimmed, "" when absent.
    pub platform: String,
    /// `[GridInfoService] gridmanagement`, trimmed, "" when absent.
    pub grid_management: String,
    /// `[GridInfoService] gridnick`, trimmed, "" when absent.
    pub grid_nick: String,
    /// The grid name after [`EnvGridName`]'s two empties: "" when no
    /// `GridName`/`gridname` is configured or the configured name is the
    /// stand-in, the name otherwise.
    pub grid_name: String,
}

impl SimulatorEnv {
    /// The config-resolved strings, or the refusal a bad `[Chat]` distance
    /// raises: the pin reads them through Nini's `GetInt`, and its throw fails
    /// region startup at the pin. The conversion is
    /// [`ferroan_services::parse_i32`], the pinned runtime's measured integer
    /// rule — the one `config.rs`'s `csharp_int` takes over the same
    /// parser-stored text — so a trailing NUL parses and a leading U+00A0 or
    /// U+2000 refuses the open, as the probe in `docs/found/Q460.md` measured.
    pub fn from_config(config: &Config) -> Result<Self, TerrainError> {
        let chat_int = |key: &str, fallback: i32| -> Result<i32, TerrainError> {
            match config.get("Chat", key) {
                None => Ok(fallback),
                Some(text) => ferroan_services::parse_i32(text).ok_or_else(|| {
                    TerrainError::SimulatorConfig(format!(
                        "[Chat] {key} is not a signed 32-bit integer"
                    ))
                }),
            }
        };
        // `gridInfo?.GetString(key, string.Empty)?.Trim() ?? string.Empty`
        // (LSLSystemAPI.cs 16920): an explicit empty stays empty, and the
        // value is trimmed. Nini's keys and section names are
        // case-sensitive, as the pin's reads are.
        let grid_info = |key: &str| {
            config
                .get("GridInfoService", key)
                .map(str::trim)
                .map(str::to_owned)
                .unwrap_or_default()
        };
        // GridInfo.cs 468-476: "GridName" over the three sections, then
        // "gridname" over them when that left nothing, then the stand-in for
        // an empty name — and EnvGridName (LSL_Api.cs 6830-6838) answers ""
        // for the stand-in and the empty alike, so the two collapse into the
        // one field.
        let sections_value = |key: &str| {
            let mut found = String::new();
            for section in GRID_NAME_SECTIONS {
                if let Some(value) = config.get(section, key) {
                    found = value.to_owned();
                }
            }
            found
        };
        let mut name = sections_value("GridName");
        if name.is_empty() {
            name = sections_value("gridname");
        }
        let grid_name = if name.is_empty() || name == UNCONFIGURED_GRID {
            String::new()
        } else {
            name
        };
        Ok(Self {
            whisper_distance: chat_int("whisper_distance", DEFAULT_WHISPER_DISTANCE)?,
            say_distance: chat_int("say_distance", DEFAULT_SAY_DISTANCE)?,
            shout_distance: chat_int("shout_distance", DEFAULT_SHOUT_DISTANCE)?,
            platform: grid_info("platform"),
            grid_management: grid_info("gridmanagement"),
            grid_nick: grid_info("gridnick"),
            grid_name,
        })
    }
}

/// The region's geometry and identity the two functions read beyond the
/// live settings: the world location the POS answer carries, the sizes, the
/// external host name, the scope the grid lookup names, and the version
/// texts (Q435's answer 5). The region installs it through
/// [`TerrainFrame::set_simulator_geo`](crate::frame::TerrainFrame) before
/// the region's scripts start; a frame that installed nothing answers the
/// fresh-`RegionInfo` state: the nil location, the 256 m sizes, the empty
/// host and the nil scope (the `RegionInfo` field initials, RegionInfo.cs
/// 67-68 and 100-107, and the empty `m_externalHostName`).
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatorGeo {
    /// `RegionInfo.WorldLocX/WorldLocY`, the world location in metres —
    /// `location * Constants.RegionSize`, the scaling the `RegionLocX`
    /// setter applies (RegionInfo.cs 399-411) and `handle()` already uses
    /// (config.rs 757).
    pub world_loc: (u32, u32),
    /// `RegionInfo.RegionSizeX/RegionSizeY`, the default 256 (RegionInfo.cs
    /// 100-107).
    pub size: (u32, u32),
    /// `RegionInfo.ExternalHostName`, null as "".
    pub external_host: String,
    /// `RegionInfo.ScopeID`, nil as `Uuid::nil()`.
    pub scope_id: Uuid,
    /// `sim_version` and `long_version`: Ferroan's own version string, the
    /// `channel_version` text (config.rs 684). The pin's layout appends its
    /// CLR runtime text, which Ferroan has no equivalent of (Q435's answer
    /// 5, docs/found/Q460.md).
    pub version: String,
    /// `short_version`: the version number alone, as
    /// `VersionInfo.VersionNumber` carries the assembly's.
    pub short_version: String,
}

impl Default for SimulatorGeo {
    fn default() -> Self {
        Self {
            world_loc: (0, 0),
            size: (256, 256),
            external_host: String::new(),
            scope_id: Uuid::nil(),
            version: concat!("Ferroan ", env!("CARGO_PKG_VERSION")).to_owned(),
            short_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

/// One region a neighbour lookup found: the fields `llRequestSimulatorData`
/// reads off the pin's `GridRegion`, each with the kvp constructor's
/// (IGridService.cs 326-408) missing-key fallback.
#[derive(Clone, Debug, PartialEq)]
pub struct NeighbourRegion {
    /// `RegionLocX`, the wire's `locX` in metres, as the `int` the
    /// constructor's `Convert.ToInt32` produces; the POS answer casts it to
    /// `uint`, so a negative wire value wraps the way the C# cast does.
    pub loc_x: i32,
    /// `RegionLocY`, as above.
    pub loc_y: i32,
    /// The response's own `flags` word, 0 when the response carries none
    /// (the constructor leaves `RegionFlags` null then, 209). The pin asks
    /// the grid a second question for the flags
    /// (`GetRegionFlags`, LSLSystemAPI.cs 16880); Ferroan reads the flags
    /// the same lookup already answered, and the two converge on every grid
    /// that serves both from one region row — docs/found/Q460.md records the
    /// divergence and the one pathological case it differs in.
    pub flags: i32,
    /// `Maturity`, derived from the wire's `access` by
    /// `ConvertAccessLevelToMaturity` (Util.cs 2689-2697: at most 13 is 0,
    /// at most 21 is 1, anything else 2); 0 when the response carries no
    /// `access` (the field initial, IGridService.cs 264).
    pub maturity: i32,
    /// `RegionSecret`, "" when the response carries none (the field
    /// initial, IGridService.cs 265).
    pub secret: String,
}

/// The grid the neighbour lookup runs through: the pin's
/// `IGridService.GetRegionByName` (GridService.cs 526-533), which the pin's
/// harness answers from its region store and a production region answers
/// from its grid server. The implementation decides the match — the pin's
/// store matches the name case-insensitively (NullRegionData's dictionary) —
/// and `None` is the grid's "no such region", which the body answers with
/// the pin's default reply.
///
/// The method runs wherever the caller runs it: the lane worker (the pin's
/// service thread) for `llRequestSimulatorData`, and it may block — the
/// production implementation drives the grid client's HTTP to completion
/// there, inside the lane's 35 s deadline.
pub trait SimulatorGrid: Send + Sync {
    /// The region the grid knows under `name` within `scope_id`, or `None`.
    fn region_by_name(&self, scope_id: Uuid, name: &str) -> Option<NeighbourRegion>;
}

/// The live region facts the lane body reads per call, answered by the
/// frame's `Request::SimulatorFacts` arm: everything the body would read off
/// `World.RegionInfo` at the pin (LSLSystemAPI.cs 16861-16878), crossing as
/// owned data.
#[derive(Clone)]
pub struct SimulatorFacts {
    /// `RegionInfo.RegionName`, the live model's `sim_name`.
    pub region_name: String,
    /// `RegionSettings.Maturity`, which a caps write moves at run time.
    pub maturity: i32,
    /// `RegionInfo.WorldLocX/WorldLocY`.
    pub world_loc: (u32, u32),
    /// `RegionInfo.ScopeID`, the lookup's scope.
    pub scope_id: Uuid,
    /// The installed grid, `None` when the region has none — the pin's
    /// `World.GridService?` null, which answers the default reply.
    pub grid: Option<Arc<dyn SimulatorGrid>>,
}

/// The lane registration for `llRequestSimulatorData`: the service lane the
/// pin's shim defers to (SyscallShim.cs 3939), the all-zeros key the
/// deadline's failure answer carries (the shim's `NULL_KEY`), and the body
/// [`request_simulator_data`] — the frame installs this on the script thread
/// at startup, before the first request, as the gate and the bridge are.
pub(crate) fn registration(facts_tx: std::sync::mpsc::Sender<Request>) -> LaneRegistration {
    LaneRegistration {
        kind: LaneKind::Service,
        failure: LaneAnswer::Key(ZERO_KEY.to_vec()),
        body: Arc::new(move |args| request_simulator_data(args, &facts_tx)),
    }
}

/// The `llRequestSimulatorData` body (LSLSystemAPI.cs 16844-16904), in the
/// pin's order: the region-gone guard, the data-code gate, the query key,
/// the local or grid answer, the posted event, the one-second sleep and the
/// returned key.
///
/// A frame that has stopped answers the all-zeros key at once with no event,
/// the pin's `World?.RegionInfo == null` return (16846): the send fails or
/// the frame drops the reply without answering, and both read as the guard.
/// A data code outside the four sleeps a second and answers the all-zeros
/// key with no event (16847-16851, "raise no event, as upstream"). The
/// query key is `UUID.Random()`'s v4 text (NewDataserverQuery 846-860).
///
/// The local match is the pin's `StringComparison.OrdinalIgnoreCase`
/// (16861); the comparison folds ASCII case only, which is where every name
/// a region config or an LSL script carries agrees with the pin's Unicode
/// folding — a non-ASCII name that differs only in a non-ASCII case pair is
/// the documented edge (docs/found/Q460.md).
///
/// The grid leg runs here, on the lane worker: the pin's body runs on the
/// service thread and its lookup may block, and so does this one, inside the
/// lane's deadline. A lookup that finds nothing, or a region with no grid,
/// leaves the pin's default reply — "UNKNOWN" for RATING, "unknown" for the
/// other three (16872) — and so does a grid whose answer the body cannot
/// use: the pin's catch (16893-16896) answers the same default when the
/// lookup or the flags question throws.
pub(crate) fn request_simulator_data(
    args: &[LaneArg],
    facts_tx: &std::sync::mpsc::Sender<Request>,
) -> Result<LaneOutcome, LaneFault> {
    let (name, data) = match (args.first(), args.get(1)) {
        (Some(LaneArg::String(name)), Some(LaneArg::Int(data))) => (name.as_slice(), *data),
        _ => {
            return Err(LaneFault {
                message: "llRequestSimulatorData arrived without its arguments".to_owned(),
            });
        }
    };
    // `World?.RegionInfo == null` (16846): the frame is gone, or stopped
    // between the send and the answer. The all-zeros key, no sleep, no event.
    let Some(facts) = simulator_facts(facts_tx) else {
        return Ok(gone());
    };
    // The data-code gate (16847-16851): a second of sleep, the all-zeros
    // key, and no event — "raise no event, as upstream".
    if data != DATA_SIM_POS
        && data != DATA_SIM_STATUS
        && data != DATA_SIM_RATING
        && data != DATA_SIM_RELEASE
    {
        return Ok(LaneOutcome {
            value: LaneAnswer::Key(ZERO_KEY.to_vec()),
            delay_ms: 1000,
            event: None,
            email: None,
        });
    }
    // `NewDataserverQuery()` (846-860): `UUID.Random()`, the query the
    // event carries and the call returns.
    let query = Uuid::new_v4().to_string();
    let reply = if name.eq_ignore_ascii_case(facts.region_name.as_bytes()) {
        // The region's own answers (16861-16870).
        match data {
            DATA_SIM_POS => pos_text(facts.world_loc.0, facts.world_loc.1),
            DATA_SIM_STATUS => b"up".to_vec(),
            DATA_SIM_RATING => rating(facts.maturity).as_bytes().to_vec(),
            _ => b"OpenSim".to_vec(),
        }
    } else {
        // The default the lookup failure or absence leaves (16872).
        let mut text = if data == DATA_SIM_RATING {
            b"UNKNOWN".to_vec()
        } else {
            b"unknown".to_vec()
        };
        if let Some(grid) = facts.grid.as_ref() {
            let lookup = grid.region_by_name(facts.scope_id, &String::from_utf8_lossy(name));
            if let Some(region) = lookup {
                text = match data {
                    DATA_SIM_POS => {
                        // The hypergrid leg (16878-16889): the Hyperlink
                        // bit and a parseable secret send the answer to the
                        // secret's handle, which carries the destination's
                        // world location; anything else reads the region's
                        // own metres.
                        if region.flags & FLAG_HYPERLINK != 0 {
                            match parse_secret(&region.secret) {
                                Some(handle) => {
                                    let (rx, ry) = long_to_uints(handle);
                                    pos_text(rx, ry)
                                }
                                None => pos_text(region.loc_x as u32, region.loc_y as u32),
                            }
                        } else {
                            pos_text(region.loc_x as u32, region.loc_y as u32)
                        }
                    }
                    DATA_SIM_STATUS => b"up".to_vec(),
                    DATA_SIM_RATING => rating(region.maturity).as_bytes().to_vec(),
                    _ => b"OpenSim".to_vec(),
                };
            }
        }
        text
    };
    // `PostDataserverEvent(queryID, reply)` (19538-19560), then
    // `ScriptSleep(1000)` (241-251), then the key's return: the lane carries
    // the event with the value and the sleep the answer carries, and the
    // pin's sleeping script runs neither until the sleep ends, so the
    // recording sees the key's line first and the event's after, as the
    // lane delivers them (docs/found/Q460.md).
    Ok(LaneOutcome {
        value: LaneAnswer::Key(query.as_bytes().to_vec()),
        delay_ms: 1000,
        event: Some(LaneEvent {
            key: query.into_bytes(),
            data: reply,
        }),
        email: None,
    })
}

/// The frame's facts, or `None` when the frame is gone: the send fails once
/// the frame dropped its receiver, and the reply channel drops when the
/// frame stopped mid-call. The reply rides the same plain channel the
/// scene-call bridge's answers ride (`Request::ScriptScene`): the worker
/// blocks for it on the lane worker thread, as the script thread blocks for
/// a scene answer, and the frame answers every request on its own loop.
fn simulator_facts(facts_tx: &std::sync::mpsc::Sender<Request>) -> Option<SimulatorFacts> {
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    if facts_tx
        .send(Request::SimulatorFacts { reply: reply_tx })
        .is_err()
    {
        return None;
    }
    reply_rx.recv().ok().flatten()
}

/// The region-gone outcome (LSLSystemAPI.cs 16846): the all-zeros key, no
/// sleep, no event.
fn gone() -> LaneOutcome {
    LaneOutcome {
        value: LaneAnswer::Key(ZERO_KEY.to_vec()),
        delay_ms: 0,
        event: None,
        email: None,
    }
}

/// `PosOf(uint worldX, uint worldY)` (LSLSystemAPI.cs 16859):
/// `new Vector3(worldX, worldY, 0f).ToString()` — the "<x, y, z>" text with
/// the general single format per component, the en-US culture the recording's
/// harness runs under (`single_text`'s own column). A `uint` past 2^24 rounds
/// to the nearest float the way the C# conversion does, and an exponent past
/// the fixed column takes the "E+09" form.
fn pos_text(x: u32, y: u32) -> Vec<u8> {
    format!(
        "<{}, {}, {}>",
        single_text(x as f32, true),
        single_text(y as f32, true),
        single_text(0.0, true)
    )
    .into_bytes()
}

/// `Rating(int maturity)` (LSLSystemAPI.cs 16858): the pin's switch, unknown
/// values included — a negative maturity lands on "UNKNOWN" the way the C#
/// `switch`'s discard arm does.
fn rating(maturity: i32) -> &'static str {
    match maturity {
        0 => "PG",
        1 => "MATURE",
        2 => "ADULT",
        _ => "UNKNOWN",
    }
}

/// `ulong.TryParse(info.RegionSecret, out handle)` (LSLSystemAPI.cs
/// 16881): the secret's decimal text under the pinned runtime's own parse
/// rules, which [`ferroan_services::parse_u64`] carries once for the
/// workspace — leading U+0009 through U+000D and U+0020 and nothing else,
/// then trailing NULs, then trailing whitespace of that same six with no
/// loop, then the unsigned 64-bit range. Probed on .NET 10.0.15 under both
/// cultures, over the spellings `docs/found/Q33d.md`'s round-8 probe ran:
/// `"8\0"`, `"8 \0"` and `"18446744073709551615\0"` parse, while `"\08"`,
/// `"8\0 "` and every leading, interior or post-whitespace NUL do not.
///
/// Rust's `str::trim` is not that rule, and the secret is a grid's own text:
/// `trim` strips every Unicode `White_Space` character the pinned parsers
/// refuse (U+0085, U+00A0, U+1680, U+2000 through U+200A, U+2028, U+2029,
/// U+202F, U+205F and U+3000), so a padded secret would send the POS answer
/// to a handle the pin refuses, and it keeps the trailing NUL `"8\0"`
/// parses, so the same secret would fall back to the region's own metres
/// where the pin answers the handle. Q33d's round 8 moved the six stored-cell
/// sites off `str::trim` onto this helper for the same reason.
fn parse_secret(secret: &str) -> Option<u64> {
    ferroan_services::parse_u64(secret)
}

/// `Utils.LongToUInts(handle, out rx, out ry)` (LSLSystemAPI.cs 16882): the
/// high and low words, the same composition `RegionHandle` reads apart
/// (`handle_to_position`, grid/wire.rs 642).
fn long_to_uints(handle: u64) -> (u32, u32) {
    ((handle >> 32) as u32, handle as u32)
}

/// The `llGetEnv` table (LSLSystemAPI.cs 16912-16954): the name in any
/// letter case over the key table, "" for every key it does not carry, and
/// the null-region guard's "" folded into the frame-gone case the scene-call
/// path cannot reach (a stopped frame refuses the call before the handler).
///
/// `frames` is the frame's counter (`World.Frame`, Scene.cs 1755),
/// `unix_start` and `now` the scene's start instant and current instant in
/// Unix seconds (`World.UnixStartTime`, Scene.cs 1657, and
/// `Util.UnixTimeSinceEpoch()`), and `up` their difference, wrapping the way
/// the pin's unchecked `long` subtraction does.
pub fn env_answer(
    env: &SimulatorEnv,
    geo: &SimulatorGeo,
    info: &RegionInfoModel,
    frames: u64,
    unix_start: i64,
    now: i64,
    name: &[u8],
) -> Vec<u8> {
    // `name.ToLowerInvariant()` (LSLSystemAPI.cs 16921): the key table is
    // lower case, and an LSL name carries ASCII in every key the table knows.
    let key = String::from_utf8_lossy(name).to_ascii_lowercase();
    let text = match key.as_str() {
        "agent_limit" => info.settings.agent_limit.to_string(),
        "dynamic_pathfinding" => "disabled".to_owned(),
        "estate_id" => info.estate.estate_id.to_string(),
        // `EstateSettings.EstateName ?? string.Empty` (16927); the model's
        // name starts at the fresh settings' "My Estate" (EstateSettings.cs
        // 52) and a stored row replaces it.
        "estate_name" => info.estate.estate_name.clone(),
        "frame_number" => frames.to_string(),
        "region_cpu_ratio" => "1".to_owned(),
        "region_idle" => "0".to_owned(),
        "region_product_name" => info.region_type.clone(),
        "region_product_sku" => "OpenSim".to_owned(),
        "region_start_time" => unix_start.to_string(),
        "region_up_time" => now.wrapping_sub(unix_start).to_string(),
        "sim_channel" => "OpenSim".to_owned(),
        "sim_version" | "long_version" => geo.version.clone(),
        "simulator_hostname" => geo.external_host.clone(),
        "region_max_prims" => info.object_capacity.to_string(),
        // `((float)RegionSettings.ObjectBonus).ToString()` (16937): the
        // f64 narrows to the single the general format reads.
        "region_object_bonus" => single_text(info.settings.object_bonus as f32, true),
        "whisper_range" => env.whisper_distance.to_string(),
        "chat_range" => env.say_distance.to_string(),
        "shout_range" => env.shout_distance.to_string(),
        "grid" | "grid_name" => env.grid_name.clone(),
        // Q435's answer 4: Ferroan runs one engine and names the pin's
        // Phlox answer, so a script that branches on it takes the branch it
        // takes at the pin.
        "script_engine" => "Phlox".to_owned(),
        "region_size_x" => geo.size.0.to_string(),
        "region_size_y" => geo.size.1.to_string(),
        "region_size_z" => REGION_HEIGHT.to_string(),
        "short_version" => geo.short_version.clone(),
        "platform" => env.platform.clone(),
        "grid_management" => env.grid_management.clone(),
        "grid_nick" => env.grid_nick.clone(),
        _ => String::new(),
    };
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> SimulatorEnv {
        SimulatorEnv::from_config(&Config::parse("").unwrap()).unwrap()
    }

    fn info() -> RegionInfoModel {
        RegionInfoModel::default()
    }

    #[test]
    fn the_empty_config_reads_the_pins_defaults() {
        let env = env();
        assert_eq!(
            (
                env.whisper_distance,
                env.say_distance,
                env.shout_distance,
                env.platform.as_str(),
                env.grid_management.as_str(),
                env.grid_nick.as_str(),
                env.grid_name.as_str()
            ),
            (10, 20, 100, "", "", "", "")
        );
    }

    #[test]
    fn the_chat_distances_read_their_keys_and_a_bad_one_refuses() {
        let config = Config::parse(
            "[Chat]\nwhisper_distance = 15\nsay_distance = 22\nshout_distance = 110\n",
        )
        .unwrap();
        let env = SimulatorEnv::from_config(&config).unwrap();
        assert_eq!(
            (env.whisper_distance, env.say_distance, env.shout_distance),
            (15, 22, 110)
        );
        // Nini's GetInt throws on text it cannot convert, and the throw fails
        // region startup at the pin (PhloxEngine.cs 279-285).
        let bad = Config::parse("[Chat]\nwhisper_distance = ten\n").unwrap();
        assert!(SimulatorEnv::from_config(&bad).is_err());
        let empty = Config::parse("[Chat]\nsay_distance =\n").unwrap();
        assert!(SimulatorEnv::from_config(&empty).is_err());
    }

    /// The `[Chat]` reads are the pin's Nini `GetInt` over the text Nini's
    /// parser stored, measured on the pin's own `nini-core.dll` under .NET
    /// 10.0.15 (the probe in `docs/found/Q460.md`): a trailing NUL parses, a
    /// leading U+00A0 or U+2000 throws `FormatException` and fails the start,
    /// and the parser's trims — the leading ASCII white space and the
    /// trailing Unicode white space, which both parsers apply — leave the
    /// value the pin answers. `ferroan-config`'s parser stores the same text
    /// Nini's does for these spellings, so the conversion alone decides.
    #[test]
    fn the_chat_distances_take_the_pinned_nini_getint_edges() {
        // nbsp_lead and u2000_lead: the leading Unicode space survives the
        // parser and GetInt throws, so the start fails.
        let nbsp = Config::parse("[Chat]\nsay_distance = \u{a0}22\n").unwrap();
        assert!(SimulatorEnv::from_config(&nbsp).is_err());
        let u2000 = Config::parse("[Chat]\nsay_distance = \u{2000} 22\n").unwrap();
        assert!(SimulatorEnv::from_config(&u2000).is_err());
        // nul_tail: "23\0" is stored "23\0" and GetInt answers 23.
        let nul = Config::parse("[Chat]\nsay_distance = 22\u{0}\n").unwrap();
        assert_eq!(SimulatorEnv::from_config(&nul).unwrap().say_distance, 22);
        // nul_tail_space: "24\0 " is stored "24\0" — the parser trims the
        // trailing space and keeps the NUL — and answers 24.
        let nul_space = Config::parse("[Chat]\nsay_distance = 22\u{0} \n").unwrap();
        assert_eq!(
            SimulatorEnv::from_config(&nul_space).unwrap().say_distance,
            22
        );
        // nul_lead and nul_inside throw as well.
        let nul_lead = Config::parse("[Chat]\nsay_distance = \u{0}22\n").unwrap();
        assert!(SimulatorEnv::from_config(&nul_lead).is_err());
        let nul_inside = Config::parse("[Chat]\nsay_distance = 2\u{0}2\n").unwrap();
        assert!(SimulatorEnv::from_config(&nul_inside).is_err());
        // spaces: "  22  " is stored "22" and answers 22 — the parser's own
        // trims, which the conversion must not undo.
        let padded = Config::parse("[Chat]\nsay_distance =   22  \n").unwrap();
        assert_eq!(SimulatorEnv::from_config(&padded).unwrap().say_distance, 22);
        // nbsp_tail: "22\u{a0}" is stored "22" — the parser trims the
        // trailing Unicode space the conversion alone would refuse — and
        // answers 22.
        let nbsp_tail = Config::parse("[Chat]\nsay_distance = 22\u{a0}\n").unwrap();
        assert_eq!(
            SimulatorEnv::from_config(&nbsp_tail).unwrap().say_distance,
            22
        );
    }

    #[test]
    fn the_grid_info_strings_trim_and_an_absent_section_is_empty() {
        let config =
            Config::parse("[GridInfoService]\nplatform = linux \ngridmanagement= mgmt\n").unwrap();
        let env = SimulatorEnv::from_config(&config).unwrap();
        assert_eq!(env.platform, "linux");
        assert_eq!(env.grid_management, "mgmt");
        assert_eq!(env.grid_nick, "");
    }

    #[test]
    fn the_grid_name_takes_the_later_section_and_drops_the_stand_in() {
        // GridInfo.cs 468-476 over LSL_Api.cs 6830-6838: a later section
        // holding the key wins, "gridname" reads only when "GridName" left
        // nothing, and the stand-in or an empty name answers "".
        let config =
            Config::parse("[Const]\nGridName = first\n[GridInfo]\nGridName = second\n").unwrap();
        assert_eq!(
            SimulatorEnv::from_config(&config).unwrap().grid_name,
            "second"
        );
        let empty_wins =
            Config::parse("[Const]\nGridName = first\n[GridInfo]\nGridName =\n").unwrap();
        assert_eq!(
            SimulatorEnv::from_config(&empty_wins).unwrap().grid_name,
            ""
        );
        let lower = Config::parse("[SimulatorFeatures]\ngridname = lower\n").unwrap();
        assert_eq!(
            SimulatorEnv::from_config(&lower).unwrap().grid_name,
            "lower"
        );
        let stand_in = Config::parse("[Const]\nGridName = Another bad configured grid\n").unwrap();
        assert_eq!(SimulatorEnv::from_config(&stand_in).unwrap().grid_name, "");
    }

    #[test]
    fn the_env_table_answers_every_key_the_pin_carries() {
        let env = env();
        let geo = SimulatorGeo::default();
        let info = info();
        let answer = |name: &str| {
            String::from_utf8_lossy(&env_answer(
                &env,
                &geo,
                &info,
                7,
                1000,
                1500,
                name.as_bytes(),
            ))
            .to_string()
        };
        // The fresh-model state: the defaults the C# field initials carry.
        assert_eq!(answer("agent_limit"), "40");
        assert_eq!(answer("dynamic_pathfinding"), "disabled");
        assert_eq!(answer("estate_id"), "0");
        assert_eq!(answer("estate_name"), "My Estate");
        assert_eq!(answer("frame_number"), "7");
        assert_eq!(answer("region_cpu_ratio"), "1");
        assert_eq!(answer("region_idle"), "0");
        assert_eq!(answer("region_product_name"), "");
        assert_eq!(answer("region_product_sku"), "OpenSim");
        assert_eq!(answer("region_start_time"), "1000");
        assert_eq!(answer("region_up_time"), "500");
        assert_eq!(answer("sim_channel"), "OpenSim");
        assert_eq!(answer("sim_version"), geo.version);
        assert_eq!(answer("long_version"), geo.version);
        assert_eq!(answer("short_version"), geo.short_version);
        assert_eq!(answer("simulator_hostname"), "");
        assert_eq!(answer("region_max_prims"), "15000");
        assert_eq!(answer("region_object_bonus"), "1");
        assert_eq!(answer("whisper_range"), "10");
        assert_eq!(answer("chat_range"), "20");
        assert_eq!(answer("shout_range"), "100");
        assert_eq!(answer("grid"), "");
        assert_eq!(answer("grid_name"), "");
        assert_eq!(answer("script_engine"), "Phlox");
        assert_eq!(answer("region_size_x"), "256");
        assert_eq!(answer("region_size_y"), "256");
        assert_eq!(answer("region_size_z"), "4096");
        assert_eq!(answer("platform"), "");
        assert_eq!(answer("grid_management"), "");
        assert_eq!(answer("grid_nick"), "");
        // The name in any letter case (16921), and the unknown key's "".
        assert_eq!(answer("AGENT_LIMIT"), "40");
        assert_eq!(answer("Grid_Name"), "");
        assert_eq!(answer("no_such_key"), "");
        assert_eq!(answer(""), "");
    }

    #[test]
    fn the_pos_text_carries_the_pins_vector_format() {
        // PosOf (16859) probed at the pinned .NET: "<x, y, 0>" with the
        // general single format, the uint-to-float rounding and the E+09
        // exponent form included.
        assert_eq!(pos_text(256000, 256000), b"<256000, 256000, 0>".to_vec());
        assert_eq!(pos_text(0, 0), b"<0, 0, 0>".to_vec());
        assert_eq!(pos_text(16777217, 0), b"<16777216, 0, 0>".to_vec());
        assert_eq!(pos_text(u32::MAX, 0), b"<4.2949673E+09, 0, 0>".to_vec());
        // A negative wire location wraps through the C# cast to uint; the
        // text of the wrapped value is the same shortest round-trip the
        // cases above pin (docs/found/Q460.md).
        assert_eq!(pos_text((-256i32) as u32, 0), pos_text(4_294_967_040, 0));
    }

    #[test]
    fn the_rating_table_is_the_pins_switch() {
        assert_eq!(rating(0), "PG");
        assert_eq!(rating(1), "MATURE");
        assert_eq!(rating(2), "ADULT");
        assert_eq!(rating(3), "UNKNOWN");
        assert_eq!(rating(-1), "UNKNOWN");
    }

    #[test]
    fn the_secret_parse_takes_only_the_decimal_text() {
        assert_eq!(parse_secret("258048"), Some(258_048));
        assert_eq!(parse_secret(" 123 "), Some(123));
        assert_eq!(parse_secret(""), None);
        assert_eq!(parse_secret("register-secret"), None);
        assert_eq!(parse_secret("-1"), None);
        // The pinned runtime's own edges, the spellings Q33d's round-8 probe
        // ran against `UInt64.TryParse` on .NET 10.0.15 under both cultures.
        // The first three are where `str::trim` and the pin part company: the
        // NUL tail the pin accepts and Rust's `trim` keeps, and the two
        // non-breaking spaces the pin refuses and `trim` strips. Each of the
        // last five is a secret the pin refuses, so each leaves the POS answer
        // on the region's own metres rather than on a handle.
        assert_eq!(parse_secret("8\0"), Some(8));
        assert_eq!(parse_secret("8 \0"), Some(8));
        assert_eq!(parse_secret("18446744073709551615"), Some(u64::MAX));
        assert_eq!(parse_secret("\08"), None);
        assert_eq!(parse_secret("8\0 "), None);
        assert_eq!(parse_secret("8\0\t"), None);
        assert_eq!(parse_secret("\u{a0}8"), None);
        assert_eq!(parse_secret("8\u{a0}"), None);
        assert_eq!(parse_secret("18446744073709551616"), None);
    }

    #[test]
    fn the_handle_splits_into_the_high_and_low_words() {
        // The composition RegionHandle reads apart (grid/wire.rs 636-650).
        assert_eq!(
            long_to_uints((258_048u64 << 32) | 256_256),
            (258_048, 256_256)
        );
        assert_eq!(long_to_uints(0), (0, 0));
    }

    #[test]
    fn the_lane_body_faults_on_arguments_it_does_not_carry() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let fault = request_simulator_data(&[], &tx).unwrap_err();
        assert!(fault.message.contains("llRequestSimulatorData"));
        let wrong = request_simulator_data(&[LaneArg::Int(5), LaneArg::String(b"x".to_vec())], &tx)
            .unwrap_err();
        assert!(wrong.message.contains("llRequestSimulatorData"));
    }

    #[test]
    fn a_gone_frame_answers_the_zero_key_at_once() {
        // The send fails once the receiver is gone: the pin's
        // `World?.RegionInfo == null` return (16846) — the all-zeros key, no
        // sleep, no event.
        let (tx, rx) = std::sync::mpsc::channel();
        drop(rx);
        let outcome = request_simulator_data(
            &[
                LaneArg::String(b"Unit test region".to_vec()),
                LaneArg::Int(DATA_SIM_POS),
            ],
            &tx,
        )
        .unwrap();
        assert_eq!(outcome.value, LaneAnswer::Key(ZERO_KEY.to_vec()));
        assert_eq!(outcome.delay_ms, 0);
        assert_eq!(outcome.event, None);
    }

    #[test]
    fn the_data_code_gate_sleeps_and_raises_no_event() {
        // 16847-16851: a code outside the four sleeps a second, answers the
        // all-zeros key and posts nothing. The frame answers the facts so
        // the gate is what this exercises.
        let (tx, rx) = std::sync::mpsc::channel();
        let responder = std::thread::spawn(move || {
            for request in rx {
                if let Request::SimulatorFacts { reply } = request {
                    let _ = reply.send(Some(SimulatorFacts {
                        region_name: "Unit test region".to_owned(),
                        maturity: 0,
                        world_loc: (256000, 256000),
                        scope_id: Uuid::nil(),
                        grid: None,
                    }));
                }
            }
        });
        let outcome = request_simulator_data(
            &[
                LaneArg::String(b"Unit test region".to_vec()),
                LaneArg::Int(99),
            ],
            &tx,
        )
        .unwrap();
        assert_eq!(outcome.value, LaneAnswer::Key(ZERO_KEY.to_vec()));
        assert_eq!(outcome.delay_ms, 1000);
        assert_eq!(outcome.event, None);
        drop(tx);
        drop(responder);
    }

    /// The grid the hypergrid leg asks: one neighbour under
    /// `NeighbourRegion`, carrying the flags word and the secret the case
    /// sets, at the world metres the pin's `else` branch reads.
    struct SecretNeighbourGrid {
        flags: i32,
        secret: String,
    }

    impl SimulatorGrid for SecretNeighbourGrid {
        fn region_by_name(&self, _scope_id: Uuid, name: &str) -> Option<NeighbourRegion> {
            (name == "NeighbourRegion").then(|| NeighbourRegion {
                loc_x: 256_256,
                loc_y: 256_000,
                flags: self.flags,
                maturity: 2,
                secret: self.secret.clone(),
            })
        }
    }

    /// The body's `DATA_SIM_POS` event text for that neighbour, with the
    /// facts served over the same request channel the lane rides (D39), the
    /// way `the_data_code_gate_sleeps_and_raises_no_event` serves them.
    fn neighbour_pos(flags: i32, secret: &str) -> Vec<u8> {
        // Owned before the spawn: the responder thread outlives this frame's
        // borrow, as the channel's reader does.
        let secret = secret.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        let responder = std::thread::spawn(move || {
            for request in rx {
                if let Request::SimulatorFacts { reply } = request {
                    let _ = reply.send(Some(SimulatorFacts {
                        region_name: "Unit test region".to_owned(),
                        maturity: 0,
                        world_loc: (256_000, 256_000),
                        scope_id: Uuid::nil(),
                        grid: Some(Arc::new(SecretNeighbourGrid {
                            flags,
                            secret: secret.clone(),
                        })),
                    }));
                }
            }
        });
        let outcome = request_simulator_data(
            &[
                LaneArg::String(b"NeighbourRegion".to_vec()),
                LaneArg::Int(DATA_SIM_POS),
            ],
            &tx,
        )
        .unwrap();
        assert_eq!(outcome.delay_ms, 1000);
        let event = outcome.event.expect("the grid leg posts the event");
        drop(tx);
        drop(responder);
        event.data
    }

    #[test]
    fn the_hypergrid_leg_reads_the_handle_and_the_two_refusals_read_the_regions_metres() {
        // 16884-16886: `if ((flags & RegionFlags.Hyperlink) != 0 &&
        // ulong.TryParse(info.RegionSecret, out handle))` answers
        // `PosOf(Utils.LongToUInts(handle, out rx, out ry))`, and the `else`
        // answers `PosOf((uint)info.RegionLocX, (uint)info.RegionLocY)`. The
        // recording carries only the first branch — the registered hypergrid
        // neighbour's secret parses, `pos-hypergrid ds <258048, 256256, 0>` —
        // and the plain neighbour's own-metres line rides the bit being clear,
        // so neither half of the pin's `&&` refusing a *set* bit is captured.
        // The pin's own `else` is what those two are read against here.
        let handle = (258_048u64 << 32) | 256_256;
        assert_eq!(
            neighbour_pos(FLAG_HYPERLINK, &handle.to_string()),
            b"<258048, 256256, 0>".to_vec()
        );
        // Not a number at all: the region's own metres.
        assert_eq!(
            neighbour_pos(FLAG_HYPERLINK, "register-secret"),
            b"<256256, 256000, 0>".to_vec()
        );
        // A leading NUL is one of the spellings `ulong.TryParse` refuses
        // (docs/found/Q33d.md round 8), so the fallback takes it too — while a
        // trailing NUL, which the pin accepts, still answers the handle. The
        // pair is what ties the fallback to the parse and not to the padding.
        assert_eq!(
            neighbour_pos(FLAG_HYPERLINK, "\u{0}258048"),
            b"<256256, 256000, 0>".to_vec()
        );
        assert_eq!(
            neighbour_pos(FLAG_HYPERLINK, &format!("{handle}\0")),
            b"<258048, 256256, 0>".to_vec()
        );
        // The Hyperlink bit clear answers the region's own metres whatever the
        // secret says, which is the plain neighbour's recorded line.
        assert_eq!(
            neighbour_pos(0, &handle.to_string()),
            b"<256256, 256000, 0>".to_vec()
        );
    }
}
