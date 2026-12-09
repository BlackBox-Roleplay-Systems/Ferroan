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
// SPDX-License-Identifier: GPL-3.0-or-later

//! `OfflineIMService`: the cap, the stored XML, and the delete-on-read.
//!
//! `StoreMessage` counts the rows already held for `im.toAgentID`, refuses at
//! `MaxOfflineIMs` with the pin's reason, and then serialises; a message holding
//! a character XML 1.0 does not allow throws in the pin's writer and so never
//! reaches the store. `GetMessages` reads every row for the principal, decodes
//! each stored XML, and only then deletes them, so a row the serializer cannot
//! read leaves the whole set in place and the caller sees the handler's failure
//! result. `DeleteMessages` removes the messages to and from one user or group.

use uuid::Uuid;

use super::message::{DecodeFailure, EncodeFailure, StoredMessage, decode, encode};
use super::store::{Column, OfflineImStore, OfflineRow, StoreError};

/// The pin's refusal text, word for word.
pub const AT_CAP: &str = "Number of offline IMs has maxed out";

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Decode(#[from] DecodeFailure),
    /// The writer refused a character XML 1.0 does not allow. The pin throws
    /// here and the connector answers its failure result.
    #[error(transparent)]
    Encode(#[from] EncodeFailure),
}

pub struct OfflineImService {
    store: OfflineImStore,
    max: i64,
}

impl OfflineImService {
    pub(crate) fn new(store: OfflineImStore, max: i64) -> Self {
        Self { store, max }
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
        let count = self.store.count(im.to_agent_id).await?;
        if count >= self.max {
            return Ok((false, AT_CAP.to_string()));
        }
        // The pin serialises after the cap check, so a message the writer
        // refuses is never counted against the recipient.
        let text = encode(im)?;
        let stored = self
            .store
            .store(&OfflineRow {
                principal_id: im.to_agent_id,
                from_id: im.from_agent_id,
                message: text,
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
