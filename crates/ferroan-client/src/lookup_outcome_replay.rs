// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The lookup-outcome replay: every case of `fixtures/landmark/round.json`'s
//! `lookupOutcomes` section, driven through the two viewer doors a landmark or
//! a map lookup arrives on and compared with what the pinned handlers left on
//! the wire.
//!
//! Q916's fixture recorded the sentences and the source lines. This section
//! records the runs: for each case, the request bytes the pin wrote, the answer
//! every service leg gave, the service calls the pinned handlers made, and every
//! packet and buffer they left behind. So the replay takes its input from the
//! recorded answer alone and its expectation from the answer's consequence,
//! which is the property Q949 asked for.
//!
//! Each case is driven the way a viewer drives it. The recorded request bytes
//! go into [`handle_packet`]; the answer is installed as a source stub before
//! they do; the seat's queue is drained into [`State::server_teleport_command`],
//! which is the frame's own call; the source hop is settled; the throttle
//! buckets are released. Then the datagrams on the wire are compared with
//! `sent` followed by `buffers`, position by position: the masked bytes, the
//! length, the packet type, the throttle category and its name, and every field
//! the recording holds for the message it decoded.
//!
//! Seven things this side cannot witness, and why:
//!
//! - **The cross-region leg's grid call.** `SourceHop` is region code
//!   (`crates/ferroan-region/src/source_hop.rs`) and ferroan-client holds no
//!   region directory, so [`hop`] installs a closure that stands in for
//!   `SourceHop.locate`. Three of its parts are the region's and none is a
//!   restatement: [`destination_corner`] reduces the handle and the position as
//!   `GetTeleportDestinationRegion` (847-876 at Pin10) does, the recording's own
//!   `answer.position` is the answer to the call it logs, and
//!   [`report_unknown_region`] sends the failure and the offline tile the
//!   region's miss branch sends. Before Q949's review the fixture held that
//!   leg's **arguments** and not its answer, and the closure concluded the miss
//!   from the shape of the call -- so a hop that stopped sending the tile would
//!   still have passed. What is left unwitnessed is the directory read, which
//!   the closure has no equivalent of, and a position answer that is a row: all
//!   28 cases record a null, the two rows that reach the leg included, so the
//!   miss is the only shape the fixture can produce and [`hop`] names a row as
//!   the one thing it cannot finish.
//! - **The scene.** `teleport_scene` posts `SceneCall::Teleport` and takes the
//!   landing back from `SceneReply::Moved`, so [`scene`] stands in for the
//!   frame and has to apply `flatten_look` itself, because the frame's own rule
//!   is unreachable from this crate: `crates/ferroan-scene/src/lib.rs` declares
//!   `mod frame;` privately and `flatten_look` is private inside it. The two
//!   recorded rows that prove the substitution are `home-here`, whose look-at
//!   `[0, 1, 0.5]` lands as `0, 1, 0`, and every landmark row, whose
//!   `[0, 0, 0]` lands as `1, 0, 0`.
//! - **The four rows whose leg threw.** The pin's exception leaves the handler
//!   and `JobEngine.ProcessRequests` catches it per job, so the viewer hears
//!   nothing; the oracle's own note on `landmark-grid-throws` says the rig sits
//!   where the connector would have, and `GridServicesConnector.cs` 243-248
//!   catches into a null, which is the handler's own sentence. So Ferroan's
//!   counterpart of a leg that threw is a read whose answer never reaches the
//!   seat, and [`Leg`] answers `Throws` by panicking inside the read's own task:
//!   tokio's task harness catches the unwind (`runtime/task/harness.rs`'s
//!   `poll_future`), drops the future so [`Slot`] frees its count, and stores
//!   the panic in a `JoinHandle` nobody holds. The seat's queue stays empty and
//!   the viewer hears nothing; the four rows print their own panic on stderr,
//!   which is the only trace the unwind leaves.
//!
//!   That is one of the **two readings of one recorded word**, and the other is
//!   production's: a connector catches its own transport failure and answers the
//!   null its handler reads, so the handler's miss sentence goes out. Both are
//!   real and they are not the same fault condition, so [`Leg::read`] takes which
//!   one to answer, [`gap`] names the rows the two tell apart, and each has its
//!   own witness -- [`a_leg_that_throws_leaves_the_seat_unanswered`] for the
//!   pin's and [`a_caught_error_answers_the_twin_row`] for production's, the
//!   second against the twin row's recording and not against a round trip.
//!   Production's reading differs from the pin's on the wire for three of the four
//!   (`landmark-asset-throws`, `landmark-grid-throws` and `home-grid-user-throws`
//!   each send the sentence their twin recorded) and on the seat for all four,
//!   because the caught error reaches the seat and is answered and the unwound
//!   leg never was. `map-grid-throws` is the one whose wire production matches:
//!   the map door suppresses the reply for anything but a row that answered a
//!   handle that is not zero, so its `Failed` is the silence the pin left.
//! - **The pin's second asset leg.** `landmark-user-asset-server` and
//!   `landmark-no-asset-server-uri` turn on `FindAssetInUserAssetServer`
//!   (10763-10780), which asks the client's own asset service through the
//!   three-argument `Get` when the first read answers null.
//!   [`LandmarkAssetSource::landmark_asset`] carries no uri and `asset_server_uri`
//!   is a region configuration field, so production asks once and
//!   `circuit_landmarks.rs` discloses the leg as un-ported. [`StubAssets`] asks
//!   the one leg production's source asks and hands the answer to
//!   [`landmark_asset_outcome`], the reduction the region's source runs, so the
//!   decision underneath the recording is the decision production runs and not a
//!   second copy of it -- which is what Q949's first fix was about, a stub that
//!   answered both legs keeping the call log exact on a row production answers
//!   differently. The consequence is that two rows no longer match their own
//!   recording: [`gap`] names them and the expectation for both is
//!   `landmark-missing`'s, whose first and second legs are both absent and whose
//!   recorded `TeleportFailed` is therefore the packet production's first-miss
//!   arm sends. `landmark-no-asset-server-uri` carries `assetServerUri: false`,
//!   the pin never reaches the second leg, and the row matches as it did.
//! - **`sent` against `buffers`.** The pin's split is its own throttle engine's:
//!   the door-65 cases settle `m_asyncPacketProcess` alone and the door-309
//!   cases also settle `ThrottleJobs`, which is why `map-here`'s reply is in
//!   `sent` and `landmark-far`'s tile is in `buffers`. Ferroan's queues are not
//!   the same split, so the replay compares the **wire order** across the two
//!   lists and witnesses the category by the queue the payload entered: a
//!   bucket holds it, so the recorded category is that bucket's number; no
//!   bucket holds it, the recorded category is `Unknown`. All 28 rows agree
//!   under that rule, and [`Drive::buckets`] is the evidence.
//! - **The door's own ack.** The recorded request is reliable, so `handle_packet`
//!   pushes its sequence into `pending_acks` and a later `maintain` would emit a
//!   `PacketAck`. The pin queues one too -- `LLUDPServer.PacketReceived`
//!   enqueues the sequence of every ordinary reliable packet at 1380, and
//!   `SendAcks` emits it with the next periodic send -- but it queues it in the
//!   transport, and the oracle enters the reference at
//!   `LLClientView.ProcessInPacket` (12990), below it, so the recording never
//!   holds an ack. The replay clears `pending_acks` after the request to put the
//!   two entries back into line and asserts that neither door left a `PacketAck`
//!   or a `StartPingCheck` behind, so a stray one cannot be filtered out of the
//!   wire unnoticed.
//! - **The seat at the door.** The seat stands in for the scene's presence, and
//!   where it is read depends on the leg. The home leg reads it once, at the
//!   door (`teleport_home`'s `(Some(home), Some(tx))`), so `home-no-presence`
//!   installs none and the guard answers before `GetGridUserInfo`; the landmark
//!   leg reads the asset at 10717 **before** the hand-off at 10754 and reads the
//!   seat again on the way back, so `landmark-no-presence` installs one and
//!   removes it before the queue is served, and the asset read's answer lands on
//!   a closed channel. The third case the rule turns on, `map-client-inactive`,
//!   is the recorded `active` word: `ServiceThrottleModule` reads `client.IsActive`
//!   at 109 before the grid is asked, and the seat is the same test here.
//!
//! Floats are compared as the IEEE-754 bit patterns the fixture records, most
//! significant byte first, the way `landmark_oracle_tests.rs` in ferroan-scene
//! spells them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_protocol::msgs::{
    MapBlockReply, PacketAck, RegionHandleRequest, RegionIDAndHandleReply, StartPingCheck,
    TeleportFailed, TeleportLandmarkRequest, TeleportLocal, TeleportStart,
};
use ferroan_protocol::{Msg, MsgId, field_str, parse_packet};
use ferroan_scene::landmark_asset::{AssetLandmark, LandmarkDecode, decode_asset_landmark};
use serde_json::Value;
use tokio::sync::mpsc::error::TryRecvError;
use uuid::Uuid;

use super::{FakeIo, LANDMARK_ROUND, captured_config, handle_packet, peer, release_throttled};
use crate::arrival::ArrivalConfig;
use crate::circuit::{
    CircuitExpect, LoginScene, SceneAnswer, SceneCall, SceneDeparture, SceneMove, SceneReply, State,
};
use crate::server_teleport::{
    GridRow, HomeOutcome, HomeSource, HomeUser, LandmarkAssetOutcome, LandmarkAssetSource,
    LandmarkRegionOutcome, LandmarkRegionSource, Read, RegionHandleOutcome, RegionHandleSource,
    ServerTeleportCommand, ServerTeleportHub, home_outcome, landmark_asset_outcome,
    landmark_region_outcome, region_handle_outcome,
};
use crate::source_hop::{
    HopOut, HopPose, HopRequest, SourceHop, destination_corner, region_loc, report_unknown_region,
};
use crate::teleport::{HOME_NO_USER, LANDMARK_NO_ASSET, LANDMARK_NO_REGION, TeleportRegion};
use crate::throttle;

/// How many `drain_hop` frames the hop settle allows. Each command the closure
/// sends is a round trip the circuit answers on its own task, so a miss costs
/// three of them and the bound is room for a slow worker.
const HOP_FRAMES: usize = 64;

/// Yielded frames between two hop drains, so a spawned task reaches its send
/// before the next drain asks for its command.
const HOP_YIELDS: usize = 8;

/// How many single yields the seat's queue is polled through before the wait
/// below. `#[tokio::test]` runs one thread, so a spawned read answers at the
/// first yield and the poll is the fast path.
const SEAT_POLLS: usize = 64;

/// The backstop wait on the seat's queue. The frame's own arm parks on the
/// runtime and so never needs one; a drive has to know when no more commands are
/// coming, and a leg that threw leaves the queue empty forever.
const SEAT_WAIT: Duration = Duration::from_millis(100);

/// How many commands one door's reads answer. A landmark door answers at most
/// twice -- the asset and then the destination -- so the bound is one more than
/// the most a single request can ask for, and it is the frame's own `select` arm
/// that ends the loop, not this.
const SEAT_COMMANDS: usize = 4;

// ---------------------------------------------------------------------------
// The recording
// ---------------------------------------------------------------------------

/// Which viewer door a case arrives on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    /// `TeleportLandmarkRequest` (65), which carries the landmark leg and the
    /// home leg and tells them apart by a nil `Info.LandmarkID`.
    Landmark,
    /// `RegionHandleRequest` (309), the map door.
    Map,
}

/// One service leg's answer. `Throws` is one recorded word with two readings --
/// the pin's exception leaving the handler, and a connector catching it -- and
/// [`Leg::read`] is where the two are told apart.
#[derive(Clone)]
enum Leg<T> {
    Found(T),
    Absent,
    Throws,
}

