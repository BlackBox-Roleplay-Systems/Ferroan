// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The account reach Q484b's two requests and `llName2Key` fall back to
//! (P4.G9.10b), and the bounded queue the frame thread hands it to.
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
//! [`AccountNames`] is the pin's `IUserAccountService` for the two lookups this
//! row reads. Both methods answer a boxed future and not a value, so the trait
//! stays object-safe for the `Arc<dyn AccountNames>` the frame holds and the
//! worker that calls it is a region task over the region's async client; the
//! pin's connector is synchronous and this is the same call with the ownership
//! the worker rule needs. Neither may be called from the frame thread.
//!
//! A region that installs none answers the pin's own null-service answer — no
//! account, and so the owed silence at 4924-4925 for the two requests and the
//! zero key for `llName2Key` — which is what a region with no
//! `[UserAccountService] UserAccountServerURI` gets at the pin too.
//!
//! # The queue
//!
//! [`ACCOUNT_JOBS`] jobs are accepted and untaken, the depth every other region
//! worker queue carries, and a job past it is refused on
//! `region.account-lookup-jobs` and answered the way a missing account is
//! answered: the two requests keep the key they already owe and raise no event,
//! and `llName2Key` answers the zero key. The pin's thread pool is unbounded
//! and its connector carries a 30 s timeout, which the region's client carries
//! with it.

use std::future::Future;
use std::pin::Pin;

use uuid::Uuid;

/// A boxed `Send` future, the object-safe shape [`AccountNames`] answers.
pub type AccountFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How many account lookups the region accepts and has not taken. Every other
/// region worker queue carries this depth (`BUY_JOBS`, `NOTECARD_JOBS`,
/// `GIVE_JOBS`, …), and the pin bounds none of its own.
pub const ACCOUNT_JOBS: usize = 16;

/// The user-account lookups the two requests and `llName2Key` read
/// (`LSLSystemAPI.cs` 4916 and 5189-5190 at Pin10 `7dbaf74dd6`).
///
/// Both answer `None` for the pin's null account: a missing service, an account
/// the service does not hold, and a lookup that failed are one answer to a
/// script, as they are at the pin, where the connector's catch logs and hands
/// its caller null (`UserAccountServicesConnector.cs` 320-323).
pub trait AccountNames: Send + Sync {
    /// `GetUserAccount(scopeID, agent)` for the two requests' account leg:
    /// the account's first and last name, which the body joins with one space
    /// at 4927.
    fn name_by_key(&self, scope: Uuid, agent: Uuid) -> AccountFuture<'_, Option<(String, String)>>;

    /// `GetUserAccount(scopeID, firstName, lastName)` for `llName2Key`'s
    /// fallback (5189-5191): the account's `PrincipalID`, which
    /// `UserAccount.PrincipalID` parses leniently and a null account leaves the
    /// body answering `UUID.Zero`.
    fn key_by_name(
        &self,
        scope: Uuid,
        first: &str,
        last: &str,
    ) -> AccountFuture<'_, Option<Uuid>>;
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

/// Which of the pin's two `GetUserAccount` forms a job asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountQuery {
    /// `GetUserAccount(scopeID, agent)` (4916), for the two requests: the
    /// account's first and last name.
    ByKey(Uuid),
    /// `GetUserAccount(scopeID, firstName, lastName)` (5189-5190), for
    /// `llName2Key`: the account's principal id.
    ByName(String, String),
}

/// What the region's account worker answers, matching the query it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountAnswer {
    /// The `ByKey` query's account, or none.
    Name(Option<(String, String)>),
    /// The `ByName` query's account, or none.
    Key(Option<Uuid>),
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
}