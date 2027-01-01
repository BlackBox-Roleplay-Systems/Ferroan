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
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs,
//   Source/OpenSim.Services.Interfaces/IUserAccountService.cs,
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs
//   Source/OpenSim.Services.Interfaces/IUserAccountService.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The account reach Q484b's two requests, `llName2Key` and Q485's two fall
//! back to (P4.G9.10b, P4.G9.11), and the bounded queue the frame thread hands
//! it to.
//!
//! The pin reaches the user-account service from inside the script engine's own
//! body: `World.UserAccountService.GetUserAccount(World.RegionInfo.ScopeID, …)`
//! at `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 4916 and 5189-5190 at Pin10
//! `7dbaf74dd6`, and the connector behind it blocks
//! (`SynchronousRestFormsRequester`), which is why the pin can call it inline.
//! Ferroan's frame thread does no I/O (D39), so the same lookup leaves the
//! frame as an [`AccountJob`] and comes back through
//! `TerrainFrame::account_resolved` when the region's account worker answers —
//! the shape Q375's notecard fetch already runs, with the asset GET replaced by
//! the account GET.
//!
//! # The trait
//!
//! [`AccountNames`] is the pin's `IUserAccountService` for the lookups the two
//! rows read. Every method answers a boxed future and not a value, so the trait
//! stays object-safe for the `Arc<dyn AccountNames>` the frame holds and the
//! worker that calls it is a region task over the region's async client; the
//! pin's connector is synchronous and this is the same call with the ownership
//! the worker rule needs. None may be called from the frame thread.
//!
//! A region that installs none answers the pin's own null-service answer — no
//! account, and so the owed silence at 4924-4925 for Q484b's two requests, the
//! zero key for `llName2Key` and the null account's answers for Q485's data
//! codes (16799-16803, 4937, 4945 and 5031 at Pin10: `""`, `"1970-01-01"`,
//! `""` and `"0"`) — which is what a region with no
//! `[UserAccountService] UserAccountServerURI` gets at the pin too.
//!
//! # The queue
//!
//! [`ACCOUNT_JOBS`] jobs are accepted and untaken, the depth every other region
//! worker queue carries, and a job past it is refused on
//! `region.account-lookup-jobs` and answered the way a missing account is
//! answered: the requests keep the key they already owe and raise no event —
//! Q484b's two at 4905 and Q485's two at 16832 and 21052 — and `llName2Key`
//! answers the zero key. The pin's thread pool is unbounded and its connector
//! carries a 30 s timeout, which the region's client carries with it.
//!
//! Beside the queue sits the cap the pin's async lane puts on concurrent
//! bodies: [`NAME_REQUEST_PLACES`] places the requests' lookups take and give
//! back, and [`NAME_REQUEST_WAITING`] entries waiting for one. That is the
//! subject of the recording's `async-cap` section and `region.name-request-places`
//! is its row. Q485's two lookups share both bounds, and
//! [`OPEN_AGENT_REQUESTS_PER_SCRIPT`] is the per-script bound the two requests
//! add beside them.

use std::future::Future;
use std::pin::Pin;

use uuid::Uuid;

/// A boxed `Send` future, the object-safe shape [`AccountNames`] answers.
pub type AccountFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How many account lookups the region accepts and has not taken. Every other
/// region worker queue carries this depth (`BUY_JOBS`, `NOTECARD_JOBS`,
/// `GIVE_JOBS`, …), and the pin bounds none of its own.
pub const ACCOUNT_JOBS: usize = 16;

