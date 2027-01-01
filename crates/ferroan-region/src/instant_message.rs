// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/InstantMessageModule.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   Source/OpenSim.Server.Handlers/Base/ControlPlaneAccess.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// `ControlPlaneAccess.cs` has no file header. The repository LICENSE supplies
// the same BSD terms. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Region instant-message transfer.
//!
//! `SendInstantMessage` delivers to a local root, then to a remembered child
//! unless `ToRootOnly` is set, then to another region. The grid send is the
//! `grid_instant_message` decision: a caller-supplied transport stands in for
//! the XML-RPC client. Offline storage is not this module. A mute hit is a
//! hook the caller supplies; with no mute service the message is not muted.
//! The viewer packet is a later row, and it stays unencoded.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ferroan_diag::{Kind, refuse};
use uuid::Uuid;

use ferroan_http::control_plane::normalize_address;

/// Ferroan cap. The transfer module does not limit a message.
pub const MESSAGE_BYTE_CAP: usize = 65_536;
/// Ferroan cap. The transfer module does not limit a sender name.
pub const NAME_BYTE_CAP: usize = 1_024;
/// Ferroan cap. The transfer module does not limit a binary bucket.
pub const BUCKET_BYTE_CAP: usize = 65_536;
/// Ferroan cap on one inbound XML-RPC scalar other than the message and the bucket.
pub const FIELD_BYTE_CAP: usize = 4_096;
/// Base64 text large enough for [`BUCKET_BYTE_CAP`] and no larger.
pub const BUCKET_TEXT_CAP: usize = BUCKET_BYTE_CAP.div_ceil(3) * 4;

/// How many times one message may chase a recipient between regions before the
/// undeliverable path runs. The pin's recursion (`SendGridInstantMessageViaXMLRPCAsync`
/// 595 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is open-ended and
/// ends when the recipient stops moving to a region it has not been tried in,
/// so this is a Ferroan bound on a cycle the reference leaves open. Q944's
/// transport reads the same figure rather than choosing one of its own: the two
/// loops are the same loop, one over snapshots and one over the services, and a
/// second number for the same question is a second answer.
pub(crate) const GRID_ATTEMPT_CAP: usize = 16;

/// Which outside field crossed a Ferroan cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Message,
    Name,
    Bucket,
    Field,
    BucketText,
}

/// A refused instant message. Nothing was delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundError {
    pub bound: Bound,
    pub observed: usize,
}

/// One grid instant message. Identifiers are `Guid` values on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct GridInstantMessage {
    pub from_agent_id: Uuid,
    pub from_agent_name: String,
    pub to_agent_id: Uuid,
    pub dialog: u8,
    pub from_group: bool,
    pub message: String,
    pub im_session_id: Uuid,
    pub offline: u8,
    pub position: [f32; 3],
    pub binary_bucket: Vec<u8>,
    pub parent_estate_id: u32,
    pub region_id: Uuid,
    pub timestamp: u32,
}

impl GridInstantMessage {
    /// Empty bucket, zero position, dialog 0.
    pub fn new(from_agent_id: Uuid, to_agent_id: Uuid) -> Self {
        Self {
            from_agent_id,
            from_agent_name: String::new(),
            to_agent_id,
            dialog: 0,
            from_group: false,
            message: String::new(),
            im_session_id: Uuid::nil(),
            offline: 0,
            position: [0.0, 0.0, 0.0],
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            timestamp: 0,
        }
    }
}

/// Fields of `ConvertGridInstantMessageToXMLRPC`, plus `region_handle` 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlFields {
    pub from_agent_id: String,
    pub from_agent_session: String,
    pub to_agent_id: String,
    pub im_session_id: String,
    pub timestamp: String,
    pub from_agent_name: String,
    pub message: String,
    pub dialog: String,
    pub from_group: String,
    pub offline: String,
    pub parent_estate_id: String,
    pub position_x: String,
    pub position_y: String,
    pub position_z: String,
    pub region_id: String,
    pub binary_bucket: String,
    pub region_handle: String,
    pub message_key: Option<String>,
}

/// One avatar the scene would return from `GetScenePresence`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneAgent {
    pub agent: Uuid,
    pub child: bool,
    pub deleted: bool,
}

/// Where a send tried to put the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    None,
    Root,
    Child,
    Grid,
    /// Inbound message with no local root. The pin raises the unhandled event.
    Unhandled,
}

/// Result of `SendInstantMessage`. `result` is `None` when the pin returns
/// without calling the callback (a zero recipient, or a grid lookup that
/// throws because this process has no scene).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendReport {
    pub result: Option<bool>,
    pub delivery: Delivery,
    pub scene: Option<usize>,
    pub undelivered: bool,
    pub cache_region: Option<Uuid>,
    pub tried: Vec<Uuid>,
    pub no_scene: bool,
}

/// Why an inbound grid message did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboundStop {
    /// Required hashtable keys were absent. Success stays false.
    Missing,
    /// `message_key` was required and did not match.
    Key,
    /// Dialog 25 or 250 from a caller that is not trusted.
    Privilege,
    /// Base64 or another conversion threw. The pin's outer catch sets success false.
    Parse,
    /// The message was parsed. Delivery may still have failed.
    Done,
}

/// Result of `processXMLRPCGridInstantMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboundReport {
    pub success: bool,
    pub stop: InboundStop,
    pub delivery: Delivery,
    pub scenes: Vec<usize>,
    pub dialog: u8,
    pub offline: u8,
    pub timestamp: u32,
    pub parent_estate_id: u32,
    pub from_group: bool,
    pub from_agent_id: Uuid,
    pub to_agent_id: Uuid,
    pub position: [String; 3],
    pub message: String,
    pub bucket_len: usize,
}

impl InboundReport {
    /// How many scenes the pin raised `OnIncomingInstantMessage` on: its own
    /// scene list when the search found a non-child recipient, and nothing
    /// otherwise. The loop at `MessageTransferModule.cs` 402-411 carries no
    /// `break`, so a recipient seated in two scenes is raised on twice; the
    /// unhandled raise at 412-422 goes to an event no subscriber holds at this
    /// pin and reaches [`on_incoming`] as zero.
    pub fn raises(&self) -> usize {
        usize::from(self.success) * self.scenes.len()
    }

    fn failed(stop: InboundStop) -> Self {
        Self {
            success: false,
            stop,
            delivery: Delivery::None,
            scenes: Vec::new(),
            dialog: 0,
            offline: 0,
            timestamp: 0,
            parent_estate_id: 0,
            from_group: false,
            from_agent_id: Uuid::nil(),
            to_agent_id: Uuid::nil(),
            position: [position_zero(), position_zero(), position_zero()],
            message: String::new(),
            bucket_len: 0,
        }
    }
}

/// The five dialogs `InstantMessageModule.OnInstantMessage` 146-156 at Pin10
/// passes on: `MessageFromAgent` 0, `StartTyping` 41, `StopTyping` 42,
/// `BusyAutoResponse` 20 and `MessageFromObject` 19. Every other value reaches
/// `default: return;` and the message goes no further. The bytes come from the
/// enumeration the pin casts, which `crates/ferroan-client/src/group_chat.rs`
/// records by reflection; 3 (`GroupInvitation`) and 13 (`SessionAdd`) are the
/// two the recording uses as values the filter refuses.
pub const PASSED_DIALOGS: [u8; 5] = [0, 41, 42, 20, 19];

/// What `OnInstantMessage` did to one message.
///
/// The record names the branches and not the clock: `stamped` says whether 162
/// ran, and `timestamp` carries what the message holds afterwards, so a
/// recording can pin the branch without pinning the second it ran in.
///
/// How many scenes the transfer module's loop at `MessageTransferModule.cs`
/// 402-411 raised on is [`InboundReport::raises`] and not a field here. The
/// raise belongs to the loop and not to the subscription: Q868's finding 3 asked
/// for one dispatch point the subscription hangs off, and a subscription is
/// invoked once per raise whatever the raise count was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Incoming {
    /// The switch at 146-156. False means it returned before either edit, so
    /// `offline` and `timestamp` are the wire's and nothing reaches a viewer.
    pub passed: bool,
    /// `offline` after 158-159. The inbound call passes `client == null`
    /// (196-204), so that edit does not run and a message that arrived marked
    /// offline stays marked offline in the packet the viewer hears.
    pub offline: u8,
    /// `timestamp` after 162-163.
    pub timestamp: u32,
    /// Whether 162-163 filled a zero with the clock.
    pub stamped: bool,
}

/// `InstantMessageModule.OnInstantMessage` 141-190 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a, applied to the message
/// `processXMLRPCGridInstantMessage` 386-399 built and raised on the scenes
/// that hold a non-child recipient.
///
/// This is the subscription's body and not the dispatch point's:
/// [`crate::incoming_message`] raises the event and
/// [`crate::incoming_message::TextSubscriber`] calls this, which is the pin's
/// shape — `OnGridInstantMessage` 196-204 hands the raised message straight to
/// `OnInstantMessage(null, msg)`, and the switch at 146-156 is the
/// subscription's own. Q868's finding 3 was the handler reaching past that
/// subscription and treating the switch as the whole event.
///
/// `now` is the caller's clock, read once here so a test can hold it still;
/// `MessageTransferModule`'s own `SendInstantMessage` is not part of this, and
/// the callback at 165-188 answers immediately on the null client (168-169), so
/// no `BusyAutoResponse` goes back to the sending region and
/// [`crate::grid_instant_message`] never reaches
/// `HandleUndeliverableMessage` 186-205 from this path. The packet the
/// subscription would send through it is
/// [`crate::incoming_message::TextSubscriber`]'s delivery.
pub fn on_incoming(message: &mut GridInstantMessage, now: u32) -> Incoming {
    let mut incoming = Incoming {
        passed: false,
        offline: message.offline,
        timestamp: message.timestamp,
        stamped: false,
    };
    if !PASSED_DIALOGS.contains(&message.dialog) {
        return incoming;
    }
    incoming.passed = true;
    // 158-159 is `if (client != null) im.offline = 0;` and the client is null.
    if message.timestamp == 0 {
        message.timestamp = now;
        incoming.timestamp = now;
        incoming.stamped = true;
    }
    incoming
}