impl<T: Clone> Leg<T> {
    /// The leg's answer as the [`Read`] a production source reduces: the value
    /// the service answered, the connector's null, or -- on a leg the rig threw
    /// and a connector would have caught -- the outage the region's log carries.
    ///
    /// `Throws` is one recorded word and the two readings of it are the two
    /// fault conditions Q949's discussion keeps apart. The pin's exception left
    /// the handler and `JobEngine.ProcessRequests` caught it per job, so the
    /// viewer heard nothing: `caught == false` panics inside the read's own task
    /// and the leg never answers. A real connector catches its own transport
    /// failure into the null its handler reads (`GridServicesConnector.cs`
    /// 229-248, `AssetServicesConnector.cs` 127-140): `caught == true` returns
    /// [`Read::Outage`] and the handler's own sentence goes out. The first
    /// reading is the recording's verdict and the second is production's, and
    /// [`gap`] names the rows the two tell apart.
    fn read(&self, caught: bool, threw: &AtomicUsize, what: &str) -> Read<T> {
        match self {
            Self::Found(value) => Read::Answered(value.clone()),
            Self::Absent => Read::Null,
            Self::Throws => {
                threw.fetch_add(1, Ordering::AcqRel);
                if caught {
                    Read::Outage(what.to_owned())
                } else {
                    panic!("{what}");
                }
            }
        }
    }

    /// The leg's answer for a read that does not count, the shape the field
    /// comparisons take.
    fn found(&self) -> Option<&T> {
        match self {
            Self::Found(value) => Some(value),
            _ => None,
        }
    }

    fn threw(&self) -> bool {
        matches!(self, Self::Throws)
    }
}

/// Every answer one case's legs gave.
#[derive(Clone)]
struct Answer {
    asset: Leg<Vec<u8>>,
    user_asset: Leg<Vec<u8>>,
    region: Leg<GridRow>,
    /// `IGridService.GetRegionByPosition`'s answer at the corner the
    /// cross-region leg reduces the destination handle to -- the read
    /// `EntityTransferModule.GetTeleportDestinationRegion` (847-876) makes
    /// before its first guard (795-816) can send anything. Null on all 28 cases,
    /// and recorded rather than inferred: the first generation of this fixture
    /// held the corner's coordinates in `calls` and not the answer, so the
    /// destination leg below could restate the miss the guard produces without
    /// ever having asked.
    position: Leg<GridRow>,
    grid_user: Leg<HomeUser>,
    /// The asset body's own `Type` field. Neither leg reads it, which is what
    /// `the_wrong_type_rows_carry_the_same_landmark_as_the_right_type_ones`
    /// witnesses; it is carried so that witness can name the pair.
    asset_type: Option<String>,
    /// Whether the circuit carries an `AssetServerURI`, the pin's word for
    /// `FindAssetInUserAssetServer`'s precondition.
    uri: bool,
}

impl Answer {
    /// The text the asset door answered with: the first leg when it carried one
    /// and the second when only the user asset server did.
    ///
    /// The second leg is the pin's and not this drive's.
    /// `FindAssetInUserAssetServer` (10763-10780) asks it when the first answers
    /// null, [`StubAssets`] asks only the leg production's source asks, and so on
    /// `landmark-user-asset-server` -- the one row whose second leg carries the
    /// landmark -- the circuit reduces the absent first leg through
    /// [`landmark_asset_outcome`] to [`LandmarkAssetOutcome::Missing`], sends the
    /// miss's own sentence and never asks the grid. The grid call and the
    /// destination belong to the recording, not to the drive: the row's calls
    /// hold the pin's second `Get` and its `GetRegionByUUID`, the drive's holds
    /// one `IAssetService.Get` and the twin's one packet, which is what [`Gap`]'s
    /// `replaces` gives it. So the second-leg arm exists to serve
    /// [`Case::asked_region`], which reads off the recording the region
    /// identifier the pin's own `GetRegionByUUID` call carried in its argument,
    /// and not because the circuit goes on to ask the grid for it.
    fn body(&self) -> Option<&Vec<u8>> {
        match (self.asset.found(), self.user_asset.found()) {
            (Some(text), _) | (_, Some(text)) => Some(text),
            (None, None) => None,
        }
    }

    /// Whether any of the four legs threw.
    fn threw(&self) -> bool {
        self.asset.threw()
            || self.user_asset.threw()
            || self.region.threw()
            || self.grid_user.threw()
    }
}

/// One of the five packets the recording holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Start,
    Local,
    Failed,
    Reply,
    MapBlock,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Start,
        Self::Local,
        Self::Failed,
        Self::Reply,
        Self::MapBlock,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Start => "TeleportStart",
            Self::Local => "TeleportLocal",
            Self::Failed => "TeleportFailed",
            Self::Reply => "RegionIDAndHandleReply",
            Self::MapBlock => "MapBlockReply",
        }
    }

    fn id(self) -> MsgId {
        match self {
            Self::Start => TeleportStart::ID,
            Self::Local => TeleportLocal::ID,
            Self::Failed => TeleportFailed::ID,
            Self::Reply => RegionIDAndHandleReply::ID,
            Self::MapBlock => MapBlockReply::ID,
        }
    }
}

/// One packet the pin recorded, from `sent` or from `buffers`. The two lists do
/// not carry the same fields: `buffers` holds the client, the category and the
/// datagram, and nothing else.
#[derive(Clone)]
struct Expected {
    kind: Kind,
    /// `sent` only: the pin's own packet name and its `65536 + number` type.
    name: Option<String>,
    type_id: Option<u32>,
    category: i32,
    category_name: String,
    length: usize,
    bytes: Vec<u8>,
    agent_id: Option<Uuid>,
    reason: Option<String>,
    reason_bytes: Option<Vec<u8>>,
    flags: u32,
    flag_name: Option<String>,
    location_id: u32,
    position_bits: Vec<String>,
    position: Option<String>,
    look_at_bits: Vec<String>,
    look_at: Option<String>,
    region_id: Option<Uuid>,
    region_handle: Option<u64>,
}

/// One case, read out of the recording.
struct Case {
    name: String,
    door: Door,
    request: Vec<u8>,
    landmark_id: Uuid,
    region_id: Option<Uuid>,
    agent_id: Uuid,
    session_id: Uuid,
    presence: String,
    active: bool,
    answer: Answer,
    calls: Vec<String>,
    sent: Vec<Expected>,
    buffers: Vec<Expected>,
    outcome: String,
}

impl Case {
    /// Whether the landmark leg or the home leg ran: the pin's own test at
    /// `LLClientView.cs` 10709-10751, a nil `Info.LandmarkID`.
    fn home(&self) -> bool {
        self.door == Door::Landmark && self.landmark_id.is_nil()
    }

    /// Whether the seat is there when the request arrives, and whether it is
    /// gone before the seat's queue is served. See the header's last item.
    fn seat_plan(&self) -> (bool, bool) {
        match self.door {
            Door::Map => (self.active, false),
            Door::Landmark if self.home() => (self.active && self.presence != "absent", false),
            Door::Landmark => (self.active, self.presence == "absent"),
        }
    }

    /// The module's own in-transit guard, `EntityTransferModule.cs` 1649 for
    /// the landmark leg and 1715 for the home one.
    fn in_transit(&self) -> bool {
        self.presence == "root-transit"
    }

    /// Every packet the pin left behind, `sent` first and then `buffers`.
    fn expected(&self) -> Vec<Expected> {
        self.sent
            .iter()
            .chain(self.buffers.iter())
            .cloned()
            .collect()
    }

    /// Whether the pin's cross-region leg ran, which is the one row shape that
    /// leaves a map block behind.
    fn hopped(&self) -> bool {
        self.buffers
            .iter()
            .any(|buffer| buffer.kind == Kind::MapBlock)
    }

    /// Whether the circuit reached `teleport_scene`, which the recording
    /// witnesses by the local packet the landing produced.
    fn landed(&self) -> bool {
        self.sent.iter().any(|row| row.kind == Kind::Local)
    }

    /// The region identifier the pin's handler passes to `GetRegionByUUID`,
    /// read off the request and the asset rather than off the answer row: the
    /// landmark's own `RegionID` (1652), the user's `HomeRegionID` (1742) and
    /// the packet's `RequestBlock.RegionID` (`ServiceThrottleModule.cs`
    /// 107-134). Case 11 asks for the landmark's region and the row answers
    /// null, which is the row this rule tells apart from the request's.
    fn asked_region(&self) -> Option<Uuid> {
        match self.door {
            Door::Map => self.region_id,
            Door::Landmark if self.home() => {
                self.answer.grid_user.found().map(|user| user.region_id)
            }
            Door::Landmark => self
                .answer
                .body()
                .and_then(|text| parsed(text).map(|asset| asset.region_id)),
        }
    }

    /// The destination handle the offline tile is cut from: the landmark
    /// asset's for the landmark door and the home row's for the home one. Read
    /// off the recording, not off the circuit.
    fn tile(&self) -> Option<(u16, u16)> {
        let handle = if self.home() {
            self.answer.region.found().map(|row| row.handle)
        } else {
            self.answer
                .body()
                .and_then(|text| parsed(text).map(|asset| asset.region_handle))
        };
        handle.map(region_loc)
    }

    /// How many commands the seat answers, read off the recording: the reads
    /// that ran and answered, in order, and for the landmark door the
    /// destination read only when the call log shows it was reached. The
    /// `absent`-presence landmark row is the one that queues a command and is
    /// never served, because the seat is gone before the queue is drained.
    fn served(&self) -> usize {
        let (at_door, gone) = self.seat_plan();
        if !at_door || gone {
            return 0;
        }
        match self.door {
            Door::Map => usize::from(!self.answer.region.threw()),
            Door::Landmark if self.home() => usize::from(
                !self.in_transit() && !self.answer.grid_user.threw() && !self.answer.region.threw(),
            ),
            Door::Landmark => {
                if self.answer.asset.threw() {
                    0
                } else if self
                    .calls
                    .iter()
                    .any(|call| call.starts_with("IGridService.GetRegionByUUID"))
                {
                    if self.answer.region.threw() { 1 } else { 2 }
                } else {
                    1
                }
            }
        }
    }
}

/// The section's own words, which the drive reads as world setup.
struct Setup {
    scope: Uuid,
    uri: String,
    own_handle: u64,
    world_x: u32,
    world_y: u32,
    size_x: f32,
    size_y: f32,
    circuit_code: u32,
    region_id: Uuid,
    /// The viewer pair the first door-65 row names. Packet 309 carries one
    /// block with one field and so names no viewer at all;
    /// `the_recording_holds_two_doors_and_four_services` asserts the two pairs
    /// the door-65 rows carry.
    viewer: (Uuid, Uuid),
}

fn round() -> Value {
    serde_json::from_str(LANDMARK_ROUND).expect("the landmark fixture parses")
}

fn section(value: &Value) -> &Value {
    let section = &value["lookupOutcomes"];
    assert!(
        section.is_object(),
        "the fixture carries a lookupOutcomes section"
    );
    section
}

fn rows(value: &Value) -> &[Value] {
    value["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the section carries cases"))
}

fn every_case(value: &Value) -> Vec<Case> {
    rows(section(value))
        .iter()
        .map(|row| one_case(row, value))
        .collect()
}