/// The places the frame holds for the requests' outstanding account lookups,
/// Q484b's cap on concurrent async calls and Q485's shared with it.
///
/// It is the pin's own cap and not a Ferroan number:
/// `MAX_ASYNC_WORKERS = 6` (`PhloxExecutionScheduler.cs` 209 at Pin10), the
/// bound every `RunAsync` body counts against — `EnsureAsyncWorker` 3486-3500
/// spawns a drain worker only while the count is under it, and
/// `DrainAsyncQueue` 3503-3523 gives the place back when the queue empties —
/// and `llRequestUsername` is one of those bodies (`SyscallShim.cs`
/// 4570-4580, `Shim_llRequestUsername` is `RunAsync`, as is
/// `Shim_llRequestDisplayName` 4590-4600). Ferroan's lane already carries the
/// same constant for the calls that are lane calls
/// (`ferroan_scripting::ASYNC_WORKERS`, `lane.rs` 206-208), and this is that
/// constant: the scene route is counted against the same cap the pin counts its
/// bodies against, so the two cannot drift apart by a rename.
///
/// What takes a place is the frame, and what gives it back is the answer: a
/// request whose lookup leaves the frame takes a place when the frame accepts
/// it and gives it back when [`TerrainFrame::account_resolved`] lands it, and
/// the requests past the cap wait in the FIFO below. The shape is the pin's —
/// the queue drains in strict FIFO order and the cap is what leaves calls
/// behind — with one difference recorded rather than hidden: the pin's six
/// workers each *run* a body that blocks on the connector, while Ferroan's
/// frame thread does no I/O (D39) and the region's one account worker
/// (`crates/ferroan-region/src/account_drive.rs`) runs its lookups one at a
/// time. Ferroan's concurrency is therefore 1, strictly inside the pin's 6, and
/// the cap bounds what the frame holds outstanding rather than what is in
/// flight on a worker.
///
/// Q485's two lookups share these places. `llRequestAgentData`'s shim is
/// `RunAsync` like Q484b's two (`SyscallShim.cs` 2653-2664 at Pin10), though
/// its body sleeps where they block and its lookup rides the pin's unbounded
/// pool (16780); `llRequestUserKey`'s shim is inline (7016-7021) and its
/// `Task.Run` lookup (21022) rides the pool uncapped, as `llName2Key`'s does on
/// its own lane. Ferroan bounds both through this machinery because the frame
/// thread does no I/O for either, and `docs/found/Q485.md` records the
/// difference.
pub const NAME_REQUEST_PLACES: usize = ferroan_scripting::ASYNC_WORKERS;

/// The depth of the FIFO of requests waiting for a place, past which a request
/// is refused on `region.name-request-places` and answered the way a missing
/// account is answered: the query key its 100 ms pause already owes it — 4905
/// for Q484b's two, 16832 for `llRequestAgentData` and 21052 for
/// `llRequestUserKey` — and no event.
///
/// The depth is [`ACCOUNT_JOBS`], the same number the region's account queue
/// carries, so the two bounds on this path are one number and not two. It is
/// reachable and not a formality: a held session makes one request at a time
/// and [`ferroan_scripting::REGION_HELD`] holds 64 of them, so 23 held scripts
/// asking at once pass it, while the pin queues without bound and would take
/// all 64.
pub const NAME_REQUEST_WAITING: usize = ACCOUNT_JOBS;

/// The agent-data and user-key requests one script may hold open, Q485's bound
/// per asking script (P4.G9.11).
///
/// The pin bounds none of them: every lookup rides `ThreadPool.QueueUserWorkItem`
/// (16780) or `Task.Run` (21022) at Pin10, and both pools are unbounded, so a
/// script whose answers do not land can ask forever. Ferroan's answers leave the
/// frame as jobs on the region's one account worker, and this is the count of
/// the queries one script has drawn and no answer has landed for, past which a
/// call keeps the query key its 100 ms already owes and raises no event,
/// reporting on `script.open-agent-requests`. The depth is [`ACCOUNT_JOBS`],
/// the same number the region's account queue and the waiting FIFO carry, so
/// the bounds on this path are one number and not three.
///
/// The bound is reachable and not a formality: a held script asks every 100 ms
/// its sleep allows, the answers of a stalled reach do not land, and the
/// seventeenth open request is refused here while the pin's pool queues all of
/// them. A reset or a state change drops the script's open requests
/// (`Scene::scene_listen_release`), an answer drops its own when it lands
/// (`Scene::account_resolved`), and the region's stop takes the frame with it.
pub const OPEN_AGENT_REQUESTS_PER_SCRIPT: usize = ACCOUNT_JOBS;