/// XML-RPC caller. `None` is a null endpoint. `script` is the script endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCaller {
    pub address: String,
    pub script: bool,
}

/// Inbound hashtable. `None` means the key is absent. A present null message
/// is `Some` of an empty string only after the pin's null coerce; pass
/// [`InboundFields::null_message`] for a present null.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboundFields {
    pub from_agent_id: Option<String>,
    pub to_agent_id: Option<String>,
    pub im_session_id: Option<String>,
    pub timestamp: Option<String>,
    pub from_agent_name: Option<String>,
    pub message: Option<String>,
    pub message_is_null: bool,
    pub dialog: Option<String>,
    pub from_group: Option<String>,
    pub offline: Option<String>,
    pub parent_estate_id: Option<String>,
    pub position_x: Option<String>,
    pub position_y: Option<String>,
    pub position_z: Option<String>,
    pub region_id: Option<String>,
    pub binary_bucket: Option<String>,
    pub message_key: Option<String>,
}

impl InboundFields {
    /// Every required key absent.
    pub fn empty() -> Self {
        Self {
            from_agent_id: None,
            to_agent_id: None,
            im_session_id: None,
            timestamp: None,
            from_agent_name: None,
            message: None,
            message_is_null: false,
            dialog: None,
            from_group: None,
            offline: None,
            parent_estate_id: None,
            position_x: None,
            position_y: None,
            position_z: None,
            region_id: None,
            binary_bucket: None,
            message_key: None,
        }
    }
}

/// Scenes, presence, and the grid transport for one transfer module.
///
/// `presence_pages` are successive `GetAgents` answers. A lookup past the last
/// page repeats that page. `regions` are the ids `GetRegionByUUID` can see.
/// `send_ok` is the set of regions whose `grid_instant_message` response is
/// `success == "TRUE"`.
#[derive(Clone, Debug, Default)]
pub struct MessageTransfer {
    pub message_key: String,
    pub to_root_only: bool,
    pub undelivered_handler: bool,
    pub scenes: Vec<Vec<SceneAgent>>,
    pub presence_pages: Vec<Vec<Uuid>>,
    pub regions: BTreeSet<Uuid>,
    pub send_ok: BTreeSet<Uuid>,
    pub cache: BTreeMap<Uuid, Uuid>,
    /// Addresses `ControlPlaneAccess` has published. Loopback is trusted
    /// without an entry. Each address is stored after [`normalize_address`].
    pub trusted: BTreeSet<IpAddr>,
}

impl MessageTransfer {
    /// `SendInstantMessage`. A muted recipient reports success and stores nothing.
    pub fn send(&mut self, im: &GridInstantMessage, muted: bool) -> Result<SendReport, BoundError> {
        check_outbound(im)?;
        let mut report = SendReport {
            result: None,
            delivery: Delivery::None,
            scene: None,
            undelivered: false,
            cache_region: self.cache.get(&im.to_agent_id).copied(),
            tried: Vec::new(),
            no_scene: false,
        };
        if im.to_agent_id.is_nil() {
            return Ok(report);
        }
        if muted {
            report.result = Some(true);
            return Ok(report);
        }
        let mut child: Option<usize> = None;
        for (index, scene) in self.scenes.iter().enumerate() {
            let Some(slot) = scene.iter().find(|slot| slot.agent == im.to_agent_id) else {
                continue;
            };
            if slot.deleted {
                continue;
            }
            if slot.child {
                child = Some(index);
            } else {
                report.delivery = Delivery::Root;
                report.scene = Some(index);
                report.result = Some(true);
                return Ok(report);
            }
        }
        if !self.to_root_only
            && let Some(index) = child
        {
            report.delivery = Delivery::Child;
            report.scene = Some(index);
            report.result = Some(true);
            return Ok(report);
        }
        self.deliver_grid(im, &mut report);
        report.cache_region = self.cache.get(&im.to_agent_id).copied();
        Ok(report)
    }

    /// `processXMLRPCGridInstantMessage`, down to the report only.
    pub fn accept(
        &self,
        fields: &InboundFields,
        caller: Option<&RemoteCaller>,
    ) -> Result<InboundReport, BoundError> {
        Ok(self.accept_message(fields, caller)?.0)
    }

