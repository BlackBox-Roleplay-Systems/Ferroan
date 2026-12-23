// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's account lookup worker (Q484b, P4.G9.10b): one task drains the
//! frame's account queue and runs the user-account GET the pin's script engine
//! blocks on inside its own body, because the frame thread does no I/O (D39).
//!
//! The pin's `llRequestUsername` (`LSLSystemAPI.cs` 4900-4931 at Pin10
//! `7dbaf74dd6`) and `llName2Key` (5169-5192) call
//! `World.UserAccountService.GetUserAccount` inline and wait, the connector
//! behind it a synchronous HTTP request. Ferroan's frame thread may not, so the
//! lookup leaves the frame as a `ferroan_scene::name_requests::AccountJob` on a
//! queue bounded by `ACCOUNT_JOBS` and reported on `region.account-lookup-jobs`,
//! and this worker runs it against the region's
//! [`ferroan_scene::name_requests::AccountNames`] reach and posts the answer
//! back through [`TerrainFrame::account_resolved`], which is the region's own
//! shape for a worker's answer (`notecard_drive.rs`, `buy_drive.rs`).
//!
//! The wait is bounded by the reach, not by this task: the region's
//! implementation is `grid::account_name` and `grid::account_principal_by_name`,
//! whose client carries the connector's own 30 s transport deadline, and a
//! failed call is the pin's null account — the connector's catch logs and hands
//! its caller null, and the two requests then answer the owed silence at
//! 4924-4925 and `llName2Key` the zero key.
//!
//! Shutdown aborts the task, as it aborts the notecard and buy workers: a
//! lookup in flight is abandoned the way the pin's pool thread dies with the
//! process, and the requests it owed are left without their events as the pin
//! leaves them. A request whose answer never lands leaves its parked
//! `llName2Key` call waiting for the frame to drop the reply, which ends the
//! wait with the bridge's own refusal rather than a hang.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::name_requests::{
    AccountAnswer, AccountInbox, AccountJob, AccountNames, AccountQuery,
};

/// Spawn the one account worker. The inbox comes from
/// [`TerrainFrame::account_inbox`] and `accounts` is the region's user-account
/// reach, the same `Arc` the frame holds. The drain ends when the frame drops
/// its sender, as every drive's does.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: AccountInbox,
    accounts: Arc<dyn AccountNames>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, accounts).await;
    })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: AccountInbox, accounts: Arc<dyn AccountNames>) {
    while let Some(job) = inbox.recv().await {
        let answer = lookup(&accounts, &job).await;
        if let Err(error) = frame.account_resolved(job, answer) {
            tracing::warn!("ferroan-region: the account answer was not posted: {error}");
        }
    }
}

/// One job's lookup, split from the drain loop so a test can drive it without a
/// frame, as `notecard_drive`'s `fetch_card` is.
async fn lookup(accounts: &Arc<dyn AccountNames>, job: &AccountJob) -> AccountAnswer {
    match &job.query {
        AccountQuery::ByKey(agent) => {
            AccountAnswer::Name(accounts.name_by_key(job.scope, *agent).await)
        }
        AccountQuery::ByName(first, last) => {
            AccountAnswer::Key(accounts.key_by_name(job.scope, first, last).await)
        }
    }
}