fn one_case(row: &Value, value: &Value) -> Case {
    let name = string(row, "name").to_owned();
    let door = match row["door"].as_str().expect("a recorded door") {
        "teleportLandmarkRequest" => Door::Landmark,
        "regionHandleRequest" => Door::Map,
        other => panic!("the recording carries no door {other} for {name}"),
    };
    assert_eq!(
        row["doorPacket"].as_u64().expect("a recorded door packet"),
        door_packet(door),
        "{name}: the row's door packet is the packet its door reads"
    );
    let request = &row["request"];
    assert!(request.is_object(), "{name}: a case carries its request");
    let landmark_id = match door {
        Door::Landmark => Some(uuid_of(string(request, "landmarkId"), "landmarkId")),
        Door::Map => None,
    };
    // The map door's row carries no agent or session: packet 309 has one block
    // with one field, and the viewer comes from the circuit.
    let (agent_id, session_id) = match (request.get("agentId"), request.get("sessionId")) {
        (Some(_), Some(_)) => (
            uuid_of(string(request, "agentId"), "agentId"),
            uuid_of(string(request, "sessionId"), "sessionId"),
        ),
        (None, None) if door == Door::Map => viewer_of(rows(section(value))),
        _ => panic!("{name}: the request carries half a viewer pair"),
    };
    let answer = row["answer"]
        .as_object()
        .unwrap_or_else(|| panic!("{name}: a case carries its answer"));
    let sent: Vec<Expected> = row["sent"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: a case carries its sent list"))
        .iter()
        .map(sent_row)
        .collect();
    let buffers: Vec<Expected> = row["buffers"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: a case carries its buffers list"))
        .iter()
        .map(buffer_row)
        .collect();
    Case {
        name,
        door,
        request: unhex(string(request, "bytes")),
        landmark_id: landmark_id.unwrap_or(Uuid::nil()),
        region_id: match door {
            Door::Map => Some(uuid_of(string(request, "regionId"), "regionId")),
            Door::Landmark => None,
        },
        agent_id,
        session_id,
        presence: string(row, "presence").to_owned(),
        active: row["active"]
            .as_bool()
            .expect("the case carries its active word"),
        answer: Answer {
            asset: asset_leg(&answer["asset"]),
            user_asset: asset_leg(&answer["userAsset"]),
            region: region_leg(&answer["region"], &answer["regionThrows"]),
            // The cross-region leg's own answer, read by the same parser as the
            // region's and with a false throw word: `Spec` arranges none on this
            // leg and the oracle's dispatch answers the row before anything here
            // can unwind.
            position: region_leg(&answer["position"], &Value::Bool(false)),
            grid_user: grid_user_leg(&answer["gridUser"], &answer["gridUserThrows"]),
            asset_type: string_or_null(&answer["asset"], "type"),
            uri: row["assetServerUri"]
                .as_bool()
                .expect("the case carries its asset server word"),
        },
        calls: strings(&row["calls"]),
        sent,
        buffers,
        outcome: string(row, "outcome").to_owned(),
    }
}

/// The packet number of a door, as the recording spells it: the protocol's own
/// message number, which [`MsgId`] carries and exposes no accessor for.
fn door_packet(door: Door) -> u64 {
    u64::from(
        low(match door {
            Door::Landmark => TeleportLandmarkRequest::ID,
            Door::Map => RegionHandleRequest::ID,
        })
        .expect("a door names a Low message"),
    )
}

/// The viewer pair the first door-65 row names.
fn viewer_of(rows: &[Value]) -> (Uuid, Uuid) {
    for row in rows {
        if row["doorPacket"].as_u64() != Some(door_packet(Door::Landmark)) {
            continue;
        }
        let request = &row["request"];
        return (
            uuid_of(string(request, "agentId"), "agentId"),
            uuid_of(string(request, "sessionId"), "sessionId"),
        );
    }
    panic!("the section carries a door-65 row")
}

fn setup_of(value: &Value) -> Setup {
    let section = section(value);
    let (world_x, world_y) = pair(string(section, "worldLoc"));
    let (size_x, size_y) = pair(string(section, "regionSize"));
    let (tile_x, tile_y) = pair(string(section, "tile"));
    assert_eq!(
        (tile_x, tile_y),
        (world_x / 256, world_y / 256),
        "the section's tile is its world location over 256"
    );
    assert_eq!(
        section["mtu"]
            .as_u64()
            .expect("the recorded MTU is a number"),
        ferroan_protocol::packet::MTU as u64,
        "the section's MTU is the protocol's own"
    );
    Setup {
        scope: uuid_of(string(section, "scopeId"), "scopeId"),
        uri: string(section, "userAssetServer").to_owned(),
        own_handle: handle_of(string(section, "ownHandle")),
        world_x: u32::try_from(world_x).expect("a world location fits a u32"),
        world_y: u32::try_from(world_y).expect("a world location fits a u32"),
        size_x: size_x as f32,
        size_y: size_y as f32,
        circuit_code: string(section, "circuitCode")
            .parse()
            .expect("the recorded circuit code is a number"),
        region_id: uuid_of(string(section, "region"), "region"),
        viewer: viewer_of(rows(section)),
    }
}

/// A body the recording holds: `Leg::Found` for the text and for the null the
/// decoder reads as the empty text, and `Leg::Throws` for the leg that left the
/// handler. A case whose door never reads the asset carries `null` rather than a
/// leg, and `null` is the same answer as an absent one: neither leg is reached.
fn asset_leg(value: &Value) -> Leg<Vec<u8>> {
    if value.is_null() {
        return Leg::Absent;
    }
    match value["kind"].as_str().expect("a recorded asset kind") {
        "found" => {
            let body = match value["dataKind"].as_str().expect("a recorded data kind") {
                "text" => string(value, "text").as_bytes().to_vec(),
                // `AssetLandmark.InternData` 66 decodes a null `Data` as the
                // empty text, the walk finds no `region_id` and throws, so the
                // null reaches the decoder as an empty body.
                "null" => Vec::new(),
                other => panic!("the recording carries no body kind {other}"),
            };
            Leg::Found(body)
        }
        "absent" => {
            assert!(
                value["dataKind"].is_null() && value["text"].is_null(),
                "an absent asset carries no body"
            );
            Leg::Absent
        }
        "throws" => {
            assert!(value["text"].is_null(), "a throwing asset carries no body");
            Leg::Throws
        }
        other => panic!("the recording carries no asset kind {other}"),
    }
}

fn region_leg(value: &Value, throws: &Value) -> Leg<GridRow> {
    if throws.as_bool().expect("a recorded region throw word") {
        return Leg::Throws;
    }
    if value.is_null() {
        return Leg::Absent;
    }
    Leg::Found(GridRow {
        region_id: uuid_of(string(value, "regionId"), "regionId"),
        handle: handle_of(string(value, "regionHandleBits")),
        world_x: u32::try_from(number(value, "regionLocX")).expect("a region location fits a u32"),
        world_y: u32::try_from(number(value, "regionLocY")).expect("a region location fits a u32"),
        size_x: size(value, "regionSizeX"),
        size_y: size(value, "regionSizeY"),
    })
}

fn grid_user_leg(value: &Value, throws: &Value) -> Leg<HomeUser> {
    if throws.as_bool().expect("a recorded grid user throw word") {
        return Leg::Throws;
    }
    if value.is_null() {
        return Leg::Absent;
    }
    Leg::Found(HomeUser {
        region_id: uuid_of(string(value, "homeRegionId"), "homeRegionId"),
        position: bits(value, "homePositionBits"),
        look_at: bits(value, "homeLookAtBits"),
    })
}

fn sent_row(row: &Value) -> Expected {
    let bytes = unhex(string(row, "bytes"));
    let kind = kind_of(&bytes);
    assert_eq!(
        row["length"].as_u64().expect("a recorded length") as usize,
        bytes.len(),
        "a {} row's own length is its bytes",
        kind.name()
    );
    Expected {
        kind,
        name: Some(string(row, "name").to_owned()),
        type_id: Some(row["type"].as_u64().expect("a recorded type") as u32),
        category: row["category"].as_i64().expect("a recorded category") as i32,
        category_name: string(row, "categoryName").to_owned(),
        length: bytes.len(),
        bytes,
        agent_id: optional_uuid(row, "agentId"),
        reason: row["reason"].as_str().map(str::to_owned),
        reason_bytes: row["reasonBytes"].as_str().map(unhex),
        flags: row["flags"].as_u64().expect("a recorded flags") as u32,
        flag_name: row["flagName"].as_str().map(str::to_owned),
        location_id: row["locationId"].as_u64().expect("a recorded location id") as u32,
        position_bits: optional_strings(row, "positionBits"),
        position: row["position"].as_str().map(str::to_owned),
        look_at_bits: optional_strings(row, "lookAtBits"),
        look_at: row["lookAt"].as_str().map(str::to_owned),
        region_id: optional_uuid(row, "regionId"),
        region_handle: row["regionHandleBits"].as_str().map(handle_of),
    }
}

fn buffer_row(row: &Value) -> Expected {
    let bytes = unhex(string(row, "bytes"));
    let kind = kind_of(&bytes);
    assert_eq!(
        row["dataLength"].as_u64().expect("a recorded data length") as usize,
        bytes.len(),
        "a {} buffer's own length is its bytes",
        kind.name()
    );
    assert_eq!(
        string(row, "client"),
        "viewer",
        "the buffer belongs to the viewer the request came from"
    );
    Expected {
        kind,
        name: None,
        type_id: None,
        category: row["category"].as_i64().expect("a recorded category") as i32,
        category_name: string(row, "categoryName").to_owned(),
        length: bytes.len(),
        bytes,
        agent_id: None,
        reason: None,
        reason_bytes: None,
        flags: 0,
        flag_name: None,
        location_id: 0,
        position_bits: Vec::new(),
        position: None,
        look_at_bits: Vec::new(),
        look_at: None,
        region_id: None,
        region_handle: None,
    }
}

fn kind_of(bytes: &[u8]) -> Kind {
    let packet = parse_packet(bytes).expect("a recorded datagram parses");
    Kind::ALL
        .into_iter()
        .find(|kind| packet.id == kind.id())
        .unwrap_or_else(|| panic!("the recording holds a packet this replay does not decode"))
}

/// A body the recording holds, decoded. `NoRegionId` and `NoLocalPos` are one
/// answer at this door: `AssetLandmark` throws `FormatException` for both and
/// the handler's catch at 10743 sends one sentence.
fn parsed(text: &[u8]) -> Option<AssetLandmark> {
    match decode_asset_landmark(text) {
        LandmarkDecode::Parsed(asset) => Some(asset),
        LandmarkDecode::NoRegionId | LandmarkDecode::NoLocalPos => None,
    }
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the recorded hex carries a half byte"
    );
    (0..text.len() / 2)
        .map(|byte| u8::from_str_radix(&text[byte * 2..byte * 2 + 2], 16).expect("a hex byte pair"))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn string<'a>(value: &'a Value, field: &str) -> &'a str {
    value[field]
        .as_str()
        .unwrap_or_else(|| panic!("the recorded {field} is a string"))
}

fn string_or_null(value: &Value, field: &str) -> Option<String> {
    value[field].as_str().map(str::to_owned)
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("the recorded list is an array"))
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .expect("a recorded entry is a string")
                .to_owned()
        })
        .collect()
}

fn optional_strings(value: &Value, field: &str) -> Vec<String> {
    match &value[field] {
        Value::Null => Vec::new(),
        list => strings(list),
    }
}

fn uuid_of(value: &str, field: &str) -> Uuid {
    Uuid::parse_str(value)
        .unwrap_or_else(|error| panic!("the recorded {field} {value} parses: {error}"))
}

fn optional_uuid(value: &Value, field: &str) -> Option<Uuid> {
    value[field].as_str().map(|text| uuid_of(text, field))
}

/// One of the row's own numbers: a world location, which is metres on the grid
/// and never more than `u32` holds.
fn number(value: &Value, field: &str) -> u64 {
    value[field]
        .as_u64()
        .unwrap_or_else(|| panic!("the recorded {field} is a number"))
}

