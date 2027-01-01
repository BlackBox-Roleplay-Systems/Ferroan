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
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Both source files carry the file header above, unchanged and identical to
// each other. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's inbound `grid_instant_message` XML-RPC method (Q868, P5.114).
//!
//! `MessageTransferModule.PostInitialise` 103-109 at Pin10 puts one handler on
//! the region's own server under that name while the module is enabled, and
//! `BaseHttpServer` reaches it at `/` and nowhere else: the root check at 639
//! encloses the content-type switch at 659, whose `default` case at 675-692 sends
//! every type but the two it names to `HandleXmlRpcRequests`, and the block
//! returns at 701. The name in the body is then the whole of the dispatch
//! (1209-1213), so a caller posts to the region's `ServerURI` verbatim.
//! `crate::remote_admin` owns the region's root read, the gzip rule, the
//! blank-name 404, the method-not-found fault and the CORS header for the admin
//! names; this module is the first name a **region-wide module** registers, and
//! it carries its own bounded read under
//! [`MAX_REQUEST_BODY`] and `im.grid-inbound-body` rather than the admin's,
//! because the pin bounds nothing here and the admin's 250 MiB cap would charge
//! a grid message refusal to an admin limit id.
//!
//! The decision is [`MessageTransfer::accept_message`]
//! (`crate::instant_message`), the port of
//! `processXMLRPCGridInstantMessage` 213-434 that Q331 built and
//! `fixtures/instant-message` records; what stands here is the part that had no
//! production caller: binding the request hashtable, reading the presence the
//! pin's loop at 402-411 searches, deciding who may call, and turning the
//! report into the two things the pin does with it.
//!
//! The reply is `InstantMessageResponse` 441-448 and nothing else: one member
//! `success`, `"TRUE"` or `"FALSE"`. The presence search decides it and not the
//! delivery, so a message the dialog filter at `InstantMessageModule.cs`
//! 146-156 refuses still answers `"TRUE"` — the pin raises the event and the
//! event's subscriber returns.
//!
//! The delivery is not here. `processXMLRPCGridInstantMessage` 402-411 raises
//! `EventManager.OnIncomingInstantMessage` and sends nothing itself; what the
//! recipient hears is the subscriptions `InstantMessageModule.RegionLoaded` 96
//! makes and the two grid arms' `AddRegion` methods make, which
//! [`crate::incoming_message`] and [`crate::grid_arms`] hold and this handler
//! raises on. The post each of them makes is `frame.send_instant_message_inbound`,
//! and this handler runs on the HTTP server's task, so it is fire-and-forget and
//! the frame never waits on the network.
//!
//! Fire-and-forget on an unbounded channel is how the post gets saturated, and
//! this handler makes a second unbounded post of its own: the presence read at
//! 402-411 is `TerrainFrame::presence_rows`, which posts the same way as
//! `send_instant_message_inbound`. Both count against `im.grid-inflight`, one
//! counter the handler and its subscriptions share — and one *request* holds
//! one slot, not one per round trip. The read takes the `FramePermit` and carries
//! it into `Request::PresenceRows`, the frame answers with the rows and the slot
//! together as a `PresenceRead`, and a subscription hands that same slot to the
//! post, which carries it to the frame and drops it where the packet is applied.
//! Giving the place back when the read answered left a window in which another
//! request took it and the delivery that search had earned had none, so the sender
//! was told `"TRUE"` for text that never entered the frame. A request the bound
//! refuses before the read is answered `FALSE`, which is what the pin answers when
//! its search finds nobody or its `m_Scenes[0]` throws (421-429); a message a
//! subscription took and did not post answers the same `FALSE` rather than the pin's
//! `"TRUE"`, the reply being the sending region's only signal that the text
//! arrived.
//!
//! Not here, and recorded in the crate's entry: the outbound send
//! (`SendGridInstantMessageViaXMLRPC` 455-464 and
//! `SendGridInstantMessageViaXMLRPCAsync` 489-602) and the offline store behind
//! `HandleUndeliverableMessage` 186-205, which Q869 owns.

use std::collections::BTreeSet;
use std::future::poll_fn;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::State;
use axum::extract::connect_info::ConnectInfo;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::Method;
use axum::http::Request;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::Response;
use axum::{Router, body::Body, body::HttpBody};

use ferroan_diag::{IM_GRID_INBOUND_BODY, Kind, refuse};
use ferroan_http::control_plane::{ControlPlaneAccess, normalize_address};
use ferroan_scene::{FramePermit, PresenceRead, TerrainFrame};

use crate::grid_arms::{InventoryArm, LureArm};
use crate::group_notice_delivery::{FrameRoots, GroupNoticeDelivery, GroupNoticeSubscriber};
use crate::incoming_message::{Admission, Dispatch, TextSubscriber};
use crate::instant_message::{InboundFields, MessageTransfer, RemoteCaller, SceneAgent};
use crate::remote_admin::{
    HttpCaller, MethodCall, Mount, RemoteAdmin, Reply, SERVER_ERROR_METHOD, Source, Value,
    drain_refused, fault, is_gzip, response, sample,
};

/// The name `MessageTransferModule.PostInitialise` 108 registers, and the name
/// `SendGridInstantMessageViaXMLRPCAsync` 489-602 posts. `god_kill.rs` carries
/// the same literal for the one sender this tree had before Q868.
pub const METHOD: &str = "grid_instant_message";

/// Bytes in one inbound body. Ferroan cap: the pin bounds nothing, and the
/// message's own fields run their caps only after the whole body is in memory.
/// One mebibyte sits above the largest body those field caps can let through,
/// counted as the wire carries it — the message and the sender name are plain
/// text and so cost up to six bytes per escaped character, the bucket is base64
/// at four thirds, and the thirteen remaining scalars answer `im.field-bytes` —
/// with room for the envelope. A body past it is refused before it is parsed and
/// answered 413 with no body, reporting under `im.grid-inbound-body`.
pub const MAX_REQUEST_BODY: usize = 1024 * 1024;

/// The fifteen keys `ContainsKey` tests at 243-251, in the pin's order, and the
/// one key the `message_key` guard at 253-264 reads. A member the pin's
/// `(string)` cast refuses throws into the catch at 425-429; the list is what
/// that cast reaches.
const CAST_KEYS: [&str; 16] = [
    "from_agent_id",
    "to_agent_id",
    "im_session_id",
    "timestamp",
    "from_agent_name",
    "message",
    "dialog",
    "from_group",
    "offline",
    "parent_estate_id",
    "position_x",
    "position_y",
    "position_z",
    "region_id",
    "binary_bucket",
    "message_key",
];

const TARGET: &str = "ferroan::grid-instant-message";

/// One region's inbound grid message handler. Built once at startup, as the
/// pin builds the module once in `Initialise` 70-88, and cloned per request by
/// the router's state.
#[derive(Clone)]
pub struct Handler {
    /// The scene the pin's `m_Scenes` holds. `None` is a region whose scene has
    /// not loaded, which is the pin's empty `m_Scenes`: the loop at 402-411
    /// finds nobody, `m_Scenes[0]` at 421 throws, and the catch at 425-429
    /// answers false — the same answer [`MessageTransfer::accept_message`] gives
    /// an empty scene list, so the two meet at `success` false either way.
    frame: Option<Arc<TerrainFrame>>,
    /// `[RemoteAdmin]`'s published addresses and name resolution: what
    /// `IsTrustedAddress` 133 at Pin10 answers from, and so what
    /// `AuthorizePrivilegedInstantMessage` 221-227 reaches for dialogs 25 and
    /// 250 alone.
    control_plane: ControlPlaneAccess,
    /// `[Messaging] MessageKey` (82), read at 253-264. Empty means the module
    /// holds no key and the guard does not run.
    message_key: String,
    /// The region's one dispatch point for an incoming message, which the
    /// pin's loop at 402-411 raises on. Built here and not per request, as
    /// `InstantMessageModule.RegionLoaded` 96 subscribes once per scene.
    dispatch: Arc<Dispatch>,
    /// `m_rpcHandlers` holding [`METHOD`], which `PostInitialise` 103-109 adds
    /// while the module is on and never adds when `[Messaging]
    /// MessageTransferModule` 77-80 names another handler. The dictionary is the
    /// whole of the dispatch at 1209-1213: a name it does not hold answers the
    /// fault at 1262-1269, this one included, so the flag is what tells a
    /// region whose gate turned the module off from one whose gate left it on.
    registered: bool,
    /// `im.grid-inflight`: the frame round trips this handler has outstanding.
    /// The presence read at 402-411 takes a slot and gives it back when the
    /// frame answers, and a subscription's delivery post takes one and gives it
    /// back where the frame applies the packet, so the two share this counter
    /// and it counts work the frame has not done rather than requests the HTTP
    /// server has accepted.
    admission: Arc<Admission>,
}

