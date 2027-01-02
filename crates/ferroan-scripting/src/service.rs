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
// The source file carries the grant this notice lists: the Halcyon and
// OpenSimulator contributor lines at LSLSystemAPI.cs 2-3 and the 2015
// BSD-3-Clause grant of 9-37 (the whole notice at 1-37); the Halcyon text
// is in licenses/Halcyon.txt, and NOTICE.md records the Phlox.ScriptEngine
// Apache-2.0 origin, licenses/Phlox.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs 15432-15450 (llEmail),
//     21574-21612 (llTargetedEmail, three arguments) and 21649-21665
//     (llTargetedEmail, four arguments) — the three bodies the email
//     registrations carry. The rest of the file is the service door Q273a
//     wrote and this row's lane wiring, Ferroan's own code.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: the three bodies keep the pin's order, guards and
// wakes, reorganised onto the lane's door — the sleep travels with the
// answer as the outcome's delay instead of a ScriptSleep call, the send
// goes over the door's reach, and the pin's own field reads arrive as one
// owned part-facts answer per call. The C# source is not copied. Ferroan
// changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The service door: the region's services a lane body reaches (Q273a).
//!
//! Q273 gave the service-call lane its park, its workers, its deadline and its
//! answer path, and left one thing out: no production [`LaneRegistration`]
//! existed, so a script that made a yielding call parked and then faulted with
//! the lane's own message. This module is the other half — the per-session door
//! a registered body runs through, and the production body of the call this row
//! proves.
//!
//! # The rule a body lives by, and how the door keeps it
//!
//! [`LaneBody`](crate::LaneBody) is documented in `lane.rs` as capturing
//! nothing the region owns, because a worker the stop join abandons — still
//! inside its body at the 5,000 ms budget, reported on `script.lane-join` —
//! keeps running and keeps whatever its closure captured past region shutdown.
//! A body that reached the region through an `Arc` would break that rule, so
//! the region's implementation of [`ServiceDoor`] holds the region's state
//! **weakly** and upgrades it before it touches anything. An abandoned body
//! therefore holds a weak reference and an owned [`ServiceHost`], and once the
//! region is gone every call answers the pin's own missing-module return —
//! `World.RequestModuleInterface<IEmailModule>()` null
//! (`LSLSystemAPI.cs` 15456-15457 at Pin10 `7dbaf74dd6`) — which is what the
//! call does there anyway.
//!
//! # Threading
//!
//! A body runs on a `ferroan-service` or `ferroan-async` worker, never on the
//! script thread and never on the frame thread (D6). The door's calls therefore
//! take the region's own locks and block nothing the frame needs: the email
//! module sits behind its own mutex, as the region's URL module sits behind
//! [`UrlHost`](crate::UrlHost)'s, and the frame is never waited on. An event the
//! body produces is not posted from the worker: it rides the lane's answer
//! ([`LaneOutcome::email`]) and the script thread posts it prim-wide, which is
//! the pin's own ordering taken one driver later — `PostObjectEvent` enqueues
//! into a per-prim lane and a thread-pool work item delivers it
//! (`PhloxEngine.cs` 1968-2017, 2022-2058), while Ferroan's driver is the
//! script thread's lane step, as every other driver is
//! (`crates/ferroan-scene/src/frame.rs`, `pump_remote_data`).
//!
//! # Bounds
//!
//! The body's arguments are the script's own strings and keys, already bounded
//! by the engine's memory account before the shim packed them and by
//! `parse_request` on the wire. What leaves the door is bounded here: the four
//! texts of one posted `email` event together at [`EMAIL_POST_BYTES`], refused
//! before any session's queue is touched under `script.email-post-bytes`, and
//! the address, the subject and the body under the email module's own caps
//! (`email.address-chars`, `email.message-chars`, `email.queue`).
//!
//! # The send half (Q370)
//!
//! Q370 adds the family's three send calls and with them the door's fourth
//! reach, [`ServiceDoor::email_send`], over [`EmailSend`]: `IEmailModule
//! .SendEmail`'s five arguments and the nine prim facts the pin resolves inside
//! the send. Those nine do not come through the door, because the pin resolves
//! them from the scenes it holds and a door holds none; they arrive by the
//! part-facts request [`PartFactsAsk`](crate::PartFactsAsk) is the seat of, on
//! the Q460 pattern, and
//! [`D-Q370`](../../../docs/decisions/D-Q370-service-lane-prim-facts-request.md)
//! records the route and the two it refuses. The three-argument form's 4096 cap
//! is counted in .NET `String.Length`, so in UTF-16 code units and not bytes,
//! and is checked before the frame is asked for anything.
//!
//! The behaviour sources are OpenSim-Tranquillity at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
//! (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`,
//! `Source/InWorldz.Phlox/Glue/SyscallShim.cs`,
//! `Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs`,
//! `Source/Phlox.ScriptEngine/PhloxEngine.cs`); no code is copied. The
//! recordings that prove the match are `fixtures/script-oracle/service-email.txt`,
//! replayed by `crates/ferroan-region/tests/service_email.rs`, and
//! `fixtures/script-oracle/email-sends.txt`, replayed by this file's own
//! `the_email_sends_recording_matches_the_p4_f3_6_row`.

use std::sync::Arc;

use ferroan_diag::{Kind, drop_bound};
use uuid::Uuid;

use crate::lane::{
    LaneAnswer, LaneArg, LaneBody, LaneFault, LaneKind, LaneOutcome, LaneRegistration,
};
use crate::part_facts::{PartFacts, PartFactsAsk};

/// The bytes the four texts of one posted `email` event may carry together
/// (docs/LIMITS.md, `script.email-post-bytes`).
///
/// Ferroan's own bound, not the pin's: `llGetNextEmail` passes `email.time`,
/// `email.sender`, `email.subject` and `email.message` straight into the event
/// with no length test (`LSLSystemAPI.cs` 15461-15470), and the offer to the
/// other engines null-coalesces the same four (15475-15477). The queue the
/// event reads came from `InsertEmail`, which the pin bounds only by
/// `m_MaxQueueSize` — a count, not a size (`EmailModule.cs` 292-314).
///
/// The number is the send path's own budget four times over.
/// `EmailModule.SendEmail` refuses `subject.Length + body.Length >
/// m_MaxEmailSize` (`EmailModule.cs` 418-422) — the two together, not each —
/// whose shipped default is 4,096 and whose configured ceiling is 1,000,000
/// (`EmailModule.cs` 191, which Ferroan ports as `MESSAGE_CHAR_DEFAULT` and
/// `MESSAGE_CHAR_MAX` in `crates/ferroan-region/src/email.rs`). This bound
/// counts UTF-8 bytes and the module counts UTF-16 code units, and a code unit
/// outside ASCII costs up to three of them, so a mail at the shipped default
/// carries at most about 12,288 bytes of subject and body; the
/// sender is an address under the module's own 320-character cap, at most 960
/// bytes, and the time is a timestamp text, which leaves the remaining 4,096
/// bytes of the four times for both. A deployment that raises `email_max_size`
/// past about 5,100 code units can therefore queue a mail this bound drops, and
/// `docs/LIMITS.md` carries the row and the divergence.
pub const EMAIL_POST_BYTES: usize = 16_384;

/// The diagnostic route the door's refusals report under.
const ROUTE: &str = "script email";

/// One queued mail, as the pin's `Email` carries it
/// (`Source/OpenSim.Region.Framework/Interfaces/IEmailModule.cs` 32-39: four
/// `string` fields and one `int`, all public fields). These are the five values
/// the pin's `email` object event carries, in the event's own order
/// (`LSLSystemAPI.cs` 15462-15469).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceMail {
    /// `Email.time`, the first event parameter.
    pub time: Vec<u8>,
    /// `Email.sender`, the second.
    pub sender: Vec<u8>,
    /// `Email.subject`, the third.
    pub subject: Vec<u8>,
    /// `Email.message`, the fourth.
    pub message: Vec<u8>,
    /// `Email.numLeft`, the fifth: the mail's integer.
    pub num_left: i32,
}

impl ServiceMail {
    /// The four texts' combined byte count, the quantity [`EMAIL_POST_BYTES`]
    /// bounds. `num_left` is an integer and is not counted.
    pub fn text_bytes(&self) -> usize {
        self.time.len() + self.sender.len() + self.subject.len() + self.message.len()
    }

    /// Whether the mail fits [`EMAIL_POST_BYTES`].
    pub fn fits(&self) -> bool {
        self.text_bytes() <= EMAIL_POST_BYTES
    }
}

/// The host facts one session's door carries: what the pin's bodies read off
/// `m_host` and `m_itemID`.
///
/// The three are the session's own routing, taken at the region start and not
/// region state, so a body holding them outlives the region harmlessly. A
/// session started with no gate facts (the pin's `m_host` null case, and a
/// restore outside a region, whose facts Q802 wires only for a region
/// restart) carries the nil host, and the door answers the missing-module
/// path for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceHost {
    /// `m_host.UUID`, the part the session's script belongs to. The pin reads
    /// it as the mail queue's key (`LSLSystemAPI.cs` 15458) and as the object
    /// id of a send (15440).
    pub prim: Uuid,
    /// `m_host.OwnerID`, the owner a send is charged to (`LSLSystemAPI.cs`
    /// 15440). Nil when the session was started with no gate facts.
    pub owner: Uuid,
    /// `m_itemID`, the script's own inventory item.
    pub item: Uuid,
}

impl ServiceHost {
    /// The nil host: a session with no routing, which the door answers as the
    /// pin answers a missing module.
    pub fn nil() -> Self {
        Self {
            prim: Uuid::nil(),
            owner: Uuid::nil(),
            item: Uuid::nil(),
        }
    }
}

/// What a key-value store reach answered when the store could not serve it:
/// the throw the pin's store work raises and `KeyValueRequest`'s catch-all
/// folds into `0,13` (`LSLSystemAPI.cs` 20550-20557 at Pin10), or the pin's
/// synchronous bodies fold into their `-1` (20468-20471, 20511-20515). The
/// text names the failure for the log the door writes at its end; the bodies
/// answer the code, not the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KvDoorError {
    /// The region holds no experience key-value store — the pin's null
    /// adapter or `HasKeyValueStore`-false adapter
    /// (`PhloxExperienceAdapter.cs` 48, 95). The bodies gate on
    /// [`ServiceDoor::kv_has_store`] before they reach here, so this arm is
    /// the abandoned-worker case: the region behind the door is gone.
    NoStore,
    /// A call to the store failed: transport, reply parse or the service's
    /// own error. The region's door logs the detail.
    Call(String),
}

impl std::fmt::Display for KvDoorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoStore => write!(formatter, "the region holds no experience store"),
            Self::Call(what) => write!(formatter, "the experience store call failed: {what}"),
        }
    }
}

impl std::error::Error for KvDoorError {}

/// The region's services behind one session's door (Q273a).
///
/// Every method answers the pin's own return for the case it cannot serve:
/// `None` is the missing module, the missing mail or the missing account; the
/// key-value reaches answer [`KvDoorError::NoStore`], which the bodies fold
/// into the pin's storage-exception and `-1` answers. A body never sees a
/// panic from here. A bound is not the door's to answer: the mail's own size
/// is bounded at the post (`admit_email_post`), and the lane carries a body's
/// fault as the session's fault.
///
/// These are the reaches the email family's calls make, plus the five
/// key-value reaches Q445's six bodies read through. The send half of the
/// email module — `IEmailModule.SendEmail`, the call `llEmail` and
/// `llTargetedEmail` make (`LSLSystemAPI.cs` 15440, 21602) — was the one D240
/// kept off the trait, because it needs five facts the door does not have: the
/// prim's name, its position text, the region's name, whether the prim is
/// present in this instance, and the set of local prims (`EmailModule.SendRequest`,
/// ported at `crates/ferroan-region/src/email.rs` 187-206). D240 directed this
/// row to take them over the Q432c scene bridge, and the paragraph above that
/// sentence closed that route: a body's reach into scene *state* stays on the
/// bridge, which is installed per drive on the script thread and permits one
/// call in flight per thread, and a lane worker is neither.
///
/// `docs/decisions/D-Q370-service-lane-prim-facts-request.md` amends the clause
/// and names the route the maintainer chose: the five facts and the
/// three-argument form's four come from the frame over a part-facts request on
/// the Q460 pattern ([`PartFactsAsk`](crate::PartFactsAsk)), and the send itself
/// is a door reach, because the module is the region's service and not scene
/// state. A second door onto scene state is still not added: the facts cross
/// once, as owned data, and the door never reaches the frame.
pub trait ServiceDoor: Send + Sync {
    /// The host facts this door's session carries.
    fn host(&self) -> ServiceHost;

    /// `IEmailModule.GetNextEmail(m_host.UUID, sender, subject)`
    /// (`EmailModule.cs` 578-694, the call at `LSLSystemAPI.cs` 15458).
    /// `None` is the missing module, the missing mailbox or the empty queue,
    /// and all three the pin answers by returning without posting
    /// (15457-15459).
    fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail>;