/// One of the row's sizes, which the recording writes as a number and the
/// rectangle carries as a float.
fn size(value: &Value, field: &str) -> f32 {
    let width = value[field]
        .as_f64()
        .unwrap_or_else(|| panic!("the recorded {field} is a number"));
    // A region is 256 m or a multiple of it, so the widening loses nothing and
    // the pin's own `(float)` cast is this cast.
    width as f32
}

fn handle_of(text: &str) -> u64 {
    u64::from_str_radix(text, 16)
        .unwrap_or_else(|error| panic!("the recorded handle {text} parses: {error}"))
}

/// One IEEE-754 pattern. Eight hex digits where a handle carries sixteen, and
/// the two never share a reader: a handle is a location and a pattern is a
/// float, and a `u64` here would not compile into `from_bits` anyway.
fn pattern(text: &str) -> u32 {
    u32::from_str_radix(text, 16)
        .unwrap_or_else(|error| panic!("the recorded bit pattern {text} parses: {error}"))
}

/// Three big-endian IEEE-754 patterns, the spelling
/// `landmark_oracle_tests.rs` in ferroan-scene uses.
fn bits(value: &Value, field: &str) -> [f32; 3] {
    let entries = value[field]
        .as_array()
        .unwrap_or_else(|| panic!("the recorded {field} is an array"));
    assert_eq!(
        entries.len(),
        3,
        "the recorded {field} carries three patterns"
    );
    let mut out = [0.0f32; 3];
    for (slot, entry) in out.iter_mut().zip(entries) {
        *slot = f32::from_bits(pattern(entry.as_str().expect("a recorded bit pattern")));
    }
    out
}

fn pair(text: &str) -> (i64, i64) {
    let mut halves = text.split(',');
    let (Some(x), Some(y), None) = (halves.next(), halves.next(), halves.next()) else {
        panic!("the recorded pair {text} carries two numbers");
    };
    let one = |half: &str| -> i64 {
        half.parse()
            .unwrap_or_else(|error| panic!("the recorded pair {text} parses: {error}"))
    };
    (one(x), one(y))
}

// ---------------------------------------------------------------------------
// The one rule a private module holds
// ---------------------------------------------------------------------------
//
// This section held four. Three of them -- `handle_world`, `grid_corner` and
// the corner reduction that used both -- were ferroan-region's private
// `source_hop` functions restated here so that the destination leg could log
// the call the pin logged. They moved to `crate::source_hop`, where production
// runs them too: `EntityTransferModule.GetTeleportDestinationRegion` (847-876
// at Pin10) reduces a destination handle and the position's own offset to the
// corner `IGridService.GetRegionByPosition` is asked about, and a replay that
// restates that reduction instead of calling it can log a corner production
// would never have asked about, or ask about a different one on the legacy-HG
// path where y is zero and the position does not ride along.
//
// `flatten_look` is the one left, because `crates/ferroan-scene/src/lib.rs`
// declares `mod frame;` privately and the dependency runs the other way.

/// `TerrainFrame`'s `flatten_look`, reached from `Request::Teleport` at
/// `frame.rs` 19174 and carried out by `TeleportStored` at 19240. Restated
/// because `crates/ferroan-scene/src/lib.rs` declares `mod frame;` privately.
fn flatten_look(mut look_at: [f32; 3]) -> [f32; 3] {
    look_at[2] = 0.0;
    if look_at[0].abs() < 0.01 && look_at[1].abs() < 0.01 {
        look_at[0] = 1.0;
        look_at[1] = 0.0;
    }
    look_at
}

/// The pin's `TeleportFlags` names, in the order the two recorded words list
/// them. Every bit the circuit sets has one, and an unknown bit fails here
/// rather than dropping out of the name.
const FLAG_NAMES: &[(u32, &str)] = &[
    (1 << 1, "SetLastToTarget"),
    (1 << 3, "ViaLandmark"),
    (1 << 4, "ViaLocation"),
    (1 << 5, "ViaHome"),
    (1 << 9, "Godlike"),
    (1 << 13, "IsFlying"),
];

fn flag_name(flags: u32) -> Option<String> {
    if flags == 0 {
        return None;
    }
    let mut names = Vec::new();
    let mut rest = flags;
    for (bit, name) in FLAG_NAMES {
        if flags & bit != 0 {
            names.push(*name);
            rest &= !bit;
        }
    }
    assert_eq!(rest, 0, "every set bit of {flags:#x} has a recorded name");
    Some(names.join(", "))
}

/// The message number of a `Low` id, which is what every packet the recording
/// holds carries. `MsgId` has no numeric accessor, so the variant is the only
/// way to recover it, and a `High` or `Medium` id answers nothing rather than a
/// guessed number.
fn low(id: MsgId) -> Option<u32> {
    match id {
        MsgId::Low(number) => Some(u32::from(number)),
        MsgId::Medium(_) | MsgId::High(_) => None,
    }
}

// ---------------------------------------------------------------------------
// The stubs
// ---------------------------------------------------------------------------

/// One log, service calls or scene posts, in order.
#[derive(Clone, Default)]
struct Recorder {
    log: Arc<Mutex<Vec<String>>>,
}

impl Recorder {
    fn note(&self, entry: String) {
        self.log
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(entry);
    }