    /// `processXMLRPCGridInstantMessage` 213-434 at Pin10, keeping the
    /// `GridInstantMessage` the pin builds at 386-399 and that its presence
    /// loop at 402-411 raises on the scenes that hold a non-child recipient.
    /// Every path that returns before 386 leaves the object empty, and every
    /// such path leaves [`Delivery`] other than [`Delivery::Root`], so a caller
    /// reads the object only where the pin raises it.
    pub fn accept_message(
        &self,
        fields: &InboundFields,
        caller: Option<&RemoteCaller>,
    ) -> Result<(InboundReport, GridInstantMessage), BoundError> {
        let stopped = |stop: InboundStop| {
            (
                InboundReport::failed(stop),
                GridInstantMessage::new(Uuid::nil(), Uuid::nil()),
            )
        };
        if !required_present(fields) {
            return Ok(stopped(InboundStop::Missing));
        }
        check_inbound_text(fields)?;
        if !self.message_key.is_empty() {
            match &fields.message_key {
                Some(key) if key == &self.message_key => {}
                _ => return Ok(stopped(InboundStop::Key)),
            }
        }
        let dialog = match one_byte(fields.dialog.as_deref().unwrap_or("")) {
            Ok(value) => value,
            Err(StopOrBound::Bound(error)) => return Err(error),
            Err(StopOrBound::Parse) => return Ok(stopped(InboundStop::Parse)),
        };
        if !authorize(dialog, caller, &self.trusted) {
            return Ok(stopped(InboundStop::Privilege));
        }
        let offline = match one_byte(fields.offline.as_deref().unwrap_or("")) {
            Ok(value) => value,
            Err(StopOrBound::Bound(error)) => return Err(error),
            Err(StopOrBound::Parse) => return Ok(stopped(InboundStop::Parse)),
        };
        let bucket = match decode_bucket(fields.binary_bucket.as_deref().unwrap_or("")) {
            Ok(bytes) => bytes,
            Err(StopOrBound::Bound(error)) => return Err(error),
            Err(StopOrBound::Parse) => return Ok(stopped(InboundStop::Parse)),
        };
        let message = if fields.message_is_null {
            String::new()
        } else {
            fields.message.clone().unwrap_or_default()
        };
        let name = fields.from_agent_name.clone().unwrap_or_default();
        check_parsed(&message, &name, &bucket)?;
        let message_object = GridInstantMessage {
            from_agent_id: parse_uuid(fields.from_agent_id.as_deref().unwrap_or("")),
            from_agent_name: name,
            to_agent_id: parse_uuid(fields.to_agent_id.as_deref().unwrap_or("")),
            dialog,
            from_group: fields.from_group.as_deref() == Some("TRUE"),
            message,
            im_session_id: parse_uuid(fields.im_session_id.as_deref().unwrap_or("")),
            offline,
            position: [
                inbound_position_value(fields.position_x.as_deref().unwrap_or("")),
                inbound_position_value(fields.position_y.as_deref().unwrap_or("")),
                inbound_position_value(fields.position_z.as_deref().unwrap_or("")),
            ],
            binary_bucket: bucket,
            parent_estate_id: convert_to_u32(fields.parent_estate_id.as_deref().unwrap_or("")),
            region_id: parse_uuid(fields.region_id.as_deref().unwrap_or("")),
            timestamp: convert_to_u32(fields.timestamp.as_deref().unwrap_or("")),
        };
        let mut report = InboundReport {
            success: false,
            stop: InboundStop::Done,
            delivery: Delivery::None,
            scenes: Vec::new(),
            dialog: message_object.dialog,
            offline: message_object.offline,
            timestamp: message_object.timestamp,
            parent_estate_id: message_object.parent_estate_id,
            from_group: message_object.from_group,
            from_agent_id: message_object.from_agent_id,
            to_agent_id: message_object.to_agent_id,
            position: [
                format_single(message_object.position[0]),
                format_single(message_object.position[1]),
                format_single(message_object.position[2]),
            ],
            message: message_object.message.clone(),
            bucket_len: message_object.binary_bucket.len(),
        };
        for (index, scene) in self.scenes.iter().enumerate() {
            let Some(slot) = scene
                .iter()
                .find(|slot| slot.agent == message_object.to_agent_id)
            else {
                continue;
            };
            if !slot.child {
                report.scenes.push(index);
                report.success = true;
            }
        }
        if report.success {
            report.delivery = Delivery::Root;
            return Ok((report, message_object));
        }
        if self.scenes.is_empty() {
            return Ok(stopped(InboundStop::Parse));
        }
        report.delivery = Delivery::Unhandled;
        report.scenes.push(0);
        Ok((report, message_object))
    }

    fn deliver_grid(&mut self, im: &GridInstantMessage, report: &mut SendReport) {
        let to = im.to_agent_id;
        let mut prev = Uuid::nil();
        let mut lookup_i = 0usize;
        for _ in 0..GRID_ATTEMPT_CAP {
            let cached = self.cache.get(&to).copied();
            let lookup = match cached {
                Some(found) => prev == found,
                None => true,
            };
            let region = if lookup {
                let page = self.page(lookup_i);
                lookup_i += 1;
                match page.iter().copied().find(|id| !id.is_nil()) {
                    Some(id) if id != prev => id,
                    _ => {
                        self.undeliverable(im, report);
                        return;
                    }
                }
            } else {
                cached.unwrap_or(Uuid::nil())
            };
            if self.scenes.is_empty() {
                report.no_scene = true;
                return;
            }
            if !self.regions.contains(&region) {
                self.undeliverable(im, report);
                return;
            }
            report.tried.push(region);
            if self.send_ok.contains(&region) {
                self.cache.insert(to, region);
                report.delivery = Delivery::Grid;
                report.result = Some(true);
                return;
            }
            prev = region;
        }
        refuse(
            ferroan_diag::IM_GRID_ATTEMPTS,
            Kind::Hard,
            GRID_ATTEMPT_CAP as u64,
            GRID_ATTEMPT_CAP as u64,
            "instant-message",
        );
        self.undeliverable(im, report);
    }

