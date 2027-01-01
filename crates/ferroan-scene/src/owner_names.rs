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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The owner identity `llTextBox`'s send is gated on (Q368, P4.F3.4a), and the
//! bounded queue the frame thread hands it to.
//!
//! The pin resolves that identity inside the send, not inside the script:
//! `LSLSystemAPI.llTextBox` (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! 1786 at Pin10 `7dbaf74dd6`) calls the six-argument
//! `DialogModule.SendTextBoxToUser`, which sends only when
//! `DialogModule.GetOwnerName` answers true (`Source/OpenSim.Region.CoreModules/
//! Avatar/Dialog/DialogModule.cs` 165-178) and which reads the resolved pair off
//! the packet it builds (`LLClientView.SendTextBoxRequest`
//! 13455-13484, `StringToBytes256` over `FirstName` and `LastName`). The
//! resolution itself is `SceneObjectPart.GetOwnerName`
//! (`Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs` 6217-6225) into
//! `SceneObjectGroup.GetOwnerName` (6973-6998), which is
//!
//! - the group leg when `RootPart.OwnerID.Equals(RootPart.GroupID)` — a test
//!   with **no** non-nil half, so an object whose owner and group are both the
//!   zero key takes it — and answers `GroupsModule.GetGroupRecord(OwnerID)`
//!   (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 778-786, over
//!   `GroupData.GetGroupRecord`): a record answers `("", GroupName)` and a null
//!   record or a null module falls through to the two empty strings and false
//!   at 6995-6997, with **no** account leg behind it; and
//! - the individual leg otherwise, `UserManagementModule.GetUserName(OwnerID,
//!   out, out)` (`Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//!   UserManagementModule.cs` 406-418), which is `GetUser`'s pair and
//!   `!IsUnknownUser` (990-1001, 1082). `GetUser`'s account leg is
//!   `m_userAccountService.GetUserAccount(scopeID, uuid)` (1024) and its
//!   awaiting-resident escape (1036-1037, 1106-1109) needs a cached local
//!   resident with `HasGridUserTried` false, which no first call can be, so the
//!   leg answers the account's two names when the service answers an account
//!   and false when it does not. The presence is **never** consulted on this
//!   path, which is why an owner who is offline, or a group, still sends.
//!
//! None of that runs on Ferroan's frame thread: the group record is a service
//! call and the account is an HTTP GET behind a 30 s transport deadline, and D39
//! keeps the frame free of both. So the send leaves the frame as an
//! [`OwnerNameJob`] carrying the text box it defers, the region's owner-name
//! worker runs [`OwnerNames::owner_name`] over the region's own clients, and the
//! answer comes back through `TerrainFrame::owner_name_resolved` with the job it
//! took — the shape Q484b's account queue already runs, in
//! [`crate::name_requests`], and on its own queue for the reason that queue's
//! row records.
//!
//! Two things the pin settles inside `SendTextBoxToUser` settle before the job
//! leaves and travel with it. The **target's presence** does (`DialogModule.cs`
//! 169-170: `GetScenePresence(avatarid)` is read at 169 and tested for null at
//! 170, *before* the lookup at 172), so a call naming a viewer the region holds
//! no seat for queues nothing at all, and the seat's feed travels to the answer
//! — 174-175
//! write through the `ControllingClient` the module captured at 169, not through
//! one it resolves again. And the **lookup keys** come off the link's root
//! (`SceneObjectPart.cs` 6217-6225 into `SceneObjectGroup.cs` 6973-6998), while
//! the packet's three fields stay the calling part's, because 1786 passes
//! `m_host`'s name, UUID and owner.
//!
//! The call then **parks**: its reply leaves the frame's `ScriptScene` arm and
//! waits with the session until the worker's answer lands, which is what puts
//! `LSLSystemAPI.cs` 1787's second after the send or the miss rather than after
//! the queueing. That is Q376's synchronous notecard read's own shape, and the
//! pin parks its script thread the same way for a synchronous read
//! (`SyscallShim.cs` 1145-1150).
//!
//! # The trait
//!
//! [`OwnerNames`] is the pin's `GetOwnerName` for the one call site that reads
//! it. It answers a boxed future and not a value, so the trait stays object-safe
//! for the `Arc<dyn OwnerNames>` the frame holds and the worker that calls it is
//! a region task over the region's async clients. It may not be called from the
//! frame thread.
//!
//! A region that installs none, and a job past the queue's depth, both answer
//! the pin's own false branch: no send, and the script's one second still due.
//! The pin's false branch is silent — `DialogModule.cs` 172 sends nothing and
//! `LSLSystemAPI.cs` 1787 sleeps whatever the send answered — so a refusal here
//! moves no observable of the script and leaves the region's readout.
//!
//! # The queue
//!
//! [`OWNER_NAME_JOBS`] jobs are accepted and untaken, the depth every other
//! region worker queue carries; `region.owner-name-jobs` is its row. A job past
//! it is refused and answered the way a lookup miss is answered, and a closed
//! queue — no worker took the inbox, which is shutdown — is logged and answered
//! the same way.
//!
//! The depth is **not reachable** through `llTextBox` since the call began to
//! park: one deferral at a time, one script thread per region and one call in
//! flight per bridge leave the queue holding at most one job, so
//! `OWNER_NAME_JOBS` is defence in depth and the `Closed` arm is the one a
//! shutdown can reach. Both arms stay, because `try_send` has to be answered
//! either way and a bound that reports nothing is a bound nobody can see hit.