/// The async-cap observables of the two requests, what the recording's
/// `async-cap` section reads and what a replay compares it against.
///
/// The four names are the pin's rig's, and each is read against the quantity
/// the pin's rig read: `workers` is the count of bodies the pin's async lane
/// holds (`AsyncWorkerCount`), `queued` the count behind them
/// (`AsyncQueueCount`), `parked` the count of scripts each held in its own call
/// and `entered` the count that got as far as the body (`Gate.Entered`).
/// [`docs/found/Q484b.md`](../../../docs/found/Q484b.md) records how far each
/// reading carries. `entered` is Ferroan's own reading of the pin's quantity:
/// the region's one account worker runs one lookup at a time, so it counts the
/// lookups the frame handed the worker and not the six the pin's six workers
/// entered. `parked` has no Ferroan observable and the replay leaves that line
/// unmatched — the bridge answers the query key inside the call, so a Ferroan
/// script is not parked in a syscall the way the pin's is, and
/// `ferroan_scripting::RunState` has no variant that says so either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NameRequestStats {
    /// The places held: requests the frame accepted whose answer has not landed.
    pub places: usize,
    /// The requests waiting for a place, in FIFO order.
    pub waiters: usize,
    /// The lookups handed to the region's account worker since the frame opened.
    /// Scoped to the four requests — Q484b's two and Q485's two — and not to
    /// `llName2Key`, whose job is not counted here however the queue takes it.
    pub entered: usize,
    /// `places + waiters`: the sessions with a lookup outstanding.
    ///
    /// No check reads it. It was what the recording's `parked 8` line was matched
    /// against until a first-pass review of Q484b showed the match could not
    /// fail: `places` and `waiters` are the two counters the section's other two
    /// lines already read, so the expectation was decoded from the quantity under
    /// test. The session read-back cannot replace it, because
    /// `ferroan_scripting::RunState` has two variants and neither is the pin's
    /// `Status.Syscall`. The field stays — a public field of a public readout —
    /// and `docs/found/Q273.md` records the round.
    pub outstanding: usize,
}

/// The user-account lookups Q484b's two requests, `llName2Key` and Q485's two
/// read (`LSLSystemAPI.cs` 4916, 5189-5190, 16799-16800 and 21032 at Pin10
/// `7dbaf74dd6`).
///
/// Every method answers `None` for the pin's null account: a missing service,
/// an account the service does not hold, and a lookup that failed are one answer
/// to a script, as they are at the pin, where the connector's catch logs and
/// hands its caller null (`UserAccountServicesConnector.cs` 382-398).
pub trait AccountNames: Send + Sync {
    /// `GetUserAccount(scopeID, agent)` for Q484b's two requests' account leg:
    /// the account's first and last name, which the body joins with one space
    /// at 4927.
    fn name_by_key(&self, scope: Uuid, agent: Uuid) -> AccountFuture<'_, Option<(String, String)>>;

    /// `GetUserAccount(scopeID, firstName, lastName)` for `llName2Key`'s
    /// fallback (5189-5191) and for `llRequestUserKey`'s lookup (21032): the
    /// account's `PrincipalID`, which `UserAccount.PrincipalID` parses leniently
    /// and a null account leaves the body answering `UUID.Zero`.
    fn key_by_name(&self, scope: Uuid, first: &str, last: &str) -> AccountFuture<'_, Option<Uuid>>;

    /// `GetUserAccount(scopeID, agent)` for Q485's account-backed data codes:
    /// the facts `DATA_BORN` (4937's `BornOf`), `DATA_ACCOUNT_TYPE` (4945's
    /// `AccountTypeOf`), `DATA_PAYINFO` (5031's `PayInfo`) and the account leg
    /// of `DATA_NAME` (16799-16803) each read off the one account, and the
    /// worker fetches it once for whichever code asked.
    fn facts_by_key(&self, scope: Uuid, agent: Uuid) -> AccountFuture<'_, Option<AccountFacts>>;
}

/// The account facts Q485's data codes read, as the pin's `UserAccount`
/// carries them (`Source/OpenSim.Services.Interfaces/IUserAccountService.cs`
/// at Pin10 `7dbaf74dd6`, the runtime class the service answers).
///
/// The wire carries every cell as text — `ToKeyValuePairs` stringifies the ints
/// and the reach parses them back (the grid's own reading at
/// `account_user_level`) — and a cell that is missing or malformed answers the
/// field's zero, which is what the null account's answers are built from:
/// `""` for the name and the title, `"1970-01-01"` for a born date of zero and
/// `"0"` for the pay info.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountFacts {
    /// `UserAccount.FirstName`.
    pub first: String,
    /// `UserAccount.LastName`.
    pub last: String,
    /// `UserAccount.Created`, the account's creation in Unix seconds, which
    /// `BornOf` (4937-4942) renders `"yyyy-MM-dd"`.
    pub created: i32,
    /// `UserAccount.UserTitle`, the label `AccountTypeOf` (4945-4946) answers,
    /// and `None` for the pin's null title, which answers `""`.
    pub title: Option<String>,
    /// `UserAccount.UserFlags`, which `PayInfo` (5031-5035) shifts right by two
    /// and masks with the two payment bits.
    pub flags: i32,
}