impl Handler {
    /// Build the handler out of `RegionConfig::messaging`, which is `[Messaging]`
    /// as `Initialise` 70-88 reads it and carries all four of the gates this
    /// handler runs on. They are one argument and not four because the pin reads
    /// them from one section, in four modules, and because three of them decide
    /// whether a subscription exists at all:
    ///
    /// * `message_key` is `[Messaging] MessageKey` (82), read only inside the
    ///   branch that leaves the transfer module enabled, and compared against a
    ///   request's `message_key` member at 253-264.
    /// * `text_subscriber` is `[Messaging] InstantMessageModule` as
    ///   `InstantMessageModule.Initialise` 54-64 reads it: a section naming
    ///   another module leaves `m_enabled` false, `AddRegion` 68-74 then adds no
    ///   scene, that subscription is never made, and the transfer module stays
    ///   registered and keeps acknowledging.
    /// * `inventory_subscriber` is `[Messaging] InventoryTransferModule` as
    ///   `InventoryTransferModule.Initialise` 52-66 reads it, and its flag starts
    ///   true so only a section naming another handler turns it off.
    /// * `lure_subscriber` is `[Messaging] LureModule` as `LureModule.Initialise`
    ///   48-58 reads it, and its flag starts false so only a section that is
    ///   present and names it turns it on.
    ///
    /// `registered` is `enabled`, which is `[Messaging] MessageTransferModule` as
    /// `Initialise` 77-80 reads it and `PostInitialise` 103-109 turns into the
    /// dictionary entry: a section naming another handler returns at 80, no name
    /// is added, and this handler answers the not-found fault for its own name
    /// like every other.
    ///
    /// The subscriptions are appended in the order the four modules' dialog sets
    /// are disjoint, so the order decides nothing a caller can observe: text,
    /// then [`InventoryArm`](crate::grid_arms::InventoryArm), then
    /// [`LureArm`](crate::grid_arms::LureArm), then the group notice one.
    ///
    /// `offers` is [`crate::offer_drive`]'s queue, `None` for a region with no
    /// scene loaded or no `[InventoryService] InventoryServerURI`. It is an
    /// argument and not something built here because the worker that holds the
    /// receiver is spawned beside the frame in `startup.rs`, and because the
    /// handler is built once per region and cloned per request: a channel built
    /// here would be a second queue with no worker in front of it.
    ///
    /// `group_subscriber` is [`group_subscriber`]'s answer: `None` is
    /// `GroupsModule.RegionLoaded` 130-131 returning on `!m_groupsEnabled`, and
    /// `Some` is 177's `+= OnGridInstantMessage`. It is the last of the four on
    /// the dispatch point, and the four never act on one message, since
    /// 146-156's five dialogs, the two arms' and 740-751's two are disjoint.
    pub fn new(
        frame: Option<Arc<TerrainFrame>>,
        control_plane: ControlPlaneAccess,
        messaging: &crate::config::Messaging,
        offers: Option<tokio::sync::mpsc::Sender<crate::offer_drive::OfferJob>>,
        group_subscriber: Option<Arc<GroupNoticeSubscriber>>,
    ) -> Self {
        let mut dispatch = Dispatch::new();
        let admission = Arc::new(Admission::new());
        if messaging.text_subscriber {
            dispatch.subscribe(Arc::new(TextSubscriber::new(frame.clone())));
        }
        if messaging.inventory_subscriber {
            dispatch.subscribe(Arc::new(InventoryArm::new(frame.clone(), offers)));
        }
        if messaging.lure_subscriber {
            dispatch.subscribe(Arc::new(LureArm::new(frame.clone())));
        }
        if let Some(subscriber) = group_subscriber {
            dispatch.subscribe(subscriber);
        }
        Self {
            frame,
            control_plane,
            message_key: messaging.message_key.clone(),
            dispatch: Arc::new(dispatch),
            registered: messaging.enabled,
            admission,
        }
    }

    /// `processXMLRPCGridInstantMessage` 213-434 for one body, with the
    /// delivery `InstantMessageModule` 141-204 makes of the message it raises.
    ///
    /// `caller` is what the pin builds at `BaseHttpServer.cs` 1219 out of the
    /// request: the address it compares against the published set, which is
    /// `remoteClient.Address` (303), and the script marker
    /// `ControlPlaneAccess.IsTrustedCaller` 216-219 refuses for a privileged
    /// dialog even from a trusted address. [`HttpCaller`] carries both halves;
    /// `From<std::net::IpAddr>` gives a caller with no marker.
    ///
    /// The body is plain. Both mounts read it through
    /// [`crate::remote_admin::Source`], which inflates a stream when a header
    /// says `gzip` (1158), applies [`MAX_REQUEST_BODY`] to it while the body's
    /// method is not known and to the whole of it once it is, and does not hand
    /// over a gzip body until the stream has been read to its end — so this
    /// handler neither inflates nor bounds a body it is given, and the check
    /// below is what a caller outside those two mounts is held to.
    pub async fn reply(&self, body: &[u8], caller: HttpCaller) -> Reply {
        // `im.grid-inbound-body`, on the body as it arrives here.
        if body.len() > MAX_REQUEST_BODY {
            refuse_body(body.len());
            return Reply::TooLarge;
        }
        // 1137-1153: an unreadable or empty body is 404 with no body.
        if body.is_empty() {
            return Reply::NotFound;
        }
        self.dispatch(body, caller).await
    }

