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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Services.Connectors/UserAccounts/UserAccountServicesConnector.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
        AccountQuery::Facts(agent, _code) => {
            // Q485's data codes: the code rides the job because the worker
            // reads the agent and not the code — `DATA_BORN`,
            // `DATA_ACCOUNT_TYPE`, `DATA_PAYINFO` and `DATA_NAME`'s account
            // leg each read a different field of the one account (16799-16803,
            // 4937-4946, 5031-5035), and the frame's answer arm formats it.
            AccountAnswer::Facts(accounts.facts_by_key(job.scope, *agent).await)
        }
        AccountQuery::UserKey(first, last) => {
            // `llRequestUserKey`'s lookup (21032): the same form and the same
            // answer as `ByName`, and the frame's arm differs — the fan-out
            // owed-ness reading instead of the parked reply.
            AccountAnswer::Key(accounts.key_by_name(job.scope, first, last).await)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::name_requests::{AccountFacts, AccountFuture};
    use uuid::Uuid;

    const SCOPE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_4840_0021);
    const AGENT: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_4840_0022);
    const PRINCIPAL: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_4840_0023);
    const PART: u32 = 0x4840_0024;
    const ASKER: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_4840_0025);

    /// A reach that holds one account, or none, and answers the pin's null
    /// account for anything it does not hold.
    ///
    /// Four gates, each standing for a way `lookup` could get it wrong and
    /// still produce an answer:
    ///
    /// - the scope must be `SCOPE`, so a `lookup` that lost `job.scope` reads as
    ///   a miss rather than as a hit. The pin's `GetUserAccount` takes the scope
    ///   as its first argument at 4916, 5189, 16799-16800 and 21032, and a call
    ///   that lost it is not the call the pin makes.
    /// - `key_by_name` compares both name parts, so a dispatch that asked for
    ///   the wrong form, or split the name into the wrong words, reads as the
    ///   null account rather than as the seeded key.
    /// - the forms carry different answers, so a `lookup` with its arms
    ///   transposed reads as the wrong variant: `Name` for the name form,
    ///   `Key` for the two key forms and `Facts` for the data codes.
    /// - the seeded facts carry a cell of their own — `created`, `title` and
    ///   `flags` — so a `Facts` answer that dropped one reads as the wrong
    ///   cell rather than as the null account.
    ///
    /// The reach holds no state a lookup writes, so it needs no lock to keep the
    /// trait's `Send + Sync`.
    struct SeededAccount {
        /// The account's cells, the one `GetUserAccount(scopeID, agent)`'s
        /// `DATA_NAME` account leg (16799-16803), `DATA_BORN` (4937-4942),
        /// `DATA_ACCOUNT_TYPE` (4945-4946) and `DATA_PAYINFO` (5031-5035) each
        /// read a different field of.
        facts: AccountFacts,
        /// The account's `PrincipalID` (21033), the two key forms' answer.
        key: Uuid,
    }

    struct SeededReach {
        /// `None` is a region whose user-account service holds nothing at all,
        /// which the pin answers the same way it answers a failed call: null
        /// (`UserAccountServicesConnector.cs` 382-398).
        account: Option<SeededAccount>,
    }

    impl AccountNames for SeededReach {
        fn name_by_key(
            &self,
            scope: Uuid,
            _agent: Uuid,
        ) -> AccountFuture<'_, Option<(String, String)>> {
            let answer = match (scope == SCOPE, &self.account) {
                (true, Some(account)) => {
                    Some((account.facts.first.clone(), account.facts.last.clone()))
                }
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }

        fn key_by_name(
            &self,
            scope: Uuid,
            first: &str,
            last: &str,
        ) -> AccountFuture<'_, Option<Uuid>> {
            let answer = match (scope == SCOPE, &self.account) {
                (true, Some(account))
                    if account.facts.first.as_str() == first
                        && account.facts.last.as_str() == last =>
                {
                    Some(account.key)
                }
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }

        fn facts_by_key(
            &self,
            scope: Uuid,
            _agent: Uuid,
        ) -> AccountFuture<'_, Option<AccountFacts>> {
            let answer = match (scope == SCOPE, &self.account) {
                (true, Some(account)) => Some(account.facts.clone()),
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    /// A job of the shape the frame posts: the scope from `RegionInfo.ScopeID`,
    /// and the asker's part and item, which this worker does not read but the
    /// fan-out answers with (`PhloxEngine.cs` 2137-2163). The query id is the
    /// zero `llName2Key` carries and nothing reads.
    fn seeded_job(query: AccountQuery) -> AccountJob {
        AccountJob {
            query,
            scope: SCOPE,
            query_id: [0; 16],
            part: PART,
            asker: ASKER,
        }
    }

    /// `ByKey` asks `name_by_key` and answers its `Name`. That is the pin's
    /// 4916 `GetUserAccount(scopeID, agent)`, whose pair the request body joins
    /// with one space at 4927.
    #[tokio::test]
    async fn the_by_key_form_asks_the_reach_for_a_name() {
        let reach: Arc<dyn AccountNames> = Arc::new(seeded());

        let answer = lookup(&reach, &seeded_job(AccountQuery::ByKey(AGENT))).await;

        assert_eq!(
            answer,
            AccountAnswer::Name(Some(("Nora".to_owned(), "Present".to_owned()))),
            "4916's GetUserAccount did not reach the reach as a ByKey lookup"
        );
    }

    /// `ByName` asks `key_by_name` and answers its `Key`: the pin's 5189-5191
    /// fallback for `llName2Key`, which answers the account's `PrincipalID` and
    /// leaves a principal it cannot parse answering `UUID.Zero` at 5191.
    ///
    /// The key-form tests together are what make the arms of `lookup`
    /// non-interchangeable: the reach holds one account carrying both a name
    /// and a key, so a dispatch with its arms transposed answers the wrong
    /// variant and one of them reads it.
    #[tokio::test]
    async fn the_by_name_form_asks_the_reach_for_the_principal_id() {
        let reach: Arc<dyn AccountNames> = Arc::new(seeded());

        let answer = lookup(
            &reach,
            &seeded_job(AccountQuery::ByName(
                "Nora".to_owned(),
                "Present".to_owned(),
            )),
        )
        .await;

        assert_eq!(
            answer,
            AccountAnswer::Key(Some(PRINCIPAL)),
            "5189-5190's GetUserAccount did not reach the reach as a ByName lookup"
        );
    }

    /// A name the reach does not hold answers the pin's null account, carried as
    /// `Key(None)` and not dropped: the connector's catch logs and hands its
    /// caller null (`UserAccountServicesConnector.cs` 382-398), so the requests
    /// turn it into the owed silence at 4924-4925 and the zero key, and what this
    /// worker owes the frame is the `None` rather than a job it keeps.
    ///
    /// The scope asked with is the job's, which is what makes this a miss and not
    /// a call that was never made — the reach answers `Nora Present` for `SCOPE`,
    /// so the two words are the only thing that differs.
    #[tokio::test]
    async fn an_account_the_reach_does_not_hold_answers_null_rather_than_nothing() {
        let reach: Arc<dyn AccountNames> = Arc::new(seeded());

        let answer = lookup(
            &reach,
            &seeded_job(AccountQuery::ByName(
                "Ghost".to_owned(),
                "Absent".to_owned(),
            )),
        )
        .await;

        assert_eq!(
            answer,
            AccountAnswer::Key(None),
            "a name the reach does not hold did not answer the null account"
        );
    }

    /// `Facts` asks `facts_by_key` and answers its `Facts`. That is Q485's
    /// 16799-16800 `GetUserAccount(scopeID, agent)`, whose cells the four
    /// account-backed data codes each read a different field of.
    #[tokio::test]
    async fn the_facts_form_asks_the_reach_for_the_account_cells() {
        let reach: Arc<dyn AccountNames> = Arc::new(seeded());

        // `3` is DATA_BORN (`SlConst.cs` 67): the worker reads the agent and
        // not the code, so any code answers the same cells.
        let answer = lookup(&reach, &seeded_job(AccountQuery::Facts(AGENT, 3))).await;

        assert_eq!(
            answer,
            AccountAnswer::Facts(Some(seeded_facts())),
            "16799-16800's GetUserAccount did not reach the reach as a Facts lookup"
        );
    }

    /// `UserKey` asks `key_by_name` and answers its `Key`: Q485's 21032
    /// `GetUserAccount(scopeID, firstName, lastName)`, the same form the
    /// `ByName` arm asks and the frame's arm answers differently.
    #[tokio::test]
    async fn the_user_key_form_asks_the_reach_for_the_principal_id() {
        let reach: Arc<dyn AccountNames> = Arc::new(seeded());

        let answer = lookup(
            &reach,
            &seeded_job(AccountQuery::UserKey(
                "Nora".to_owned(),
                "Present".to_owned(),
            )),
        )
        .await;

        assert_eq!(
            answer,
            AccountAnswer::Key(Some(PRINCIPAL)),
            "21032's GetUserAccount did not reach the reach as a UserKey lookup"
        );
    }

    /// The reach holding one account. `Nora Present` / `PRINCIPAL`, with the
    /// cells Q485's data codes read: `created` a known date, `title` set and
    /// unset on the two seeded accounts' shapes, `flags` carrying both payment
    /// bits above the shift.
    fn seeded() -> SeededReach {
        SeededReach {
            account: Some(SeededAccount {
                facts: seeded_facts(),
                key: PRINCIPAL,
            }),
        }
    }

    /// The cells the seeded account carries.
    fn seeded_facts() -> AccountFacts {
        AccountFacts {
            first: "Nora".to_owned(),
            last: "Present".to_owned(),
            created: 1_000_000_000,
            title: Some("Resident".to_owned()),
            flags: 0b1100,
        }
    }
}