use std::future::Future;
use std::pin::Pin;

use uuid::Uuid;

/// A boxed `Send` future, the object-safe shape [`OwnerNames`] answers.
pub type OwnerNameFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Jobs the owner-name queue holds, untaken (Q368).
///
/// The depth every other region worker queue carries
/// ([`ACCOUNT_JOBS`](crate::name_requests::ACCOUNT_JOBS), `NOTECARD_JOBS`,
/// `RESPONSE_JOBS`), and its own bound for the reason
/// `docs/limits/region.account-lookup-jobs.md` gives for that one: a second
/// producer on a shared queue would stale that row's recorded arithmetic, which
/// D-Q790 puts out of this row's reach, so the text box's lookups ride a queue
/// of their own.
pub const OWNER_NAME_JOBS: usize = 16;

/// The pin's `SceneObjectGroup.GetOwnerName` (6973-6998 at Pin10), as one call.
///
/// `owner` is the root part's `OwnerID` and `group` its `GroupID`; the trait
/// makes the pin's own test, `owner == group`, and answers whichever leg that
/// selects. `scope` is `RegionInfo.ScopeID`, which the individual leg's
/// `GetUserAccount` reads and the group leg does not.
///
/// `Some((first, last))` is the pin's true branch and the pair
/// `SendTextBoxRequest` writes. `None` is its false branch: the group leg's null
/// record or null module, and the individual leg's unknown user. The two legs
/// never share a fallback — a group-owned root whose group record is missing
/// does **not** go on to read the account, which is the pin's own shape at
/// 6985-6993 and not an oversight to correct here.
pub trait OwnerNames: Send + Sync {
    /// One root's owner identity, off the frame thread.
    fn owner_name(
        &self,
        scope: Uuid,
        owner: Uuid,
        group: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>>;
}

/// The `llTextBox` send an [`OwnerNameJob`] defers (Q368).
///
/// Everything `TextBoxRequest` carries except the two names the answer supplies.
/// The host's three fields are read off the part at the call, before the job
/// leaves, because the part may be gone by the time the answer lands and the pin
/// reads them inside the send it has already made; a send whose object has since
/// been deleted still goes, as the pin's queued packet would.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferredTextBox {
    /// The avatar the viewer pressed the button for, `llTextBox`'s first key.
    pub avatar: Uuid,
    /// The message, already cut to the pin's 1024 characters.
    pub message: String,
    /// The channel the dialog asked for.
    pub channel: i32,
    /// The host part's name.
    pub object_name: String,
    /// The host part's uuid.
    pub object_id: Uuid,
    /// The **calling part's** `OwnerID`, which `LSLSystemAPI.cs:1786` passes as
    /// `m_host.OwnerID`: a child prim in a link names itself and the packet
    /// carries the child's owner, not its root's. It is not a lookup key — the
    /// two keys are [`OwnerNameJob::owner`] and [`OwnerNameJob::group`], read
    /// off the root (FIX 1).
    pub owner_id: Uuid,
}

/// One owner identity the frame asked the region for (Q368).
///
/// The job carries the send it defers, so the answer needs no correlation id:
/// the worker posts back the job it took and the frame sends from it. What the
/// frame does hold beside it is **one** parked call — `Scene::pending_text_box` —
/// carrying the reply to answer and the viewer's session to send through, which
/// is what puts `LSLSystemAPI.cs` 1787's second after the send rather than after
/// the queueing and binds the box to the seat the call found. One parked call,
/// not a table, for the reason `Scene::pending_sync_reply` gives: the region runs
/// one script thread and the bridge has one call in flight, so a second deferral
/// would have nowhere to land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerNameJob {
    /// `RegionInfo.ScopeID`, the individual leg's scope.
    pub scope: Uuid,
    /// The root's `OwnerID`.
    pub owner: Uuid,
    /// The root's `GroupID`, which the pin tests for equality with `owner`.
    pub group: Uuid,
    /// The text box this resolution defers.
    pub send: DeferredTextBox,
}

/// The region's owner-name worker takes this once and runs each admitted job.
///
/// The shape [`AccountInbox`](crate::name_requests::AccountInbox) carries: the
/// receiver is held in a `Mutex<Option<_>>` on the frame and taken once, so a
/// second take answers `None` and a region start cannot box two workers on one
/// queue.
pub struct OwnerNameInbox {
    receiver: tokio::sync::mpsc::Receiver<OwnerNameJob>,
}

impl OwnerNameInbox {
    pub(crate) fn new(receiver: tokio::sync::mpsc::Receiver<OwnerNameJob>) -> Self {
        Self { receiver }
    }

    /// The next job, or `None` when the queue closed.
    pub async fn recv(&mut self) -> Option<OwnerNameJob> {
        self.receiver.recv().await
    }

    /// The next job without waiting, the shape `AccountInbox::try_recv`
    /// carries. The region's worker awaits [`Self::recv`]; a frame-level replay
    /// drains the queue on the test's own thread, where an empty queue must
    /// answer rather than block it.
    pub fn try_recv(&mut self) -> Result<OwnerNameJob, tokio::sync::mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }
}