    fn page(&self, index: usize) -> &[Uuid] {
        if self.presence_pages.is_empty() {
            &[]
        } else {
            let slot = index.min(self.presence_pages.len() - 1);
            &self.presence_pages[slot]
        }
    }

    fn undeliverable(&self, im: &GridInstantMessage, report: &mut SendReport) {
        if self.undelivered_handler {
            report.undelivered = true;
            report.result = Some(im.dialog == 0);
            return;
        }
        report.result = Some(false);
    }
}

/// `ConvertGridInstantMessageToXMLRPC`. `from_agent_session` is the zero UUID.
pub fn xmlrpc_fields(im: &GridInstantMessage, message_key: &str) -> Result<XmlFields, BoundError> {
    check_outbound(im)?;
    let key = if message_key.is_empty() {
        None
    } else {
        Some(message_key.to_owned())
    };
    Ok(XmlFields {
        from_agent_id: im.from_agent_id.to_string(),
        from_agent_session: Uuid::nil().to_string(),
        to_agent_id: im.to_agent_id.to_string(),
        im_session_id: im.im_session_id.to_string(),
        timestamp: im.timestamp.to_string(),
        from_agent_name: im.from_agent_name.clone(),
        message: im.message.clone(),
        dialog: STANDARD.encode([im.dialog]),
        from_group: if im.from_group {
            "TRUE".to_owned()
        } else {
            "FALSE".to_owned()
        },
        offline: STANDARD.encode([im.offline]),
        parent_estate_id: im.parent_estate_id.to_string(),
        position_x: format_single(im.position[0]),
        position_y: format_single(im.position[1]),
        position_z: format_single(im.position[2]),
        region_id: im.region_id.to_string(),
        binary_bucket: STANDARD.encode(&im.binary_bucket),
        region_handle: "0".to_owned(),
        message_key: key,
    })
}

/// .NET `float.ToString()` under en-US: shortest round-trip, scientific when
/// the exponent is below -4 or at least 9, then the tie rule below applied.
pub fn format_single(value: f32) -> String {
    apply_dotnet_tie_break(&shortest_round_trip(value), value)
}

/// The shortest round-tripping spelling before the tie rule: Rust's `Display`
/// digits rebuilt in .NET's notation window, its upper-case exponent marker and
/// its sign shape. At an exact decimal midpoint `Display` picks either of the
/// two equally near spellings, and [`apply_dotnet_tie_break`] decides which one
/// .NET keeps.
fn shortest_round_trip(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        };
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let neg = value.is_sign_negative();
    let text = format!("{}", value.abs());
    let (digits, exp) = significand_and_exp(&text);
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if !(-4..9).contains(&exp) {
        let Some(first) = digits.chars().next() else {
            return "0".to_owned();
        };
        out.push(first);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('E');
        out.push(if exp >= 0 { '+' } else { '-' });
        let ae = exp.unsigned_abs();
        if ae < 10 {
            out.push('0');
        }
        out.push_str(&ae.to_string());
    } else if exp >= 0 {
        let places = exp as usize;
        if places + 1 >= digits.len() {
            out.push_str(&digits);
            for _ in digits.len()..places + 1 {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..=places]);
            out.push('.');
            out.push_str(&digits[places + 1..]);
        }
    } else {
        out.push_str("0.");
        for _ in 0..(-exp - 1) {
            out.push('0');
        }
        out.push_str(&digits);
    }
    out
}

