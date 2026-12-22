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
//   Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `OfflineIMService`: the cap, the stored XML, and the delete-on-read.
//!
//! `StoreMessage` counts the rows already held for `im.toAgentID` and refuses
//! at `MaxOfflineIMs` with the pin's reason, it refuses a text the writer would
//! throw on — a character XML 1.0 does not allow — it refuses a document the
//! writer would produce past `MESSAGE_BYTE_CAP` before it writes one, and it
//! refuses one that would take the principal's stored bytes past `MAX_GET_BYTES`,
//! the bound the read puts on that set.
//! `GetMessages` reads every row for the principal — within the three bounds
//! `store.rs` puts on that read — decodes each stored XML, and only then deletes
//! them, so a row the serializer cannot read leaves the whole set in place and
//! the caller sees the handler's failure result. `DeleteMessages` removes the
//! messages to and from one user or group.

use uuid::Uuid;

use super::message::{
    DecodeFailure, EncodeFailure, MESSAGE_BYTE_CAP, StoredMessage, decode, encode,
};
use super::store::{Column, MAX_GET_BYTES, OfflineImStore, OfflineRow, StoreError};

/// The pin's refusal text, word for word.
pub(crate) const AT_CAP: &str = "Number of offline IMs has maxed out";

#[derive(Debug, thiserror::Error)]
pub(crate) enum ServiceError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Decode(#[from] DecodeFailure),
    #[error(transparent)]
    Encode(#[from] EncodeFailure),
}

pub(crate) struct OfflineImService {
    store: OfflineImStore,
    max: i64,
    /// Held across the cap check, the two bounds and the write in
    /// [`OfflineImService::store_message`], which read the database and then
    /// write to it. One lock for every principal and not a map of them, because
    /// a map is a cache whose size comes from outside.
    write: tokio::sync::Mutex<()>,
}

impl OfflineImService {
    pub(crate) fn new(store: OfflineImStore, max: i64) -> Self {
        Self {
            store,
            max,
            write: tokio::sync::Mutex::new(()),
        }
    }

    /// Test-only: the store behind the service, for a row the service has no
    /// method to write and for a row snapshot, and the cap the pin read.
    #[cfg(test)]
    pub(crate) fn store(&self) -> &OfflineImStore {
        &self.store
    }

    #[cfg(test)]
    pub(crate) const fn max(&self) -> i64 {
        self.max
    }

    pub(crate) fn pool_occupancy(&self) -> (u32, u32) {
        self.store.pool_occupancy()
    }

    pub(crate) fn closer(&self) -> ferroan_db::PoolCloser {
        self.store.closer()
    }

    /// `OfflineIMService.GetMessages`: read the set, then delete it.
    pub(crate) async fn get_messages(
        &self,
        principal: Uuid,
    ) -> Result<Vec<StoredMessage>, ServiceError> {
        let rows = self.store.get(principal).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let mut messages = Vec::with_capacity(rows.len());
        for row in &rows {
            messages.push(decode(&row.message)?);
        }
        self.store.delete(Column::Principal, principal).await?;
        Ok(messages)
    }

    /// `OfflineIMService.StoreMessage`, with the reason the C# `out` parameter
    /// carries.
    pub(crate) async fn store_message(
        &self,
        im: &StoredMessage,
    ) -> Result<(bool, String), ServiceError> {
        // The cap and the aggregate bound below are each read from the database
        // and compared before the row is written, so two stores to one principal
        // running at the same time each read the same held total and each pass,
        // and the pair takes the principal past a bound this service then refuses
        // on every read — the state the guard, the README and the
        // `offlineim.get-bytes` row all say cannot happen, and the one thing the
        // guard exists to prevent. This lock is what makes that impossible inside
        // one process: it is held across the count, the encode, both bounds and
        // the write, so the second store waits for the first to land and then
        // reads the total that landed.
        //
        // One lock for every principal and not a per-principal map, because a map
        // is a cache whose size comes from outside and section 6 of AGENTS.md
        // bounds those. A store is rare — a viewer writes one when it disconnects
        // — and each already makes three round trips, so serialising them costs
        // nothing beside the wait.
        //
        // What this does not close: two Robust processes sharing one database each
        // hold their own lock, so the window is open across processes. Closing
        // that needs the count and the write in one transaction taking a row lock
        // on the principal, which would restructure the PostgreSQL
        // update-then-insert whose row order `fixtures/offlineim/service-postgres.json`
        // records. The README and the `offlineim.get-bytes` row say what this
        // holds rather than claiming more.
        let _write = self.write.lock().await;
        let count = self.store.count(im.to_agent_id).await?;
        if count >= self.max {
            return Ok((false, AT_CAP.to_string()));
        }
        // The pin serializes here and lets the writer's throw reach the
        // handler's catch, which answers the failure result and stores nothing.
        // A text carrying a character XML 1.0 does not allow is refused the same
        // way, before any row is written: a stored document the pin's own reader
        // cannot deserialize would hold this principal's whole set until the
        // two-week expiry removed it.
        let stored_text = encode(im)?;
        // The pin serialises after the cap check and writes whatever the
        // serializer produces, with no bound on its length. Ferroan's read
        // refuses a stored text past `MESSAGE_BYTE_CAP`, and `GetMessages`
        // decodes every row before it deletes any, so a row this service
        // accepted and a later read then refused would hold that principal's
        // whole set until the two-week expiry removed it. The writer's own
        // length is therefore checked before the write, and the refusal is the
        // handler's failure result, as every other bound in this handler is.
        if stored_text.len() > MESSAGE_BYTE_CAP {
            ferroan_diag::refuse(
                ferroan_diag::OFFLINEIM_MESSAGE_BYTES,
                ferroan_diag::Kind::Hard,
                MESSAGE_BYTE_CAP as u64,
                stored_text.len() as u64,
                "offlineim",
            );
            return Err(ServiceError::Store(StoreError::Message {
                cap: MESSAGE_BYTE_CAP,
                got: stored_text.len(),
            }));
        }
        // The aggregate bound sits on the read and the write that can fill a
        // principal is here, so the two have to refuse on the same number: 25
        // rows at the widest admitted body are 100 MiB, past the 64 MiB one read
        // returns, and a row this service wrote and a later read then refused
        // would hold that principal's whole set until the two-week expiry
        // removed it. The pin reads every row and has neither bound, so this is
        // Ferroan's, and the refusal is the same `offlineim.get-bytes` the read
        // reports.
        let held = self.store.stored_bytes(im.to_agent_id).await?;
        let total = held.saturating_add(stored_text.len() as i64);
        if total > MAX_GET_BYTES as i64 {
            ferroan_diag::refuse(
                ferroan_diag::OFFLINEIM_GET_BYTES,
                ferroan_diag::Kind::Hard,
                MAX_GET_BYTES as u64,
                total as u64,
                "offlineim",
            );
            return Err(ServiceError::Store(StoreError::Bytes {
                cap: MAX_GET_BYTES,
                got: total as usize,
            }));
        }
        let stored = self
            .store
            .store(&OfflineRow {
                principal_id: im.to_agent_id,
                from_id: im.from_agent_id,
                message: stored_text,
            })
            .await?;
        Ok((stored, String::new()))
    }

    /// `OfflineIMService.DeleteMessages`: the messages to and from one user or
    /// group. The pin ignores both delete results.
    pub(crate) async fn delete_messages(&self, user: Uuid) -> Result<(), ServiceError> {
        self.store.delete(Column::Principal, user).await?;
        self.store.delete(Column::From, user).await?;
        Ok(())
    }

    /// `IOfflineIMData.DeleteOld`, which the constructor runs once per process.
    pub(crate) async fn delete_old(&self) -> Result<u64, ServiceError> {
        Ok(self.store.delete_old().await?)
    }
}