    /// `World.UserAccountService.GetUserAccount(World.RegionInfo.ScopeID,
    /// recipient).Email` (`LSLSystemAPI.cs` 21598-21599), the address the
    /// three-argument `llTargetedEmail` sends to. `None` is the missing account
    /// or the account with no email, and the pin sends nothing for either
    /// (21599).
    ///
    /// Q273a's row registered `llGetNextEmail`, which reads no account, and
    /// Q370's two `llTargetedEmail` forms are the bodies that call it
    /// (`targeted_email_body` below). A region that holds no account service
    /// answers `None`, which is what the pin answers when
    /// `World.UserAccountService` is null (21598).
    fn account_email(&self, id: Uuid) -> Option<Vec<u8>>;

    /// `IEmailModule.SendEmail(objectID, ownerID, address, subject, body)`
    /// (`EmailModule.cs` 376-440), the send `llEmail` makes at
    /// `LSLSystemAPI.cs` 15440 and the three-argument `llTargetedEmail` at
    /// 21602. `None` is no send having happened: the missing module — the pin's
    /// `World.RequestModuleInterface<IEmailModule>()` null for `llEmail`
    /// (15456) and its `emailModule?.` for the targeted form (21602) — or the
    /// module's own refusal under one of its caps, which reports on that cap's
    /// limit id. Both callers answer it by returning into their own `finally`,
    /// which is the sleep and nothing else, and so does the pin's `SendEmail`
    /// returning after it logs a refusal.
    ///
    /// `Some` carries the module's own outcome name, the string the ported
    /// `send` answers (`crates/ferroan-region/src/email.rs` 320-357); no script
    /// observes it, and it is here so a test can tell the pin's five outcomes
    /// apart instead of counting that a send happened.
    ///
    /// The five facts [`PartFacts`](crate::PartFacts) carries are inputs and not
    /// reads: the pin resolves them inside `SendEmail` from `m_Scenes`
    /// (`findPrim`, `resolveNamePositionRegionName`, `IsLocal`,
    /// `EmailModule.cs` 316-360) and a door holds no scenes, so the body asks
    /// the frame for them and passes them on. A door that invented them would
    /// send a mail the pin would not.
    fn email_send(&self, request: &EmailSend) -> Option<&'static str>;

    /// Whether the region holds an experience key-value store: the pin's
    /// `store == null || !store.HasKeyValueStore` gate
    /// (`LSLSystemAPI.cs` 20543-20544), and the synchronous bodies'
    /// `expService != null` tests (20459, 20465, 20482, 20505, 20510). False
    /// is the pin's null adapter or module-only adapter: Ferroan's client has
    /// no module-only shape, so one flag answers both
    /// (`PhloxExperienceAdapter.cs` 48, 95).
    fn kv_has_store(&self) -> bool {
        false
    }

    /// `PhloxExperienceAdapter.DataSizeKeyValue(experienceId)`
    /// (`PhloxExperienceAdapter.cs` 118-119), the used size the quota
    /// projections read — UTF-8 bytes of the pairs the store holds
    /// (`LSLSystemAPI.cs` 20426's basis; the pin's store answers
    /// `SUM(LENGTH(key)+LENGTH(value))` in .NET units,
    /// `ExperienceService.cs` `GetSize`).
    fn kv_size(&self, _experience: Uuid) -> Result<i64, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.ReadKeyValue(experienceId, key)`
    /// (`PhloxExperienceAdapter.cs` 73-74): `None` is the missing key — the
    /// pin's null — and a stored empty value is `Some(empty)`, the distinction
    /// the wiki read's `0,14` and the SL read's `0,14`-for-empty turn on
    /// (20596, 20728-20730).
    fn kv_get(&self, _experience: Uuid, _key: &[u8]) -> Result<Option<Vec<u8>>, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.CreateKeyValueStatus(experienceId, key, value)`
    /// (`PhloxExperienceAdapter.cs` 98-99): the store's own status text —
    /// `"success"`, `"exists"`, `"full"` or `"error"`
    /// (`ExperienceService.cs` 622-637) — exactly as the service answers it;
    /// the bodies map the statuses.
    fn kv_create(
        &self,
        _experience: Uuid,
        _key: &[u8],
        _value: &[u8],
    ) -> Result<String, KvDoorError> {
        Err(KvDoorError::NoStore)
    }

    /// `PhloxExperienceAdapter.UpdateKeyValueStatus(experienceId, key, value,
    /// check, original)` (`PhloxExperienceAdapter.cs` 102-103): the store's
    /// status text — `"success"`, `"mismatch"`, `"missing"`, `"full"` or
    /// `"error"` (`ExperienceService.cs` 639-657), never a create. The
    /// synchronous bodies read the same call's bool form, `"success"` and
    /// nothing else (`PhloxExperienceAdapter.cs` 79-86), which the SL bodies
    /// map over this reach's status.
    fn kv_update(
        &self,
        _experience: Uuid,
        _key: &[u8],
        _value: &[u8],
        _check: bool,
        _original: &[u8],
    ) -> Result<String, KvDoorError> {
        Err(KvDoorError::NoStore)
    }
}

/// One `IEmailModule.SendEmail` the door makes (Q370).
///
/// The pin's five arguments and the five facts its `SendEmail` resolves from
/// `m_Scenes`, crossing as owned bytes: a body runs on a lane worker, and the
/// texts are the script's own strings, which the wire carries as bytes and the
/// module's own comparisons need as `String`s. A text that is not UTF-8 has no
/// .NET-string counterpart, so the region's door answers the lookup miss for
/// it — the same divergence `email_next`'s sender and subject carry
/// (`docs/found/Q273a.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailSend {
    /// `objectID`, `m_host.UUID` (15440, 21602): the prim the mail is charged
    /// to and the key its mailbox is read under.
    pub object_id: Uuid,
    /// `ownerID`: `m_host.OwnerID` for `llEmail` (15440) and `parent.OwnerID`
    /// for the targeted form (21602), which is the group's owner and not the
    /// part's.
    pub owner_id: Uuid,
    /// `address`: the script's first argument, or the recipient's account email
    /// in the targeted form (21599, 21602).
    pub address: Vec<u8>,
    /// `subject`.
    pub subject: Vec<u8>,
    /// `body`.
    pub body: Vec<u8>,
    /// The five facts, taken from [`PartFacts`](crate::PartFacts) verbatim.
    pub facts: PartFacts,
}

/// The region's services behind one door per session.
///
/// The thread holds one of these for the region and boxes a [`ServiceDoor`] per
/// session at the start, the shape the URL module's host takes at a region
/// start (`crates/ferroan-region/src/url_host.rs`, P4.F3.9). The door is
/// per-session because the body is: a body's registration closes over its own
/// session's host facts, and the lane hands it nothing else (`lane.rs`
/// 342-358).
pub trait ServiceDoorSource: Send + Sync {
    /// The door for one session's host facts.
    fn door(&self, host: ServiceHost) -> Arc<dyn ServiceDoor>;
}

/// The three ids the pin's `RequestURL` reads off the script's host, and the
/// seat a [`UrlHostSource`] answers (Q844a).
///
/// The pin takes all three off `host`, the `SceneObjectPart` the script's item
/// sits in (`UrlModule.cs` 243-248 at Pin10 `7dbaf74dd6`): `hostID = host.UUID`
/// is the part itself, and `groupID = host.ParentGroup.UUID` is the **root
/// part's** UUID, because `SceneObjectGroup.UUID` answers
/// `m_rootPart.UUID` (`SceneObjectGroup.cs` 2033-2036) and `ParentGroup` is the
/// group the part belongs to (`SceneObjectPart.cs` 1376). So `group` is the
/// frame's root and not the part the script runs in, and the two differ for
/// every linkset member but one.
///
/// A session the frame started with no root — a linkset member whose root no
/// layer holds — carries the nil group, and the region's source still answers
/// it, where [`ServiceHost::nil`]'s door answers the missing-module path. The
/// two differ because the pin has no rootless path here to answer:
/// `UrlModule.cs` 243 and 264-267 read `host.ParentGroup.UUID` and charge the
/// count without testing it, so a refused seat would refuse a grant the pin
/// runs, and the nil key is only the module's per-group count, which the
/// release of that same URL clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UrlSeat {
    /// `host.ItemID`, the script's own inventory item.
    pub item: Uuid,
    /// The part the script runs in, which is the pin's `hostID` and the key
    /// `UrlModule`'s `ObjectRemoved` walks by.
    pub part: Uuid,
    /// `host.ParentGroup.UUID`: the root part's UUID, the object the granted
    /// URL names and the group `m_countsPerSOG` charges. Nil with no root.
    pub group: Uuid,
}

/// The region's source of URL bridges, one box per session (Q844a).
///
/// The shape is [`ServiceDoorSource`]'s and it lives here for the reason
/// `ServiceDoorSource`'s own doc gives: the region holds the module, the frame
/// holds this, and a session's start boxes the bridge over the three ids above
/// and hands it to the script thread as that start's URL slot. The module is
/// region state every script shares, and the per-session part is exactly the
/// seat.
///
/// The region's implementation holds the module **strongly**, and not weakly the
/// way `crates/ferroan-region/src/service_door.rs` holds its services. The
/// difference is what a holder keeps alive past its own need: a service door
/// closes over an inventory client, a grid client and the database pool, and
/// D240's rule keeps an abandoned lane worker from holding them, while a bridge
/// holds one `Arc<Mutex<UrlModule>>` — a map of granted URLs and the requests
/// each carries — bounded by the session that holds it.
///
/// `None` is the pin's no-module case and not an error: `LSLSystemAPI.cs` 15396
/// and 15420 answer `UUID.Zero.ToString()` and `0` when
/// `RequestModuleInterface<IUrlModule>()` is null, and a Ferroan region reaches
/// that by installing no source. A module the `[Network]` gate left off is not
/// that case — `UrlModule.cs` 227-231 posts the denial with the module's own
/// error text, so it needs a bridge to answer through — and neither is a seat
/// with no root, which [`UrlSeat`] covers.
pub trait UrlHostSource: Send + Sync {
    /// The bridge for one seat, or `None` for the pin's no-module path.
    fn host(&self, seat: UrlSeat) -> Option<Arc<dyn crate::executor::UrlHost>>;
}

/// The door of a region with no services behind it.
///
/// The thread boxes one for a session when the region handed it no
/// [`ServiceDoorSource`], so the call still parks and resumes as the pin's
/// `RunAsync` does while answering the pin's own missing-module return:
/// `World.RequestModuleInterface<IEmailModule>()` null makes `llGetNextEmail`
/// return without posting (`LSLSystemAPI.cs` 15456-15457), and
/// `RequestModuleInterface` null makes `llEmail` return into its `finally`
/// (15438-15439). Without this the call would fault with the lane's own
/// "no service body is registered" message, which is Q273's shipped path for a
/// thread nothing registered and not what the pin does with no module.
struct NoServices {
    host: ServiceHost,
}

impl ServiceDoor for NoServices {
    fn host(&self) -> ServiceHost {
        self.host
    }

    fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
        None
    }

    fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
        None
    }

    fn email_send(&self, _request: &EmailSend) -> Option<&'static str> {
        None
    }
}

/// The no-services door for one session's host facts.
pub(crate) fn no_services_door(host: ServiceHost) -> Arc<dyn ServiceDoor> {
    Arc::new(NoServices { host })
}

/// Reads the two string arguments `llGetNextEmail` carries.
///
/// The arity and the kinds are fixed by the declared signature the engine
/// compiles against (`builtins.txt` 158, `void llGetNextEmail( string address,
/// string subject )`), and the shim packs what the stack carries
/// (`executor.cpp`, `ferroan_lane_call`). A wire that does not carry two strings
/// is therefore a wiring bug no running script can reach, and it is reported as
/// the lane's own fault rather than guessed at.
fn two_strings(args: &[LaneArg]) -> Result<(&[u8], &[u8]), LaneFault> {
    let [LaneArg::String(first), LaneArg::String(second)] = args else {
        return Err(LaneFault {
            message: "llGetNextEmail's wire does not carry two string arguments".to_owned(),
        });
    };
    Ok((first, second))
}

/// The production body of `llGetNextEmail` (Q273a).
///
/// The pin's shim routes it through `RunAsync` (`SyscallShim.cs` 2345-2357), so
/// the registration is [`LaneKind::Async`](crate::LaneKind) and the body never
/// sees a deadline. The body itself is `LSLSystemAPI.cs` 15451-15483: the
/// module's `GetNextEmail` on the host's own queue, the mail posted as the
/// prim-wide `email` event when there is one, and no sleep on any path — the
/// syscall's delay stays 0 (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 189).
///
/// The post is not made here. The body answers with the mail on
/// [`LaneOutcome::email`] and the script thread posts it to every script of the
/// prim, which is the pin's ordering — the post is enqueued inside the body,
/// before the async return — without a worker holding a path to the sessions.
pub(crate) fn email_next_body(door: Arc<dyn ServiceDoor>) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (address, subject) = two_strings(args)?;
        // The pin passes the two LSL strings on unchanged; the module's own
        // match is `StringComparison.InvariantCultureIgnoreCase` over the
        // queued sender and subject (`EmailModule.cs` 636-692), and a sender or
        // subject the module cannot match is its lookup miss, which is `None`
        // here and the pin's return without a post.
        let mail = door.email_next(address, subject);
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: 0,
            event: None,
            email: mail,
        })
    })
}