/// Apply .NET's round-half-to-even tie-break, and only at an exact decimal
/// midpoint.
///
/// .NET's `Single.ToString` writes the shortest decimal that reads back as the
/// same single. Two equally short spellings identify one single only when the
/// single sits exactly on their decimal midpoint, and .NET then keeps the one
/// ending in the even digit. Everywhere else the single is strictly nearer one
/// spelling, and .NET keeps that nearer one — which is the spelling Rust's
/// `Display` already wrote, so no digit moves.
///
/// Decrementing an odd last digit whenever the decrement still round-trips is
/// not that rule: it reaches the strictly-nearer case too and moves the text one
/// digit away from the pin. For the single with bits `0x43000003`, exactly
/// 128.0000457763671875, both `128.00004` and `128.00005` read back as it and
/// the first is farther by 1.55e-6; the writer `EventQueueGetHandlers.cs` 183
/// calls emits `<real>128.00005</real>`, and the older rule emitted
/// `128.00004`. The recorded tie beside it, bits `0x43000400` exactly
/// 128.015625, is a true midpoint and still moves to the even `128.01562`.
/// `docs/found/Q754.md` carries the measurement of both through the assembly.
///
/// Extreme values keep their canonical spelling: the range guard below has
/// already returned for `f32::MAX` and `f32::MIN` and everything past them.
fn apply_dotnet_tie_break(formatted: &str, original: f32) -> String {
    // Skip tie-breaking for extreme values where the representation is canonical
    let abs_original = original.abs();
    if abs_original >= 1e37 || abs_original <= 1e-37 {
        return formatted.to_owned();
    }

    // Find the last digit in the mantissa (before any 'E' for scientific notation)
    let mantissa_end = formatted.find('E').unwrap_or(formatted.len());
    let mantissa = &formatted[..mantissa_end];

    // Find the last digit character
    let last_digit_pos = mantissa.chars().rev().position(|c| c.is_ascii_digit());
    let Some(last_digit_pos) = last_digit_pos else {
        return formatted.to_owned();
    };
    let byte_pos = mantissa.len() - 1 - last_digit_pos;

    let last_digit = mantissa.as_bytes()[byte_pos] - b'0';

    // Only adjust if the last digit is odd (1, 3, 5, 7, 9)
    if last_digit.is_multiple_of(2) {
        return formatted.to_owned();
    }

    // Decrement the last digit and build candidate string
    let new_digit = last_digit - 1;
    let mut candidate = String::with_capacity(formatted.len());
    candidate.push_str(&mantissa[..byte_pos]);
    candidate.push((b'0' + new_digit) as char);
    candidate.push_str(&mantissa[byte_pos + 1..]);
    // Append the exponent part if present
    if mantissa_end < formatted.len() {
        candidate.push_str(&formatted[mantissa_end..]);
    }

    // Both halves of the rule: the candidate has to read back as the same
    // single, and the single has to sit exactly on the midpoint between the
    // candidate and the spelling `formatted` carries.
    let candidate_value: f32 = candidate.parse().unwrap_or(f32::NAN);
    if candidate_value == original
        && is_exact_decimal_midpoint(original, mantissa, &formatted[mantissa_end..])
    {
        candidate
    } else {
        formatted.to_owned()
    }
}

/// Whether `original` sits exactly on the decimal midpoint between the two
/// equally short spellings the tie-break weighs: `mantissa`'s digits read as the
/// text carries them, and the same digits one less at the last place, under the
/// notation `exponent` — `E±xx` for a scientific string, empty for a positional
/// one.
///
/// With the single decomposed as `v = m · 2^e` from its bits and the two
/// spellings sharing `d` decimal places and exponent `E`, the digits are `S` and
/// the midpoint is `(2S - 1) · 10^(E - d) / 2`, so the question is the integer
/// equation
///
/// ```text
/// m · 2^(e + 1) == (2S - 1) · 10^(E - d)
/// ```
///
/// with both sides brought to integers and compared in `u128`. An overflow
/// answers "no": the side that passed `u128::MAX` is then larger than anything
/// the other side can be, `2v` staying under 2e38 by the caller's range guard
/// and `2S - 1` under 2^32 because a single's shortest spelling carries at most
/// nine digits. A fractional side against an integer side is no tie either.
fn is_exact_decimal_midpoint(original: f32, mantissa: &str, exponent: &str) -> bool {
    // The notation's exponent: zero for a positional string, the E±xx value for
    // a scientific one. format_single builds that suffix itself, so an
    // unrecognisable one is not a structure this test reads.
    let sci_exp: i64 = if exponent.is_empty() {
        0
    } else {
        match exponent[1..].parse::<i64>() {
            Ok(value) => value,
            Err(_) => return false,
        }
    };

    // The mantissa's digits with the point dropped, and how many places the
    // point sits from the mantissa's end.
    let mut digits = String::with_capacity(mantissa.len());
    let mut places = 0usize;
    for (index, ch) in mantissa.char_indices() {
        if ch == '.' {
            places = mantissa.len() - index - 1;
        } else if ch.is_ascii_digit() {
            digits.push(ch);
        }
    }
    let Ok(s_int) = digits.parse::<u128>() else {
        return false;
    };
    // The candidate is `s_int` one less at the last place, so the midpoint's odd
    // factor is 2·s_int - 1.
    let Some(doubled) = s_int.checked_mul(2) else {
        return false;
    };
    let Some(q) = doubled.checked_sub(1) else {
        return false;
    };

    // v = m · 2^e from the bits. The caller's range guard has already excluded
    // zero, the subnormals and both ends of the range, so every value here is
    // normal; the subnormal branch keeps the decomposition exact should that
    // guard ever move.
    let bits = original.abs().to_bits();
    // Nine bits survive the shift — the sign and the eight of the exponent
    // field — so the mask is 0xFF and not the 0x7F an unshifted word takes:
    // masking 0x7F here drops the exponent's top bit and reads every value of
    // two and more as 128 octaves lower.
    let exp_field = i64::from((bits >> 23) & 0xFF);
    let mant = bits & 0x7F_FFFF;
    let (m, e): (u128, i64) = if exp_field == 0 {
        (u128::from(mant), -149)
    } else {
        (u128::from(mant) | (1u128 << 23), exp_field - 150)
    };
    // 2v = m · 2^e2, and the tie is that against (2S - 1) · 10^t.
    let e2 = e + 1;
    let Some(t) = sci_exp.checked_sub(i64::try_from(places).unwrap_or(i64::MAX)) else {
        return false;
    };

    // 10^t or 5^u as a u128, or nothing when the exponent is out of range.
    fn power(exp: i64, base: u128) -> Option<u128> {
        let exp = u32::try_from(exp).ok()?;
        base.checked_pow(exp)
    }

    if t >= 0 {
        // (2S - 1) · 10^t is an integer here, and so is m · 2^e2 unless e2 is
        // negative — then the 2s have to cancel against m's trailing zeros.
        let Some(pow10) = power(t, 10) else {
            return false;
        };
        let Some(rhs) = q.checked_mul(pow10) else {
            return false;
        };
        let lhs = if e2 >= 0 {
            m.checked_shl(u32::try_from(e2).unwrap_or(u32::MAX))
        } else if (-e2) <= i64::from(m.trailing_zeros()) {
            m.checked_shr(u32::try_from(-e2).unwrap_or(u32::MAX))
        } else {
            None
        };
        return lhs == Some(rhs);
    }

    // t negative: multiply both sides by 10^-t, which leaves
    // m · 5^u · 2^(e2 + u) against 2S - 1.
    let u = -t;
    let Some(pow5) = power(u, 5) else {
        return false;
    };
    let Some(m5) = m.checked_mul(pow5) else {
        return false;
    };
    let Some(f) = e2.checked_add(u) else {
        return false;
    };
    if f >= 0 {
        return m5.checked_shl(u32::try_from(f).unwrap_or(u32::MAX)) == Some(q);
    }
    let j = -f;
    // 5^u is odd, so the left side is an integer only when m's trailing zeros
    // reach as far as the divisor.
    if j > i64::from(m.trailing_zeros()) {
        return false;
    }
    m5.checked_shr(u32::try_from(j).unwrap_or(u32::MAX)) == Some(q)
}