    fn entries(&self) -> Vec<String> {
        self.log
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

/// `m_assetService.Get` (`LLClientView.cs` 10717), the one read production's
/// [`GridLandmarkAssetSource`] makes.
///
/// The pin's handler runs a second read when the first answers null:
/// `FindAssetInUserAssetServer` (10763-10780) asks the client's own asset
/// service through the three-argument `Get`, and the fixture holds that leg on
/// two rows. This stub does not ask it, and that is Q949's first fix rather
/// than an omission. A stub that made a call production's source does not make
/// would keep the call log exact on a row production answers differently, which
/// is how the replay came to pass while the viewer heard the wrong sentence; so
/// the stub asks what the source asks, and the gap the second leg leaves is
/// reported by [`gap`] and not absorbed here.
struct StubAssets {
    asset: Leg<Vec<u8>>,
    recorder: Recorder,
    threw: Arc<AtomicUsize>,
    /// Whether a leg the rig threw answers the outage instead of unwinding: the
    /// pin's reading and production's, see [`Leg::read`].
    caught: bool,
}

impl StubAssets {
    fn ask(&self, landmark_id: Uuid) -> Read<Vec<u8>> {
        self.recorder
            .note(format!("IAssetService.Get(\"{landmark_id}\")"));
        self.asset.read(
            self.caught,
            &self.threw,
            "the asset service threw at 10717, outside the try at 10742, so the \
             exception leaves HandleTeleportLandmarkRequest and \
             JobEngine.ProcessRequests catches it",
        )
    }
}

impl LandmarkAssetSource for StubAssets {
    fn landmark_asset(
        &self,
        landmark_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkAssetOutcome> + Send + '_>> {
        Box::pin(async move {
            // The decision, and production's: `landmark_asset_outcome` is the
            // reduction `GridLandmarkAssetSource` answers its caller with, over
            // the one leg this source asks. The replay used to carry a second
            // copy of it, which is how one run could answer a body that decodes
            // and a null two different ways.
            landmark_asset_outcome(landmark_id, self.ask(landmark_id))
        })
    }
}

/// A grid row read for its handle alone, which is what the two sources that do
/// not reduce a rectangle ask for: the map door's `RegionHandleSource` and the
/// home leg's second read. The row, the null and the outage all carry through.
fn map_handle(answer: Read<GridRow>) -> Read<u64> {
    match answer {
        Read::Answered(row) => Read::Answered(row.handle),
        Read::Null => Read::Null,
        Read::Outage(text) => Read::Outage(text),
    }
}

/// `IGridService.GetRegionByUUID` through both doors that ask it:
/// `EntityTransferModule.RequestTeleportLandmark` (1652) for the destination row
/// and `TeleportHome` (1742) for the home one, and
/// `ServiceThrottleModule.OnRegionHandleRequest` (107-134) for the map door.
#[derive(Clone)]
struct StubGrid {
    region: Leg<GridRow>,
    scope: Uuid,
    recorder: Recorder,
    threw: Arc<AtomicUsize>,
    caught: bool,
}

impl StubGrid {
    fn asked(&self, region_id: Uuid) {
        self.recorder.note(format!(
            "IGridService.GetRegionByUUID({}, {region_id})",
            self.scope
        ));
    }

    fn row(&self, asked: Uuid) -> Read<GridRow> {
        let answer = self.region.read(
            self.caught,
            &self.threw,
            "GetRegionByUUID threw and nothing between it and the packet engine \
             caught, so the handler's own sentence is never reached",
        );
        if let Read::Answered(row) = &answer {
            assert_eq!(
                row.region_id, asked,
                "the row answered is the row that was asked for"
            );
        }
        answer
    }

    /// The row as the handle read, which is what the map door's source asks
    /// [`GridClient::region_handle_by_uuid`] for: the same reply, read for its
    /// handle alone and not for its rectangle.
    fn row_handle(&self, asked: Uuid) -> Read<u64> {
        map_handle(self.row(asked))
    }
}

impl LandmarkRegionSource for StubGrid {
    fn region_by_uuid(
        &self,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = LandmarkRegionOutcome> + Send + '_>> {
        Box::pin(async move {
            self.asked(region_id);
            // The decision, and `GridLandmarkSource`'s: a row is `Found` with
            // the handle it carries and the rectangle the landmark's own position
            // is reduced against, a null is the miss at 1653.
            landmark_region_outcome(region_id, self.row(region_id))
        })
    }
}

impl RegionHandleSource for StubGrid {
    fn region_handle(
        &self,
        scope: Uuid,
        region_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = RegionHandleOutcome> + Send + '_>> {
        Box::pin(async move {
            assert_eq!(scope, self.scope, "the map door passes the null scope");
            self.asked(region_id);
            // The decision, and `GridRegionHandleSource`'s:
            // `ServiceThrottleModule` 127-128 sends the reply only for a row that
            // answered and a handle that is not zero, so a held row, a zero handle
            // and a null are one silence. This stub used to carry that test
            // itself, which is the control Q949's first fix names -- deleting the
            // production guard left every replay row green, because the row the
            // map door answered here was reduced by this file and not by the
            // region's source.
            region_handle_outcome(region_id, self.row_handle(region_id))
        })
    }
}

/// `EntityTransferModule.TeleportHome`'s two reads (1722, 1742), which the
/// region's home source makes and answers as one [`HomeOutcome`].
struct StubHome {
    grid_user: Leg<HomeUser>,
    region: Leg<GridRow>,
    scope: Uuid,
    recorder: Recorder,
    threw: Arc<AtomicUsize>,
    caught: bool,
}

impl StubHome {
    /// The second read, as the handle the first named: `TeleportHome` asks
    /// `GetRegionByUUID(UUID.Zero, uinfo.HomeRegionID)` at 1742 and reads
    /// `regionInfo.RegionHandle` at 1753, so the row's rectangle is not its.
    fn home_row(&self, asked: Uuid) -> Read<u64> {
        let answer = self.region.read(
            self.caught,
            &self.threw,
            "GetRegionByUUID threw on the home leg",
        );
        if let Read::Answered(row) = &answer {
            assert_eq!(
                row.region_id, asked,
                "the row answered is the row that was asked for"
            );
        }
        map_handle(answer)
    }
}

impl HomeSource for StubHome {
    fn home(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>> {
        Box::pin(async move {
            // The two reads and the three refusals between them are
            // `home_outcome`'s and not written out here, as
            // [`GridHomeSource`]'s are not: the first leg answers a [`HomeUser`]
            // or the connector's null, and the second is reached only for a home
            // region the first named.
            home_outcome(
                agent,
                async move {
                    self.recorder
                        .note(format!("IGridUserService.GetGridUserInfo(\"{agent}\")"));
                    self.grid_user.read(
                        self.caught,
                        &self.threw,
                        "GetGridUserInfo threw, the packet engine swallowed it and \
                         TeleportHome left uncaught",
                    )
                },
                move |region_id| async move {
                    self.recorder.note(format!(
                        "IGridService.GetRegionByUUID({}, {region_id})",
                        self.scope
                    ));
                    self.home_row(region_id)
                },
            )
            .await
        })
    }
}

/// The posts this replay reaches: the landing `teleport_scene` forwards and the
/// departure `begin_hop_for` asks for. The variant's own name is what is
/// recorded, so a post this stub does not handle is still witnessed rather than
/// answered blind.
fn scene(posts: Recorder) -> LoginScene {
    Arc::new(move |agent: Uuid, call: SceneCall| {
        posts.note(format!(
            "{}({agent})",
            format!("{call:?}")
                .split(['(', ' '])
                .next()
                .expect("a scene call names itself")
        ));
        match call {
            SceneCall::Teleport(request) => {
                let moved = SceneMove {
                    position: request.position,
                    look_at: flatten_look(request.look_at),
                    flags: request.flags,
                };
                SceneAnswer::Ready(Ok(SceneReply::Moved(moved)))
            }
            SceneCall::Departure => SceneAnswer::Ready(Ok(SceneReply::Departure(SceneDeparture {
                flying: false,
                pose: HopPose::default(),
                attachments: Vec::new(),
            }))),
            _ => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        }
    })
}

/// `SourceHop`'s destination leg, standing in for the region's `perform`.
///
/// Three parts of it are the region's and none is a restatement.
/// [`destination_corner`] reduces the handle and the position exactly as
/// `GetTeleportDestinationRegion` (847-876 at Pin10) does, so the call logged
/// is the call production would log -- the same corner, and no call at all on
/// the legacy-HG path where y is zero. `answer.position` is the recording's own
/// answer to that call rather than a conclusion drawn from the call's shape.
/// And [`report_unknown_region`] is the region's own miss branch, so the failure
/// and the offline tile are the two packets production sends and not two this
/// replay builds to match what the recording happened to hold: before Q949's
/// review found the answer missing from the fixture, a hop that stopped sending
/// the tile at all would still have passed.
fn hop(
    recorder: Recorder,
    scope: Uuid,
    answer: Leg<GridRow>,
    seen: Arc<AtomicUsize>,
    running: Arc<AtomicUsize>,
) -> SourceHop {
    SourceHop::new(move |request: HopRequest, out: HopOut| {
        let recorder = recorder.clone();
        let answer = answer.clone();
        let running = Arc::clone(&running);
        seen.fetch_add(1, Ordering::AcqRel);
        running.fetch_add(1, Ordering::AcqRel);
        Box::pin(async move {
            if let Some(corner) = destination_corner(request.region_handle, request.position) {
                recorder.note(format!(
                    "IGridService.GetRegionByPosition({scope}, {x}, {y})",
                    x = corner.x,
                    y = corner.y
                ));
            }
            // The recorded answer to the call above. Null on all 28 cases and on
            // both rows that reach it, which is the whole of what those two
            // witness: the connector's null is what `EntityTransferModule.cs`
            // 795 tests, and the guard's two packets go out at 801 and 814. An
            // outage takes the same miss, because the region's `locate` folds a
            // failed grid read into the same `None`.
            let read = match answer {
                Leg::Found(row) => Read::Answered(row),
                Leg::Absent => Read::Null,
                Leg::Throws => Read::Outage("GetRegionByPosition threw".to_owned()),
            };
            match read {
                Read::Answered(row) => panic!(
                    "a recorded position row {region} would need the rest of the \
                     region's destination leg and no case arranges one",
                    region = row.region_id
                ),
                Read::Null | Read::Outage(_) => {
                    report_unknown_region(&out, request.agent_id, request.region_handle).await;
                }
            }
            running.fetch_sub(1, Ordering::AcqRel);
        })
    })
}

// ---------------------------------------------------------------------------
// The drive
// ---------------------------------------------------------------------------

/// Everything one case's drive produced.
struct Drive {
    /// Every datagram the circuit put on the wire, in order, the pings and the
    /// acks taken out and counted.
    datagrams: Vec<Vec<u8>>,
    /// How many `StartPingCheck` and `PacketAck` datagrams were taken out.
    pings: usize,
    acks: usize,
    /// Which throttle bucket each queued payload came from, keyed by the masked
    /// framing it will leave in.
    buckets: HashMap<Vec<u8>, usize>,
    /// The service calls and the scene posts, each in order.
    calls: Vec<String>,
    posts: Vec<String>,
    /// How many commands the seat answered.
    served: usize,
    /// The hop closure's own counters.
    hops_seen: usize,
    hops_running: usize,
    /// The four read counters, all read back to zero.
    reads: (usize, usize, usize, usize),
    /// How many legs threw.
    threw: usize,
    /// Whether the drive left the circuit in transit.
    transit: bool,
}

/// A datagram with its sequence number zeroed, which is the only part of a
/// packet the circuit and the pin cannot agree on.
fn masked(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    // `[flags u8][sequence u32 big-endian at 1..5][extra length u8]`.
    out[1..5].copy_from_slice(&[0, 0, 0, 0]);
    out
}

fn category_name(bucket: usize) -> &'static str {
    match bucket {
        throttle::RESEND => "Resend",
        throttle::LAND => "Land",
        throttle::WIND => "Wind",
        throttle::TASK => "Task",
        throttle::ASSET => "Asset",
        other => panic!("the circuit queued on bucket {other}"),
    }
}

/// The four outboxes and the held land replies beside them: `take_held_land`
/// moves a held reply into `pending_land` and nothing else releases it.
fn queued(state: &State) -> Vec<(usize, crate::circuit::Payload)> {
    let mut out = Vec::new();
    for payload in state.pending_land.iter() {
        out.push((throttle::LAND, payload.clone()));
    }
    for held in state.held_land.iter() {
        for payload in held.0.iter() {
            out.push((throttle::LAND, payload.clone()));
        }
    }
    if let Some(payload) = state.pending_wind.as_ref() {
        out.push((throttle::WIND, payload.clone()));
    }
    for payload in state.pending_task.iter() {
        out.push((throttle::TASK, payload.clone()));
    }
    for payload in state.pending_asset.iter() {
        out.push((throttle::ASSET, payload.clone()));
    }
    out
}

async fn idle(frames: usize) {
    for _ in 0..frames {
        tokio::task::yield_now().await;
    }
}

/// The seat's next command. How many steps a read takes is not a fact the
/// recording holds, so the queue is polled rather than counted, and the wait at
/// the end is for the rows whose read never answers. Three ways to no command
/// meet here and all three are the same `None`: the frame dropped the seat, the
/// channel closed, or the read ran out of time. The last is the whole of the
/// wait's `unwrap_or_default`: tokio's `recv` answers `Option` and not `Result`,
/// its `RecvError` being deprecated with the note "This type is unused because
/// recv returns an Option", so the timeout yields
/// `Result<Option<ServerTeleportCommand>, Elapsed>` and `Elapsed` falls to `None`
/// through `Option`'s own `Default`.
async fn seat_command(state: &mut State) -> Option<ServerTeleportCommand> {
    for _ in 0..SEAT_POLLS {
        let seat = state.teleport_seat.as_mut()?;
        match seat.rx.try_recv() {
            Ok(command) => return Some(command),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => {}
        }
        idle(1).await;
    }
    let seat = state.teleport_seat.as_mut()?;
    tokio::time::timeout(SEAT_WAIT, seat.rx.recv())
        .await
        .unwrap_or_default()
}

/// The frame's own `select` arm: receive on the seat's queue, serve, and back
/// to the select. The difference is that the frame parks on the runtime and this
/// drive has to know when no more commands are coming, which is the wait inside
/// [`seat_command`]; [`SEAT_COMMANDS`] is the bound beside it.
async fn serve_seat(state: &mut State, io: &FakeIo, expect: &CircuitExpect) -> usize {
    let mut served = 0;
    loop {
        let Some(command) = seat_command(state).await else {
            break;
        };
        served += 1;
        state
            .server_teleport_command(io, peer(), expect, command)
            .await
            .expect("the seat's command is served");
        if served >= SEAT_COMMANDS {
            break;
        }
    }
    served
}

/// Drain the hop until its task has run to the end. Each command is a round trip
/// the circuit answers on its own task, so a miss costs three drains, and the
/// terminal condition is the `Settle` that `SettleOnDrop` queues when the task
/// ends: `in_transit` is the flag it clears.
async fn settle_hops(
    state: &mut State,
    io: &FakeIo,
    seen: &AtomicUsize,
    running: &AtomicUsize,
) -> bool {
    for _ in 0..HOP_FRAMES {
        idle(HOP_YIELDS).await;
        state.drain_hop(io).await.expect("the hop drains");
        if seen.load(Ordering::Acquire) == 0 {
            // No destination leg ran. `begin_hop_for` raises `in_transit` before
            // it spawns, so a case that never reached it -- or one the recorded
            // presence already had in transit -- has nothing to settle.
            return true;
        }
        if running.load(Ordering::Acquire) == 0 && !state.in_transit {
            return true;
        }
    }
    false
}

/// One case driven through the door it arrives on, with `caught` picking which
/// reading of a thrown leg the stubs answer: the pin's, which unwinds inside the
/// read's own task and leaves the viewer nothing, or a connector's, which
/// answers the outage and sends the miss's own sentence. See [`Leg::read`].
async fn replay_with(setup: &Setup, case: &Case, caught: bool) -> Drive {
    let calls = Recorder::default();
    let posts = Recorder::default();
    let threw = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(AtomicUsize::new(0));
    let running = Arc::new(AtomicUsize::new(0));

    let region = TeleportRegion {
        world_x: setup.world_x,
        world_y: setup.world_y,
        size_x: setup.size_x,
        size_y: setup.size_y,
        default_landing: [128.0, 128.0, 30.0],
        half_height: 1.9 / 2.0,
        allow_movement: true,
        godlike: false,
        position: Arc::new(Mutex::new([128.0, 128.0, 25.0])),
    };
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            teleport: Some(region),
            source_hop: Some(hop(
                calls.clone(),
                setup.scope,
                case.answer.position.clone(),
                Arc::clone(&seen),
                Arc::clone(&running),
            )),
            region_handle: setup.own_handle,
            ..ArrivalConfig::default()
        },
    );
    // The seat gate at 7820-7870 is the `UseCircuitCode` path: a circuit that
    // already has its peer is past it, and the recorded request is not one.
    state.peer = Some(peer());
    state.login_scene = Some(scene(posts.clone()));

    let (seated, dropped) = case.seat_plan();
    if seated {
        state.teleport_seat = Some(ServerTeleportHub::new().seat(case.agent_id));
    }
    if case.in_transit() {
        state.in_transit = true;
    }
    let grid = StubGrid {
        region: case.answer.region.clone(),
        scope: setup.scope,
        recorder: calls.clone(),
        threw: Arc::clone(&threw),
        caught,
    };
    state.landmark_source = Some(Arc::new(grid.clone()));
    state.region_handle_source = Some(Arc::new(grid));
    state.landmark_asset_source = Some(Arc::new(StubAssets {
        asset: case.answer.asset.clone(),
        recorder: calls.clone(),
        threw: Arc::clone(&threw),
        caught,
    }));
    state.home_source = Some(Arc::new(StubHome {
        grid_user: case.answer.grid_user.clone(),
        region: case.answer.region.clone(),
        scope: setup.scope,
        recorder: calls.clone(),
        threw: Arc::clone(&threw),
        caught,
    }));
    let reads = [
        Arc::clone(&state.landmark_asset_reads),
        Arc::clone(&state.home_reads),
        Arc::clone(&state.landmark_reads),
        Arc::clone(&state.region_handle_reads),
    ];

