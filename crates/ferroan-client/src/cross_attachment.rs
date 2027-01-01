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
//   Source/OpenSim.Framework/ChildAgentDataUpdate.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One worn attachment as a crossing payload carries it: the group's XML, its
//! extra field, the group-changed mark and the script state snapshot.
//!
//! `ChildAgentDataUpdate.Pack` (`Source/OpenSim.Framework/ChildAgentDataUpdate.cs`
//! 574–598 at Pin10 `7dbaf74dd6`) writes one `OSDMap` per entry of
//! `AttachmentObjects` with the keys `sog` (`so.ToXml2()`), `extra`
//! (`so.ExtraToXmlString()`), `modified` (`so.HasGroupChanged`) and `state`
//! (`AttachmentObjectStates[i++]`), and writes the array as `attach_objects`
//! right before `parent_part` while the list is non-null. `Unpack` (892–908)
//! reads the same four keys back, skips an element that is not a map, and caps
//! nothing. Both directions of a hop share this type: the source hop's
//! `HopRequest` carries it out of the departing region and the returning
//! `ReturnPose` carries it into the arriving one.

/// One decoded `attach_objects` entry. `sog` is the group as XML v2, `extra`
/// the `<ExtraFromItemID>` wrapper around it, `modified` the pin's
/// `HasGroupChanged` mark at the send, and `state` the script state snapshot.
/// Ferroan has no script state to snapshot (Phase 4, P4.22), so a sender here
/// writes `state` empty and the receiver drops a non-empty one with a log line
/// instead of the pin's `SetState`.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossAttachment {
    /// `so.ToXml2()` — the group as XML v2, `GroupPosition` holding the
    /// attach offset for a worn group (`AttachmentsModule.cs` 332's comment:
    /// "Attachment module assumes that GroupPosition holds the offsets...!").
    pub sog: String,
    /// `so.ExtraToXmlString()` — the `<ExtraFromItemID>` wrapper; the receiver
    /// reads the item id back out of it (`ChildAgentDataUpdate.cs` 902).
    pub extra: String,
    /// `so.HasGroupChanged` at the send (`ChildAgentDataUpdate.cs` 585 and
    /// 903): Ferroan's runtime dirty mark for the group's root.
    pub modified: bool,
    /// `AttachmentObjectStates[i]` at the send (`ChildAgentDataUpdate.cs` 587
    /// and 905). Empty from a Ferroan sender; the receiver drops a non-empty
    /// one, which no pin-built payload carries.
    pub state: String,
}