    /// The dispatch once the body is plain text.
    async fn dispatch(&self, body: &[u8], caller: HttpCaller) -> Reply {
        let address = caller.address;
        // 1176-1189: a body the deserializer refuses is logged and answered 404
        // with no body. The error text goes into the warning, which carries no
        // cap of its own, so the record takes the body's length alone and the
        // warning quotes the error through [`sample`].
        let request = match MethodCall::parse(body) {
            Ok(request) => request,
            Err(error) => {
                ferroan_diag::log_malformed("grid-instant-message", body, &error);
                tracing::warn!(
                    target: TARGET,
                    "Fail to decode XMLRPC request from {address}: {error}",
                    error = sample(&error)
                );
                return Reply::NotFound;
            }
        };
        // 1201-1203 returns on a blank name before the lookup at 1212, so a name
        // of only whitespace answers the 404 the pin's default carries and not
        // the fault. Nothing here trims it: the pin tests `IsNullOrWhiteSpace`
        // and then takes the name as it is.
        if request.method.trim().is_empty() {
            return Reply::NotFound;
        }
        // 1209-1213 looks the name up in `m_rpcHandlers` and 1262-1269 answers a
        // name the dictionary does not hold: 200, `text/xml`, the connection
        // closed, and no CORS header, because 1260 adds that only inside the
        // branch where a method was found. The name is written back inside
        // brackets. The lookup runs before `InvokeXmlRpcMethod` 215-242, so it is
        // the whole of the dispatch — and a region whose gate turned the module
        // off answers its own name here, like every other.
        if !self.registered || request.method != METHOD {
            return Reply::Xml {
                body: fault(
                    SERVER_ERROR_METHOD,
                    &format!("Requested method [{}] not found", request.method),
                ),
                cors: false,
            };
        }
        // 241: `(Hashtable)request.Params[0]`. An absent parameter or one that
        // is not a struct throws, and the catch at 425-429 answers false.
        let Some(Value::Struct(members)) = request.params.first() else {
            tracing::warn!(
                target: TARGET,
                "A grid instant message from {address} carried no parameter struct"
            );
            return refusal();
        };
        // 243-251 tests fifteen keys with `ContainsKey` and casts none of them,
        // so an absent key reaches the report as a missing one and the reply is
        // false either way. What runs first is the cast itself: a member present
        // with neither text nor null throws at 267-383 into the same catch, and
        // the reply is false however many members are like it.
        if cast_fault(members, !self.message_key.is_empty()) {
            tracing::warn!(
                target: TARGET,
                "A grid instant message from {address} carried a member the cast at 267-383 refuses"
            );
            return refusal();
        }
        let fields = bind(members);
        // 253-264 runs before 402-411 and answers `FALSE` without searching, so
        // the handler asks the same question before it spends a frame round trip
        // on a caller whose key it has not seen. `accept_message` asks it again
        // and reports `InboundStop::Key`, and the two answers are one reply.
        if !self.message_key.is_empty()
            && fields.message_key.as_deref() != Some(self.message_key.as_str())
        {
            return refusal();
        }
        // 402-411 searches every scene for a presence that is not a child. The
        // pin holds its scene list for the module's life; Ferroan reads the live
        // one per request, because a snapshot would be staler than the frame and
        // would answer `Delivery::None` for an agent who arrived since.
        //
        // That read is a post on the frame's unbounded request channel exactly as
        // a delivery is (`TerrainFrame::presence_rows` reaches it the same way
        // `send_instant_message_inbound` does), so it takes an `im.grid-inflight`
        // slot. A request the bound refuses is answered `FALSE` without the post:
        // the pin reaches the same answer when its search finds nobody and falls
        // through to 412, and when `m_Scenes[0]` throws and 425-429 catches it.
        //
        // The slot travels inside the question and comes back with the answer
        // (Q868's ruling 2), so the message holds its one place at the frame from
        // here to the delivery and not twice over: releasing it when the read
        // answered left a window in which another request took the place and the
        // delivery this search earned had none, and the sender was told `TRUE`
        // for text that never entered the frame.
        let Some(permit) = self.admission.admit() else {
            return refusal();
        };
        let (scenes, slot) = match self.scenes(Some(permit)).await {
            Ok(pair) => pair,
            Err(()) => return refusal(),
        };
        // 303 hands the dialog and the endpoint to
        // `ControlPlaneAccess.AuthorizePrivilegedInstantMessage` 221-227, which
        // returns true before any address is compared for a dialog
        // `IsPrivilegedInstantMessageDialog` 229-232 does not name and otherwise
        // asks `IsTrustedCaller` 216-219. That is where the pin's own guard for a
        // script's request lives — `remote is not ScriptRequestEndPoint` at 218 —
        // and the marker the HTTP boundary read is what Ferroan's `script` flag
        // carries: a script's `llHTTPRequest` to this host's own public address
        // arrives from an address the host may trust and is refused for dialogs
        // 250 and 25 all the same. [`crate::instant_message::authorize`] is the
        // test, and it reads the flag before it reads the set.
        let remote = RemoteCaller {
            address: address.to_string(),
            script: caller.script,
        };
        // `IsTrustedAddress` is consulted only for dialogs 250 and 25, and the
        // answer is used nowhere else, so the call costs a cached lookup on
        // every request and no behaviour on any of them.
        let trusted = if self.control_plane.allows(address).await {
            BTreeSet::from([normalize_address(address)])
        } else {
            BTreeSet::new()
        };
        let transfer = MessageTransfer {
            message_key: self.message_key.clone(),
            scenes,
            trusted,
            ..Default::default()
        };
        let (report, mut message) = match transfer.accept_message(&fields, Some(&remote)) {
            Ok(accepted) => accepted,
            // Every bound the core charges has already reported under its own
            // `im.*` id by the time it returns one. The pin has no bound here,
            // so there is no pin answer to match; `success` false is the answer
            // its own catch at 425-429 gives a request it could not finish.
            Err(error) => {
                tracing::warn!(
                    target: TARGET,
                    "A grid instant message from {address} was refused at {:?} with {observed} bytes",
                    error.bound,
                    observed = error.observed
                );
                return refusal();
            }
        };
        // The pin raises `OnIncomingInstantMessage` once per scene whose
        // `GetScenePresence` returns a non-child recipient (402-411), and the
        // loop carries no `break`, so a recipient seated twice is raised on
        // twice and the count is the report's scene list. With no local root it
        // raises `TriggerUnhandledInstantMessage` on `m_Scenes[0]` instead
        // (412-422) so the groups module can pick a group message up; nothing
        // subscribes to that event at this pin (`EventManager.cs` 411, triggered
        // 2146-2165), so that raise is unobservable and this one is zero.
        //
        // The raise is the region's dispatch point and not this handler's
        // business beyond deciding whether one happens: what a subscription does
        // with the message is
        // [`crate::incoming_message`]'s, and the five-dialog switch at
        // `InstantMessageModule.cs` 146-156 is the text subscription's own. The
        // reply is the presence search's either way, which is why a message no
        // subscription took still answers `"TRUE"` here as it does at 409.
        //
        // The one case that answers otherwise is a message a subscription took
        // and did not hand over: the frame stopped, the slot was gone, or an
        // offer's queue was full or closed. The pin has no delivery of its own to
        // fail — `MessageTransferModule.cs` 402-411 raises and 409 answers from
        // the presence search — so `FALSE` is Ferroan's, and it is the answer the
        // pin's own catch at 425-429 gives a request it could not finish. The
        // sending region is then told to look the recipient up again rather than
        // to believe the text arrived.
        //
        // `owed` is what keeps this branch off the two offers (Q907). An offer
        // whose read the pin would make at 445, 457, 483 or 491 cannot be read
        // here — the frame thread does no I/O and this raise runs on the HTTP
        // task — so `crate::offer_drive` owes the bulk update and the post after
        // the reply is written, and one of `InventoryTransferModule`'s own silent
        // returns at 431, 436, 447-448 or 459-460 posted nothing and will post
        // nothing later. Neither is a failure the region can report: 409 answers
        // from the presence search either way, so a `FALSE` here would contradict
        // the pin.
        if report.raises() > 0 {
            let triggered = self.dispatch.trigger(&mut message, slot).await;
            if triggered.taken && !triggered.delivered && !triggered.owed {
                tracing::warn!(
                    target: TARGET,
                    dialog = message.dialog,
                    "A grid instant message to a recipient here reached the frame and was not posted; the sending region is answered FALSE"
                );
                return refusal();
            }
            if !triggered.taken {
                // One line, with the dialog number, because a dialog the four
                // subscriptions built here refuse is one another module at the pin
                // takes and this tree does not load — the nonlocal kick 250
                // (`GodsModule.cs` 332-346), the calling card 211
                // (`CallingCardModule.cs` 297-307), and the group invitation and
                // the group notice of the XmlRpcGroups module where the groups
                // arm is not mounted or the message is not from a group. The two
                // inventory offers 4 and 9 are not among them any more (Q907):
                // their arm is subscribed here, takes them at
                // `InventoryTransferModule.cs` 429 and 472 and answers `Owed`, so
                // an offer that arrives is never untaken and this line never names
                // one. The pin's answer stands — presence decided it — and this is
                // the only record that a message arrived for a module that is not
                // here.
                tracing::warn!(
                    target: TARGET,
                    dialog = message.dialog,
                    subscribers = triggered.invoked,
                    "A grid instant message reached a recipient here and no subscription took it; the groups module forwards only a dialog it has a case for and only from a group"
                );
            }
        }
        success_reply(report.success)
    }

    /// The pin's `m_Scenes`, as one scene holding every presence the frame
    /// reports, and the slot the question was posted with (Q868's ruling 2).
    ///
    /// `slot` goes into the question and not beside it, so a caller that stops
    /// waiting does not free the frame's place while the frame is still reading
    /// for it: the frame answers with the rows and the slot together, and the
    /// slot is dropped only when that answer is dropped or handed on. An error is
    /// the frame stopped, which the pin has no case for; the answer is false,
    /// which tells the sending region to look up the recipient's location again
    /// rather than to believe the message arrived, and the refused post has
    /// already dropped the slot with the request it built.
    async fn scenes(
        &self,
        slot: Option<FramePermit>,
    ) -> Result<(Vec<Vec<SceneAgent>>, Option<FramePermit>), ()> {
        let Some(frame) = self.frame.as_ref() else {
            // No frame, no read and no delivery to post, so the slot comes back
            // for the raise to drop.
            return Ok((Vec::new(), slot));
        };
        let read = match frame.presence_rows(slot) {
            Ok(pending) => pending.wait().await,
            Err(error) => {
                tracing::warn!(
                    target: TARGET,
                    "A grid instant message could not read the region's presences: {error}"
                );
                return Err(());
            }
        };
        let read = match read {
            Ok(read) => read,
            Err(error) => {
                tracing::warn!(
                    target: TARGET,
                    "A grid instant message could not read the region's presences: {error}"
                );
                return Err(());
            }
        };
        let PresenceRead { rows, slot } = read;
        Ok((
            vec![
                rows.iter()
                    .map(|row| SceneAgent {
                        agent: row.uuid,
                        child: row.child,
                        // A presence the frame has dropped is absent from the list, so
                        // nothing here is deleted.
                        deleted: false,
                    })
                    .collect(),
            ],
            slot,
        ))
    }
}