/// The sleep `llEmail` and both `llTargetedEmail` forms carry (Q370).
///
/// `ScriptSleep(20000)` is in a `finally` on all three (`LSLSystemAPI.cs`
/// 15446-15449, 21608-21610, 21664), so the twenty seconds are on every path
/// the body survives — no module, a caught exception, a group-owned target, a
/// text over the cap — and the four-argument form's type 2 carries forty: its
/// `llEmail` call's own `finally` has already added 20000 and the outer one adds
/// 20000 again (21649-21665), which is TB173 and
/// `docs/plans/PHASE4-FUNCTIONS-COMMS.md` 324. The lane carries the sleep with
/// the answer ([`LaneOutcome::delay_ms`]) as the pin's `AddDelay` does for a
/// deferred call, and it accumulates the way the pin's does for the nested
/// case, so the two wakes are 20000 and 40000 and not one of each.
pub(crate) const EMAIL_SLEEP_MS: u32 = 20_000;

/// The subject-plus-message cap of the three-argument `llTargetedEmail` (Q370).
///
/// `(subject ?? "").Length + (message ?? "").Length > 4096` (21580), a count of
/// .NET `string.Length`, so UTF-16 code units and not bytes. The cap is checked
/// before the group and creator rules and before the account lookup, so a text
/// over it returns with no frame round trip and no send, and the sleep still
/// runs.
pub(crate) const TARGETED_TEXT_CAP: usize = 4_096;

/// The three-argument form's two targets (Q370), `LSLSystemAPI.cs` 21576.
const TARGET_ROOT_CREATOR: i64 = 1;
const TARGET_OBJECT_OWNER: i64 = 2;

/// The four-argument form's one type that sends (Q370), 21650-21663. Its 2 is
/// "external email — same as `llEmail`" and not the three-argument form's
/// target 2, "the object owner": the same number means two different things in
/// the two bodies, and a body that read one as the other would mail an object
/// owner an external address or stub an external send.
const TARGETED_EXTERNAL: i64 = 2;

/// The UTF-16 code-unit count of two byte strings taken as .NET `string.Length`
/// would (Q370).
///
/// A byte that is not UTF-8 decodes to one U+FFFD per invalid sequence, the
/// replacement the .NET conversion the pin's own strings came through writes, so
/// the count is taken **lossily**: a text that cannot be decoded counts its
/// replacements rather than nothing, and an arbitrarily long invalid subject or
/// message cannot pass the cap by being unreadable. The cap sits at 4096 units
/// and only the boundary case can tell the two counts apart, and it is the same
/// divergence `email_next`'s sender and subject carry
/// (`docs/found/Q273a.md`).
fn targeted_units(subject: &[u8], message: &[u8]) -> usize {
    let subject = String::from_utf8_lossy(subject).encode_utf16().count();
    let message = String::from_utf8_lossy(message).encode_utf16().count();
    subject + message
}

/// Reads the arguments one of the three bodies carries (Q370).
///
/// The arity and the kinds are fixed by the declared signatures the engine
/// compiles against (`builtins.txt` 75 and 502, and
/// `slua-patch/ll-builtins.txt` for the four-argument form the engine does not
/// declare), and the shim packs what the stack carries (`executor.cpp`,
/// `ferroan_lane_call`). A wire that does not carry them is a wiring bug no
/// running script can reach, and it is reported as the lane's own fault rather
/// than guessed at, as `two_strings` reports `llGetNextEmail`'s.
/// One send call's three texts in the order the pin reads them: address,
/// subject and message (`LSLSystemAPI.cs` 15432-15450, 21574-21612).
type SendTexts<'a> = (&'a [u8], &'a [u8], &'a [u8]);

fn send_strings<'a>(args: &'a [LaneArg], function: &str) -> Result<SendTexts<'a>, LaneFault> {
    let [
        LaneArg::String(first),
        LaneArg::String(second),
        LaneArg::String(third),
    ] = args
    else {
        return Err(LaneFault {
            message: format!("{function}'s wire does not carry three string arguments"),
        });
    };
    Ok((first, second, third))
}

/// `IEmailModule.SendEmail(m_host.UUID, owner, address, subject, body)` over the
/// facts the frame answered (Q370).
///
/// The frame's answer is `None` where the frame is gone, which is the pin's
/// `World?.RequestModuleInterface<IEmailModule>()` null for `llEmail` (15438)
/// and its `World == null` return for the targeted form (21579): no send, and
/// the body's own `finally` sleep still runs. The door answers `None` where the
/// region holds no module, which is the same return the pin gives with
/// `RequestModuleInterface` null and `emailModule?.` (15439, 21602). Neither is
/// observable to a script beyond the sleep, which is why the no-module case is
/// the case a shipped region runs (Q370b supplies the module).
///
/// The facts the send carries are the ones the caller already resolved and not a
/// second ask. The three-argument form judges its recipient rules on them, so a
/// second read could answer a mail whose name, position, region and membership
/// are not the ones the rule decided on; and it would copy the local-prim set —
/// bounded at `LOCAL_PRIM_CAP`, the region's whole prim population — across the
/// channel twice per call for nothing. `llEmail` and the four-argument form ask
/// once each, in their own bodies, because they resolve no rule; a frame gone
/// answers no send on any of the three paths, which is the pin's `World == null`
/// inside `SendEmail` (`EmailModule.cs` 424-425) and not a refusal a script can
/// see beyond the sleep.
fn door_send(
    door: &dyn ServiceDoor,
    facts: &PartFacts,
    host: ServiceHost,
    owner: Uuid,
    address: Vec<u8>,
    subject: Vec<u8>,
    body: Vec<u8>,
) {
    let _ = door.email_send(&EmailSend {
        object_id: host.prim,
        owner_id: owner,
        address,
        subject,
        body,
        facts: facts.clone(),
    });
}

/// The facts one body asks the frame for, or `None` when the frame is gone.
fn asked(ask: Option<&Arc<dyn PartFactsAsk>>, host: ServiceHost) -> Option<PartFacts> {
    ask.and_then(|ask| ask.part_facts(host.prim, host.item))
}

/// The production body of `llEmail` (Q370).
///
/// The pin's shim routes it through `RunAsync` (`SyscallShim.cs` 2331-2343), so
/// the registration is [`LaneKind::Async`](crate::LaneKind) and the body never
/// sees a deadline. The body is `LSLSystemAPI.cs` 15432-15450: the module
/// lookup, the send charged to `m_host.OwnerID`, the caught exception logged and
/// the `finally` sleep. No address is rewritten, no event is posted, and the
/// sleep is 20000 on every path including no module.
pub(crate) fn email_body(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let (address, subject, body) = send_strings(args, "llEmail")?;
        let host = door.host();
        // `llEmail` resolves no rule, so this is its one ask — the pin's own
        // resolution happens inside the module's `SendEmail`.
        if let Some(facts) = asked(ask.as_ref(), host) {
            door_send(
                door.as_ref(),
                &facts,
                host,
                host.owner,
                address.to_vec(),
                subject.to_vec(),
                body.to_vec(),
            );
        }
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: EMAIL_SLEEP_MS,
            event: None,
            email: None,
        })
    })
}

