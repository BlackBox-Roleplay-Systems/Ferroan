// Copyright (c) 2026 Ferroan contributors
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