/// `MessageTransferModule.PostInitialise` 103-109 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a, and the `[Messaging]` gate
/// `Initialise` 77-80 puts in front of it.
///
/// A section naming another handler turns the module off at 80, `AddRegion`
/// 90-101 then registers no module interface and `PostInitialise` 103-109 adds no
/// name, which the pin answers as the not-found fault at `BaseHttpServer`
/// 1262-1269. The region's port still runs that dispatch, so the gate reaches the
/// handler's `registered` flag and not the shape of the mount: a post the gate
/// turned away is answered with the fault the pin writes, and a body that does
/// not parse is answered 404 with no body as it was before the module existed.
///
/// Where the mount goes follows the admin. Port 0 shares the admin onto the
/// region's own port and `RemoteAdmin::middleware` owns `/`, so the name rides
/// the admin's slot and its dispatch arm answers it before the plugin's password
/// and address checks; any other port, off or refused, leaves the region's own
/// root dispatch without the name and [`mount`] is the only one carrying it —
/// which the shipped `[RemoteAdmin]`, off, makes the usual case.
// The lint's ceiling is seven and this is eight, because the join puts Q942's
// groups client and delivery handle beside Q907's offer queue. All three come
// from `serve`, which holds all three, and each is spent once here; a struct
// would move the same three values across the same call and not reduce them.
#[allow(clippy::too_many_arguments)]
pub async fn attach(
    app: Router,
    messaging: &crate::config::Messaging,
    terrain: &Option<Arc<TerrainFrame>>,
    control_plane: &ControlPlaneAccess,
    shared: Option<&Arc<RemoteAdmin>>,
    groups: &crate::groups::GroupsClient,
    // The region's **one** delivery handle (Q942's second finding). `serve` builds
    // it from the frame, clones it here for the group subscription and moves the
    // original to `stage_circuits`, which clones it into group chat and into the
    // notice create path — the way `estate_connector` is shared between the `/estate`
    // route and the (260) completion. A second handle would be a second budget.
    delivery: Option<Arc<dyn crate::group_chat::Delivery>>,
    offers: Option<tokio::sync::mpsc::Sender<crate::offer_drive::OfferJob>>,
) -> Router {
    let handler = Arc::new(Handler::new(
        terrain.clone(),
        control_plane.clone(),
        messaging,
        offers,
        group_subscriber(groups, terrain, delivery),
    ));
    match shared {
        Some(admin) => {
            // The admin's dispatch looks the name up in a dictionary of its own,
            // so a module the gate turned off leaves the slot empty and the admin
            // writes the fault at 1262-1269 itself.
            if messaging.enabled {
                admin.set_grid_instant_message(Arc::clone(&handler)).await;
            }
            app
        }
        None => mount(app, handler),
    }
}

/// `GroupsModule.cs` 177's
/// `scene.EventManager.OnIncomingInstantMessage += OnGridInstantMessage;`, or
/// nothing, which is `RegionLoaded` 130-131's `if (!m_groupsEnabled) return;`.
///
/// Q942's first finding. Before it existed the region's dispatch point carried the
/// text subscription alone, and `InstantMessageModule.cs` 146-156 refuses dialog
/// 32 and dialog 3 — neither is one of the five the viewer shows — so a group
/// notice arriving from another region was acknowledged, dropped and answered with
/// the presence search's success, which is the pin's own answer and reads as a
/// delivery. `crate::group_notice_delivery` documents the loss and the arm it
/// mounts; this is the gate and the two seams the subscription is built from.
///
/// The gate is the connector's registration and **not**
/// [`crate::groups::GroupsClient::notices_enabled`]: 177 subscribes whatever
/// `m_groupsEnabled` says, 141-144 turns that off when the connector answers null,
/// and 738-751 reads no notice switch. A region with `[Groups] NoticesEnabled =
/// false` therefore still forwards a grid group notice, and the create path's own
/// 429-430 gate is the other one.
///
/// `None` also answers a region with no frame, and that is not a gate but an
/// absence: [`FrameRoots`] needs one, and a region with no frame has no presence
/// for 402-411's search to raise on, so the dispatch never runs and nothing is
/// subscribed to.
pub fn group_subscriber(
    groups: &crate::groups::GroupsClient,
    terrain: &Option<Arc<TerrainFrame>>,
    delivery: Option<Arc<dyn crate::group_chat::Delivery>>,
) -> Option<Arc<GroupNoticeSubscriber>> {
    if !groups.registered() {
        return None;
    }
    let (Some(frame), Some(delivery)) = (terrain.as_ref(), delivery) else {
        return None;
    };
    Some(Arc::new(GroupNoticeSubscriber::new(
        GroupNoticeDelivery::new(Arc::new(FrameRoots::new(Arc::clone(frame))), delivery),
    )))
}

/// Put the region's XML-RPC dispatch on an app whose own root dispatch does not
/// own `/`, which is what [`attach`] does when `RemoteAdmin` is off or listens on
/// another port.
///
/// A layer and not a route, because `BaseHttpServer.HandleRequest` is one
/// dispatch and not a route table. `OPTIONS` is answered at 622-637 before the
/// path is tested, on any path, and the root check at 639 encloses the
/// content-type switch at 659; a merge of `Router::new().route("/", post(root))`
/// takes `/` out of that dispatch and answers 405 for `OPTIONS` and 404 for a
/// JSON-RPC object, neither of which the region's port answered before the module
/// existed. [`grid_root`] intercepts only the branch the switch's `default` case
/// at 675-692 sends to `HandleXmlRpcRequests` and hands every other request to
/// the app, so the region's own root dispatch keeps answering the rest.
pub fn mount(app: Router, handler: Arc<Handler>) -> Router {
    app.layer(axum::middleware::from_fn_with_state(handler, grid_root))
}

/// The layer [`mount`] installs, and the pin's `default` case at 675 and nothing
/// else of its root dispatch.
async fn grid_root(
    State(handler): State<Arc<Handler>>,
    request: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    // 622-637 answers `OPTIONS` before the path is tested and on any path, with
    // the pin's three headers and a 200; the region's own dispatch writes them.
    if request.method() == Method::OPTIONS || request.uri().path() != "/" {
        return next.run(request).await;
    }
    // The switch at 659 names two content types and sends each to a handler of
    // its own, which the region's dispatch answers; every other type, and no type
    // at all, falls through to 690's `HandleXmlRpcRequests`.
    if !xml_rpc(request.headers()) {
        return next.run(request).await;
    }
    root(handler, request).await
}

/// The switch at 659 compares the whole `Content-Type` header, as .NET compares
/// it and as the region's own root dispatch does beside it.
fn xml_rpc(headers: &HeaderMap) -> bool {
    !matches!(
        headers.get(CONTENT_TYPE).map(HeaderValue::as_bytes),
        Some(b"application/json-rpc" | b"application/llsd+xml")
    )
}

async fn root(handler: Arc<Handler>, request: Request<Body>) -> Response {
    let gzip = is_gzip(request.headers());
    let Some(ConnectInfo(address)) = request.extensions().get::<ConnectInfo<SocketAddr>>() else {
        // A server started without connect info has no address to check the
        // published set against, and refusing is the only answer that is not a
        // guess. The same rule as `root_with` in `crate::remote_admin`.
        tracing::error!(target: TARGET, "A grid instant message arrived with no connect info");
        return Reply::NotFound.into_response();
    };
    // `BaseHttpServer.cs` 1219 builds the caller out of the request and not out
    // of the address alone, and the script marker is half of it.
    let caller = HttpCaller::of(request.headers(), address.ip());
    // `HttpRequest.cs` 327-328 refuses on the declared `Content-Length` before
    // any handler runs; the loop below then covers a body with no header at all,
    // which a chunked request has. The bound is the mount's own, which is the
    // one [`Source`] reads the frames under.
    let mount = Mount::Inbound;
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    if let Some(declared) = declared
        && declared > mount.raw_cap() as u64
    {
        mount.raw_leg().refuse(declared as usize);
        return Reply::TooLarge.into_response();
    }
    // The body is read frame by frame rather than with `axum::body::to_bytes`,
    // which reports the limit and every other failure a body can have through
    // one error type. The two must not read alike: the limit is a refusal
    // charged to `im.grid-inbound-body` with a size actually read, while
    // anything else is a transport fault the pin answers as a request whose body
    // it could not read. The observed size is the bytes read up to and including
    // the frame that crossed the bound, not the bound itself.
    //
    // [`Source`] is the reading, and it refuses a frame at a time: a body that
    // has passed the cap ends here and the rest of it is never *kept*, and a gzip
    // one is not handed over until its stream has been read to its end. It is
    // still read and thrown away before the answer goes out, which
    // `crate::remote_admin::drain_refused` does for both mounts.
    let mut body = request.into_body();
    let mut source = Source::new(gzip, mount);
    loop {
        let next = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await;
        match next {
            None => break,
            Some(Err(error)) => {
                tracing::warn!(
                    target: TARGET,
                    "the request body from {} could not be read: {error}",
                    caller.address
                );
                return Reply::NotFound.into_response();
            }
            Some(Ok(frame)) => {
                // A frame carrying trailers holds no data.
                let Ok(chunk) = frame.into_data() else {
                    continue;
                };
                if let Err(reply) = source.push(&chunk) {
                    // The refusal is decided; the caller's rest of the body is
                    // read and discarded before the answer goes out, so that a
                    // caller still writing reads an answer and not an abort.
                    // The drain is charged on what the listener consumed — the
                    // frame that crossed the cap included, which the source does
                    // not retain — so an exhausted raw budget owes it no wait.
                    let read = source.consumed_len();
                    drain_refused(body, mount, read, declared).await;
                    return reply.into_response();
                }
            }
        }
    }
    if let Err(reply) = source.finish() {
        return reply.into_response();
    }
    handler.reply(source.body(), caller).await.into_response()
}