/// One presence's name facts, as the frame's scan and its one-key lookup both
/// answer them.
///
/// The pin's two legs read `ScenePresence.Firstname` and `ScenePresence.Lastname`
/// apart — `llName2Key` compares each under
/// `StringComparison.InvariantCultureIgnoreCase` at 5182-5183, while
/// `llRequestUsername` takes `sp.Name`, the pair joined by one space
/// (`ScenePresence.cs` 1200-1202) — so the two parts cross separately and the
/// join is the reader's, as `presence_name`'s is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamePresence {
    /// The presence's key.
    pub key: Uuid,
    /// `ScenePresence.Firstname`.
    pub first: String,
    /// `ScenePresence.Lastname`.
    pub last: String,
    /// `ScenePresence.IsChildAgent` (`ScenePresence.cs` 1001), the flag
    /// `llRequestUsername` tests at 4910 and `llName2Key` at 5181 and neither
    /// of Q484a's three getters tests.
    pub child: bool,
}

impl NamePresence {
    /// The name the two requests answer for a presence: `sp.Name`, the first
    /// and last joined by one space.
    pub fn name(&self) -> String {
        format!("{} {}", self.first, self.last)
    }
}

/// Which of the pin's `GetUserAccount` forms a job asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountQuery {
    /// `GetUserAccount(scopeID, agent)` (4916), for Q484b's two requests: the
    /// account's first and last name.
    ByKey(Uuid),
    /// `GetUserAccount(scopeID, firstName, lastName)` (5189-5190), for
    /// `llName2Key`: the account's principal id.
    ByName(String, String),
    /// `GetUserAccount(scopeID, agent)` (16799-16800) for Q485's
    /// account-backed data codes: the account's facts. The data code rides the
    /// job because the worker reads the agent and not the code — the code
    /// selects the answer's format at the frame, where `DATA_BORN`,
    /// `DATA_ACCOUNT_TYPE`, `DATA_PAYINFO` and `DATA_NAME`'s account leg each
    /// read a different field of the one account (4937, 4945, 5031 and
    /// 16801-16803).
    Facts(Uuid, i32),
    /// `GetUserAccount(scopeID, firstName, lastName)` (21032), for
    /// `llRequestUserKey`: the account's principal id, the same form and the
    /// same answer as `ByName` and answered by the same
    /// [`AccountNames::key_by_name`].
    UserKey(String, String),
}

/// What the region's account worker answers, matching the query it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountAnswer {
    /// The `ByKey` query's account, or none.
    Name(Option<(String, String)>),
    /// The `ByName` and `UserKey` queries' account, or none.
    Key(Option<Uuid>),
    /// The `Facts` query's account, or none.
    Facts(Option<AccountFacts>),
}

/// One account lookup the frame thread handed to the region's worker.
///
/// The job carries the asker's part and item so the answer can be delivered
/// where the pin delivers it — to every script of the asker's prim, through
/// `PostDataserverToPrim` (`PhloxEngine.cs` 2137-2163) — and so an answer that
/// lands after the part is gone or the script is gone finds nothing to post to
/// and goes nowhere.
#[derive(Clone, Debug)]
pub struct AccountJob {
    /// Which lookup, and what it asks for.
    pub query: AccountQuery,
    /// `RegionInfo.ScopeID`, the scope both forms read.
    pub scope: Uuid,
    /// The query id the call drew (`NewDataserverQuery`, 846-851) and answers.
    /// `llName2Key` draws none and carries the zero, which nothing reads.
    pub query_id: [u8; 16],
    /// The asker's part local id, the fan-out's prim.
    pub part: u32,
    /// The asking script's item id, the fan-out's asker: every other script of
    /// the prim is marked `answersOtherScript` against it (2160).
    pub asker: Uuid,
}

/// The region's account worker takes this once and runs each admitted job.
///
/// The shape `crate::notecard::NotecardInbox` carries: the receiver is held in
/// a `Mutex<Option<_>>` on the frame and taken once, so a second take answers
/// `None` and a region start cannot box two workers on one queue.
pub struct AccountInbox {
    receiver: tokio::sync::mpsc::Receiver<AccountJob>,
}

impl AccountInbox {
    pub(crate) fn new(receiver: tokio::sync::mpsc::Receiver<AccountJob>) -> Self {
        Self { receiver }
    }

    /// The next job, or `None` when the queue closed.
    pub async fn recv(&mut self) -> Option<AccountJob> {
        self.receiver.recv().await
    }

    /// The next job without waiting, the shape `NotecardInbox::try_recv`
    /// carries. The region's worker awaits [`Self::recv`]; a frame-level replay
    /// drains the queue on the test's own thread, where an empty queue must
    /// answer rather than block it.
    pub fn try_recv(&mut self) -> Result<AccountJob, tokio::sync::mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }
}