/// The production body of both `llTargetedEmail` forms (Q370).
///
/// One registration serves both overloads, as the pin's one LSL name does: the
/// engine declares the three-argument form (`builtins.txt` 502) and the
/// four-argument one the region appends (`slua-patch/ll-builtins.txt`, the pin's
/// `Defaults.cs` 4617-4622, table index 653), the compiler picks by the call's
/// argument count (D167's overload rule) and the shim packs what the stack
/// carries, so the body reads the arity off the wire. The pin's shims are two
/// (`Shim_llTargetedEmail3` 6350-6356 and `Shim_llTargetedEmail` 7148-7155),
/// both `Defer` with the needs-service argument `true`, so the registration is
/// [`LaneKind::Service`](crate::LaneKind) and the body runs inside the lane's
/// deadline.
///
/// The three-argument form is `LSLSystemAPI.cs` 21574-21612 in the pin's order:
/// the null-host guard, the 4096-unit cap, the parent's null, the target's
/// recipient rule — target 2 refuses a group-owned part and mails the group's
/// owner, target 1 mails the root creator only when this script's own item was
/// created by that creator, and any other target returns — the account lookup,
/// the send charged to `parent.OwnerID`, and the `finally` sleep. The
/// four-argument form is 21649-21665: type 2 calls `llEmail`, whose own
/// `finally` has already added 20000, and then adds 20000 again for 40000
/// (TB173); the other types call `Stub`, which logs and does not shout
/// (238-239), and sleep 20000.
pub(crate) fn targeted_email_body(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> LaneBody {
    Arc::new(move |args: &[LaneArg]| {
        let host = door.host();
        // The four-argument form first: its first argument is an integer and
        // its second a string, and the three-argument form's is too, so the
        // arity is the only thing that tells them apart.
        let delay = match args {
            [
                LaneArg::Int(target),
                LaneArg::String(subject),
                LaneArg::String(message),
            ] => three_arg_targeted(door.as_ref(), ask.as_ref(), host, *target, subject, message),
            [
                LaneArg::Int(target_type),
                LaneArg::String(address),
                LaneArg::String(subject),
                LaneArg::String(message),
            ] => four_arg_targeted(
                door.as_ref(),
                ask.as_ref(),
                host,
                *target_type,
                address,
                subject,
                message,
            ),
            _ => {
                return Err(LaneFault {
                    message: "llTargetedEmail's wire carries neither of its two declared \
                              arities"
                        .to_owned(),
                });
            }
        };
        Ok(LaneOutcome {
            value: LaneAnswer::Void,
            delay_ms: delay,
            event: None,
            email: None,
        })
    })
}

/// The three-argument form's half of [`targeted_email_body`] (Q370).
fn three_arg_targeted(
    door: &dyn ServiceDoor,
    ask: Option<&Arc<dyn PartFactsAsk>>,
    host: ServiceHost,
    target: i64,
    subject: &[u8],
    message: &[u8],
) -> u32 {
    // `if (m_host == null || World == null) return;` (21579): the session with
    // no routing, and the frame gone. The sleep still runs.
    if host.prim.is_nil() {
        return EMAIL_SLEEP_MS;
    }
    // The cap (21580), before the group and creator rules and before the
    // account lookup, so a text over it costs no frame round trip.
    if targeted_units(subject, message) > TARGETED_TEXT_CAP {
        return EMAIL_SLEEP_MS;
    }
    // One ask for the whole call: the rules below and the send's own five texts
    // read the same answer, which is what the pin's two reads inside one call
    // cannot arrange and what a second channel round trip would cost twice.
    let Some(facts) = asked(ask, host) else {
        return EMAIL_SLEEP_MS;
    };
    // `parent == null` (21583): the region holds no such part.
    if !facts.present {
        return EMAIL_SLEEP_MS;
    }
    let recipient = if target == TARGET_OBJECT_OWNER {
        // `parent.OwnerID == parent.GroupID` (21587): a group-owned part
        // returns before the send.
        if facts.group_owner == facts.group_id {
            return EMAIL_SLEEP_MS;
        }
        facts.group_owner
    } else if target == TARGET_ROOT_CREATOR {
        // `item == null || item.CreatorID != parent.RootPart.CreatorID`
        // (21593): upstream's guard against creator spam.
        if !facts.item_present || facts.item_creator != facts.root_creator {
            return EMAIL_SLEEP_MS;
        }
        facts.root_creator
    } else {
        return EMAIL_SLEEP_MS;
    };
    // `GetUserAccount(...)` (21598) and its two refusals (21599).
    let Some(account) = door.account_email(recipient) else {
        return EMAIL_SLEEP_MS;
    };
    // The facts the rules above judged on, and not a second read of them.
    door_send(
        door,
        &facts,
        host,
        facts.group_owner,
        account,
        subject.to_vec(),
        message.to_vec(),
    );
    EMAIL_SLEEP_MS
}

/// The four-argument form's half of [`targeted_email_body`] (Q370).
fn four_arg_targeted(
    door: &dyn ServiceDoor,
    ask: Option<&Arc<dyn PartFactsAsk>>,
    host: ServiceHost,
    target_type: i64,
    address: &[u8],
    subject: &[u8],
    message: &[u8],
) -> u32 {
    if target_type != TARGETED_EXTERNAL {
        // `Stub` (238-239): a warning log and nothing a script hears. The pin's
        // text names the type and the item.
        log::warn!(
            "[PhloxAPI]: STUB llTargetedEmail(targetType={target_type}) called from {}",
            host.item
        );
        return EMAIL_SLEEP_MS;
    }
    // `llEmail(address, subject, message)` (21657), whose own `finally` has
    // already added the first 20000 (15446-15449). The four-argument form
    // resolves no rule either, so this is its one ask.
    if let Some(facts) = asked(ask, host) {
        door_send(
            door,
            &facts,
            host,
            host.owner,
            address.to_vec(),
            subject.to_vec(),
            message.to_vec(),
        );
    }
    // TB173: the outer `ScriptSleep(20000)` (21664) on top of the inner one.
    EMAIL_SLEEP_MS * 2
}

/// The three per-item email registrations one session's door and the region's
/// part-facts seat make (Q370).
///
/// The thread boxes them at the region start beside `llGetNextEmail`'s, because
/// a body's own context is one per script — the pin's `LSLSystemAPI` reads
/// `m_host` and `m_itemID` off itself (15440, 15458) — and the lane's
/// thread-level map holds one entry per function. A thread the region handed no
/// part-facts seat boxes the bodies with `None`, which answers the pin's
/// `World == null` on every path and still sleeps.
pub(crate) fn email_registrations(
    door: Arc<dyn ServiceDoor>,
    ask: Option<Arc<dyn PartFactsAsk>>,
) -> Vec<(String, LaneRegistration)> {
    vec![
        (
            "llEmail".to_owned(),
            LaneRegistration {
                // `Shim_llEmail` routes it through `RunAsync`
                // (`SyscallShim.cs` 2331-2343), so the call runs on the async
                // lane: no deadline, and the failure value is never used.
                kind: LaneKind::Async,
                failure: LaneAnswer::Void,
                body: email_body(Arc::clone(&door), ask.clone()),
            },
        ),
        (
            "llTargetedEmail".to_owned(),
            LaneRegistration {
                // Both shims `Defer` with the needs-service argument `true`
                // (`SyscallShim.cs` 6350-6356 and 7148-7155), so the call runs
                // on the service lane and carries the deadline. The failure
                // value is what the script sees when the deadline wins; both
                // forms answer nothing, so it is the void answer the pin's
                // `Defer` pushes for a null result (1136-1143).
                kind: LaneKind::Service,
                failure: LaneAnswer::Void,
                body: targeted_email_body(door, ask),
            },
        ),
    ]
}

/// Whether one mail may be posted, reporting the drop.
///
/// Returns `false` when the mail's four texts pass [`EMAIL_POST_BYTES`]. Called
/// on the script thread, at the post, before any session's queue is touched, so
/// a dropped mail is never copied into one. The action is a drop and not a
/// refusal, as the posted queue's own depth drops are (`events.rs`): no caller
/// is answered with an error, the mail is simply not delivered, and cutting it
/// would tell a script a sender or a subject the queue does not hold.
pub(crate) fn admit_email_post(mail: &ServiceMail) -> bool {
    if mail.fits() {
        return true;
    }
    drop_bound(
        ferroan_diag::SCRIPT_EMAIL_POST,
        Kind::Hard,
        EMAIL_POST_BYTES as u64,
        mail.text_bytes() as u64,
        ROUTE,
    );
    false
}

/// The tests that read or move the `script.email-post-bytes` counter serialize
/// on this guard.
///
/// The counter is process-global and this crate's tests run in parallel in one
/// binary, so a test measuring a delta across its run sees another test's
/// increment land inside the window. Three touch it: the bound's own count
/// test below, the drop test in `thread.rs` (`FixedMail::Oversize` drops one
/// mail through the real post), and the no-source probe in `thread.rs`, which
/// reads the counter to prove the missing-module path leaves no readout. One
/// guard per test, held for the test's whole body, keeps the three windows from
/// overlapping. A panicking test must not strand the other two, so a poisoned
/// guard is taken over rather than propagated.
#[cfg(test)]
pub(crate) mod bound_series {
    use std::sync::{Mutex, MutexGuard};

    static SERIES: Mutex<()> = Mutex::new(());

    /// The series guard, held until dropped.
    pub(crate) fn take() -> MutexGuard<'static, ()> {
        SERIES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lane::{Lane, LaneClock, LaneCore, LaneMode, LanePark};

    /// A door over fixed answers, for the body tests.
    struct FixedDoor {
        host: ServiceHost,
        mail: Option<ServiceMail>,
        asked: std::sync::Mutex<Vec<(Vec<u8>, Vec<u8>)>>,
    }

    impl FixedDoor {
        fn new(mail: Option<ServiceMail>) -> Arc<Self> {
            Arc::new(Self {
                host: ServiceHost {
                    prim: Uuid::from_u128(1),
                    owner: Uuid::from_u128(2),
                    item: Uuid::from_u128(3),
                },
                mail,
                asked: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn taken(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
            self.asked.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }
    }

    impl ServiceDoor for FixedDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, sender: &[u8], subject: &[u8]) -> Option<ServiceMail> {
            self.asked
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((sender.to_vec(), subject.to_vec()));
            self.mail.clone()
        }

        fn account_email(&self, _id: Uuid) -> Option<Vec<u8>> {
            None
        }

        fn email_send(&self, _request: &EmailSend) -> Option<&'static str> {
            // This door holds a mail to read and no module to send through:
            // the send's own proofs build their door (Q370).
            None
        }
    }

    fn args(strings: &[&[u8]]) -> Vec<LaneArg> {
        strings
            .iter()
            .map(|text| LaneArg::String(text.to_vec()))
            .collect()
    }

    fn mail(message: usize) -> ServiceMail {
        ServiceMail {
            time: b"1700000000".to_vec(),
            sender: b"sender@example.com".to_vec(),
            subject: b"subj".to_vec(),
            message: vec![b'm'; message],
            num_left: 2,
        }
    }

    #[test]
    fn the_email_next_body_answers_the_mail_and_no_value() {
        let want = mail(4);
        let body = email_next_body(FixedDoor::new(Some(want.clone())));
        let outcome = body(&args(&[b"filter@example.com", b"subj"])).expect("the body answers");
        assert_eq!(
            outcome,
            LaneOutcome {
                value: LaneAnswer::Void,
                delay_ms: 0,
                event: None,
                email: Some(want),
            },
            "llGetNextEmail answers no value, sleeps nothing and carries the mail"
        );
    }

    #[test]
    fn the_email_next_body_passes_the_two_arguments_on_unchanged() {
        let door = FixedDoor::new(None);
        let body = email_next_body(Arc::clone(&door) as Arc<dyn ServiceDoor>);
        body(&args(&[b"", b""])).expect("the body answers");
        assert_eq!(
            door.taken().as_slice(),
            [(b"".to_vec(), b"".to_vec())],
            "the pin passes both LSL strings on, empty included"
        );
    }

    #[test]
    fn the_email_next_body_answers_no_mail_when_the_module_has_none() {
        let body = email_next_body(FixedDoor::new(None));
        let outcome = body(&args(&[b"", b""])).expect("the body answers");
        assert_eq!(outcome.email, None, "the missing mail is the pin's return");
        assert_eq!(outcome.delay_ms, 0, "llGetNextEmail sleeps on no path");
    }

    #[test]
    fn a_wire_that_is_not_two_strings_faults() {
        let body = email_next_body(FixedDoor::new(None));
        let fault = body(&[LaneArg::Int(1), LaneArg::Int(2)]).expect_err("the kinds are wrong");
        assert!(
            fault.message.contains("two string arguments"),
            "the fault names the shape: {}",
            fault.message
        );
        let short = body(&args(&[b"only one"])).expect_err("the arity is wrong");
        assert!(
            short.message.contains("two string arguments"),
            "the one-argument wire is the same fault: {}",
            short.message
        );
    }

    #[test]
    fn the_post_bound_counts_the_four_texts_together() {
        // The bound's counter is read and moved by two other tests in this
        // binary; the series guard keeps their windows apart from this one's
        // drop below (`bound_series`).
        let _series = bound_series::take();
        assert!(admit_email_post(&mail(64)), "an ordinary mail passes");
        // The three short texts are the pin suite's own stand-in's — 10 bytes of
        // time, 18 of sender and 4 of subject — so the message is what reaches
        // the cap, and the bound counts the four together and not the message
        // alone. The count is read off an empty-message mail rather than written
        // down twice, and the writing-down is what the last line holds.
        let fixed = mail(0).text_bytes();
        assert_eq!(fixed, 32, "the three short texts' own count");
        let at = mail(EMAIL_POST_BYTES - fixed);
        assert_eq!(at.text_bytes(), EMAIL_POST_BYTES);
        assert!(admit_email_post(&at), "the cap itself passes");
        let over = mail(EMAIL_POST_BYTES - fixed + 1);
        assert_eq!(over.text_bytes(), EMAIL_POST_BYTES + 1);
        assert!(!admit_email_post(&over), "one byte past is dropped");
    }

    // ── Q370: the three send calls ────────────────────────────────────────
    //
    // Every expected value below is read off the pin's own lines at Pin10
    // `7dbaf74dd6d4c520d31875b7e37a31fade29323a` and named at the assertion,
    // not derived from this code: the bodies are `LSLSystemAPI.cs` 15432-15450
    // (`llEmail`), 21574-21612 (the three-argument `llTargetedEmail`) and
    // 21649-21665 (the four-argument one), and the module the send lands in is
    // `EmailModule.cs` 376-440.

    /// A door over one module, one account and a record of every send.
    struct SendDoor {
        host: ServiceHost,
        module: bool,
        account: Option<Vec<u8>>,
        sends: std::sync::Mutex<Vec<EmailSend>>,
        accounts: std::sync::Mutex<Vec<Uuid>>,
    }

    impl SendDoor {
        fn new(module: bool) -> Arc<Self> {
            Self::with_host(
                ServiceHost {
                    prim: Uuid::from_u128(0x370_0001),
                    owner: Uuid::from_u128(0x370_0002),
                    item: Uuid::from_u128(0x370_0003),
                },
                module,
            )
        }

        /// A door over the host one section's recording names, so the send it
        /// records carries that section's object and owner and not a fixed pair.
        fn with_host(host: ServiceHost, module: bool) -> Arc<Self> {
            Arc::new(Self {
                host,
                module,
                account: Some(b"recipient@example.invalid".to_vec()),
                sends: std::sync::Mutex::new(Vec::new()),
                accounts: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn taken(&self) -> Vec<EmailSend> {
            self.sends.lock().unwrap_or_else(|p| p.into_inner()).clone()
        }

        fn asked_accounts(&self) -> Vec<Uuid> {
            self.accounts
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
        }

        /// The account email every lookup of this door answers with, so the
        /// replay can hold a targeted send's address to what the door gave
        /// instead of to the recording's (the two harnesses answer the account
        /// with different addresses).
        fn account_answer(&self) -> Vec<u8> {
            self.account
                .clone()
                .unwrap_or_else(|| panic!("the send door holds no account answer"))
        }
    }

    impl ServiceDoor for SendDoor {
        fn host(&self) -> ServiceHost {
            self.host
        }

        fn email_next(&self, _sender: &[u8], _subject: &[u8]) -> Option<ServiceMail> {
            None
        }

        fn account_email(&self, id: Uuid) -> Option<Vec<u8>> {
            self.accounts
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(id);
            self.account.clone()
        }

        fn email_send(&self, request: &EmailSend) -> Option<&'static str> {
            if !self.module {
                return None;
            }
            self.sends
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(request.clone());
            Some("smtp")
        }
    }

    /// The frame's answer, fixed: `None` is the frame gone.
    struct FixedAsk(Option<PartFacts>);

    impl PartFactsAsk for FixedAsk {
        fn part_facts(&self, _prim: Uuid, _item: Uuid) -> Option<PartFacts> {
            self.0.clone()
        }
    }

    /// One present part with the ids the three-argument form's rules read.
    fn facts() -> PartFacts {
        PartFacts {
            name: "Q370 prim".to_owned(),
            position: "(12, 40, 23)".to_owned(),
            region: "Unit test region (256000, 256000)".to_owned(),
            present: true,
            local: vec![Uuid::from_u128(0x370_0001)],
            group_owner: Uuid::from_u128(0x370_0004),
            group_id: Uuid::nil(),
            root_creator: Uuid::from_u128(0x370_0005),
            item_present: true,
            item_creator: Uuid::from_u128(0x370_0005),
        }
    }

    fn text(value: &str) -> LaneArg {
        LaneArg::String(value.as_bytes().to_vec())
    }

    fn run(body: &LaneBody, args: &[LaneArg]) -> LaneOutcome {
        match body(args) {
            Ok(outcome) => outcome,
            Err(fault) => panic!("the body faulted: {}", fault.message),
        }
    }

    /// `llEmail` sends the pin's five arguments and carries 20000 ms
    /// (15432-15450): the send is charged to `m_host.OwnerID` (15440) and the
    /// object id is `m_host.UUID`, and the `finally` sleep is on the send path
    /// as it is on every other.
    #[test]
    fn ll_email_sends_the_pins_five_arguments_and_sleeps_twenty_seconds() {
        let door = SendDoor::new(true);
        let ask: Arc<dyn PartFactsAsk> = Arc::new(FixedAsk(Some(facts())));
        let outcome = run(
            &email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask)),
            ),
            &[text("sender@example.invalid"), text("sub"), text("body")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "15446-15449");
        assert_eq!(outcome.value, LaneAnswer::Void);
        assert!(outcome.event.is_none(), "no event is posted (15432-15450)");
        assert!(outcome.email.is_none(), "llEmail posts no mail");
        let sends = door.taken();
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].object_id, door.host.prim, "m_host.UUID (15440)");
        assert_eq!(sends[0].owner_id, door.host.owner, "m_host.OwnerID (15440)");
        assert_eq!(sends[0].address, b"sender@example.invalid");
        assert_eq!(sends[0].subject, b"sub");
        assert_eq!(sends[0].body, b"body");
        let sent = &sends[0].facts;
        assert_eq!(sent.name, "Q370 prim");
        assert_eq!(sent.position, "(12, 40, 23)");
        assert_eq!(sent.region, "Unit test region (256000, 256000)");
        assert!(sent.present);
        assert_eq!(sent.local, vec![Uuid::from_u128(0x370_0001)]);
    }

    /// The three no-send paths of `llEmail`, each still carrying 20000 ms: a
    /// missing module (15438-15439, the case a shipped region runs until Q370b
    /// supplies one), a frame gone — the pin's `World?.` null, which is the same
    /// return — and a wire that is not three strings, which is the lane's own
    /// fault and not a send.
    #[test]
    fn ll_email_sleeps_twenty_seconds_with_no_module_and_with_no_frame() {
        let no_module = SendDoor::new(false);
        let outcome = run(
            &email_body(
                Arc::clone(&no_module) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(
            outcome.delay_ms, EMAIL_SLEEP_MS,
            "the finally sleeps either way"
        );
        assert!(no_module.taken().is_empty(), "15438-15439 sends nothing");

        let gone = SendDoor::new(true);
        let outcome = run(
            &email_body(
                Arc::clone(&gone) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(None))),
            ),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(gone.taken().is_empty(), "World?. null is the same return");

        // No ask at all: a region start the frame installed no seat for.
        let seatless = SendDoor::new(true);
        let outcome = run(
            &email_body(Arc::clone(&seatless) as Arc<dyn ServiceDoor>, None),
            &[text("a@example.invalid"), text("s"), text("b")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(seatless.taken().is_empty());

        let fault = email_body(
            SendDoor::new(true) as Arc<dyn ServiceDoor>,
            Some(Arc::new(FixedAsk(Some(facts())))),
        )(&[text("only-one")]);
        assert!(fault.is_err(), "a wire that is not three strings faults");
    }

    /// Target 2 of the three-argument form mails the object owner and is charged
    /// to `parent.OwnerID` (21585-21588, 21602), and carries 20000 ms (21608-21610).
    #[test]
    fn the_three_argument_form_mails_the_object_owner() {
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        let sends = door.taken();
        assert_eq!(sends.len(), 1);
        assert_eq!(
            sends[0].address, b"recipient@example.invalid",
            "21599, 21602"
        );
        assert_eq!(
            sends[0].owner_id,
            facts().group_owner,
            "parent.OwnerID, not m_host.OwnerID (21602)"
        );
        assert_eq!(sends[0].object_id, door.host.prim, "m_host.UUID (21602)");
        assert_eq!(door.asked_accounts(), vec![facts().group_owner], "21598");
    }

    /// Target 1 of the three-argument form mails the root part's creator when
    /// the script's own item carries the same creator (21590-21594) and is still
    /// charged to `parent.OwnerID` (21602). The fixture's two are different
    /// people — `0x370_0005` to mail and `0x370_0004` to charge — so a body that
    /// mailed the owner instead would answer the lookup with another id and fail
    /// here, which the send count alone would not: both rules send once.
    #[test]
    fn the_three_argument_form_mails_the_root_creator_when_the_item_matches() {
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(1), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert_ne!(
            facts().root_creator,
            facts().group_owner,
            "the fixture's two rules read two different people"
        );
        assert_eq!(door.asked_accounts(), vec![facts().root_creator], "21598");
        let sends = door.taken();
        assert_eq!(sends.len(), 1);
        assert_eq!(
            sends[0].owner_id,
            facts().group_owner,
            "still charged to parent.OwnerID (21602)"
        );
        assert_eq!(sends[0].object_id, door.host.prim, "m_host.UUID (21602)");
    }

    /// An ask that counts, so the number of channel round trips one call costs
    /// is held and not assumed.
    struct CountingFacts(std::sync::Mutex<usize>);

    impl PartFactsAsk for CountingFacts {
        fn part_facts(&self, _prim: Uuid, _item: Uuid) -> Option<PartFacts> {
            *self
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;
            Some(facts())
        }
    }

    fn asks(ask: &CountingFacts) -> usize {
        *ask.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One call asks the frame **once** on every path that sends, and a path
    /// that sends nothing after resolving the part asks once too — the pin reads
    /// `parent` before it dispatches on the target (21582-21596). The
    /// three-argument form used to ask twice, once for its recipient rules and
    /// again inside the send, which cost a second copy of the whole local-prim
    /// set across the frame's single request channel per call. The counts are
    /// held here because the send's own answer is what a second read would
    /// change, and looking only at the send cannot see it.
    #[test]
    fn one_call_asks_the_frame_once_on_every_path() {
        // The three-argument form, target 2: the rules read the facts and the
        // send mails them.
        let ask = Arc::new(CountingFacts(std::sync::Mutex::new(0)));
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask) as Arc<dyn PartFactsAsk>),
            ),
            &[LaneArg::Int(2), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert_eq!(door.taken().len(), 1, "the send happened");
        assert_eq!(asks(&ask), 1, "one call, one ask");

        // `llEmail`, which resolves no rule and so asks once in its own body.
        let ask = Arc::new(CountingFacts(std::sync::Mutex::new(0)));
        let door = SendDoor::new(true);
        let outcome = run(
            &email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask) as Arc<dyn PartFactsAsk>),
            ),
            &[text("addr@example.invalid"), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert_eq!(door.taken().len(), 1);
        assert_eq!(asks(&ask), 1, "one call, one ask");

        // The four-argument form's type 2, which mails the address it was given.
        let ask = Arc::new(CountingFacts(std::sync::Mutex::new(0)));
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask) as Arc<dyn PartFactsAsk>),
            ),
            &[
                LaneArg::Int(2),
                text("addr@example.invalid"),
                text("sub"),
                text("msg"),
            ],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS * 2);
        assert_eq!(door.taken().len(), 1);
        assert_eq!(asks(&ask), 1, "one call, one ask");

        // A target neither 1 nor 2 resolves the part and then sends nothing
        // (21596). One ask, no send: the count is not the only thing this path
        // holds, and a body that moved the ask after the dispatch would still
        // send here and answer 0.
        let ask = Arc::new(CountingFacts(std::sync::Mutex::new(0)));
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::clone(&ask) as Arc<dyn PartFactsAsk>),
            ),
            &[LaneArg::Int(7), text("sub"), text("msg")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(door.taken().is_empty());
        assert_eq!(asks(&ask), 1, "resolved once, sent nothing");
    }

    /// The lane entries the marker scan generated for the C side, read off the
    /// shipped include and not retyped: `(table, LSL name, short name)` per
    /// `register_lane` line of the `FERROAN_LANE_ENTRIES` list. The list is the
    /// only thing that puts the three calls in a script's table, the name it
    /// writes is the closure's upvalue, and the upvalue is the name
    /// [`Lane::defer`](crate::lane) looks a body up by on the script thread.
    fn generated_lane_entries() -> Vec<(String, String, String)> {
        let include = std::fs::read_to_string(format!("{}/ferroan_bindings.inc", env!("OUT_DIR")))
            .unwrap_or_else(|error| panic!("the build wrote no ferroan_bindings.inc: {error}"));
        let mut entries = Vec::new();
        let mut inside = false;
        for line in include.lines() {
            let line = line.strip_suffix('\\').unwrap_or(line).trim();
            if line.starts_with("#define FERROAN_LANE_ENTRIES(L)") {
                inside = true;
                continue;
            }
            if !inside {
                continue;
            }
            let Some(call) = line.strip_prefix("register_lane((L), ") else {
                break;
            };
            // `"table", "lsl name", "short"`: every other field is the separator.
            let quoted: Vec<&str> = call.split('"').skip(1).step_by(2).collect();
            assert_eq!(
                quoted.len(),
                3,
                "a generated lane line does not carry its table, its LSL name and its \
                 short name: {line}"
            );
            entries.push((
                quoted[0].to_owned(),
                quoted[1].to_owned(),
                quoted[2].to_owned(),
            ));
        }
        entries
    }

    /// The `(id, LSL name, lane, arguments)` the shipped binding files declare,
    /// in id order, read off the disk beside the include above.
    fn shipped_lane_markers() -> Vec<(i64, String, String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bindings");
        let reading = std::fs::read_dir(&dir)
            .unwrap_or_else(|error| panic!("cannot read the bindings directory: {error}"));
        let mut paths: Vec<std::path::PathBuf> = reading
            .map(|entry| {
                entry
                    .map(|found| found.path())
                    .unwrap_or_else(|error| panic!("the bindings directory lists badly: {error}"))
            })
            .collect();
        paths.sort();
        let mut found = Vec::new();
        for path in paths {
            if path.extension().and_then(|ext| ext.to_str()) != Some("cpp") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
            for line in text.lines() {
                let Some(rest) = line.trim_start().strip_prefix("// ferroan-binding id=") else {
                    continue;
                };
                let mut fields = rest.split_whitespace();
                let id: i64 = fields
                    .next()
                    .and_then(|token| token.parse().ok())
                    .unwrap_or_else(|| panic!("a binding marker's id is not a number: {line}"));
                let mut lsl = None;
                let mut lane = None;
                let mut args = None;
                for field in fields {
                    if let Some(value) = field.strip_prefix("lsl=") {
                        lsl = Some(value.to_owned());
                    }
                    if let Some(value) = field.strip_prefix("lane=") {
                        lane = Some(value.to_owned());
                    }
                    if let Some(value) = field.strip_prefix("args=") {
                        args = Some(value.to_owned());
                    }
                }
                // A lane marker and nothing else: the scene and pure markers carry
                // no `lane=` key, and the parser refuses one that does.
                let Some(lane) = lane else { continue };
                found.push((
                    id,
                    lsl.unwrap_or_else(|| panic!("the lane marker {id} names no LSL function")),
                    lane,
                    args.unwrap_or_else(|| panic!("the lane marker {id} declares no arguments")),
                ));
            }
        }
        found.sort_by_key(|(id, _, _, _)| *id);
        found
    }

    /// One item's own marker block: the ids the queue's rule gives it, its number
    /// times 100 up to +99 (Q370's email family is 37000 to 37002).
    ///
    /// The two tests below compare a marker against a **registration**, and a
    /// registration only exists where a body is installed under the generated
    /// name. [`email_registrations`] installs the email family's and nothing
    /// else; Q450f's two rez calls are installed by `ferroan_scene`'s
    /// `rez_lane_factory`, which this crate cannot name. Comparing the whole
    /// directory against one family's registrations was true while the directory
    /// held three markers and all three were the email family's, and Q450f's two
    /// make it red on a tree where every name is registered correctly — a false
    /// claim and not a guard. Both tests are therefore scoped to this block, and
    /// the cross-family claim they keep is the one that holds for every name: the
    /// scan generates exactly the names the directory's markers declare, on both
    /// tables, under the LSL name less its `ll`.
    const fn marker_block(item: i64) -> std::ops::RangeInclusive<i64> {
        item * 100..=item * 100 + 99
    }

    /// The shipped lane markers of one item's block, in id order.
    fn markers_of(item: i64) -> Vec<(i64, String, String, String)> {
        let block = marker_block(item);
        shipped_lane_markers()
            .into_iter()
            .filter(|(id, ..)| block.contains(id))
            .collect()
    }

    /// The `ll`-prefixed names the markers of one item's block declare, which is
    /// the form the generator writes, [`Lane::defer`] looks a body up by and
    /// [`email_registrations`] installs it under.
    fn names_of(item: i64) -> Vec<String> {
        markers_of(item)
            .iter()
            .map(|(_, lsl, _, _)| format!("ll{lsl}"))
            .collect()
    }

    /// Q370's item number, whose marker block the registration comparison below
    /// is scoped to. The rule that gives it 37000 to 37099 is the queue's: an
    /// item takes its ids from its own number times 100 up to +99.
    const EMAIL_ITEM: i64 = 370;

    /// Q450f's item number, the block whose two names are the reason the
    /// comparison above is scoped and the reason the second control below exists.
    const REZ_ITEM: i64 = 450;

    /// The email family's markers generate exactly the names a session registers
    /// through [`email_registrations`], and the whole directory generates exactly
    /// the names its markers declare.
    ///
    /// The two sides are written in two languages and meet in one string. A
    /// marker's `lsl` gains an `ll` in the generator and becomes the closure's
    /// upvalue; the upvalue is the key [`Lane::defer`] looks a body up by; and
    /// `email_registrations` is what installs the body under that key. Nothing
    /// else in the tree compares the three. A marker renamed `lsl=Mail` would
    /// generate `llMail`, compile, link and register cleanly, and fault every
    /// script that called `llEmail` with the lane's own "no service body is
    /// registered" — as would a key renamed here, a `lane=` moved off the shim
    /// the registration's kind cites, or a short name that no longer matches the
    /// table field the script calls.
    ///
    /// The first comparison is scoped to [`EMAIL_ITEM`]'s block and the second is
    /// not, and the split is a finding rather than a convenience. A registration
    /// exists only where a body is installed under the generated name, and this
    /// crate installs the email family's alone: Q450f's two rez calls are
    /// installed by `ferroan_scene`'s `rez_lane_factory`, which it cannot name.
    /// The whole directory against one family's registrations was therefore a
    /// false claim from the moment a second family shipped, and was red on a tree
    /// where every name is registered correctly. What holds across families is the
    /// other comparison: the scan generates the directory's markers and nothing
    /// else, on both tables, under the LSL name less its `ll`.
    #[test]
    fn the_generated_lane_entries_are_the_names_and_kinds_the_registrations_use() {
        let generated = generated_lane_entries();
        assert!(
            !generated.is_empty(),
            "the scan generated no lane entry, so this test would compare nothing"
        );
        let mut names: Vec<&str> = generated.iter().map(|(_, name, _)| name.as_str()).collect();
        names.sort();
        names.dedup();

        // The whole directory, and the claim that holds for every family: every
        // marker's name and every generated name, and nothing on either side the
        // other does not have.
        let markers = shipped_lane_markers();
        let mut declared: Vec<String> = markers
            .iter()
            .map(|(_, lsl, _, _)| format!("ll{lsl}"))
            .collect();
        declared.sort();
        declared.dedup();
        let declared: Vec<&str> = declared.iter().map(String::as_str).collect();
        assert_eq!(
            names,
            declared,
            "the scan generates {} and the directory's {} markers declare {}, so a generated \
             name has no marker behind it or a marker's name is not generated",
            names.join(", "),
            markers.len(),
            declared.join(", ")
        );

        // [`EMAIL_ITEM`]'s block against the registrations this crate installs.
        let registrations = email_registrations(
            SendDoor::new(true) as Arc<dyn ServiceDoor>,
            Some(Arc::new(FixedAsk(Some(facts()))) as Arc<dyn PartFactsAsk>),
        );
        let mut keys: Vec<&str> = registrations.iter().map(|(key, _)| key.as_str()).collect();
        keys.sort();
        let mut owned: Vec<String> = names_of(EMAIL_ITEM);
        owned.sort();
        owned.dedup();
        let email: Vec<&str> = owned.iter().map(String::as_str).collect();
        assert_eq!(
            email,
            keys,
            "Q370's markers generate {} and a session registers {}, so a call to the \
             difference resolves no body",
            email.join(", "),
            keys.join(", ")
        );

        // Both tables carry every entry, and the short name is the LSL name less
        // its `ll` — the form the hand-written lane lines in `executor.cpp` use,
        // and the field a script's `ll.` lookup reads.
        for table in ["ll", "llcompat"] {
            let mut carried: Vec<&str> = generated
                .iter()
                .filter(|(found, _, _)| found == table)
                .map(|(_, name, _)| name.as_str())
                .collect();
            carried.sort();
            assert_eq!(
                carried,
                names,
                "the {table} table carries {} and the scan generated {} for the other",
                carried.join(", "),
                names.join(", ")
            );
        }
        for (_, name, short) in &generated {
            assert_eq!(
                short,
                name.strip_prefix("ll").unwrap_or_else(|| panic!(
                    "a generated lane name carries no `ll` prefix: {name}"
                )),
                "{name} is installed in the table under {short}"
            );
        }

        // The directory's size, and the lane each registration carries against the
        // marker behind it.
        assert_eq!(
            markers.len(),
            5,
            "the bindings directory ships {} lane markers: Q370's three email ones and \
             Q450f's two rez ones. A sixth block needs a registration this crate can \
             name, or a family of its own here, and the count is what says so",
            markers.len()
        );
        for (key, registration) in &registrations {
            let (_, _, lane, _) = markers
                .iter()
                .find(|(_, lsl, _, _)| format!("ll{lsl}") == *key)
                .unwrap_or_else(|| panic!("no marker declares {key}, which a session registers"));
            let want = match lane.as_str() {
                "async" => LaneKind::Async,
                "service" => LaneKind::Service,
                other => panic!("the marker for {key} declares lane={other}, which is no lane"),
            };
            assert_eq!(
                registration.kind, want,
                "{key} is registered on one lane and its marker declares the {lane}"
            );
        }
    }

    /// The wire one marker's `args` spelling declares, for the markers the test
    /// below drives. The lane's alphabet carries six kinds and Q370's three
    /// markers declare two of them, text and integer, so the values are the ones
    /// the recording's sending sections use: 2 is the target and the type that
    /// mails, and the texts are only ever counted and carried.
    ///
    /// A letter outside those two is a marker this function does not serve and
    /// not a kind the wire lacks. Q450f's two rez markers declare `svvri`, whose
    /// vector and rotation arms the bindings' own tests and `ferroan_scene`'s
    /// replay drive, and whose bodies a factory in another crate installs. The
    /// panic names that, because the old text — "`v` is not an argument of a lane
    /// call's wire" — is false, and sent the reader who met it looking for a
    /// defect in the wire rather than at the scope of the test.
    fn wire_for(args: &str) -> Vec<LaneArg> {
        args.chars()
            .map(|letter| match letter {
                'i' => LaneArg::Int(2),
                's' => LaneArg::String(b"Q370 text".to_vec()),
                other => panic!(
                    "`{other}` is not an argument Q370's markers declare, and this test's \
                     registrations serve that block alone: the lane's wire carries float, \
                     vector and rotation as well, and a marker spelling one belongs to a \
                     family with a registration of its own"
                ),
            })
            .collect()
    }

    /// How long the wire one marker declares sleeps, in sleeps. The
    /// four-argument form's type 2 calls `llEmail`, whose own `finally` has
    /// already added the first 20000, so it carries 40000 (TB173, and the
    /// recording's `targeted4-type2` section); the other two carry one each.
    fn sleeps_for(args: &str) -> u32 {
        if args.starts_with('i') && args.matches('s').count() == 3 {
            2
        } else {
            1
        }
    }

    /// The generated name reaches the body through the lane's own lookup, on the
    /// wire the marker declares.
    ///
    /// The test above holds the two strings equal. This holds the equality is
    /// the one that matters: it puts the generated name into `Lane::defer` — the
    /// lookup the host function's upvalue is read for — and watches the body run
    /// and the door take the send. The wire is built from the marker's own `args`
    /// spelling rather than typed here, so a marker whose arity moved off the
    /// signature the pin declares faults the session in this test and not in a
    /// region, and the two `llTargetedEmail` overloads are each driven because
    /// one registration serves both and the body reads the arity off the wire.
    /// The last defer is the control: a name the scan did not generate faults
    /// with the lane's own message, so the answers above are the lookup and not
    /// something else installed under a name that happens to match. The one after
    /// it is Q450f's: a name the scan **did** generate, from another item's
    /// block, faults here too, because the body that seats it lives in a crate
    /// this one cannot name.
    ///
    /// The markers driven are [`EMAIL_ITEM`]'s block and no other, for the reason
    /// the test above gives. The bodies installed here are the email family's, and
    /// a defer of another family's name answers the lane's "no service body is
    /// registered" — which is the correct answer for a body nobody seated and a
    /// false one for a tree where the body is seated in another crate. Driving
    /// the whole directory would have made Q450f's two markers red on a wire they
    /// cross correctly, and the second control is what keeps that scoping from
    /// being read as hiding a name nobody registered.
    #[test]
    fn the_lane_resolves_the_generated_names_on_the_wire_their_markers_declare() {
        let item = Uuid::from_u128(0x370_0009);
        let generated = generated_lane_entries();
        let markers = markers_of(EMAIL_ITEM);
        for (id, lsl, lane, args) in &markers {
            let door = SendDoor::new(true);
            let mut lane_handle = Lane::new(
                LaneCore::new(Arc::new(|| true)),
                LaneMode::Never,
                LaneClock::Injected {
                    cell: Arc::new(std::sync::atomic::AtomicU64::new(0)),
                },
            );
            for (function, registration) in email_registrations(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts()))) as Arc<dyn PartFactsAsk>),
            ) {
                lane_handle.register_for(item, function, registration);
            }
            // The name the scan generated for this marker, and not the marker's
            // own spelling of it.
            let name = format!("ll{lsl}");
            assert!(
                generated.iter().any(|(_, found, _)| *found == name),
                "marker {id} declares lsl={lsl} and the scan generated no {name}"
            );
            let parked = lane_handle.defer(item, &name, wire_for(args));
            let want_kind = match lane.as_str() {
                "async" => LaneKind::Async,
                "service" => LaneKind::Service,
                other => panic!("the marker for {lsl} declares lane={other}"),
            };
            if want_kind == LaneKind::Service {
                match parked {
                    Ok(LanePark::Inline(Ok(outcome))) => {
                        assert_eq!(
                            outcome.delay_ms,
                            EMAIL_SLEEP_MS * sleeps_for(args),
                            "the {name} call on the {args} wire woke the wrong number of \
                             milliseconds"
                        );
                        assert_eq!(
                            door.taken().len(),
                            1,
                            "the {name} body on the {args} wire sent {} times",
                            door.taken().len()
                        );
                    }
                    Ok(LanePark::Inline(Err(fault))) => {
                        panic!(
                            "the {name} body faulted on the {args} wire: {}",
                            fault.message
                        )
                    }
                    Ok(LanePark::Handed) => panic!(
                        "the {name} defer on the {} lane went to a worker under LaneMode::Never",
                        lane
                    ),
                    Err(fault) => panic!(
                        "the {name} defer faulted though a session registered it: {}",
                        fault.message
                    ),
                }
            } else {
                // The async lane always hands, as the pin's `RunAsync` does. The
                // hand is the lookup's answer; the send is the body's, and the
                // worker runs it, so the wait is for that and not for the hand.
                assert!(
                    matches!(parked, Ok(LanePark::Handed)),
                    "the {name} defer on the async lane answered something but a hand"
                );
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while door.taken().is_empty() && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                assert_eq!(
                    door.taken().len(),
                    1,
                    "the {name} body on the {args} wire sent {} times within the wait",
                    door.taken().len()
                );
            }
        }
        // The control.
        let door = SendDoor::new(true);
        let mut lane_handle = Lane::new(
            LaneCore::new(Arc::new(|| true)),
            LaneMode::Never,
            LaneClock::Injected {
                cell: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            },
        );
        for (function, registration) in email_registrations(
            Arc::clone(&door) as Arc<dyn ServiceDoor>,
            Some(Arc::new(FixedAsk(Some(facts()))) as Arc<dyn PartFactsAsk>),
        ) {
            lane_handle.register_for(item, function, registration);
        }
        match lane_handle.defer(item, "llNotOneOfTheThree", vec![LaneArg::Int(1)]) {
            Err(fault) => assert!(
                fault.message.contains("no service body is registered"),
                "the control faulted with something else: {}",
                fault.message
            ),
            Ok(_) => panic!("the lane resolved a name no session registered"),
        }
        // The second control, and the one a second family makes worth having:
        // Q450f's two names are generated by the scan, are on the wire the markers
        // declare, and still fault here, because the factory that seats their
        // bodies is `ferroan_scene`'s and this crate cannot name it. The fault is
        // the lane's own answer for a body no session seated, which is what it is
        // and not a defect in either marker.
        for rez in names_of(REZ_ITEM) {
            assert!(
                generated.iter().any(|(_, found, _)| *found == rez),
                "the scan generated no {rez}, so this control compares nothing"
            );
            match lane_handle.defer(item, &rez, vec![LaneArg::String(b"box".to_vec())]) {
                Err(fault) => assert!(
                    fault.message.contains("no service body is registered"),
                    "the {rez} control faulted with something else: {}",
                    fault.message
                ),
                Ok(_) => panic!("the lane resolved a name this crate seats no body for"),
            }
        }
        assert!(door.taken().is_empty());
    }

    /// The three-argument form's four returns before the send, each carrying
    /// 20000 ms: a group-owned target 2 (21587), target 1 whose item's creator
    /// is not the root creator's (21593), a target neither 1 nor 2 (21596), and
    /// an account with no email (21599).
    #[test]
    fn the_three_argument_form_returns_before_the_send_on_its_four_guards() {
        // A group-owned part: OwnerID == GroupID.
        let mut group_owned = facts();
        group_owned.group_id = group_owned.group_owner;
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(group_owned)))),
            ),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(door.taken().is_empty(), "21587 returns before the send");
        assert!(door.asked_accounts().is_empty(), "and before the lookup");

        // Target 1 whose item was made by someone else.
        let mut other = facts();
        other.item_creator = Uuid::from_u128(0x370_0009);
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(other)))),
            ),
            &[LaneArg::Int(1), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(
            door.taken().is_empty(),
            "21593 is upstream's creator-spam guard"
        );

        // Target 1 with no item at all is the same return.
        let mut no_item = facts();
        no_item.item_present = false;
        let door = SendDoor::new(true);
        run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(no_item)))),
            ),
            &[LaneArg::Int(1), text("s"), text("m")],
        );
        assert!(door.taken().is_empty(), "item == null (21593)");

        // Any other target.
        let door = SendDoor::new(true);
        for target in [0, 3, -1] {
            let outcome = run(
                &targeted_email_body(
                    Arc::clone(&door) as Arc<dyn ServiceDoor>,
                    Some(Arc::new(FixedAsk(Some(facts())))),
                ),
                &[LaneArg::Int(target), text("s"), text("m")],
            );
            assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "target {target}");
        }
        assert!(
            door.taken().is_empty(),
            "21596 returns for every other target"
        );

        // An account with no email, which `SendDoor`'s fixed account cannot be:
        // the miss is proved through a door that answers none, the same `None`
        // the pin's `account == null || string.IsNullOrEmpty(account.Email)`
        // reads (21599).
        //
        // The door carries a **live** host, not the nil one `ServiceHost::nil()`
        // gives. With a nil prim the body returns at 21579's `m_host == null`
        // guard before it reaches the lookup, the sleep below is the guard's and
        // not the miss's, and the `panic!` in `email_send` is never reached — so
        // the case proved nothing about 21599 and the pin's account refusal had
        // no coverage anywhere in the row. The nil host has its own test above,
        // `the_three_argument_form_answers_a_nil_host_without_asking_the_frame`,
        // which is where its coverage lives.
        struct NoAccount(std::sync::Mutex<Vec<Uuid>>);

        impl NoAccount {
            fn asked(&self) -> Vec<Uuid> {
                self.0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone()
            }
        }

        impl ServiceDoor for NoAccount {
            fn host(&self) -> ServiceHost {
                ServiceHost {
                    prim: Uuid::from_u128(0x370_0001),
                    owner: Uuid::from_u128(0x370_0002),
                    item: Uuid::from_u128(0x370_0003),
                }
            }
            fn email_next(&self, _: &[u8], _: &[u8]) -> Option<ServiceMail> {
                None
            }
            fn account_email(&self, id: Uuid) -> Option<Vec<u8>> {
                self.0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(id);
                None
            }
            fn email_send(&self, _: &EmailSend) -> Option<&'static str> {
                panic!("a door with no account must not reach the send (21599)")
            }
        }
        let door: Arc<NoAccount> = Arc::new(NoAccount(std::sync::Mutex::new(Vec::new())));
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        // The lookup happened, and for the recipient target 2 picks, so the body
        // ran past the nil-host guard, past the 4096 cap and past the group rule
        // to reach 21599 — and the `panic!` above is what proves the send was
        // not reached, since a door that answered an account would have sent.
        assert_eq!(
            door.asked(),
            [facts().group_owner],
            "21599's lookup is not the one the nil-host guard or the cap short-circuited"
        );
    }

    /// The 4096-unit cap is checked before the group and creator rules and
    /// before the account lookup (21580), in .NET `string.Length` units, and
    /// the sleep still runs.
    #[test]
    fn the_three_argument_form_caps_the_text_before_it_asks_the_frame() {
        let door = SendDoor::new(true);
        // 4096 units exactly: the cap is `> 4096`, so this one sends.
        let at_cap = "a".repeat(4096);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text(&at_cap), text("")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert_eq!(door.taken().len(), 1, "21580 admits exactly 4096");

        // One unit over: nothing is asked of the frame and nothing is sent.
        let over = SendDoor::new(true);
        struct CountingAsk;
        impl PartFactsAsk for CountingAsk {
            fn part_facts(&self, _: Uuid, _: Uuid) -> Option<PartFacts> {
                panic!("the cap is checked before the frame round trip (21580)")
            }
        }
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&over) as Arc<dyn ServiceDoor>,
                Some(Arc::new(CountingAsk)),
            ),
            &[LaneArg::Int(2), text(&"a".repeat(4097)), text("")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "21608-21610");
        assert!(over.taken().is_empty());

        // An astral character counts as two units, the way `string.Length` does.
        let wide = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&wide) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[LaneArg::Int(2), text(&"a".repeat(4095)), text("\u{1f600}")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
        assert!(
            wide.taken().is_empty(),
            "4095 + 2 units is over the cap, and the pin counts a surrogate pair as two"
        );

        // A text that is not UTF-8 counts its replacement characters and so
        // cannot pass the cap by being unreadable: 5000 invalid bytes are 5000
        // units, and the cap refuses them before the frame is asked. Counting a
        // non-UTF-8 text as nothing, which is what this function did when the
        // row first shipped, let exactly this through.
        let invalid = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&invalid) as Arc<dyn ServiceDoor>,
                Some(Arc::new(CountingAsk)),
            ),
            &[LaneArg::Int(2), LaneArg::String(vec![0xff; 5000]), text("")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "21580 still sleeps");
        assert!(invalid.taken().is_empty(), "and nothing is sent");
    }

    /// The four-argument form: type 2 calls `llEmail` and carries 40000 ms
    /// because the inner `finally` has already added 20000 (21649-21665, TB173),
    /// and types 0 and 1 stub and carry 20000 with no send (238-239).
    #[test]
    fn the_four_argument_form_doubles_the_sleep_for_type_two() {
        let door = SendDoor::new(true);
        let outcome = run(
            &targeted_email_body(
                Arc::clone(&door) as Arc<dyn ServiceDoor>,
                Some(Arc::new(FixedAsk(Some(facts())))),
            ),
            &[
                LaneArg::Int(2),
                text("external@example.invalid"),
                text("sub"),
                text("msg"),
            ],
        );
        assert_eq!(
            outcome.delay_ms,
            EMAIL_SLEEP_MS * 2,
            "TB173: the inner finally added 20000 and the outer adds 20000 (21657, 21664)"
        );
        let sends = door.taken();
        assert_eq!(sends.len(), 1, "one send, as llEmail makes");
        assert_eq!(sends[0].address, b"external@example.invalid", "21657");
        assert_eq!(
            sends[0].owner_id, door.host.owner,
            "llEmail's own owner, m_host.OwnerID (15440), not parent.OwnerID"
        );

        for target_type in [0, 1, 3] {
            let stub = SendDoor::new(true);
            let outcome = run(
                &targeted_email_body(
                    Arc::clone(&stub) as Arc<dyn ServiceDoor>,
                    Some(Arc::new(FixedAsk(Some(facts())))),
                ),
                &[
                    LaneArg::Int(target_type),
                    text("external@example.invalid"),
                    text("sub"),
                    text("msg"),
                ],
            );
            assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS, "type {target_type}");
            assert!(stub.taken().is_empty(), "type {target_type} sends nothing");
        }
    }

    /// The three-argument form's null-host guard: a session with no routing
    /// answers the pin's `m_host == null` return (21579) with the sleep and no
    /// frame round trip.
    #[test]
    fn the_three_argument_form_answers_a_nil_host_without_asking_the_frame() {
        struct NilHostDoor;
        impl ServiceDoor for NilHostDoor {
            fn host(&self) -> ServiceHost {
                ServiceHost::nil()
            }
            fn email_next(&self, _: &[u8], _: &[u8]) -> Option<ServiceMail> {
                None
            }
            fn account_email(&self, _: Uuid) -> Option<Vec<u8>> {
                None
            }
            fn email_send(&self, _: &EmailSend) -> Option<&'static str> {
                panic!("a nil host must not send (21579)")
            }
        }
        struct CountingAsk;
        impl PartFactsAsk for CountingAsk {
            fn part_facts(&self, _: Uuid, _: Uuid) -> Option<PartFacts> {
                panic!("a nil host must not ask the frame (21579)")
            }
        }
        let outcome = run(
            &targeted_email_body(Arc::new(NilHostDoor), Some(Arc::new(CountingAsk))),
            &[LaneArg::Int(2), text("s"), text("m")],
        );
        assert_eq!(outcome.delay_ms, EMAIL_SLEEP_MS);
    }

    /// A wire carrying neither declared arity is the lane's own fault, as
    /// `two_strings` reports `llGetNextEmail`'s: the arity is fixed by the
    /// signatures the engine compiles against and a script cannot reach the
    /// other shape.
    #[test]
    fn a_wire_of_another_arity_faults_the_session() {
        let door = SendDoor::new(true);
        let body = targeted_email_body(door, Some(Arc::new(FixedAsk(Some(facts())))));
        let two = body(&[LaneArg::Int(2), text("s")]);
        assert!(two.is_err(), "neither arity");
        let five = body(&[LaneArg::Int(2), text("a"), text("b"), text("c"), text("d")]);
        assert!(five.is_err(), "and not three of them");
    }
    // ── The Q370 recording ─────────────────────────────────────────────────
    //
    // `fixtures/script-oracle/email-sends.txt` is the pin's: the three send calls
    // over the pin's own engine at Pin10, one section each for the eleven
    // arrangements `docs/plans/PHASE4-FUNCTIONS-COMMS.md` 196-200 names for this
    // row, and every section recording the wake the call left on the frozen
    // engine clock, the sends the module was asked for with their five arguments,
    // the arrangement the recipient rules read, and the lines the script said.
    // This replays each section through the bodies above with the arrangement the
    // section itself records, and matches the two numbers the row is about — the
    // wake and the send count — beside the owner the send was charged to, the
    // three texts each recorded send carries decoded from the recording's own
    // hex, and the absence of an event.
    //
    // What it does **not** replay is the scene side of the nine facts. The
    // recording's `owner`, `root-creator`, `item-creator` and `group` lines are
    // fed to the bodies as the `PartFacts` the pin's `m_host` and its parent
    // held, so what is matched here is the bodies' rules and wakes and not
    // `Scene::part_facts`'s production of the facts from a stored scene; that
    // side is `crates/ferroan-scene`'s, and `docs/found/Q370.md` records the
    // gap.

    const SENDS_RECORDING: &str = include_str!("../../../fixtures/script-oracle/email-sends.txt");
    const SENDS_DIGEST: &str = include_str!("../../../fixtures/script-oracle/email-sends.sha256");
    const SENDS_LSL: &str = include_str!("../../../fixtures/script-oracle/email-sends.lsl");

    /// The lines a section of [`SENDS_RECORDING`] carries that the replay below
    /// does **not** observe, and what pins the same fact on this side.
    ///
    /// `said`, `debug` and `state` are the pin's readout of its own run: the
    /// lines its script said, its debug-channel count, and the run state it
    /// ended in. Reproducing any of the three needs the script driven through
    /// the engine on a region start that holds the door and the part-facts
    /// seat; what this test drives is the production body directly, so those
    /// three are asserted as the recording's own lines — a guard on the fixture
    /// the test is named for, and not an observation of Ferroan. The facts they
    /// stand for are held on this side by the wake, the recipient the rule
    /// asked for, the send count, the owner each send was charged to and the
    /// two `is_none()` checks. The same accounting
    /// `crates/ferroan-region/tests/service_email.rs` makes in its
    /// `NOT_REPLAYED` table for the lines its harness cannot reach.
    const SENDS_NOT_REPLAYED: &[(&str, &str)] = &[
        (
            "said",
            "the body is driven directly and posts no event, so nothing is said on              either side of the call",
        ),
        (
            "debug",
            "the pin's `Stub` logs and shouts nothing (`LSLSystemAPI.cs` 238-239),              and this side answers no event: `outcome.event.is_none()`",
        ),
        (
            "state",
            "a deferred call parks its handler and the frozen clock never reaches              the wake, which is `outcome.delay_ms`",
        ),
    ];

    fn send_sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The recording's sections, each with its own lines, in file order.
    fn send_sections(text: &str) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut current: Option<(String, Vec<String>)> = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("section ") {
                if let Some(done) = current.take() {
                    out.push(done);
                }
                current = Some((rest.to_owned(), Vec::new()));
                continue;
            }
            if let Some((_, lines)) = current.as_mut()
                && !line.is_empty()
            {
                lines.push(line.to_owned());
            }
        }
        if let Some(done) = current {
            out.push(done);
        }
        out
    }

    /// One field of one section by its key, the key's trailing space included so
    /// `sends` is not read off a `send` line.
    fn send_field<'a>(lines: &'a [String], key: &str) -> Option<&'a str> {
        lines
            .iter()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
    }

    /// One recorded `send` line's fields, as (key, value) pairs in the order the
    /// oracle wrote them: `object`, `owner`, `address`, `subject`, `body`
    /// (`tools/script-oracle/Sets/EmailSends.cs` 493-497). No field carries a
    /// space — a UUID, a hex text or `(empty)` — so the line is key and value
    /// alternating, and a line that ends with a key is a recording this test
    /// cannot read.
    fn recorded_send_fields(line: &str) -> Vec<(&str, &str)> {
        let mut words = line.split(' ').filter(|word| !word.is_empty());
        let mut out: Vec<(&str, &str)> = Vec::new();
        while let Some(key) = words.next() {
            let value = words.next().unwrap_or_else(|| {
                panic!("the recorded send line ends with a key and no value: {line}")
            });
            out.push((key, value));
        }
        out
    }

    /// Decode one recorded text: `TextOf` is the hex of the UTF-8 bytes of the
    /// pin's argument, or `(empty)` for an empty one
    /// (`tools/script-oracle/Sets/ServiceEmail.cs` 498-499). The recording is
    /// this row's fixture, so a value that is not hex fails the test here
    /// rather than decoding to something wrong.
    fn decode_recorded_text(section: &str, what: &str, value: &str) -> Vec<u8> {
        if value == "(empty)" {
            return Vec::new();
        }
        assert!(
            value.len().is_multiple_of(2) && value.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "section {section}: the recorded {what} is not hex: {value}"
        );
        let mut out = Vec::with_capacity(value.len() / 2);
        for pair in value.as_bytes().chunks(2) {
            let digits = std::str::from_utf8(pair).unwrap_or_else(|error| {
                panic!("section {section}: the recorded {what} is not UTF-8: {value}: {error}")
            });
            let byte = u8::from_str_radix(digits, 16).unwrap_or_else(|error| {
                panic!("section {section}: the recorded {what} is not hex: {value}: {error}")
            });
            out.push(byte);
        }
        out
    }

    /// The scripts behind the `email-sends.lsl` markers, each with its body.
    fn send_lsl_parts() -> Vec<(String, String)> {
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut name = String::new();
        let mut body = String::new();
        for line in SENDS_LSL.lines() {
            if let Some(rest) = line.strip_prefix("// == ") {
                if !name.is_empty() {
                    parts.push((std::mem::take(&mut name), std::mem::take(&mut body)));
                }
                name = rest
                    .strip_suffix(" ==")
                    .expect("a marker ends with the name")
                    .to_owned();
                continue;
            }
            if !name.is_empty() {
                body.push_str(line);
                body.push('\n');
            }
        }
        assert!(!name.is_empty(), "email-sends.lsl holds no marker");
        parts.push((name, body));
        parts
    }

    #[test]
    fn the_email_sends_recording_matches_the_p4_f3_6_row() {
        // The digest is this set's own, so the file below is the pinned one and
        // not an edited copy.
        assert_eq!(
            send_sha256(SENDS_RECORDING.as_bytes()),
            SENDS_DIGEST.trim(),
            "email-sends.txt does not match its email-sends.sha256"
        );

        let mut pin = None;
        let mut engine = None;
        let mut scripts: Vec<(String, String)> = Vec::new();
        for line in SENDS_RECORDING
            .lines()
            .take_while(|line| !line.starts_with("section "))
        {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", revision] => pin = Some(*revision),
                ["engine", name] => engine = Some(*name),
                ["script", name, hash] => scripts.push((name.to_string(), hash.to_string())),
                _ => panic!("unknown header line in email-sends.txt: {line}"),
            }
        }
        // The pin literal is bound to the reference record it comes from.
        let literal = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
        assert_eq!(pin, Some(literal));
        let references = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/REFERENCES.md"
        ))
        .expect("REFERENCES.md");
        let row = references
            .lines()
            .find(|line| line.starts_with("| `OpenSim-Tranquillity` "))
            .expect("REFERENCES.md has no OpenSim-Tranquillity row");
        assert!(
            row.contains(&format!("`{literal}`")),
            "the OpenSim-Tranquillity row of REFERENCES.md does not carry {literal}: {row}"
        );
        assert_eq!(engine, Some("InWorldz.Phlox"));

        let parts = send_lsl_parts();
        assert_eq!(
            parts.len(),
            scripts.len(),
            "the marker count and the hash count differ"
        );
        for ((lsl_name, lsl_body), (script_name, sha)) in parts.iter().zip(&scripts) {
            assert_eq!(lsl_name, script_name);
            assert_eq!(
                send_sha256(lsl_body.as_bytes()),
                *sha,
                "script {script_name} is not the source behind its marker"
            );
        }

        // The accounting names exactly the lines this replay does not observe,
        // so a fourth appearing or one being dropped fails here rather than
        // leaving the test claiming coverage it does not have.
        let mut accounted: Vec<&str> = SENDS_NOT_REPLAYED.iter().map(|(key, _)| *key).collect();
        accounted.sort_unstable();
        assert_eq!(
            accounted,
            ["debug", "said", "state"],
            "the not-replayed accounting and the three lines it accounts for have              diverged"
        );

        let sections = send_sections(SENDS_RECORDING);
        let names: Vec<&str> = sections.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "email-module",
                "email-no-module",
                "targeted-2-owner",
                "targeted-1-creator-match",
                "targeted-1-creator-differs",
                "targeted-2-group-owned",
                "targeted-text-over-cap",
                "targeted-no-module",
                "targeted4-type2",
                "targeted4-type0",
                "targeted4-type1",
            ],
            "the sections are not the eleven the plan names for this row"
        );

        for (name, lines) in &sections {
            let field = |key: &str| {
                send_field(lines, key)
                    .unwrap_or_else(|| panic!("section {name} has no `{key}` line"))
            };
            let wake: u32 = field("wake ")
                .parse()
                .unwrap_or_else(|error| panic!("section {name}'s wake is not a number: {error}"));
            let sends: usize = field("sends ")
                .parse()
                .unwrap_or_else(|error| panic!("section {name}'s sends is not a number: {error}"));
            let id = |key: &str| {
                Uuid::parse_str(field(key))
                    .unwrap_or_else(|error| panic!("section {name}'s {key} is not a UUID: {error}"))
            };
            let owner = id("owner ");
            let facts = PartFacts {
                name: "Q370 prim".to_owned(),
                position: "(12, 40, 23)".to_owned(),
                region: "Unit test region (256000, 256000)".to_owned(),
                present: true,
                local: vec![owner],
                // The pin's `parent.OwnerID` and `parent.GroupID`, and the
                // target-1 pair, read off the section's own arrangement lines.
                group_owner: owner,
                group_id: id("group "),
                root_creator: id("root-creator "),
                item_present: true,
                item_creator: id("item-creator "),
            };
            let address = "addr@example.invalid";
            let args: Vec<LaneArg> = match name.as_str() {
                "email-module" | "email-no-module" => {
                    vec![text(address), text("subj"), text("body")]
                }
                "targeted-2-owner" | "targeted-2-group-owned" | "targeted-no-module" => {
                    vec![LaneArg::Int(2), text("subj"), text("body")]
                }
                "targeted-1-creator-match" | "targeted-1-creator-differs" => {
                    vec![LaneArg::Int(1), text("subj"), text("body")]
                }
                // The pin counts .NET `String.Length`, so 4097 characters in the
                // subject and four in the message are 4101 units against a cap
                // of 4096 (LSLSystemAPI.cs 21580).
                "targeted-text-over-cap" => {
                    vec![LaneArg::Int(2), text(&"x".repeat(4097)), text("body")]
                }
                "targeted4-type2" => {
                    vec![LaneArg::Int(2), text(address), text("subj"), text("body")]
                }
                "targeted4-type0" => {
                    vec![LaneArg::Int(0), text(address), text("subj"), text("body")]
                }
                "targeted4-type1" => {
                    vec![LaneArg::Int(1), text(address), text("subj"), text("body")]
                }
                other => {
                    panic!("email-sends.txt carries a section this row does not name: {other}")
                }
            };
            let door = SendDoor::with_host(
                ServiceHost {
                    prim: Uuid::from_u128(0x370_0001),
                    owner,
                    item: Uuid::from_u128(0x370_0003),
                },
                // The two `no-module` sections are the only ones whose scene
                // holds no email module, and the pin's missing-module return is
                // what `SendDoor` answers with `module: false`.
                !name.ends_with("no-module"),
            );
            let ask: Arc<dyn PartFactsAsk> = Arc::new(FixedAsk(Some(facts)));
            let body = if name.starts_with("email-") {
                email_body(
                    Arc::clone(&door) as Arc<dyn ServiceDoor>,
                    Some(Arc::clone(&ask)),
                )
            } else {
                targeted_email_body(Arc::clone(&door) as Arc<dyn ServiceDoor>, Some(ask))
            };
            // The recipient the section's own rule picks. The send count does
            // not pin it: `targeted-1-creator-match` mails the root's creator
            // and is charged to the owner, so a body that mailed the owner would
            // still record one send under the right owner and pass. The pin asks
            // for the account before it asks for the module (21598-21602), so a
            // section with no module still asks.
            let recipient: Option<Uuid> = match name.as_str() {
                "targeted-2-owner" | "targeted-no-module" => Some(owner),
                "targeted-1-creator-match" => Some(id("root-creator ")),
                _ => None,
            };
            let outcome = run(&body, &args);
            assert_eq!(outcome.delay_ms, wake, "section {name}: the wake");
            assert_eq!(
                door.asked_accounts(),
                recipient.into_iter().collect::<Vec<_>>(),
                "section {name}: the account the recipient rule asked for"
            );
            assert!(
                outcome.event.is_none() && outcome.email.is_none(),
                "section {name}: none of the three calls posts an event"
            );
            let taken = door.taken();
            assert_eq!(taken.len(), sends, "section {name}: the sends");
            // Whether this section's address is the script's own: `llEmail`
            // takes it as its first argument and passes it on unchanged
            // (15432-15440), and the four-argument form hands it to `llEmail`
            // (21657), so the recording's address is the literal the script
            // wrote and both sides hold the same bytes. The three-argument
            // form's address is the recipient's account email (21599-21602):
            // the oracle's account stub answers `target@example.invalid`
            // (`EmailSends.cs` 226) and Ferroan's door answers its own, so
            // the two differ by harness and not by behaviour.
            let script_address = name.starts_with("email-") || name.starts_with("targeted4-");
            for (index, sent) in taken.iter().enumerate() {
                let recorded = send_field(lines, &format!("send {index} ")).unwrap_or_else(|| {
                    panic!("section {name} records {sends} sends and no line {index}")
                });
                let fields = recorded_send_fields(recorded);
                // The key the send is charged to, read off the recording's own
                // `send` line and matched against what Ferroan's body charged.
                // The pin passes `m_host.OwnerID` for `llEmail` (15440) and
                // `parent.OwnerID` for both `llTargetedEmail` forms (21602),
                // and the two bodies here charge `host.owner` and
                // `facts.group_owner` respectively, so a body that charged the
                // send to another key — the recipient, the group, the root's
                // creator, a nil UUID — fails here. Nothing about the
                // recording's own text can see that: its `owner` field and the
                // section's `owner` arrangement line are both fixture text, and
                // comparing one against the other proves nothing about the
                // body. This fixture sets `group_owner` to the section's owner
                // line, so it does not tell the two charge keys apart; the unit
                // tests do, on arrangements whose ids differ
                // (`ll_email_sends_the_pins_five_arguments_and_sleeps_twenty_seconds`
                // and `the_four_argument_form_doubles_the_sleep_for_type_two`
                // hold `owner_id` to `door.host.owner`, and
                // `the_three_argument_form_mails_the_object_owner` and
                // `the_three_argument_form_mails_the_root_creator_when_the_item_matches`
                // to `facts().group_owner`).
                let recorded_owner = fields
                    .iter()
                    .find(|(field, _)| *field == "owner")
                    .map(|(_, value)| *value)
                    .unwrap_or_else(|| panic!("section {name}: send {index} records no owner"));
                assert_eq!(
                    sent.owner_id,
                    Uuid::parse_str(recorded_owner).unwrap_or_else(|error| {
                        panic!(
                            "section {name}: send {index} records an owner that is not a UUID: {error}"
                        )
                    }),
                    "section {name}: send {index} was charged to another owner than the pin's: {recorded}"
                );
                // The recording's `object` field is **not** matched here, for
                // the same reason the three-argument form's address is not:
                // this replay's host is Ferroan's own fixture part
                // (`0x370_0001`) and the recording carries the oracle's own, so
                // the comparison would be between two harnesses' part UUIDs and
                // would say nothing about behaviour. The `m_host.UUID` charge
                // is held instead by the four unit tests above, each of which
                // asserts `sends[0].object_id` against `door.host.prim`.
                // The recording's own three texts: the pin passed these five
                // arguments to `SendEmail` (15440, 21602) and the oracle
                // recorded them at the module (`EmailSends.cs` 123-127 and
                // 493-497), so decoding the hex and matching it against what
                // the body sent is a comparison against the pin. A body that
                // swapped the subject and the message, dropped either, or sent
                // a text the script did not write fails here.
                let recorded_text = |key: &str| -> Vec<u8> {
                    let value = fields
                        .iter()
                        .find(|(field, _)| *field == key)
                        .map(|(_, value)| *value)
                        .unwrap_or_else(|| panic!("section {name}: send {index} records no {key}"));
                    decode_recorded_text(name, key, value)
                };
                assert_eq!(
                    sent.subject,
                    recorded_text("subject"),
                    "section {name}: send {index} carried a subject the recording does not hold"
                );
                assert_eq!(
                    sent.body,
                    recorded_text("body"),
                    "section {name}: send {index} carried a body the recording does not hold"
                );
                if script_address {
                    assert_eq!(
                        sent.address,
                        recorded_text("address"),
                        "section {name}: send {index} carried an address the recording does not hold"
                    );
                } else {
                    // The targeted form's address is the recipient's account
                    // email and is not matched against the recording: the two
                    // harnesses answer the account with different addresses,
                    // as the comment above the loop names. What is matched
                    // instead is that the send carries the account answer the
                    // door's lookup gave — the pin's third argument
                    // (21602 `account.Email`) — so a body that rewrote it, or
                    // sent an empty one, fails here.
                    assert_eq!(
                        sent.address,
                        door.account_answer(),
                        "section {name}: send {index} did not carry the account's answer"
                    );
                }
            }
            // The three lines below are the recording's own and not
            // observations of Ferroan, and they are held so that a recording
            // which gained a second `said` line, a debug channel that was not
            // zero, or a state other than `Sleeping` fails here. What this side
            // reproduces of the same three facts is above: the wake, the
            // recipient the rule asked for, the send count, the owner each send
            // was charged to, the three texts each send carries, and the two
            // `is_none()` checks. [`SENDS_NOT_REPLAYED`] is the accounting.
            let said: Vec<&str> = lines
                .iter()
                .filter_map(|line| line.strip_prefix("said "))
                .collect();
            assert_eq!(
                said,
                ["before"],
                "section {name}: the recording's own `said` lines, which this replay                  does not reproduce"
            );
            assert_eq!(
                field("debug "),
                "0",
                "section {name}: the recording's own debug-channel count, which this                  replay does not reproduce"
            );
            assert_eq!(
                field("state "),
                "Sleeping",
                "section {name}: the recording's own end state, which this replay does                  not reproduce"
            );
        }
    }
}