/// `InstantMessageResponse` 441-448: one member, `"TRUE"` or `"FALSE"`. The
/// CORS header rides along because the pin adds it only inside the branch where
/// a method was found (1260), and this one was.
fn success_reply(success: bool) -> Reply {
    Reply::Xml {
        body: response(&[(
            "success".to_owned(),
            Value::String(if success { "TRUE" } else { "FALSE" }.to_owned()),
        )]),
        cors: true,
    }
}

/// `FailureResponse` 436-439, which is `InstantMessageResponse(false)`.
fn refusal() -> Reply {
    success_reply(false)
}

/// Charge one crossing of [`MAX_REQUEST_BODY`] to `im.grid-inbound-body`, with
/// the size actually read. `crate::remote_admin::Leg::Inbound` reaches it, which
/// is what lets one source report a crossing under either of the two bounds.
pub(crate) fn refuse_body(observed: usize) {
    refuse(
        IM_GRID_INBOUND_BODY,
        Kind::Hard,
        MAX_REQUEST_BODY as u64,
        observed as u64,
        "grid-instant-message",
    );
}

/// Whether any of [`CAST_KEYS`] the pin reaches holds a value that is neither
/// text nor null. `message_key` is reached only while the module holds a key
/// (253-264), and a member the guard never reads throws nothing.
fn cast_fault(members: &[(String, Value)], message_key_read: bool) -> bool {
    CAST_KEYS.iter().any(|name| {
        if !message_key_read && *name == "message_key" {
            return false;
        }
        matches!(
            member(members, name),
            Some(value) if !matches!(value, Value::String(_) | Value::Nil)
        )
    })
}

/// One member's value, by the first hit. A repeated member name never reaches
/// here — `MethodCall::parse` refuses the body the way the pin's deserializer
/// does — so the first hit is the only hit.
fn member<'a>(members: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    members
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// The text of one member: `None` when the key is absent, and `None` for a
/// member the cast refuses too, which [`cast_fault`] has already answered false
/// and which therefore never reaches this.
fn text_of(members: &[(String, Value)], name: &str) -> Option<String> {
    match member(members, name) {
        Some(Value::String(text)) => Some(text.clone()),
        // `<nil/>` boxes as null. Every cast the pin runs on a null string
        // answers what it answers on the empty one — `UUID.TryParse` fails,
        // `Convert.ToInt32` gives 0, `IsNullOrEmpty` is true, `== "TRUE"` is
        // false — except `fromAgentName` at 286, which keeps the null where
        // Ferroan carries the empty string. The crate's entry records that one
        // difference; no viewer reads the name off a null.
        Some(Value::Nil) => Some(String::new()),
        _ => None,
    }
}

/// The request hashtable as [`InboundFields`], with the pin's own null coerce
/// for `message` at 287-289.
fn bind(members: &[(String, Value)]) -> InboundFields {
    InboundFields {
        from_agent_id: text_of(members, "from_agent_id"),
        to_agent_id: text_of(members, "to_agent_id"),
        im_session_id: text_of(members, "im_session_id"),
        timestamp: text_of(members, "timestamp"),
        from_agent_name: text_of(members, "from_agent_name"),
        message: text_of(members, "message"),
        message_is_null: matches!(member(members, "message"), Some(Value::Nil)),
        dialog: text_of(members, "dialog"),
        from_group: text_of(members, "from_group"),
        offline: text_of(members, "offline"),
        parent_estate_id: text_of(members, "parent_estate_id"),
        position_x: text_of(members, "position_x"),
        position_y: text_of(members, "position_y"),
        position_z: text_of(members, "position_z"),
        region_id: text_of(members, "region_id"),
        binary_bucket: text_of(members, "binary_bucket"),
        message_key: text_of(members, "message_key"),
    }
}