fn significand_and_exp(text: &str) -> (String, i32) {
    let (mant, exp_part) = match text.find(['e', 'E']) {
        Some(index) => {
            let exp = text[index + 1..].parse::<i32>().unwrap_or(0);
            (&text[..index], exp)
        }
        None => (text, 0),
    };
    let (ip, fp) = match mant.find('.') {
        Some(index) => (&mant[..index], &mant[index + 1..]),
        None => (mant, ""),
    };
    let mut digits = String::new();
    digits.push_str(ip);
    digits.push_str(fp);
    let lead = digits.chars().take_while(|c| *c == '0').count();
    if lead == digits.len() {
        return ("0".to_owned(), 0);
    }
    let sci = ip.len() as i32 - 1 + exp_part - lead as i32;
    let trimmed = digits[lead..].trim_end_matches('0').to_owned();
    if trimmed.is_empty() {
        ("0".to_owned(), 0)
    } else {
        (trimmed, sci)
    }
}

fn position_zero() -> String {
    "0".to_owned()
}

fn required_present(fields: &InboundFields) -> bool {
    fields.from_agent_id.is_some()
        && fields.to_agent_id.is_some()
        && fields.im_session_id.is_some()
        && fields.timestamp.is_some()
        && fields.from_agent_name.is_some()
        && (fields.message.is_some() || fields.message_is_null)
        && fields.dialog.is_some()
        && fields.from_group.is_some()
        && fields.offline.is_some()
        && fields.parent_estate_id.is_some()
        && fields.position_x.is_some()
        && fields.position_y.is_some()
        && fields.position_z.is_some()
        && fields.region_id.is_some()
        && fields.binary_bucket.is_some()
}

fn authorize(dialog: u8, caller: Option<&RemoteCaller>, trusted: &BTreeSet<IpAddr>) -> bool {
    if dialog != 250 && dialog != 25 {
        return true;
    }
    let Some(caller) = caller else {
        return false;
    };
    if caller.script {
        return false;
    }
    // `AuthorizePrivilegedInstantMessage`: a non-script caller, then
    // `IsTrustedAddress` (loopback, the published set, IPv4-mapped and scoped
    // forms). Name refresh stays in `ControlPlaneAccess` before this set.
    let Some(address) = caller_address(&caller.address) else {
        return false;
    };
    address.is_loopback() || trusted.contains(&address)
}

/// `IPAddress.TryParse`, then `NormalizeAddress`. A zone (`fe80::1%2`) is dropped.
pub fn caller_address(text: &str) -> Option<IpAddr> {
    let bare = match text.split_once('%') {
        Some((host, _)) => host,
        None => text,
    };
    let parsed = bare.parse::<IpAddr>().ok()?;
    Some(normalize_address(parsed))
}

enum StopOrBound {
    Parse,
    Bound(BoundError),
}

fn one_byte(text: &str) -> Result<u8, StopOrBound> {
    if text.is_empty() {
        return Ok(0);
    }
    if text.len() > FIELD_BYTE_CAP {
        return Err(StopOrBound::Bound(refuse_field(text.len())));
    }
    let bytes = STANDARD.decode(text).map_err(|_| StopOrBound::Parse)?;
    bytes.first().copied().ok_or(StopOrBound::Parse)
}

