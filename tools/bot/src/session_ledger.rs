// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The sessions this run's logins issued, per principal, and the grid
//! harness's recovery state for the post-run settle (Q808).
//!
//! A C# region's `PresenceDetector.OnConnectionClose` sends one
//! `LogoutAgent` POST and ignores the result (`PresenceDetector.cs` 89-95
//! and `PresenceServicesConnector.cs` 124-161 at Pin10 `7dbaf74dd6`), so one
//! dropped POST leaves the user's Presence row until that user's next login
//! deletes the previous row (`PresenceService.cs` 60-77). The harness settle
//! that follows a run may clear at most one such row per user, and only for
//! a session this run's login issued: this ledger is what tells the leftover
//! row from one an earlier run or another user left. The bot records every
//! session `enter_prepared` logs in; the settle in `xtask` reads it back and
//! prints what it cleared.
//!
//! Q812 added the instant of each issue. The service answered a run's failure
//! with a row it then refused to clear (`PresenceService.cs` 185-202 reads
//! its process-wide caches, 102-121 deletes from the store and returns the
//! store's verdict), and an 8-hex session prefix cannot say whose row that
//! was. The ledger now keeps each login's time so the settle's failure can
//! name the sessions this run logged the user in with and when — at most the
//! newest `grid.recovery-candidates` (64) of them, which is the window the
//! recovery walks and the bound `docs/limits/grid.recovery-candidates.md`
//! documents; the ledger's whole length reaches that failure text only as the
//! total figure the probed count is read against, never as a list.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard},
    time::SystemTime,
};

use uuid::Uuid;

/// One Presence row the harness cleared after the C# region's logout was
/// lost, for the run's report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearedPresence {
    /// The account whose logout the C# region lost.
    pub principal: Uuid,
    /// The session the lost logout named.
    pub session_id: Uuid,
}

/// One session this run's login issued, and the instant the login reply
/// carried it (Q812). The time is what tells two sessions of one user apart
/// in the settle's failure evidence: the service answers `GetAgents` without a
/// session id (`IPresenceService.cs` 49-57 at Pin10), so the only way to say
/// which login a row came from is to name every login this run made and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionIssue {
    pub session_id: Uuid,
    pub issued_at: SystemTime,
}

/// Every session this run's logins issued, per principal, plus the recovery
/// state: at most one recovered row per principal per run, and the cleared
/// rows the report prints.
#[derive(Default)]
pub struct SessionLedger {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// The sessions per principal, in login order.
    sessions: HashMap<Uuid, Vec<SessionIssue>>,
    /// The principals whose lost logout the harness already recovered.
    recovered: HashSet<Uuid>,
    /// The cleared rows the report has not taken yet.
    cleared: Vec<ClearedPresence>,
}

impl SessionLedger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one session this run's login issued for `principal`, stamped
    /// with the instant it was recorded.
    ///
    /// The call site is fixed by `xtask/src/login_gate.rs`, which requires
    /// `enter_prepared` to record the login reply's session for the principal
    /// it logged in, so the stamp is taken here rather than passed in.
    pub fn record(&self, principal: Uuid, session_id: Uuid) {
        self.record_at(principal, session_id, SystemTime::now());
    }

    /// [`SessionLedger::record`] with an explicit instant, for a test that
    /// needs two sessions' times to differ by a known amount.
    pub fn record_at(&self, principal: Uuid, session_id: Uuid, issued_at: SystemTime) {
        self.lock()
            .sessions
            .entry(principal)
            .or_default()
            .push(SessionIssue {
                session_id,
                issued_at,
            });
    }

    /// The sessions this run logged `principal` in, in login order.
    pub fn sessions_for(&self, principal: Uuid) -> Vec<Uuid> {
        self.sessions_with_times_for(principal)
            .into_iter()
            .map(|issue| issue.session_id)
            .collect()
    }

    /// The sessions this run logged `principal` in with the instant of each,
    /// in login order (Q812).
    pub fn sessions_with_times_for(&self, principal: Uuid) -> Vec<SessionIssue> {
        self.lock()
            .sessions
            .get(&principal)
            .cloned()
            .unwrap_or_default()
    }

    /// True when the harness has not recovered a lost logout for `principal`
    /// this run.
    pub fn recovery_available(&self, principal: Uuid) -> bool {
        !self.lock().recovered.contains(&principal)
    }

    /// The number of principals recovered this run: the report's summary
    /// count.
    pub fn recovered_count(&self) -> usize {
        self.lock().recovered.len()
    }

    /// Mark `principal` recovered and record the cleared row for the report.
    pub fn mark_recovered(&self, principal: Uuid, session_id: Uuid) {
        let mut inner = self.lock();
        inner.recovered.insert(principal);
        inner.cleared.push(ClearedPresence {
            principal,
            session_id,
        });
    }

    /// Take the cleared rows recorded since the last call.
    pub fn drain_cleared(&self) -> Vec<ClearedPresence> {
        std::mem::take(&mut self.lock().cleared)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic inside the ledger must not wedge a later run's settle: the
        // guard recovers the poisoned lock the way `redact_scan` does.
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ledger_keeps_login_order_and_one_recovery_per_principal() {
        let ledger = SessionLedger::new();
        let principal = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        let first = Uuid::from_u128(11);
        let second = Uuid::from_u128(12);
        assert!(ledger.sessions_for(principal).is_empty());
        ledger.record(principal, first);
        ledger.record(other, second);
        ledger.record(principal, second);
        assert_eq!(ledger.sessions_for(principal), vec![first, second]);
        assert_eq!(ledger.sessions_for(other), vec![second]);
        assert!(ledger.recovery_available(principal));
        assert_eq!(ledger.recovered_count(), 0);
        assert!(ledger.drain_cleared().is_empty());
        ledger.mark_recovered(principal, second);
        assert!(!ledger.recovery_available(principal));
        assert!(ledger.recovery_available(other));
        assert_eq!(ledger.recovered_count(), 1);
        let cleared = ledger.drain_cleared();
        assert_eq!(
            cleared,
            vec![ClearedPresence {
                principal,
                session_id: second
            }]
        );
        assert!(ledger.drain_cleared().is_empty());
    }

    /// Q812: the settle's failure evidence names every session this run logged
    /// the user in with and the instant of each, in login order.
    #[test]
    fn the_ledger_keeps_the_instant_of_every_session_it_recorded() {
        let ledger = SessionLedger::new();
        let principal = Uuid::from_u128(1);
        let first = Uuid::from_u128(11);
        let second = Uuid::from_u128(12);
        let later = std::time::UNIX_EPOCH + std::time::Duration::from_secs(7);
        // `record` stamps the instant itself; `record_at` pins one so a test
        // tells the two sessions' times apart without sleeping.
        ledger.record(principal, first);
        ledger.record_at(principal, second, later);
        let issues = ledger.sessions_with_times_for(principal);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].session_id, first);
        assert_eq!(issues[1].session_id, second);
        assert_eq!(issues[1].issued_at, later);
        assert!(issues[0].issued_at >= std::time::UNIX_EPOCH);
        assert_ne!(issues[0].issued_at, issues[1].issued_at);
        // The id view the recovery used before Q812 keeps the same order.
        assert_eq!(ledger.sessions_for(principal), vec![first, second]);
        assert!(
            ledger
                .sessions_with_times_for(Uuid::from_u128(9))
                .is_empty()
        );
    }
}