#[cfg(test)]
mod tests {
    use super::{ControlPlaneAccess, Handler, TerrainFrame, refusal};
    use crate::config::Messaging;
    use crate::incoming_message::{Dispatch, GRID_INFLIGHT, TextSubscriber};
    use ferroan_scene::terse::ViewerFeed;
    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, GodController, ObjectGroup, Presence, ViewerLink,
    };
    use std::net::IpAddr;
    use std::sync::atomic::{AtomicBool, AtomicU32};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use uuid::Uuid;

    /// `[Messaging]` with the transfer module on and no key, which is the shape a
    /// shipped region reads, and with the three subscriptions Q907's arms join.
    /// Neither test below drives a dialog an arm takes: the first is refused by
    /// the bound before the raise, and the second replaces the dispatch it built.
    fn gates(text_subscriber: bool) -> Messaging {
        Messaging {
            enabled: true,
            message_key: String::new(),
            text_subscriber,
            inventory_subscriber: true,
            lure_subscriber: true,
        }
    }

    /// Q868's finding 6: the handler's own frame round trip is inside the bound,
    /// so a request the bound turns away is answered `FALSE` and posts nothing.
    /// `FALSE` is the pin's answer when its search at 402-411 finds nobody and
    /// falls through to 412, and when `m_Scenes[0]` throws and 425-429 catches
    /// it; a request the bound will not admit is the second of those.
    #[tokio::test]
    async fn a_saturated_bound_answers_false_without_posting_a_read() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let handler = Handler::new(
            Some(Arc::clone(&frame)),
            ControlPlaneAccess::default(),
            &gates(true),
            None,
            None,
        );
        let mut held = Vec::new();
        for index in 0..GRID_INFLIGHT {
            let permit = handler.admission.admit();
            assert!(
                permit.is_some(),
                "slot {index} of {GRID_INFLIGHT} had room and was refused"
            );
            held.push(permit);
        }
        // The smallest body that reaches the bound: `bind` reads whatever the
        // struct carries and `cast_fault` finds no member to cast, so nothing
        // past the bound is exercised and nothing past it can fail.
        let body = "<methodCall><methodName>grid_instant_message</methodName><params>\
                    <param><value><struct></struct></value></param></params></methodCall>";
        assert_eq!(
            handler
                .reply(body.as_bytes(), IpAddr::from([127, 0, 0, 1]).into())
                .await,
            refusal(),
            "the bound turned the request away and the pin's answer is false"
        );
        assert_eq!(
            handler.admission.outstanding(),
            GRID_INFLIGHT,
            "the turned-away request posted nothing and holds nothing"
        );
    }

    /// The recipient who is here: seated, logged in and arrived, which is the
    /// shape the search at `MessageTransferModule.cs` 402-411 raises on.
    const RECIPIENT: Uuid = Uuid::from_u128(0x868_0011);
    /// The sender in the region that posted, which is neither recipient.
    const SENDER: Uuid = Uuid::from_u128(0x868_0012);
    /// The session id, not nil, so a packet's `id` is it and not the XOR
    /// `LLClientView.cs` 1197-1200 writes for a nil one.
    const SESSION: Uuid = Uuid::from_u128(0x868_0013);
    /// The region the *sending* region named.
    const REMOTE_REGION: Uuid = Uuid::from_u128(0x868_0014);
    /// The window that proves nothing was delivered. The post is refused and not
    /// delayed, so the window is for the frame's own delivery thread and it is the
    /// one `tests/grid_instant_message.rs` gives the same question.
    const QUIET: Duration = Duration::from_millis(1_500);

    /// A `grid_instant_message` call carrying the fifteen members
    /// `MessageTransferModule.cs` 243-251 tests with `ContainsKey` and casts
    /// none of them, in the pin's order, as the integration rig's `call` builds
    /// it. A unit test of the handler carries its own body: the two cannot share
    /// one across the crate boundary, and the fifteen members are what the
    /// deserializer's own guards read.
    fn body() -> String {
        body_over_dialog("AA==")
    }

    /// [`body`] over another dialog. Dialog 32 is `GroupNotice` and the base64 of
    /// its byte is `IA==`; the fixture's case 11a records the same figure as
    /// `in  dialog=32`. The other fourteen members are unchanged, and
    /// `MessageTransferModule.cs` 243-251 tests each by name and casts none, so
    /// the dialog is the only thing the two bodies differ in.
    fn body_over_dialog(dialog: &str) -> String {
        body_over_dialog_from_group(dialog, "TRUE")
    }

    /// [`body_over_dialog`] with the `from_group` member set to `from_group`.
    /// 738's `msg.fromGroup == true` is the arm's filter, and the cast at
    /// `instant_message.rs` 514 reads it as `== Some("TRUE")`, so `"FALSE"` is the
    /// body a group did not send: the dialog the switch at 743 admits and the
    /// member the filter reads disagreeing. The fixture's inbound grid cases are
    /// all `from_group=1` and the arm's own false case lives behind fakes in
    /// `group_notice_delivery`'s tests; what `"FALSE"` drives here is the mapping
    /// through `receive` and the handler's reply, which no fake reaches.
    fn body_over_dialog_from_group(dialog: &str, from_group: &str) -> String {
        let members = [
            ("from_agent_id", SENDER.to_string()),
            ("to_agent_id", RECIPIENT.to_string()),
            ("im_session_id", SESSION.to_string()),
            ("timestamp", "1710000000".to_owned()),
            ("from_agent_name", "Remote Sender".to_owned()),
            ("message", "hello from the next region over".to_owned()),
            ("dialog", dialog.to_owned()),
            ("from_group", from_group.to_owned()),
            ("offline", "AA==".to_owned()),
            ("parent_estate_id", "4".to_owned()),
            ("position_x", "1".to_owned()),
            ("position_y", "2".to_owned()),
            ("position_z", "3".to_owned()),
            ("region_id", REMOTE_REGION.to_string()),
            ("binary_bucket", "Bw==".to_owned()),
        ];
        let mut out = String::from(
            "<methodCall><methodName>grid_instant_message</methodName><params><param>\
             <value><struct>",
        );
        for (name, value) in members {
            out.push_str("<member><name>");
            out.push_str(name);
            out.push_str("</name><value><string>");
            out.push_str(&value);
            out.push_str("</string></value></member>");
        }
        out.push_str("</struct></value></param></params></methodCall>");
        out
    }

    /// The fmt lines a captured run writes, under a lock, as `attachment_save.rs`
    /// and `remote_admin.rs`'s own tests carry them.
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            CapturedLines(Arc::clone(&self.0))
        }
    }

    /// A running frame with [`RECIPIENT`] attached, logged in and arrived, and the
    /// feed its viewer reads.
    ///
    /// The arrival is not decoration. `ScenePresence` sets `IsChildAgent` true in
    /// its constructor (1185) and only `MakeRootAgent` (1484), which
    /// `CompleteMovement` reaches (2375), clears it, so a presence the frame holds
    /// between the two is a child to the search at 402-411, the raise count is
    /// zero and the arm this file's next test drives is never reached.
    async fn seated() -> (Arc<TerrainFrame>, Arc<ViewerFeed>) {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let feed = frame.new_feed();
        frame
            .attach(
                RECIPIENT,
                ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Rita".into(),
                        last_name: "Receiver".into(),
                        title: String::new(),
                        visual_params: vec![1],
                        texture: vec![2],
                        height: 1.8,
                        hover: 0.0,
                    }),
                    teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                    rights: DeleteRights::default(),
                    god: GodController::default(),
                },
            )
            .expect("the frame takes the attach")
            .wait()
            .await
            .expect("the attach answered");
        let pose = Presence {
            position: [96.0, 96.0, 20.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .post_login(RECIPIENT, pose, Uuid::nil())
            .expect("the frame takes the login")
            .wait()
            .await
            .expect("the login answered");
        frame
            .arrive(RECIPIENT, pose, [1.0, 0.0, 0.0])
            .expect("the frame takes the arrival")
            .wait()
            .await
            .expect("the arrival answered");
        (frame, feed)
    }

    /// Stop a frame and wait until it refuses a post. `stop` hands the request to
    /// the worker and answers nothing, so the refusal is not immediate; the probe
    /// is the frame's own door and the thousand-millisecond bound is the test's
    /// own, reported as a panic rather than waited out.
    async fn stopped(frame: &Arc<TerrainFrame>) {
        frame.stop();
        for _ in 0..1_000 {
            if frame.presence_rows(None).is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the frame never refused a post");
    }

    /// Q868's fourth self-review round, finding 2: the arm that answers `FALSE`
    /// when the raise reports a subscription took the message and no delivery
    /// entered the frame. Without this test that arm could be deleted and the
    /// whole suite would stay green, which is the finding.
    ///
    /// Production reaches it one way and the way is a race. The presence read at
    /// `MessageTransferModule.cs` 402-411 answers, the region stops before
    /// `InstantMessageModule.cs` 165-188's post reaches the frame, and `deliver`
    /// finds its permit and a closed channel and answers [`Outcome::Undelivered`]
    /// from `incoming_message::deliver`. No test can time that without a seam, and
    /// the seam here is the one the arm reads: the dispatch the handler raises on
    /// is replaced with one carrying a real [`TextSubscriber`] built over a frame
    /// that has stopped, while the handler keeps the live frame its own presence
    /// search reads. [`Handler::new`] gives the subscription the handler's own
    /// frame, so the pair this test builds is one production does not build. What
    /// it drives is the production arm and the production subscription's refusal;
    /// what it witnesses is the reply and not the race that reaches it.
    ///
    /// `FALSE` is not the pin's answer for this state — the pin has no delivery of
    /// its own to fail, 402-411 raises and 409 answers from the presence search —
    /// so the expectation is the pin's own catch at 425-429, the answer a request
    /// the pin could not finish gets, and the sending region is then told to look
    /// the recipient up again rather than to believe the text arrived.
    ///
    /// **What the arm under test is witnessed by is the reply and the two lines,
    /// and not the quiet window below.** The handler has one delivery path,
    /// `self.dispatch.trigger` at 435, and this test replaces that dispatch at
    /// 1054, so the only post the message can make is the one `deliver` makes to
    /// the frame the subscription holds — `closed`, stopped, and with no thread
    /// draining its queue to a feed of its own. No `InstantMessage` packet can
    /// therefore reach `feed`, and `!delivered` cannot go red whatever the arm at
    /// 436-443 does. It is kept as a **control** against a second delivery path
    /// appearing — the handler posting to the frame it was handed instead of to
    /// the dispatch, which would deliver the message and answer FALSE for it, the
    /// double delivery the reply exists to prevent — and not as a witness. What
    /// drives the arm red is the mutation: `.scratch/mutation4.sh` deletes
    /// 436-443 and runs the lib binary against it, 1543 passed and 1 failed, the
    /// one failure this test answering TRUE where it expects FALSE. A control that
    /// cannot be driven red is worth less than the time it costs unless it says so,
    /// so it says so here rather than reading as a guarantee.
    #[tokio::test]
    async fn a_message_a_subscription_took_and_never_posted_answers_false() {
        let (frame, feed) = seated().await;
        let closed = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        stopped(&closed).await;

        let mut handler = Handler::new(
            Some(Arc::clone(&frame)),
            ControlPlaneAccess::default(),
            &gates(true),
            None,
            None,
        );
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(TextSubscriber::new(Some(closed))));
        handler.dispatch = Arc::new(dispatch);

        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let body = body();
        let reply = handler
            .reply(body.as_bytes(), IpAddr::from([127, 0, 0, 1]).into())
            .await;
        assert_eq!(
            reply,
            refusal(),
            "the raise took the message and nothing entered the frame, so the \
             sender is told the text did not arrive"
        );

        // The control the doc names. It watches the feed of the frame the handler
        // holds, which is not the frame the delivery is posted to, so it cannot go
        // red on the wiring above; what it guards is a second delivery path
        // appearing and delivering for a message the handler answers FALSE for.
        let mut delivered = false;
        let deadline = Instant::now() + QUIET;
        while Instant::now() < deadline {
            for packet in feed.take_avatar_packets(64) {
                if matches!(packet, AvatarPacket::InstantMessage(_)) {
                    delivered = true;
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(
            !delivered,
            "control, not witness: a second delivery path reached the recipient's \
             viewer for a message the handler answered FALSE for"
        );

        // Two lines and both are the arm's: the subscription's own record that the
        // post was refused, and the handler's that the sender is answered FALSE
        // for it. The second is the line the deleted arm used to write, and
        // requiring it is what makes this test fail when that arm goes.
        let captured =
            String::from_utf8_lossy(&lines.lock().unwrap_or_else(|poison| poison.into_inner()))
                .to_string();
        for wanted in [
            "was not posted to the frame",
            "reached the frame and was not posted",
        ] {
            assert!(
                captured.contains(wanted),
                "the capture carries no line containing {wanted:?}: {captured:?}"
            );
        }
    }

    /// A groups connector that answers [`crate::groups::GroupsClient::registered`], which is
    /// [`super::group_subscriber`]'s gate: `GroupsModule.cs` 130-131's `m_groupsEnabled`,
    /// turned off at 141-144 when the connector answers null. The remote
    /// connector is the one that registers without opening a store, and the arm it
    /// gates makes **no** connector call — case 11a records `connector_calls=-` —
    /// so the URI is never dialled. Port 9 is the discard service and nothing
    /// listens on it in a test run.
    fn registered_groups() -> crate::groups::GroupsClient {
        let config = ferroan_config::Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
             ServicesConnectorModule=Groups Remote Service Connector\n\
             GroupsServerURI=http://127.0.0.1:9/\n",
        )
        .expect("the groups section parses");
        let client = crate::groups::GroupsClient::from_config(&config)
            .expect("the remote connector registers");
        assert!(
            client.registered(),
            "the gate the subscription is built behind, and a client that answers \
             false here would leave the test driving the text subscription alone"
        );
        client
    }

    /// Q942's first finding, replayed through the production handler: a group
    /// notice arriving from another region reaches the seated root it names.
    ///
    /// Before the fix the dispatch point carried the text subscription alone and
    /// `InstantMessageModule.cs` 146-156's `default: return;` refuses dialog 32
    /// and dialog 3, so the message was acknowledged and dropped and the only
    /// record left was the handler's untaken line. `GroupsModule.cs` 177
    /// subscribes this arm and 748 forwards the message to the local root; the
    /// subscription is [`super::group_subscriber`]'s and the gate is the connector's
    /// registration, so this test builds one and drives `Handler::reply`.
    ///
    /// **The witness is the packet on the recipient's feed and not the reply.**
    /// The reply is `TRUE` before and after, because the pin's answer at
    /// `MessageTransferModule.cs` 409 is the presence search's and not the
    /// delivery's — which is exactly why the loss was invisible to the sending
    /// region. What the packet carries is the message the body carried, unedited:
    /// the timestamp the sender posted and not one the region stamped, `offline`
    /// 0 and not the 1 `deliver` writes for the text
    /// path, and the session id the body named rather than the XOR the encoder's
    /// nil branch exists for. `GroupsModule.cs` 748 hands `msg` on and case 11a
    /// records `sent_is_the_same_object=1`, `connector_calls=-` and
    /// `notice_stored=0`, so nothing is re-stamped, no connector is read and no
    /// row is stored. The second witness is the **absence** of the untaken line.
    ///
    /// The expectations are the C# at the pin over this body's own members, and
    /// the fixture supplies the shape of the forward and not these figures. The
    /// field-level witness of case 11a's recorded wire block — all sixteen
    /// `wire_0_im_*` lines against the same arm's output — is
    /// `group_notice_delivery::tests::the_wire_block_matches`, which is where the
    /// fixture is read; duplicating it here would put a second copy of the
    /// encoder's expectations in a second file.
    #[tokio::test]
    async fn a_grid_group_notice_is_forwarded_to_the_seated_root_through_the_handler() {
        let (frame, feed) = seated().await;
        let groups = registered_groups();
        let delivery: Arc<dyn crate::group_chat::Delivery> =
            Arc::new(crate::group_chat::FrameDelivery::new(Arc::clone(&frame)));
        let subscriber =
            super::group_subscriber(&groups, &Some(Arc::clone(&frame)), Some(delivery))
                .expect("a registered connector, a frame and a handle build the subscription");
        let handler = Handler::new(
            Some(Arc::clone(&frame)),
            ControlPlaneAccess::default(),
            &gates(true),
            None,
            Some(subscriber),
        );

        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let log = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(log);

        let body = body_over_dialog("IA==");
        let reply = handler
            .reply(body.as_bytes(), IpAddr::from([127, 0, 0, 1]).into())
            .await;
        assert_eq!(
            reply,
            super::success_reply(true),
            "the presence search found the recipient and the reply is its own, \
             which is the pin's answer at 409 whatever the delivery did"
        );

        // The whole window, not until the first packet: a second forward would
        // be a second delivery for one message, and 748's send runs once.
        let mut delivered = Vec::new();
        let deadline = Instant::now() + QUIET;
        while Instant::now() < deadline {
            for packet in feed.take_avatar_packets(64) {
                if let AvatarPacket::InstantMessage(message) = packet {
                    delivered.push(message);
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            delivered.len(),
            1,
            "one forward reached the recipient's viewer, which is the loss this \
             test closes: before it the count was zero and the reply was still TRUE"
        );
        let block = &delivered[0].message_block;
        assert_eq!(block.dialog, 32, "the dialog the switch at 743 admitted");
        assert!(block.from_group, "738's `msg.fromGroup == true`");
        assert_eq!(
            block.to_agent_id, RECIPIENT,
            "744-745's `msg.toAgentID`, the agent the walk found"
        );
        assert_eq!(
            delivered[0].agent_data.agent_id, SENDER,
            "748 hands the message on and `fromAgentID` is not rewritten"
        );
        assert_eq!(
            block.id, SESSION,
            "the session id the body named, and not the encoder's nil branch: a \
             re-stamped or rebuilt message would carry the XOR or a new one"
        );
        assert_eq!(
            block.timestamp, 1_710_000_000,
            "the sender's timestamp, forwarded and not re-stamped"
        );
        assert_eq!(
            block.offline, 0,
            "the body's own offline byte and not the 1 [`deliver`] writes for the \
             text path, whose five dialogs do not include 32"
        );
        assert_eq!(block.parent_estate_id, 4, "ParentEstateID, forwarded");
        assert_eq!(block.region_id, REMOTE_REGION, "RegionID, forwarded");
        assert!(
            String::from_utf8_lossy(&block.message).starts_with("hello from the next region over"),
            "the body the arm forwarded is the body that arrived: {:?}",
            String::from_utf8_lossy(&block.message)
        );

        let captured =
            String::from_utf8_lossy(&lines.lock().unwrap_or_else(|poison| poison.into_inner()))
                .to_string();
        assert!(
            !captured.contains("no subscription took it"),
            "the loss left that line behind and nothing was delivered; the message \
             was forwarded here, so the line must be gone: {captured:?}"
        );
    }

    /// A [`crate::group_chat::Delivery`] that refuses the way a spent budget does:
    /// `Err` at the seam and nothing on any feed. The shape is
    /// `group_notice_delivery::tests`' `FakeDelivery::refusing`, which is private
    /// to that module, and the error is [`crate::group_chat::DeliveryError::NoPermit`]
    /// because the region here is running and not stopping.
    struct RefusingDelivery;

    impl crate::group_chat::Delivery for RefusingDelivery {
        fn send(
            &self,
            _to: Uuid,
            _message: &ferroan_scene::instant_message::OutboundMessage,
        ) -> Result<(), crate::group_chat::DeliveryError> {
            Err(crate::group_chat::DeliveryError::NoPermit)
        }
    }

    /// Q942's self-review round, finding 5, the `NotSent` arm: a dialog-32 group
    /// notice whose forward the delivery refuses. `GroupNoticeSubscriber::receive`
    /// maps `Forwarded::NotSent` to `Outcome::Undelivered` — taken, and no
    /// delivery entered the frame — and `taken && !delivered` is the one case the
    /// handler answers otherwise than with the presence search's answer. The pin
    /// has no case for this at 748, whose `SendInstantMessage` returns void on a
    /// client the walk found, so the `FALSE` is Ferroan's, as the `Undelivered`
    /// doc says. Flipping the mapping to `Refused` reddens this test twice over:
    /// the reply becomes `TRUE` and the line becomes the untaken one. The forward
    /// test above witnesses `Sent => Outcome::Taken` from the other side, and the
    /// from-no-group test below witnesses the reply side of `Refused`.
    #[tokio::test]
    async fn a_group_notice_whose_delivery_refuses_answers_false_through_the_handler() {
        let (frame, feed) = seated().await;
        let groups = registered_groups();
        let delivery: Arc<dyn crate::group_chat::Delivery> = Arc::new(RefusingDelivery);
        let subscriber =
            super::group_subscriber(&groups, &Some(Arc::clone(&frame)), Some(delivery))
                .expect("a registered connector, a frame and a handle build the subscription");
        let handler = Handler::new(
            Some(Arc::clone(&frame)),
            ControlPlaneAccess::default(),
            &gates(true),
            None,
            Some(subscriber),
        );

        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let log = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(log);

        let body = body_over_dialog("IA==");
        let reply = handler
            .reply(body.as_bytes(), IpAddr::from([127, 0, 0, 1]).into())
            .await;
        assert_eq!(
            reply,
            refusal(),
            "the subscription took the message and no delivery entered the frame, \
             which is the one case the handler answers FALSE for and not with the \
             presence search's TRUE"
        );

        // The refusal never reaches a feed, read over the whole window the forward
        // test reads its own: the handle refused at the seam and the viewer holds
        // nothing.
        let mut delivered = 0;
        let deadline = Instant::now() + QUIET;
        while Instant::now() < deadline {
            for packet in feed.take_avatar_packets(64) {
                if let AvatarPacket::InstantMessage(_) = packet {
                    delivered += 1;
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(
            delivered, 0,
            "the handle refused before the frame saw a post"
        );

        let captured =
            String::from_utf8_lossy(&lines.lock().unwrap_or_else(|poison| poison.into_inner()))
                .to_string();
        assert!(
            captured.contains("reached the frame and was not posted"),
            "the taken-but-not-delivered line is the handler's record of the arm's \
             `NotSent`: {captured:?}"
        );
        assert!(
            !captured.contains("no subscription took it"),
            "the message was taken, and the untaken line belongs to `!taken`: {captured:?}"
        );
    }

    /// Q942's self-review round, finding 5, the `Refused` arm: a dialog-32 body
    /// that is not from a group. 738's `msg.fromGroup == true` fails, the arm
    /// returns `Forwarded::Refused`, and `receive` maps `Refused` to
    /// `Outcome::Refused` — the raise reads nothing back, the reply is the
    /// presence search's own at 409, and the untaken line is the only record a
    /// refusal leaves. Flipping the `Refused | NoRoot` mapping to `Undelivered`
    /// reddens this test twice over: the reply becomes `FALSE` and the line
    /// becomes the not-posted one. The `NoRoot` half of the same arm is witnessed
    /// at the raise by the test below, which the handler cannot reach: a recipient
    /// whose presence is a child or absent gives the search at 402-411 no raise,
    /// so the subscription is never invoked.
    #[tokio::test]
    async fn a_group_notice_from_no_group_is_refused_and_answers_the_presence_answer() {
        let (frame, feed) = seated().await;
        let groups = registered_groups();
        let delivery: Arc<dyn crate::group_chat::Delivery> =
            Arc::new(crate::group_chat::FrameDelivery::new(Arc::clone(&frame)));
        let subscriber =
            super::group_subscriber(&groups, &Some(Arc::clone(&frame)), Some(delivery))
                .expect("a registered connector, a frame and a handle build the subscription");
        let handler = Handler::new(
            Some(Arc::clone(&frame)),
            ControlPlaneAccess::default(),
            &gates(true),
            None,
            Some(subscriber),
        );

        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let log = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(log);

        let body = body_over_dialog_from_group("IA==", "FALSE");
        let reply = handler
            .reply(body.as_bytes(), IpAddr::from([127, 0, 0, 1]).into())
            .await;
        assert_eq!(
            reply,
            super::success_reply(true),
            "738 declined before 745's walk and the raise reads nothing back, so \
             the reply is the presence search's own at 409"
        );

        // The real handle would have delivered a from-group notice to the seated
        // root over the whole window; the filter must have refused before 748.
        let mut delivered = 0;
        let deadline = Instant::now() + QUIET;
        while Instant::now() < deadline {
            for packet in feed.take_avatar_packets(64) {
                if let AvatarPacket::InstantMessage(_) = packet {
                    delivered += 1;
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(delivered, 0, "the arm forwarded nothing past 738");

        let captured =
            String::from_utf8_lossy(&lines.lock().unwrap_or_else(|poison| poison.into_inner()))
                .to_string();
        assert!(
            captured.contains("no subscription took it"),
            "the untaken line is the only record a refusal leaves: {captured:?}"
        );
        assert!(
            !captured.contains("reached the frame and was not posted"),
            "nothing was taken, so nothing was taken-and-lost: {captured:?}"
        );
    }

    /// Q942's self-review round, finding 5, the `NoRoot` arm at the raise: 745's
    /// walk finding no active root answers null at 747, and `receive` maps
    /// `Forwarded::NoRoot` to `Outcome::Refused` beside `Refused` — one arm, one
    /// mapping. The handler cannot reach it, which is why this test drives
    /// `Dispatch::trigger` with the real subscription as the finding names: a
    /// recipient whose presence is a child or absent gives the search at 402-411
    /// no raise, `report.raises()` is zero and the subscription is never invoked.
    /// The pair is the mapping's whole effect on the raise — `invoked` 1, `taken`
    /// false, `delivered` false — and flipping `NoRoot` to `Undelivered` sets
    /// `taken` and reddens it. The reply the handler gives on `Outcome::Refused`,
    /// the presence answer, is witnessed by the from-no-group test above through
    /// `Handler::reply`.
    #[tokio::test]
    async fn a_group_notice_to_an_agent_with_no_root_here_is_refused_by_the_subscription() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let delivery: Arc<dyn crate::group_chat::Delivery> =
            Arc::new(crate::group_chat::FrameDelivery::new(Arc::clone(&frame)));
        let subscriber = super::group_subscriber(
            &registered_groups(),
            &Some(Arc::clone(&frame)),
            Some(delivery),
        )
        .expect("a registered connector, a frame and a handle build the subscription");
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(subscriber);

        // 744-745's message: dialog 32, from a group, to an agent this region
        // holds no root for. The frame is bare, so 745's walk answers null at 747
        // and nothing is forwarded; the real handle is never reached.
        let mut message = crate::instant_message::GridInstantMessage::new(SENDER, RECIPIENT);
        message.dialog = ferroan_client::DIALOG_GROUP_NOTICE;
        message.from_group = true;
        message.im_session_id = SESSION;

        let triggered = dispatch.trigger(&mut message, None).await;
        assert_eq!(
            triggered,
            crate::incoming_message::Triggered {
                invoked: 1,
                taken: false,
                delivered: false,
                owed: false,
            },
            "747's null is the arm's walk finding nobody, and Refused leaves the \
             raise reading nothing back"
        );
    }

    /// Q942's self-review round, finding 4: the gate is the connector's
    /// registration and nothing else. `group_subscriber` answers `None` on
    /// `!groups.registered()` — `GroupsModule.RegionLoaded` 130-131's
    /// `m_groupsEnabled` — before it reads the frame or the handle, so the shipped
    /// default connector builds no subscription even with both seams present. The
    /// four `[Messaging]` tests in `tests/grid_instant_message.rs` pass the
    /// default connector **and** no delivery handle, so they answer `None` on the
    /// second clause either way and cannot tell the gate from the missing handle.
    /// This test holds the two seams fixed and moves only the connector, so
    /// deleting the gate reddens it; the registered half is the same two seams
    /// with the connector that answers, which is 177's `+=`.
    #[test]
    fn the_group_notice_subscription_gate_is_the_connector_registration() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let delivery: Arc<dyn crate::group_chat::Delivery> =
            Arc::new(crate::group_chat::FrameDelivery::new(Arc::clone(&frame)));

        assert!(
            super::group_subscriber(
                &crate::groups::GroupsClient::default(),
                &Some(Arc::clone(&frame)),
                Some(Arc::clone(&delivery)),
            )
            .is_none(),
            "130-131 answers before the seams are read: the shipped default \
             connector registers no source and builds nothing"
        );

        let registered = registered_groups();
        assert!(
            super::group_subscriber(&registered, &Some(Arc::clone(&frame)), Some(delivery))
                .is_some(),
            "177's `+=` on a registered connector, over the same two seams the \
             `None` above carried"
        );
    }
}