    let expect = CircuitExpect {
        agent_id: case.agent_id,
        session_id: case.session_id,
        generation: Uuid::from_u128(3),
        circuit_code: setup.circuit_code,
        region_id: captured_config().region_id,
    };
    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &case.request).await;
    // The header's sixth item, and where the drive enters the reference:
    // `handle_packet` stands in for `LLClientView.ProcessInPacket` (12990), the
    // entryway from the client, and not for the transport above it. The
    // transport is where Pin10 queues an acknowledgement for an ordinary
    // reliable packet -- `LLUDPServer.PacketReceived` at 1380, `PendingAcks`
    // before the packet ever reaches the client -- so entering at
    // `ProcessInPacket` is below it and the drive queues nothing. Ferroan's
    // circuit does both jobs, and `handle` pushes the sequence into
    // `pending_acks` as the transport would have, so the clear puts the two
    // entries back into line. Neither door is an `AckImmediate` packet, and the
    // assertion below keeps a stray acknowledgement from being filtered out of
    // the wire unnoticed.
    state.pending_acks.clear();
    if dropped {
        // `landmark-no-presence`: the serve is over, and with it the seat the
        // destination read would have answered.
        state.teleport_seat = None;
    }
    let served = serve_seat(&mut state, &io, &expect).await;
    let settled = settle_hops(&mut state, &io, &seen, &running).await;
    let buckets: HashMap<Vec<u8>, usize> = queued(&state)
        .into_iter()
        .map(|(bucket, payload)| {
            (
                masked(&crate::circuit::wire(&payload, 0, payload.reliable, false)),
                bucket,
            )
        })
        .collect();
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap().clone();
    let mut datagrams = Vec::new();
    let mut pings = 0;
    let mut acks = 0;
    for bytes in &sent {
        let packet = parse_packet(bytes).expect("a datagram the circuit sent parses");
        if packet.id == StartPingCheck::ID {
            pings += 1;
        } else if packet.id == PacketAck::ID {
            acks += 1;
        } else {
            datagrams.push(bytes.clone());
        }
    }
    assert!(settled, "{}: the destination leg settled", case.name);
    Drive {
        datagrams,
        pings,
        acks,
        buckets,
        calls: calls.entries(),
        posts: posts.entries(),
        served,
        hops_seen: seen.load(Ordering::Acquire),
        hops_running: running.load(Ordering::Acquire),
        reads: (
            reads[0].load(Ordering::Acquire),
            reads[1].load(Ordering::Acquire),
            reads[2].load(Ordering::Acquire),
            reads[3].load(Ordering::Acquire),
        ),
        threw: threw.load(Ordering::Acquire),
        transit: state.in_transit,
    }
}

/// One case driven the way the recording was taken: a leg the rig threw unwinds,
/// which is what the pinned handler's exception did.
async fn replay(setup: &Setup, case: &Case) -> Drive {
    replay_with(setup, case, false).await
}

/// The same case driven the way production's connector answers the same
/// arrangement: the leg is reached, the read returns the outage and the handler's
/// own sentence goes out. [`a_caught_error_answers_the_twin_row`] is the witness.
async fn replay_caught(setup: &Setup, case: &Case) -> Drive {
    replay_with(setup, case, true).await
}

// ---------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------

fn compare(
    name: &str,
    case: &Case,
    expected: &Expected,
    bytes: &[u8],
    buckets: &HashMap<Vec<u8>, usize>,
) {
    let packet = parse_packet(bytes).expect("a datagram the circuit sent parses");
    let framing = masked(bytes);
    assert_eq!(
        packet.id,
        expected.kind.id(),
        "{name}: the pin left a {} and the circuit left {:#?}",
        expected.kind.name(),
        packet.id
    );
    assert_eq!(bytes.len(), expected.length, "{name}: the length");
    assert_eq!(
        framing,
        masked(&expected.bytes),
        "{name}: {} differs\n  recorded {}\n  circuit  {}",
        expected.kind.name(),
        hex(&expected.bytes),
        hex(bytes)
    );
    if let (Some(recorded), Some(number)) = (expected.type_id, low(packet.id)) {
        assert_eq!(
            recorded,
            65536 + number,
            "{name}: the pin's packet type is 65536 plus the message number"
        );
    }
    if let Some(recorded) = &expected.name {
        assert_eq!(
            recorded.as_str(),
            expected.kind.name(),
            "{name}: the pin's own packet name"
        );
    }
    let (category, held) = match buckets.get(&framing).copied() {
        Some(bucket) => (
            i32::try_from(bucket).expect("a bucket number"),
            category_name(bucket),
        ),
        None => (-1, "Unknown"),
    };
    assert_eq!(
        expected.category,
        category,
        "{name}: the pin wrote {} on this {} and the circuit queued it on {}",
        expected.category_name,
        held,
        expected.kind.name()
    );
    assert_eq!(
        expected.category_name, held,
        "{name}: the category's own name"
    );
    fields(name, case, expected, bytes);
}

/// Every field the recording holds for this message, read back off the datagram
/// the circuit sent. The byte comparison above already covers them; these are
/// the ones a divergence has to name.
fn fields(name: &str, case: &Case, expected: &Expected, bytes: &[u8]) {
    let packet = parse_packet(bytes).expect("a datagram the circuit sent parses");
    match expected.kind {
        Kind::Start => {
            let start = packet.decode::<TeleportStart>().expect("a start");
            assert_eq!(
                start.info.teleport_flags, expected.flags,
                "{name}: the flags"
            );
            assert_eq!(
                expected.flag_name.as_deref(),
                flag_name(expected.flags).as_deref(),
                "{name}: the flag names"
            );
        }
        Kind::Local => {
            let local = packet.decode::<TeleportLocal>().expect("a local");
            assert_eq!(
                local.info.agent_id,
                expected.agent_id.expect("an agent"),
                "{name}: the agent"
            );
            assert_eq!(
                local.info.location_id, expected.location_id,
                "{name}: the location id"
            );
            let position = [
                local.info.position.x,
                local.info.position.y,
                local.info.position.z,
            ];
            let look_at = [
                local.info.look_at.x,
                local.info.look_at.y,
                local.info.look_at.z,
            ];
            assert_eq!(
                position,
                floats(&expected.position_bits),
                "{name}: the position"
            );
            assert_eq!(
                look_at,
                floats(&expected.look_at_bits),
                "{name}: the look at"
            );
            assert_eq!(
                local.info.teleport_flags, expected.flags,
                "{name}: the flags"
            );
            assert_eq!(
                expected.flag_name.as_deref(),
                flag_name(expected.flags).as_deref(),
                "{name}: the flag names"
            );
            if let Some(recorded) = &expected.position {
                assert_eq!(
                    recorded,
                    &spelled(&position),
                    "{name}: the position spelled"
                );
            }
            if let Some(recorded) = &expected.look_at {
                assert_eq!(recorded, &spelled(&look_at), "{name}: the look at spelled");
            }
        }
        Kind::Failed => {
            let failed = packet.decode::<TeleportFailed>().expect("a failure");
            assert_eq!(
                failed.info.agent_id,
                expected.agent_id.expect("an agent"),
                "{name}: the agent"
            );
            assert_eq!(
                failed.info.reason.as_slice(),
                expected.reason_bytes.as_deref().expect("a reason"),
                "{name}: the reason bytes, the sentence and its terminator"
            );
            assert_eq!(
                field_str(&failed.info.reason),
                expected.reason.as_deref().expect("a reason"),
                "{name}: the sentence"
            );
            assert!(failed.alert_info.is_empty(), "{name}: no alert block");
        }
        Kind::Reply => {
            let reply = packet.decode::<RegionIDAndHandleReply>().expect("a reply");
            assert_eq!(
                reply.reply_block.region_id,
                expected.region_id.expect("a region"),
                "{name}: the region"
            );
            assert_eq!(
                reply.reply_block.region_handle,
                expected.region_handle.expect("a handle"),
                "{name}: the handle"
            );
        }
        Kind::MapBlock => {
            let block = packet.decode::<MapBlockReply>().expect("a tile");
            assert_eq!(
                block.agent_data.agent_id, case.agent_id,
                "{name}: the agent the tile names"
            );
            assert_eq!(block.agent_data.flags, 0, "{name}: the flags");
            assert_eq!(block.data.len(), 1, "{name}: one tile");
            let tile = &block.data[0];
            assert_eq!(
                (tile.x, tile.y),
                case.tile().expect("the recording names a tile"),
                "{name}: the tile, cut from the destination's own handle"
            );
            assert_eq!(
                tile.access,
                crate::source_hop::MAP_DOWN,
                "{name}: the access byte"
            );
            assert_eq!(tile.region_flags, 0, "{name}: the region flags");
            assert_eq!(tile.water_height, 0, "{name}: the water height");
            assert_eq!(tile.agents, 0, "{name}: the agent count");
            assert!(tile.name.is_empty(), "{name}: the name is empty");
            assert_eq!(tile.map_image_id, Uuid::nil(), "{name}: the image id");
            assert!(
                block.size.is_empty(),
                "{name}: the size block carries no count"
            );
        }
    }
}

fn floats(patterns: &[String]) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (slot, text) in out.iter_mut().zip(patterns) {
        *slot = f32::from_bits(pattern(text));
    }
    out
}

