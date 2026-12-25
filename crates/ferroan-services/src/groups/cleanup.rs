// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The once-a-day retention pass over the groups store (Q824).
//!
//! The pin builds its timer in the constructor a connector runs
//! (`GroupsService.cs` 150-165): a `System.Timers.Timer` of
//! `24 * 60 * 60 * 1000` milliseconds with `AutoReset` set, started at once,
//! and a handler of two statements.
//!
//! ```csharp
//! private void m_CleanupTimer_Elapsed(object sender, ElapsedEventArgs e)
//! {
//!     m_Database.DeleteOldNotices();
//!     m_Database.DeleteOldInvites();
//! }
//! ```
//!
//! Both statements had a port in each of the three stores, and until this module
//! only a test drove them — the cross-reads', which call the store directly and
//! stand in for the timer; `docs/found/Q33e.md` scoped the timer out when it
//! ported the rest of the constructor. Three things differ here from the pin,
//! and each is recorded as a decision or a bug rather than left to the reader.
//!
//! **A pass is a day away, not now.** `System.Timers.Timer` raises its first
//! `Elapsed` one interval after `Start`, so the timer the pin starts at
//! construction removes nothing for a full day and a grid that restarts more
//! often than that never runs it at the pin either. The first sleep below is
//! that interval, and not a tick of zero.
//!
//! **A pass logs.** The pin's handler has no `try` and no line of its own, so
//! a statement that fails is silent — and on PostgreSQL 16 the plugin's own
//! statement failed every time, which is TB266. Ferroan writes one line for a
//! pass that removed both sets and one line per statement that failed, at
//! `warn`, and the timer runs on afterwards: a database that was briefly
//! unreachable should not cost the grid a day of retention with it. The
//! statements report no count, so a line names what the pass ran over and not
//! how many rows it took.
//!
//! **The stop is Ferroan's.** The pin never stops its timer. `GroupsService`
//! signals this one and waits, and the wait ends at the pass in flight rather
//! than inside it, so no statement is cancelled and the pools are not closed
//! under one that is still running.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::backend::GroupsStoreBackend;

/// How often the pass runs: the pin's `24 * 60 * 60 * 1000` milliseconds
/// (`GroupsService.cs` 155), as a duration.
pub(crate) const CLEANUP_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// The retention pass: the channel that stops it and the task that runs it.
/// The task owns the store it passes over, so the service keeps no handle of
/// its own here.
pub(crate) struct Cleanup {
    stop: watch::Sender<bool>,
    /// The pass's task, held under a lock so [`Cleanup::stop`] can take it out:
    /// awaiting a `JoinHandle` needs it by value, and a second stop then finds
    /// nothing to wait for, which is what makes a second `close` harmless the
    /// way a second pool close is.
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Cleanup {
    /// Start the pass over `store` on `interval`. The first run is one
    /// `interval` after this call, as the pin's first `Elapsed` is one interval
    /// after `Start`.
    ///
    /// This spawns, so it needs a runtime; `groups/open.rs` calls it from the
    /// connector's own open, which is async.
    pub(crate) fn start(store: Arc<GroupsStoreBackend>, interval: Duration) -> Self {
        let (stop, mut stopped) = watch::channel(false);
        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(interval) => {}
                    // A signal that arrived during a pass is already in the
                    // channel and the receiver has not seen it, so this
                    // resolves at once and the loop ends without another
                    // statement.
                    _ = stopped.changed() => break,
                }
                run(&store).await;
            }
        });
        Self {
            stop,
            task: Mutex::new(Some(task)),
        }
    }

    /// Signal the pass to stop and wait for it.
    ///
    /// The wait is one statement long at most: the pass checks the channel
    /// between passes, so what finishes here is whatever `delete_old_notices`
    /// or `delete_old_invites` was already running and nothing after it. A
    /// task that has already finished answers at once, and one that panicked
    /// answers with the panic and not with a hang, which is what the caller
    /// wants at a shutdown.
    pub(crate) async fn stop(&self) {
        let _ = self.stop.send(true);
        let task = self
            .task
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(task) = task {
            let _ = task.await;
        }
    }

    /// Test-only: whether [`Cleanup::stop`] has taken the task, which is what
    /// tells a stopped pass from one still running.
    ///
    /// A pass that outlived the service is not observable through the store:
    /// `GroupsService::close` stops the pass and then closes the very pools the
    /// pass writes through, and a statement against a closed pool fails, so the
    /// rows a stopped pass would have taken stay taken-looking either way. The
    /// handle is the one piece of the pass a test can read after the close.
    #[cfg(test)]
    pub(crate) fn stopped(&self) -> bool {
        self.task
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_none()
    }
}

/// One pass: the pin's two statements in the pin's order, and each on its own.
///
/// The timer's handler runs both whatever the first answered, so a pass that
/// could not remove the notices still removes the invitations. The store's own
/// answer is the only thing logged: the pin logs nothing, and what an operator
/// needs from a pass that failed is which statement failed.
async fn run(store: &GroupsStoreBackend) {
    let mut failed = false;
    if let Err(error) = store.delete_old_notices().await {
        failed = true;
        tracing::warn!(
            "[Groups]: the daily retention pass could not remove the aged notices: {error}"
        );
    }
    if let Err(error) = store.delete_old_invites().await {
        failed = true;
        tracing::warn!(
            "[Groups]: the daily retention pass could not remove the aged invitations: {error}"
        );
    }
    if !failed {
        tracing::info!(
            "[Groups]: the daily retention pass removed the notices and invitations older than \
             14 days"
        );
    }
}
