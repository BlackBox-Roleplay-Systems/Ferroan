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
//   Addons/OpenSim.Addons.OfflineIM/
//   Source/OpenSim.Data/IOfflineIMData.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// and, for the identifier and vector text, from
//   OpenMetaverse.Types/UUID.cs, Vector3.cs and Utils.cs
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Offline instant messages: `POST /offlineim` and the `im_offline` stores.
//!
//! An instant message to an agent who is logged out is stored by the region and
//! handed back when that agent next asks for it. This crate holds the Robust
//! side: the service, the three stores, and the connector. The region module
//! that stores an undelivered message and the client that asks for the stored
//! set are later rows (`docs/plans/PHASE6-VOICE-SEARCH-IM.md` section 3).
//!
//! The stored form is the whole `GridInstantMessage` as XML under the `Message`
//! column, written by the pin's `XmlSerializer` and read by it. The region
//! connector, the remote XML-RPC connector and the viewer packet are not here.

mod http;
mod message;
mod open;
mod service;
mod store;
mod uuid_text;

#[cfg(test)]
mod tests;

pub use http::OfflineImHttp;
// `decode`, `DecodeFailure` and `position_text` are beside `StoredMessage` and
// `ParseFailure` because they are the other half of the same three: a caller
// that holds the `Message` text a store row carries reads it back with `decode`,
// writes a message with `StoredMessage::from_fields` and renders a position the
// way the reply does with `position_text`. The hypergrid groups replay needs two
// of them — it reads what an invitation stored with `decode`, compares its
// thirteen fields and renders the `Vector3.ToString()` of its zero position with
// `position_text` (Q37f1) — and never writes one, so `from_fields` is not among
// them.
pub use message::{DecodeFailure, ParseFailure, StoredMessage, decode, position_text};
pub use open::{CONNECTOR, OfflineImError, SECTION};

// The hypergrid groups service is handed an `IOfflineIMService` and not a
// handler, so it opens the service itself rather than mounting the connector
// (`HGGroupsService.cs` 48-51, Q37f1).
pub(crate) use open::open_service;
pub(crate) use service::OfflineImService;