fn spelled(values: &[f32; 3]) -> String {
    values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The scene posts the recording's own consequence implies: a landing posts the
/// `Teleport` that produced the local packet; a hop posts the `Departure` that
/// produced the tile and, because `begin_hop_for` raises the flag on its way in,
/// the `InTransit` the next `maintain` forwards -- which is the `maintain` the
/// release runs, so the post is here and not on the wire; and a failure sentence
/// posts nothing. The `InTransit` pair is the region's own business and is not
/// compared; the post is what witnesses the hop.
fn posts_of(case: &Case) -> Vec<&'static str> {
    if case.landed() {
        vec!["Teleport"]
    } else if case.hopped() {
        vec!["Departure", "InTransit"]
    } else {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// The rows production answers differently
// ---------------------------------------------------------------------------

/// How many service calls production's one-leg asset source makes on a row whose
/// [`Gap`] `replaces` is set: the read at `LLClientView.cs` 10717, and not the
/// pin's retry against the client's own asset service at 10724.
const PRODUCTION_ASSET_CALLS: usize = 1;

/// One row whose recording holds the pin's verdict and production's answer is
/// something else: the row whose recording carries production's expectation, the
/// sentence that arm sends, and whether the drive compares against it.
///
/// Two arrangements put a row on a different answer than the pin left, and both
/// are disclosed where the stub holds them rather than absorbed there.
///
/// **The pin's second asset leg** (`replaces: true`). The pin's handler reads the
/// landmark once (10717) and, when that answers null, asks the client's own
/// asset service through the three-argument `Get`
/// (`FindAssetInUserAssetServer`, 10763-10780) and teleports to what it finds.
/// `GridLandmarkAssetSource` in ferroan-region carries no uri -- `AssetServerURI`
/// is a region configuration field and the trait's one argument is the
/// identifier -- so it asks once and answers `Missing`, which
/// `teleport_landmark_asset_resolved` turns into a `TeleportFailed`. The fixture
/// holds both legs on exactly the two rows whose circuit carries an
/// `AssetServerURI` and whose first leg is absent:
///
/// - `landmark-missing`, whose second leg is absent too. The pin's consequence
///   is the miss's own, so the row names itself as its twin and only the call log
///   moves: two calls recorded, one made.
/// - `landmark-user-asset-server`, whose second leg carries the landmark. The
///   pin's teleport proceeds and production's answers `Missing`, so the whole of
///   the recorded consequence moves -- the third call, the two packets, the
///   landing's post and the seat's second command -- and what production leaves
///   is the miss's own.
///
/// **A leg that threw** (`replaces: false`). The rig's proxy throws straight out
/// of the handler, so the exception leaves it, `JobEngine.ProcessRequests` catches
/// it per job and the viewer hears nothing; a real connector catches its own
/// transport failure into the null its handler reads
/// (`GridServicesConnector.cs` 229-248, `AssetServicesConnector.cs` 127-140).
/// The row's own recording stays the expectation, because the panic **is** the
/// pin's verdict and the row is driven against it; the twin is named so the
/// sentence production sends in the pin's place is compared with the one the
/// pin's own miss recorded, and the seat's count moves with it, because the
/// caught error reaches the seat and is answered and the unwound leg never was.
/// [`a_caught_error_answers_the_twin_row`] drives those four. `map-grid-throws`
/// is the one of them whose wire production matches: the map door suppresses the
/// reply for anything but a row that answered a handle that is not zero, so its
/// `Failed` is the silence the pin left.
#[derive(Clone, Copy)]
struct Gap {
    /// The row whose recording carries production's expectation. Every twin
    /// shares its row's request bytes, landmark identifier, agent, session,
    /// presence and door, so the packets are the same packets and not a near
    /// match, and the expectation stays a recording and not a round trip.
    twin: &'static str,
    /// The production constant the twin's recorded reason must be, and `None`
    /// where production sends nothing and there is no sentence to name.
    reason: Option<&'static str>,
    /// Whether the twin's recording **replaces** the row's own expectation in
    /// [`every_recorded_lookup_outcome_reaches_the_wire_as_the_pin_left_it`].
    replaces: bool,
}

fn gap(name: &str) -> Option<Gap> {
    Some(match name {
        // The second asset leg, and the miss it leaves behind.
        "landmark-missing" => Gap {
            twin: "landmark-missing",
            reason: Some(LANDMARK_NO_ASSET),
            replaces: true,
        },
        "landmark-user-asset-server" => Gap {
            twin: "landmark-missing",
            reason: Some(LANDMARK_NO_ASSET),
            replaces: true,
        },
        // The leg the rig threw and a connector catches.
        "landmark-asset-throws" => Gap {
            twin: "landmark-missing",
            reason: Some(LANDMARK_NO_ASSET),
            replaces: false,
        },
        "landmark-grid-throws" => Gap {
            twin: "landmark-region-not-found",
            reason: Some(LANDMARK_NO_REGION),
            replaces: false,
        },
        "home-grid-user-throws" => Gap {
            twin: "home-grid-user-null",
            reason: Some(HOME_NO_USER),
            replaces: false,
        },
        "map-grid-throws" => Gap {
            twin: "map-unknown",
            reason: None,
            replaces: false,
        },
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// The whole section, case by case: the wire, the service calls, the scene
/// posts, the seat's traffic and the four read counters, each read off the
/// recording and none of them off the circuit.
#[tokio::test]
async fn every_recorded_lookup_outcome_reaches_the_wire_as_the_pin_left_it() {
    let value = round();
    let setup = setup_of(&value);
    let cases = every_case(&value);
    assert_eq!(cases.len(), 28, "the section carries 28 cases");
    for case in &cases {
        let drive = replay(&setup, case).await;

        // The row's own gap, and the row whose recording carries production's
        // expectation. Every expectation below is the twin's on the rows whose
        // gap `replaces`; the call log is the one leg production's source asks on
        // those rows too. See [`Gap`].
        let entry = gap(&case.name);
        let twin = match entry {
            None
            | Some(Gap {
                replaces: false, ..
            }) => case,
            Some(Gap { twin, .. }) => cases
                .iter()
                .find(|row| row.name == twin)
                .unwrap_or_else(|| panic!("{}: the recording carries the twin {twin}", case.name)),
        };
        let calls: &[String] = match entry {
            Some(Gap { replaces: true, .. }) => &case.calls[..PRODUCTION_ASSET_CALLS],
            _ => &case.calls,
        };

        // The wire, position by position.
        let expected = twin.expected();
        assert_eq!(
            drive.datagrams.len(),
            expected.len(),
            "{}: the pin left {} packet(s) and the circuit left {}\n  recorded [{}]\n  circuit  [{}]\n  pings {} acks {}",
            case.name,
            expected.len(),
            drive.datagrams.len(),
            expected
                .iter()
                .map(|row| row.kind.name())
                .collect::<Vec<_>>()
                .join(", "),
            drive
                .datagrams
                .iter()
                .map(|bytes| format!("{:?}", parse_packet(bytes).expect("a datagram parses").id))
                .collect::<Vec<_>>()
                .join(", "),
            drive.pings,
            drive.acks
        );
        // Neither door is an `AckImmediate` packet and no ping is due, so a
        // `PacketAck` or a `StartPingCheck` here would have been filtered out of
        // the wire above unnoticed.
        assert_eq!(drive.acks, 0, "{}: no ack was appended", case.name);
        assert_eq!(drive.pings, 0, "{}: no ping was due", case.name);
        for (index, want) in expected.iter().enumerate() {
            compare(
                &format!("{} packet {index}", case.name),
                twin,
                want,
                &drive.datagrams[index],
                &drive.buckets,
            );
        }

        // The service calls, in the order the pin made them.
        assert_eq!(drive.calls, calls, "{}: the service calls", case.name);

        // The seat's traffic, and the reads it cost.
        assert_eq!(
            drive.served,
            twin.served(),
            "{}: the seat answered",
            case.name
        );
        assert_eq!(
            drive.reads,
            (0, 0, 0, 0),
            "{}: every read freed its slot",
            case.name
        );

        // The legs that threw unwound rather than never started.
        assert_eq!(
            drive.threw > 0,
            case.answer.threw(),
            "{}: the throw was reached",
            case.name
        );

        // The scene posts.
        let posts: Vec<&str> = drive
            .posts
            .iter()
            .map(|entry| entry.split('(').next().expect("a post names itself"))
            .collect();
        assert_eq!(posts, posts_of(twin), "{}: the scene posts", case.name);

        // The hop's own counters, when a hop ran.
        assert_eq!(
            drive.hops_seen,
            usize::from(twin.hopped()),
            "{}: the destination leg ran once",
            case.name
        );
        assert_eq!(drive.hops_running, 0, "{}: the leg ended", case.name);
        assert_eq!(
            drive.transit,
            twin.in_transit(),
            "{}: the transit flag",
            case.name
        );
    }
}

/// The seat's model for a leg that threw, on its own: the read runs, the leg
/// throws inside its own task, tokio catches the unwind and drops the future,
/// the slot frees and the seat's queue stays empty, so the viewer hears nothing.
/// Without this the four rows above rest on a claim no test makes.
#[tokio::test]
async fn a_leg_that_throws_leaves_the_seat_unanswered() {
    let value = round();
    let setup = setup_of(&value);
    let cases = every_case(&value);
    for name in [
        "landmark-asset-throws",
        "landmark-grid-throws",
        "home-grid-user-throws",
        "map-grid-throws",
    ] {
        let case = cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("the recording carries {name}"));
        let drive = replay(&setup, case).await;
        assert!(drive.threw > 0, "{name}: the leg threw");
        // Three of the four throw on their only read and the seat is left with
        // nothing at all. `landmark-grid-throws` throws on the destination read,
        // so the asset answer arrives first and is served, and the unwinding
        // leaves on the way back: one command, and no second.
        let served = match name {
            "landmark-grid-throws" => 1,
            _ => 0,
        };
        assert_eq!(drive.served, served, "{name}: the seat answered");
        assert_eq!(
            drive.served,
            case.served(),
            "{name}: which the recording's own rule agrees with"
        );
        assert_eq!(drive.reads, (0, 0, 0, 0), "{name}: the slot freed");
        assert!(
            !drive.calls.is_empty(),
            "{name}: the leg was asked before it threw"
        );
        assert_eq!(drive.datagrams.len(), 0, "{name}: silence");
        assert_eq!(drive.posts, Vec::<String>::new(), "{name}: no scene post");
    }
}

/// The other reading of the same four rows, and the one production takes: the leg
/// is reached, the read answers the outage a connector catches into instead of
/// unwinding, and the reduction sends what the twin row's own miss sent.
///
/// The two fault conditions are different and the recording witnesses only the
/// first. The pin's exception left the handler and `JobEngine.ProcessRequests`
/// caught it per job, so the viewer heard nothing; a connector catches its own
/// transport failure and answers the null its handler reads, so the viewer hears
/// the miss's sentence. [`Gap`] names the rows the two tell apart and
/// [`a_leg_that_throws_leaves_the_seat_unanswered`] is the first's witness; this
/// is the second's, and every expectation in it is the twin's recording. The four
/// rows share their twin's request bytes, landmark identifier, agent, session,
/// presence and door, so the packets are the same packets, and the sentence each
/// arm sends is the constant the table names, compared here against the reason
/// the twin recorded and not against a Ferroan round trip.
#[tokio::test]
async fn a_caught_error_answers_the_twin_row() {
    let value = round();
    let setup = setup_of(&value);
    let cases = every_case(&value);
    let mut driven = 0;
    for case in &cases {
        let entry = match gap(&case.name) {
            Some(entry) if !entry.replaces => entry,
            // The second-leg rows are driven by the test above, against their own
            // recording with the twin standing in for the expectation.
            _ => continue,
        };
        let twin = cases
            .iter()
            .find(|row| row.name == entry.twin)
            .unwrap_or_else(|| {
                panic!(
                    "{}: the recording carries the twin {}",
                    case.name, entry.twin
                )
            });
        let drive = replay_caught(&setup, case).await;

        // The leg ran and the connector caught it, rather than the packet engine
        // catching the handler.
        assert!(drive.threw > 0, "{}: the leg ran", case.name);
        assert_eq!(
            drive.calls, case.calls,
            "{}: production asks the calls the pin asked",
            case.name
        );

        // The wire: the twin row's, position by position.
        let expected = twin.expected();
        assert_eq!(
            drive.datagrams.len(),
            expected.len(),
            "{}: production left {} packet(s) and the circuit left {}\n  recorded [{}]\n  circuit  [{}]\n  pings {} acks {}",
            case.name,
            expected.len(),
            drive.datagrams.len(),
            expected
                .iter()
                .map(|row| row.kind.name())
                .collect::<Vec<_>>()
                .join(", "),
            drive
                .datagrams
                .iter()
                .map(|bytes| format!("{:?}", parse_packet(bytes).expect("a datagram parses").id))
                .collect::<Vec<_>>()
                .join(", "),
            drive.pings,
            drive.acks
        );
        assert_eq!(drive.acks, 0, "{}: no ack was appended", case.name);
        assert_eq!(drive.pings, 0, "{}: no ping was due", case.name);
        for (index, want) in expected.iter().enumerate() {
            compare(
                &format!("{} packet {index} on the caught error", case.name),
                twin,
                want,
                &drive.datagrams[index],
                &drive.buckets,
            );
        }

        // The seat: the caught error reaches it and is answered, which the
        // unwound leg never was. This is the one axis the two readings differ on
        // for all four rows, the map row included.
        assert_eq!(
            drive.served,
            twin.served(),
            "{}: the seat answered the outage {}'s read answered",
            case.name,
            twin.name
        );
        assert_eq!(
            drive.reads,
            (0, 0, 0, 0),
            "{}: every read freed its slot",
            case.name
        );

        // The scene posts and the hop counters, which a failure leaves alone.
        let posts: Vec<&str> = drive
            .posts
            .iter()
            .map(|entry| entry.split('(').next().expect("a post names itself"))
            .collect();
        assert_eq!(posts, posts_of(twin), "{}: the scene posts", case.name);
        assert_eq!(
            drive.hops_seen,
            usize::from(twin.hopped()),
            "{}: the destination leg ran once",
            case.name
        );
        assert_eq!(drive.hops_running, 0, "{}: the leg ended", case.name);
        assert_eq!(
            drive.transit,
            twin.in_transit(),
            "{}: the transit flag",
            case.name
        );

        // The sentence, by name: production's constant against the reason the
        // twin recorded, and nothing at all where production sends nothing.
        match entry.reason {
            Some(reason) => {
                let failed = twin
                    .sent
                    .iter()
                    .find(|row| row.kind == Kind::Failed)
                    .unwrap_or_else(|| {
                        panic!("{}: the twin {} records a failure", case.name, twin.name)
                    });
                assert_eq!(
                    failed.reason.as_deref(),
                    Some(reason),
                    "{}: the arm an outage reaches sends what {} recorded",
                    case.name,
                    twin.name
                );
            }
            None => assert!(
                twin.expected().is_empty(),
                "{}: the twin {} left nothing either, so production's silence is \
                 the pin's and not a second verdict",
                case.name,
                twin.name
            ),
        }
        driven += 1;
    }
    assert_eq!(driven, 4, "the four rows whose leg threw");
}

/// The section's own shape: two doors and the packets they name, three answers,
/// two viewers, and the call log's four services and eight shapes, told apart by
/// arity alone on the asset leg. So the replay above is walking a recording that
/// says what it is.
#[test]
fn the_recording_holds_two_doors_and_four_services() {
    let value = round();
    let setup = setup_of(&value);
    let cases = every_case(&value);

    assert_eq!(
        setup.scope,
        Uuid::nil(),
        "the grid service is asked with the null scope"
    );
    assert_eq!(setup.uri, "http://asset.example:9000/");
    assert_eq!(setup.circuit_code, 123);
    assert_eq!(setup.own_handle, handle_of("0003e8000003e800"));
    assert_eq!(
        setup.region_id.to_string(),
        "6a5d2c1e-0f3b-4a7d-9e8c-1b2a3c4d5e6f"
    );
    assert_eq!((setup.world_x, setup.world_y), (256000, 256000));
    assert_eq!((setup.size_x, setup.size_y), (256.0, 256.0));

    // Two doors, and the packet each names.
    let mut doors: BTreeMap<u32, usize> = BTreeMap::new();
    for case in &cases {
        let packet = match case.door {
            Door::Landmark => TeleportLandmarkRequest::ID,
            Door::Map => RegionHandleRequest::ID,
        };
        *doors
            .entry(low(packet).expect("a door names a Low message"))
            .or_default() += 1;
    }
    assert_eq!(
        doors.values().copied().collect::<Vec<_>>(),
        vec![23, 5],
        "two doors, the landmark one carrying both of its legs"
    );
    assert!(doors.contains_key(&low(TeleportLandmarkRequest::ID).expect("a Low id")));
    assert!(doors.contains_key(&low(RegionHandleRequest::ID).expect("a Low id")));

    // Three answers.
    let mut outcomes: BTreeMap<&str, usize> = BTreeMap::new();
    for case in &cases {
        *outcomes.entry(case.outcome.as_str()).or_default() += 1;
    }
    assert_eq!(
        outcomes.into_iter().collect::<Vec<_>>(),
        vec![("failure", 12), ("reply", 6), ("silence", 10)],
        "every answer the row names is present"
    );

    // Two viewers: one drives every row, and the pair the two `absent` rows
    // name is the other. The door-309 rows name no viewer at all.
    let mut pairs: Vec<(Uuid, Uuid)> = Vec::new();
    for case in &cases {
        if case.door == Door::Landmark && !pairs.contains(&(case.agent_id, case.session_id)) {
            pairs.push((case.agent_id, case.session_id));
        }
    }
    assert_eq!(pairs.len(), 2, "the door-65 rows carry two viewers");
    assert_eq!(
        pairs[0], setup.viewer,
        "and the first is the one the section names"
    );
    let absent = cases
        .iter()
        .filter(|case| case.presence == "absent")
        .map(|case| (case.agent_id, case.session_id))
        .collect::<Vec<_>>();
    assert_eq!(absent.len(), 2, "two rows are driven by the second viewer");
    assert_eq!(absent[0], absent[1], "and it is the same viewer");
    assert!(
        absent.contains(&pairs[1]),
        "which is the pair the census did not name first"
    );
    assert!(
        cases
            .iter()
            .filter(|case| case.door == Door::Map)
            .all(|case| case.active || case.presence == "root"),
        "the map door's rows are root, the one it turns off being the only one"
    );

    // Four services and eight shapes. The asset leg's two are told apart by
    // arity alone, and the ids are quoted asymmetrically: the asset and grid-user
    // ids in quotes, the grid service's scope and region ids bare.
    let mut services: Vec<String> = Vec::new();
    let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
    for case in &cases {
        for call in &case.calls {
            let service = call
                .split('(')
                .next()
                .expect("a call names its service")
                .to_owned();
            if !services.contains(&service) {
                services.push(service);
            }
            *shapes.entry(call.clone()).or_default() += 1;
        }
    }
    services.sort();
    assert_eq!(
        services,
        vec![
            "IAssetService.Get",
            "IGridService.GetRegionByPosition",
            "IGridService.GetRegionByUUID",
            "IGridUserService.GetGridUserInfo",
        ],
        "the services the pin's handlers reach"
    );
    assert_eq!(shapes.len(), 8, "the eight call shapes the section holds");
    let arity: BTreeSet<usize> = cases
        .iter()
        .flat_map(|case| case.calls.iter())
        .filter(|call| call.starts_with("IAssetService.Get"))
        .map(|call| call.matches(',').count() + 1)
        .collect();
    assert_eq!(
        arity,
        BTreeSet::from([1, 3]),
        "the two asset legs are told apart by arity alone"
    );

    // Every region identifier a call asks for is the one the request or the
    // asset names, and not the one the answer row happens to carry: `landmark-
    // region-not-found` asks for the landmark's own region and the row answers
    // null, and `map-unknown` asks for the packet's and the row is null too.
    for case in &cases {
        let asked = case.asked_region().map(|id| id.to_string());
        for call in case
            .calls
            .iter()
            .filter(|call| call.starts_with("IGridService.GetRegionByUUID"))
        {
            let (_, tail) = call
                .split_once('(')
                .unwrap_or_else(|| panic!("{}: {call} carries its arguments", case.name));
            let mut arguments = tail.trim_end_matches(')').split(", ");
            let (Some(scope), Some(region), None) =
                (arguments.next(), arguments.next(), arguments.next())
            else {
                panic!("{}: {call} carries a scope and a region", case.name);
            };
            assert_eq!(
                scope,
                setup.scope.to_string(),
                "{}: {call} asks with the section's own scope",
                case.name
            );
            assert_eq!(
                asked.as_deref(),
                Some(region),
                "{}: {call} asks for the region the request names, not the row",
                case.name
            );
        }
    }

    // The gap table against the recording's own words. Which rows carry the
    // second asset leg's precondition, which carry a leg that threw, which of
    // the two the table replaces and which it only reports, and whether every
    // twin is the row its gap claims: same request bytes, same viewer, same
    // landmark, same door and same presence, so the packets the twin recorded are
    // the packets production's arm sends and not a near match. A row the fixture
    // grows with either arrangement reddens here rather than passing on one leg.
    let second_leg = cases
        .iter()
        .filter(|case| {
            case.door == Door::Landmark
                && !case.home()
                && case.answer.asset.found().is_none()
                && !case.answer.asset.threw()
                && case.answer.uri
        })
        .map(|case| case.name.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        second_leg,
        BTreeSet::from(["landmark-missing", "landmark-user-asset-server"]),
        "the two landmark rows whose circuit carries an AssetServerURI and whose \
         first leg is absent, which is `FindAssetInUserAssetServer`'s precondition \
         at 10770"
    );
    let thrown = cases
        .iter()
        .filter(|case| case.answer.threw())
        .map(|case| case.name.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        thrown,
        BTreeSet::from([
            "landmark-asset-throws",
            "landmark-grid-throws",
            "home-grid-user-throws",
            "map-grid-throws",
        ]),
        "the four rows whose leg unwound"
    );
    let named_by = |replaces: bool| {
        cases
            .iter()
            .filter(|case| gap(&case.name).is_some_and(|entry| entry.replaces == replaces))
            .map(|case| case.name.as_str())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(named_by(true), second_leg, "only the second leg replaces");
    assert_eq!(named_by(false), thrown, "only an unwound leg reports");

    for case in &cases {
        let Some(entry) = gap(&case.name) else {
            continue;
        };
        let twin = cases
            .iter()
            .find(|row| row.name == entry.twin)
            .unwrap_or_else(|| panic!("{}: the table names the twin {}", case.name, entry.twin));
        assert_eq!(
            twin.request, case.request,
            "{}: the twin's request bytes",
            case.name
        );
        assert_eq!(
            twin.agent_id, case.agent_id,
            "{}: the twin's viewer",
            case.name
        );
        assert_eq!(
            twin.session_id, case.session_id,
            "{}: the twin's session",
            case.name
        );
        assert_eq!(
            twin.landmark_id, case.landmark_id,
            "{}: the twin's landmark",
            case.name
        );
        assert_eq!(
            twin.region_id, case.region_id,
            "{}: the twin's region",
            case.name
        );
        assert_eq!(twin.door, case.door, "{}: the twin's door", case.name);
        assert_eq!(
            twin.presence, case.presence,
            "{}: the twin's presence",
            case.name
        );
        assert_eq!(
            twin.active, case.active,
            "{}: the twin's client state",
            case.name
        );
    }
}

/// `AssetLandmark(AssetBase)` reads no `Type` field, so a texture carrying
/// landmark text teleports and a malformed body under either type answers the
/// same sentence. The recording says so by holding four rows whose bytes differ
/// only in that word; the replay above already drives all four, and this is the
/// assertion that pairs them.
#[test]
fn the_wrong_type_rows_carry_the_same_landmark_as_the_right_type_ones() {
    let cases = every_case(&round());
    let named = |name: &str| {
        cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("the recording carries {name}"))
    };
    for (right, wrong) in [
        ("landmark-here", "landmark-wrong-type"),
        ("landmark-malformed", "landmark-malformed-wrong-type"),
    ] {
        let (right, wrong) = (named(right), named(wrong));
        assert_eq!(
            right.answer.asset_type.as_deref(),
            Some("Landmark"),
            "{}: the right type",
            right.name
        );
        assert_eq!(
            wrong.answer.asset_type.as_deref(),
            Some("Texture"),
            "{}: the wrong one",
            wrong.name
        );
        let bytes = |case: &Case| {
            case.expected()
                .into_iter()
                .map(|row| row.bytes)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            bytes(right),
            bytes(wrong),
            "{} and {} leave the same bytes on the wire",
            right.name,
            wrong.name
        );
        assert_eq!(right.calls, wrong.calls, "{}: the same calls", right.name);
        assert_eq!(
            right.outcome, wrong.outcome,
            "{}: the same answer",
            right.name
        );
        assert_eq!(
            right.served(),
            wrong.served(),
            "{}: the same seat traffic",
            right.name
        );
    }
}