fn decode_bucket(text: &str) -> Result<Vec<u8>, StopOrBound> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    if text.len() > BUCKET_TEXT_CAP {
        refuse(
            ferroan_diag::IM_BUCKET_TEXT,
            Kind::Hard,
            BUCKET_TEXT_CAP as u64,
            text.len() as u64,
            "instant-message",
        );
        return Err(StopOrBound::Bound(BoundError {
            bound: Bound::BucketText,
            observed: text.len(),
        }));
    }
    let bytes = STANDARD.decode(text).map_err(|_| StopOrBound::Parse)?;
    if bytes.len() > BUCKET_BYTE_CAP {
        return Err(StopOrBound::Bound(refuse_bucket(bytes.len())));
    }
    Ok(bytes)
}

fn parse_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| Uuid::nil())
}

/// `Convert.ToInt32` then a `uint` cast. Failures stay 0.
pub fn convert_to_u32(text: &str) -> u32 {
    convert_to_i32(text).map(|value| value as u32).unwrap_or(0)
}

fn convert_to_i32(text: &str) -> Option<i32> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (sign, rest) = if let Some(rest) = text.strip_prefix('+') {
        (1i64, rest)
    } else if let Some(rest) = text.strip_prefix('-') {
        (-1i64, rest)
    } else {
        (1i64, text)
    };
    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if rest.len() > 10 {
        return None;
    }
    let magnitude = rest.parse::<i64>().ok()?;
    let value = magnitude.checked_mul(sign)?;
    i32::try_from(value).ok()
}

/// `pos_x`, `pos_y` and `pos_z` at 320-372: `Convert.ToInt32` then a `float`
/// cast. A failure leaves the component 0.
fn inbound_position_value(text: &str) -> f32 {
    match convert_to_i32(text) {
        Some(parsed) => (parsed as u32) as f32,
        None => 0.0,
    }
}

fn check_outbound(im: &GridInstantMessage) -> Result<(), BoundError> {
    check_parsed(&im.message, &im.from_agent_name, &im.binary_bucket)
}

fn check_parsed(message: &str, name: &str, bucket: &[u8]) -> Result<(), BoundError> {
    if message.len() > MESSAGE_BYTE_CAP {
        return Err(refuse_message(message.len()));
    }
    if name.len() > NAME_BYTE_CAP {
        return Err(refuse_name(name.len()));
    }
    if bucket.len() > BUCKET_BYTE_CAP {
        return Err(refuse_bucket(bucket.len()));
    }
    Ok(())
}

fn check_inbound_text(fields: &InboundFields) -> Result<(), BoundError> {
    let scalars = [
        fields.from_agent_id.as_deref(),
        fields.to_agent_id.as_deref(),
        fields.im_session_id.as_deref(),
        fields.timestamp.as_deref(),
        fields.from_agent_name.as_deref(),
        fields.dialog.as_deref(),
        fields.from_group.as_deref(),
        fields.offline.as_deref(),
        fields.parent_estate_id.as_deref(),
        fields.position_x.as_deref(),
        fields.position_y.as_deref(),
        fields.position_z.as_deref(),
        fields.region_id.as_deref(),
        fields.message_key.as_deref(),
    ];
    for text in scalars.into_iter().flatten() {
        if text.len() > FIELD_BYTE_CAP {
            return Err(refuse_field(text.len()));
        }
    }
    if let Some(message) = &fields.message
        && message.len() > MESSAGE_BYTE_CAP
    {
        return Err(refuse_message(message.len()));
    }
    if let Some(name) = &fields.from_agent_name
        && name.len() > NAME_BYTE_CAP
    {
        return Err(refuse_name(name.len()));
    }
    Ok(())
}

fn refuse_message(observed: usize) -> BoundError {
    refuse(
        ferroan_diag::IM_MESSAGE_BYTES,
        Kind::Hard,
        MESSAGE_BYTE_CAP as u64,
        observed as u64,
        "instant-message",
    );
    BoundError {
        bound: Bound::Message,
        observed,
    }
}

fn refuse_name(observed: usize) -> BoundError {
    refuse(
        ferroan_diag::IM_NAME_BYTES,
        Kind::Hard,
        NAME_BYTE_CAP as u64,
        observed as u64,
        "instant-message",
    );
    BoundError {
        bound: Bound::Name,
        observed,
    }
}

fn refuse_bucket(observed: usize) -> BoundError {
    refuse(
        ferroan_diag::IM_BUCKET_BYTES,
        Kind::Hard,
        BUCKET_BYTE_CAP as u64,
        observed as u64,
        "instant-message",
    );
    BoundError {
        bound: Bound::Bucket,
        observed,
    }
}

fn refuse_field(observed: usize) -> BoundError {
    refuse(
        ferroan_diag::IM_FIELD_BYTES,
        Kind::Hard,
        FIELD_BYTE_CAP as u64,
        observed as u64,
        "instant-message",
    );
    BoundError {
        bound: Bound::Field,
        observed,
    }
}
