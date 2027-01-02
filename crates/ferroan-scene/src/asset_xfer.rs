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
//   Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AssetXferUploader.cs
//     40-54   the ten `defaultIDs`
//     64-69   `UploadState`
//     138-179 `HandleXferPacket`
//     194-235 `StartUpload`
//     237-246 `RequestStartXfer`
//     248-289 `SendCompleteMessage`
//     341-389 `RequestUpdateInventoryItem`
//     417-445 `CompleteItemUpdate`
//     525-544 `IsLibraryTexture` and its injected-rule sibling
//     546-637 `ValidateAssets`
//     655-658 `SetOldData`
//     660-696 `ExtractTexturesFromOldData`
//   Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AgentAssetsTransactions.cs
//     68-90   `RequestXferUploader`
//     92-134  `HandleXfer`
//     136-152 `RemoveXferUploader`
//     189-206 `RequestUpdateInventoryItem`
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     6037-6046 `SendAssetUploadCompleteMessage`
//     6047-6057 `SendXferRequest`
//     6059-6066 `SendConfirmXfer`
//     10334-10346 `HandleAssetUploadRequest`, whose `UUID.Combine` is ported as
//                 [`combined_asset_id`]
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//
// The BSD-3-Clause conditions and disclaimer above are the source file's own,
// reproduced unchanged from `AssetXferUploader.cs` 2-25 as `docs/PORTING.md`
// requires of a ported file; the ported part of this file stays under that
// licence and only Ferroan's changes are MIT.
//
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MIT

//! The pin's UDP asset upload, as a pure state machine.
//!
//! [`AssetXferUploader`] is the pin's class of the same name (37-697): one
//! object per in-flight asset transfer, holding the bytes the viewer has sent
//! so far and the inventory item the transfer is for. [`Uploaders`] is the pin's
//! `AgentAssetTransactions` (42-207) — the per-agent collection the pin keys by
//! transaction id — and [`AgentUploads`] is the pin's `AssetAssetTransactionsModule`
//! collection (`AssetTransactionModule.cs` 108-139), keyed by agent.
//!
//! As in [`crate::xfer_upload`], this module holds no clock, sends nothing and
//! routes nothing: it answers with the messages the caller sends and the work
//! the caller posts. Two differences from the terrain machine are the pin's own
//! and not Ferroan's, and both are load-bearing:
//!
//! * **No packet ordering.** `HandleXferPacket` (138-179) appends whatever it
//!   is given when `m_asset.Data.Length > 1` and replaces the buffer with
//!   `data[4..]` when it is not, with no counter of the packet numbers and no
//!   wait-for-ahead. The terrain machine's `next_packet` and its
//!   `Refusal::NotSentCorrectly` have no counterpart here.
//! * **The confirm always goes out.** Line 169 sits outside the length branches
//!   and outside the last-packet test, so every datagram whose id matches is
//!   confirmed even when its bytes are discarded.
//!
//! What Ferroan adds is the bounds the pin does not have: a ceiling on the
//! bytes one upload assembles ([`MAX_UPLOAD_BYTES`], `asset-xfer.upload-bytes`),
//! a ceiling on the uploads one circuit may hold open
//! ([`MAX_OPEN_UPLOADS`], `asset-xfer.open`), an idle lifetime
//! ([`IDLE_MS`], `asset-xfer.idle-ms`), a ceiling on how many textures one old
//! asset's text contributes to the wearable's permission check
//! ([`MAX_OLD_TEXTURES`], `asset-xfer.old-textures`) and a ceiling on how many
//! bytes of it are read at all ([`MAX_OLD_TEXT_BYTES`],
//! `asset-xfer.old-text-bytes`). Each reports through [`ferroan_diag`] rather
//! than growing a buffer or a map without end.
//!
//! The byte ceiling is the one with a consequence beyond memory, because the
//! buffer it bounds is assembled from datagrams and a refused datagram's bytes
//! are gone. A transaction any of whose datagrams crossed it — or whose request
//! carried an over-limit `AssetData` inline — is **poisoned**: ineligible for
//! completion and for storage, since a smaller final chunk would otherwise
//! complete it and hand back an asset short by whatever was refused, under an id
//! the viewer had already been confirmed for. Four places answer the poison:
//! [`AssetXferUploader::refused`], [`PacketReply::Refused`] for every datagram
//! after the crossing one, [`Held::Poisoned`] for
//! [`AssetXferUploader::request_update_item`], and `None` from
//! [`AssetXferUploader::send_complete_message`]. The pin has no counterpart to
//! any of them, because it grows the buffer without end and so cannot leave
//! bytes out.

use std::collections::HashMap;

use ferroan_diag::{self, Kind};
use uuid::Uuid;

use crate::xfer_upload::{LAST_PACKET, XferIdSource};

/// The route the five bounds report on, as [`crate::xfer_upload`]'s two do at
/// its own `ROUTE`: the frame thread, which is where an upload lives and where
/// the byte and open ceilings are reached.
const ROUTE: &str = "scene";

/// The largest number of bytes one asset upload may assemble
/// (`asset-xfer.upload-bytes`, Q931).
///
/// The pin has no ceiling at all: `HandleXferPacket` 151-157 grows
/// `m_asset.Data` by a `new byte[assetLength + dataLength]` on every datagram
/// whose id matches, and the only thing that stops it is the circuit's own
/// datagram cap, which bounds one packet and not the upload. A viewer that kept
/// sending would grow the region's memory without end.
///
/// The figure is not invented: it is the ceiling the region already puts on an
/// uploaded asset on the parity route, `viewer_bakes.rs` 58
/// (`bakes.upload-bytes`), which is 6,000,000 bytes and which the HTTP
/// `NewFileAgentInventory` uploader has to live under anyway. An edited shirt,
/// skin or body shape is a wearable's texture set — the brief's own example —
/// and is orders of magnitude below it, so no legitimate edit is refused by the
/// UDP route that the HTTP route would have accepted.
///
/// It is reached from two places, and bounding only one would leave the other
/// open: a datagram that would carry the assembled buffer past it
/// (`HandleXferPacket` 151-157), and a request whose own `AssetData` is past it
/// (`StartUpload` 216), which 227-234 completes inside the request itself and so
/// never reaches a datagram. Either refusal poisons the transaction.
pub const MAX_UPLOAD_BYTES: usize = 6_000_000;

/// The largest number of uploads one circuit may hold open at once
/// (`asset-xfer.open`, Q931).
///
/// The pin keys `XferUploaders` by transaction id (`AgentAssetsTransactions.cs`
/// 49) and removes an uploader only when its transfer completes
/// (`RemoveXferUploader` 136-152) or the agent leaves the region
/// (`AssetTransactionModule.cs` 131-139, called from `Scene.cs` 4096). A viewer
/// that sent `AssetUploadRequest` with distinct transaction ids and never sent
/// the packets would leave one uploader per id, each holding its own buffer.
/// Ferroan bounds the map per agent; the bound is well above any number of
/// wearables an editor saves in one sitting, and past it the new upload is
/// refused and reported rather than accepted.
pub const MAX_OPEN_UPLOADS: usize = 32;

/// How long an upload with no traffic is kept, in milliseconds
/// (`asset-xfer.idle-ms`, Q931).
///
/// The figure is the pin's *terrain* route's and not its asset route's:
/// `EstateManagementModule.TerrainUploadIdle` (`EstateManagementModule.cs`
/// 1793) is `TimeSpan.FromMinutes(2)`, a static readonly and not a region
/// setting, applied at 1830-1837 in `HandleUploadTerrain` against
/// `LastActivity`. Nothing on the asset route ages an upload at all — the
/// module's three files read a clock exactly once, at `AssetXferUploader.cs`
/// 282, inside `if (m_dumpAssetToFile)` and only to name a debug dump — and the
/// pin frees an uploader only by `RemoveXferUploader` (136-152) or
/// `RemoveAgentAssetTransactions` (131-139), so a viewer that vanished
/// mid-transfer holds its bytes until it reconnects. Ferroan reuses the terrain
/// figure so the two routes age the same way; `scene_terrain_upload.rs`'s
/// `TERRAIN_UPLOAD_IDLE_MS` is Ferroan's name for it and not the pin's.
pub const IDLE_MS: i64 = 2 * 60 * 1000;

/// The largest number of `(index, texture)` pairs one old asset's text
/// contributes (`asset-xfer.old-textures`, Q931).
///
/// The pin counts nothing. `ExtractTexturesFromOldData` (660-696) writes one
/// `result[id] = tx` entry per well-formed line of `m_oldData` (103) into a
/// `Dictionary<int, UUID>`, and `m_oldData` is whatever the asset service
/// answered for the item's current asset (`AgentAssetsTransactions.cs`
/// 200-202), so how many pairs there are is the stored asset's size and not the
/// upload's. The shortest line that yields a pair is 35 bytes — `0 `, a
/// 32-character compact uuid and the newline — so a 6 MB text, the figure
/// [`MAX_UPLOAD_BYTES`] puts on an upload and [`MAX_OLD_TEXT_BYTES`] now puts on
/// an old asset's text, yields 171,428 of them, and the pin's collection is that
/// large with no ceiling on it.
///
/// **This bound is on retention and not on time.** The pin consults that
/// dictionary for every texture line of the *new* asset at 596, but with
/// `ContainsKey` and `[id]`, which are O(1) on a `Dictionary<int, UUID>`, so its
/// own wearable branch is linear in the two texts and its only defect here is
/// the unbounded collection. The quadratic was Ferroan's: the port held the
/// pairs as a slice and [`validate_assets`] scanned it per line, and the
/// `HashMap` there removes that. What this bound buys is the size of the
/// collection. [`extract_textures_from_old_data`] parses the old text to the end
/// of what [`MAX_OLD_TEXT_BYTES`] lets it see, as the pin does, retains the first
/// this many pairs and reports the total it found.
///
/// 256 is fifteen times `AvatarWearable.MAX_WEARABLES`, the pin's own ceiling on
/// the textures one wearable names (`Source/OpenSim.Framework/AvatarWearable.cs`
/// 75, `MAX_WEARABLES_PV7` 16 at 72, `LEGACY_VERSION_MAX_WEARABLES` 15 at 68),
/// so no edit an editor saves reaches it. The margin is set where a false
/// refusal is dearer than a larger bound: the pairs are consulted only at the
/// index they were read at (596), so a pair past the cap has its texture asked
/// of the inventory service instead of allowed, and one the agent does not hold
/// is `return 0` at 620 — a refusal that costs the resident their save.
///
/// A text past the cap is an **unestablished** mapping and not merely a short
/// one, and that is a second consequence of the same event which the paragraph
/// above does not reach. There the margin is argued pair by pair: a pair past the
/// cap has its texture asked instead of allowed. With the flag the ask is not
/// confined to the pairs past the cap — 685's `result[id] = tx` keeps the last
/// assignment at an index while the retention keeps the first this many pairs, so
/// an index the text assigned again among the pairs it dropped is keyed here at a
/// texture it has since replaced, and 596 comparing against that pair exempts a
/// texture the old asset no longer holds at that index. [`OldTextures`]'s
/// `established` closes the grant by closing the whole exemption, every texture
/// the wearable names being asked at 602; the readout figure and the flag are the
/// same event seen twice.
pub const MAX_OLD_TEXTURES: usize = 256;

/// The largest number of bytes of an old asset's text that
/// [`extract_textures_from_old_data`] reads (`asset-xfer.old-text-bytes`, Q931).
///
/// [`MAX_OLD_TEXTURES`] bounds what such a text **contributes** and this bounds
/// what it **costs to read**, which are two figures and the pin bounds neither.
/// `ExtractTexturesFromOldData` (660-696) decodes all of `m_oldData` (103),
/// splits it on newlines and walks every line, so its cost is the stored asset's
/// length; `m_oldData` is whatever the asset service answered for the item's
/// current asset (`AgentAssetsTransactions.cs` 200-202), and nothing on this
/// route caps that length — `asset.remote-body` (16 MiB) bounds a hypergrid hop
/// and `http.asset-body` (50,000,000) a bake read, and neither is on it.
///
/// The figure is [`MAX_UPLOAD_BYTES`]'s and not a new one, because it answers the
/// same question: the largest asset this route handles. An old asset bigger than
/// the largest asset the route will upload is not one this route replaces, and
/// [`MAX_OLD_TEXTURES`]'s own arithmetic — 171,428 pairs from a 6 MB text — is
/// what a text at this ceiling yields, so the retention cap's margin is measured
/// against the worst case the parse can now see and not against an unbounded one.
///
/// The parse stops at the ceiling and reports under this id with the text's true
/// length, so [`MAX_OLD_TEXTURES`]'s observed value for a longer text is the pairs
/// in its first this many bytes and not the whole text's.
///
/// The cut is the same event on the bytes rather than on the pairs, and it costs
/// in two ways: a line the ceiling ends inside reads as a complete field it is
/// not, and an index a later line assigns again is keyed here at the texture the
/// later line replaced, 685's last write being one the parse never reached.
/// [`OldTextures`]'s `established` is false for either and [`validate_assets`]
/// then exempts nothing at 596 — a mapping the ceiling cut short is not a mapping
/// the ceiling did not cut.
///
/// `region.landmark-asset-text-bytes` is the same shape on the landmark route:
/// the pin bounds nothing there either and Ferroan caps the work and not the
/// memory.
pub const MAX_OLD_TEXT_BYTES: usize = MAX_UPLOAD_BYTES;

/// The ten ids `defaultIDs` (40-54) holds: the viewer's own default texture and
/// the five OpenSim library textures a wearable may name without the uploader
/// asking the inventory service whether the agent holds them. The first five are
/// commented as such at the pin and the comments are kept with the ids.
pub const DEFAULT_IDS: [Uuid; 10] = [
    // Viewer's notion of the default texture: others == default blank
    uuid::uuid!("5748decc-f629-461c-9a36-a35a221fe21f"),
    // hair
    uuid::uuid!("7ca39b4c-bd19-4699-aff7-f93fd03d3e7b"),
    // eyes
    uuid::uuid!("6522e74d-1660-4e7f-b601-6f48c1659a77"),
    // skin
    uuid::uuid!("c228d1cf-4b5d-4ba8-84f4-899a0796aa97"),
    // transparency for alpha
    uuid::uuid!("8dcd4a48-2d37-4909-9f78-f7a9eb4ef903"),
    // opensim assets textures possibly obsolete now
    uuid::uuid!("00000000-0000-1111-9999-000000000010"),
    uuid::uuid!("00000000-0000-1111-9999-000000000011"),
    uuid::uuid!("00000000-0000-1111-9999-000000000012"),
    // other transparency defined in assets
    uuid::uuid!("3a367d1c-bef1-6d43-7595-e88c1e3aadb3"),
    uuid::uuid!("1578a2b1-5179-4b53-b618-fe00ca5a5594"),
];

/// `LLClientView.cs` 10340: `UUID.Combine(request.AssetBlock.TransactionID,
/// c.SecureSessionId)` — the id the uploaded asset is stored under, the id
/// `SendAssetUploadCompleteMessage` reports back (6044) and the id
/// `CompleteItemUpdate` 434-438 puts in the item's `AssetID`.
///
/// `UUID.Combine` is OpenMetaverse's, not the pin's, and its byte order is not
/// the one a reading of the C# suggests. Measured against the pinned assembly at
/// Pin10 over four pairs, one of which is non-degenerate in every byte position:
/// the result is the MD5 of the two ids' **RFC 4122** bytes — the bytes their
/// printed form already reads as, and *not* `Guid.ToByteArray()`, which reverses
/// the first three groups — and the result's printed form is that digest read
/// big-endian. For `01020304-0506-0708-090a-0b0c0d0e0f10` and
/// `10111213-1415-1617-1819-1a1b1c1d1e1f` the pin answers
/// `8d43b2fb-ff58-7a8a-872b-86c52c812625`, which is
/// `md5(0102…0f10 ‖ 1011…1e1f)` and nothing else of the five rules tried: the
/// digest read in `ToByteArray` order, that reading crossed with the two input
/// orders, and the two printed forms read as ASCII. A pair whose bytes are
/// palindromes inside each group cannot tell the input orders apart — zero
/// against zero matched two of the five — which is why the non-degenerate pair is
/// the one that settles it.
///
/// `Uuid::as_bytes` is the RFC 4122 order and `Uuid::from_bytes` reads it back,
/// so the digest goes in unchanged.
pub fn combined_asset_id(transaction: Uuid, session: Uuid) -> Uuid {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(transaction.as_bytes());
    hasher.update(session.as_bytes());
    let digest = hasher.finalize();
    // `Md5::digest` answers exactly 16 bytes for every input, so the conversion
    // cannot fail; the fallback keeps this free of an `unwrap` on a value no
    // outside input reaches (AGENTS.md §6), the same shape as `bot.rs`'s
    // `outfit_key`.
    let bytes: [u8; 16] = digest.as_slice().try_into().unwrap_or_default();
    Uuid::from_bytes(bytes)
}

/// `UploadState` (64-69): `New -> Uploading -> Complete`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadState {
    /// 77: the state an uploader is created in (`RequestXferUploader` 76).
    New,
    /// 213: `StartUpload` has run.
    Uploading,
    /// 254: `SendCompleteMessage` has run.
    Complete,
}

/// The item a held update carries, as `RequestUpdateInventoryItem` 341-389
/// reads and writes it. The pin holds an `InventoryItemBase`; Ferroan's frame
/// holds only the fields the transaction touches and the worker holds the rest,
/// so the held update is these five and nothing more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    /// `item.ID` — the item the reply names (`CompleteItemUpdate` 439).
    pub id: Uuid,
    /// `item.Name`, which the refusal alert interpolates (426).
    pub name: String,
    /// `item.Description`, which becomes the asset's (347).
    pub description: String,
    /// `(sbyte)item.AssetType` (348), the asset's type once held.
    pub asset_type: i8,
    /// `item.AssetID`, which 368-374 compares against zero and 436 replaces.
    pub asset_id: Uuid,
}

/// What one completed upload leaves behind: the asset the worker stores and the
/// item the worker repoints. `SendCompleteMessage` 248-289's payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedAsset {
    /// `m_asset.FullID` (218), the id the viewer was given at 10340.
    pub full_id: Uuid,
    /// `m_asset.Type` (219).
    pub type_: i8,
    /// `m_asset.CreatorID` (220), `remoteClient.AgentId.ToString()`.
    pub creator: Uuid,
    /// `m_asset.Data`, assembled by `HandleXferPacket` 148-166.
    pub data: Vec<u8>,
    /// `m_asset.Local` (222), the request's `StoreLocal`.
    pub local: bool,
    /// `m_asset.Temporary` (223), the request's `Tempfile`.
    pub temporary: bool,
    /// `m_asset.Name`, set from the item at 317 or 346.
    pub name: String,
    /// `m_asset.Description`, set from the item at 318 or 347.
    pub description: String,
}

/// Why [`AssetXferUploader::start_upload`] or [`Uploaders::request_xfer_uploader`] refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// 204-211: the uploader is not in `UploadState.New`, so a second
    /// `AssetUploadRequest` for the same transaction is refused and logged.
    AlreadyStarted,
    /// The bytes would pass [`MAX_UPLOAD_BYTES`]: the assembled buffer would,
    /// from a datagram (`HandleXferPacket` 151-157), or the request's own
    /// `AssetData` would, from `StartUpload` 221 and never reaching a datagram.
    /// Ferroan's own; the pin grows the buffer without end.
    TooLarge {
        /// The ceiling.
        max: usize,
    },
    /// [`Uploaders::request_xfer_uploader`] past [`MAX_OPEN_UPLOADS`]. Ferroan's own.
    TooManyOpen {
        /// The ceiling.
        max: usize,
    },
}

/// What [`AssetXferUploader::handle_xfer_packet`] answers with.
///
/// Not `Eq`: the confirm inside it is a generated packet type, which the
/// protocol crate derives `PartialEq` on and not `Eq`.
#[derive(Debug, Clone, PartialEq)]
pub enum PacketReply {
    /// 144: the id is not this uploader's, so nothing at all happens — no
    /// confirm and no bytes.
    Foreign,
    /// 169-175: the confirm goes out with the number the viewer sent, high bit
    /// intact, and `taken` carries the whole asset when that number also carried
    /// the last-packet bit and the upload was not over the ceiling.
    Confirm {
        /// The `ConfirmXferPacket` to send.
        confirm: ferroan_protocol::msgs::ConfirmXferPacket,
        /// `SendCompleteMessage`'s payload, when the transfer is over. Taking
        /// it has already moved the uploader to [`UploadState::Complete`], as
        /// 254 does before the choice at 256-272; the caller owes the choice
        /// itself, the `Store` at 271 and the send at 273.
        taken: Option<UploadedAsset>,
    },
    /// 169 with the ceiling reached, or with a datagram arriving on a
    /// transaction the ceiling was already reached on: the confirm still goes
    /// out, because the pin's confirm has no refusal path and a viewer that is
    /// not confirmed waits forever, but the bytes are not stored and the
    /// transfer is not taken. The upload stays open on both, retired only by
    /// `asset-xfer.idle-ms` or the agent's departure.
    ///
    /// `asset-xfer.upload-bytes` is reported here on the datagram that crossed
    /// the ceiling and not on the later ones, which are refused because the
    /// transaction is poisoned and not because anything they carried was
    /// measured against the limit.
    Refused {
        /// The `ConfirmXferPacket` to send.
        confirm: ferroan_protocol::msgs::ConfirmXferPacket,
        /// Why.
        refusal: Refusal,
    },
}

/// `GetAssetPermissions`'s failure face: the call threw instead of answering.
///
/// The pin's `int GetAssetPermissions` throws rather than answering when the
/// connector's post fails, and `ValidateAssets`' per-line `catch` at 630-633
/// swallows the throw, skips the `textures--` at 627 and carries on with the
/// count where it was — so a wearable whose lookup **fails** is accepted. What
/// the connector answers without throwing is always an `int`, 0 included: 675-676
/// a null reply, 680 a result that is not a string and 682 a refused
/// `int.TryParse` all answer 0, and `IInventoryService.cs` 212-214 promises
/// "the permissions or 0 if no such asset is found".
///
/// This type used to be an `Option<u32>` whose `None` became 0 at 397, which
/// collapsed the two faces and refused a wearable the pin accepts.
/// [Q931](../../../docs/found/Q931.md) records both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionsUnavailable;

/// `IsLibraryTexture`'s injected rule (537-544), with the two lookups of the
/// private sibling (525-530) supplied by the caller. `permissions_of` answers
/// the pin's `int` from `GetAssetPermissions` as an `Ok`, and reports a throw as
/// an `Err`; a texture the principal simply does not hold is `Ok(0)`, which the
/// pin's cast turns into 0 and so into a refusal.
pub type PermissionsOf<'a> = &'a dyn Fn(Uuid, Uuid) -> Result<u32, PermissionsUnavailable>;

/// `IsLibraryTexture` (537-544): whether a texture is one the grid's library
/// holds with the full rights the resident would have needed.
///
/// The rule is the pin's, byte for byte: a zero library owner answers false
/// without asking, and otherwise the library owner's own permissions for the
/// texture must carry every bit `required`. Anything else — another resident's
/// texture, a texture nobody holds — is unchanged and stays a refusal.
///
/// `None` is the third face the pin's own rule cannot return and its caller can
/// see: 542's lookup threw, and the throw leaves `IsLibraryTexture` for the
/// per-line `catch` at 630-633 to swallow, so the line is skipped whole rather
/// than refused.
pub fn is_library_texture(
    texture: Uuid,
    library_owner: Uuid,
    required: u32,
    permissions_of: PermissionsOf<'_>,
) -> Option<bool> {
    if library_owner.is_nil() {
        return Some(false);
    }
    let Ok(perms) = permissions_of(library_owner, texture) else {
        return None;
    };
    Some((perms & required) == required)
}

/// `ValidateAssets` (546-637), the wearable branch only.
///
/// The pin starts at `0x7fffffff` (548) and narrows it with the permissions each
/// referenced texture carries, returning 0 when any of them fails the full mask
/// at 572. The `AnimationSet` branch (552-567) is not ported. It needs the pin's
/// `AnimationSet.Validate` (`Source/OpenSim.Framework/AnimationSet.cs` 167, the
/// one live overload — the `bool` predecessor at 144-165 sits inside the pin's
/// own comment block, and its delegate at 32 is commented out beside the `uint`
/// one at 33, so it could not bind at all) over the asset's own binary
/// layout, and Ferroan's
/// `AnimationSet` (`crates/ferroan-scene/src/animation.rs` 840-870) is a
/// different and smaller port of it — accessors over `Anim` fields, with neither
/// `Validate` nor `enforceItemPermitions` (59) — so an `AnimationSet` upload
/// takes the no-branch path here and validates nothing, which is what the pin
/// does for every type that is neither `AnimationSet`, `Clothing` nor `Bodypart`.
/// [Q931](../../../docs/found/Q931.md) records that.
///
/// The parse is the pin's and its looseness is kept: lines are split on `\n`
/// only (574), a line starting `textures ` sets the count from everything after
/// its ninth byte (585-586), and any other line while the count is positive is
/// split on whitespace and read as an index and a uuid (590-593). A line that
/// does not parse is skipped, not fatal — the pin's `catch` at 630-633 — and so
/// is a uuid field OpenMetaverse's own constructor refuses.
///
/// 592's read is `new UUID(parts[1])` — the **constructor**, and not
/// `UUID.TryParse`, which is what [`crate::objects::omv_uuid_parsed`] ports and
/// what the script-key and teleport routes this crate's other uuid fields go
/// through. The two do not accept the same text. Measured against the pinned
/// assembly at Pin10 over twenty-one spellings, recorded in
/// `fixtures/xfer-upload/asset-upload.json`'s `uuid_spellings` block and read by
/// `tests/asset_upload_fixture.rs` rather than transcribed: the constructor trims
/// ASCII spaces and then takes the first 36 characters when they are dashed and
/// the first 32 when they are compact hex, **over-length fields included**, while
/// `TryParse` refuses every over-length field. Ferroan reads the field through
/// `omv_uuid_parsed`, which trims spaces and accepts only a field of exactly 32
/// or 36 characters, so the two agree on the dashed, compact, uppercase,
/// space-padded, braced, `urn:uuid:`, non-hex, empty and zero spellings and
/// disagree on the two over-length ones the constructor truncates: Ferroan skips
/// the line as 630-633 would and the pin reads its first 36 or 32 characters.
/// The divergence is recorded in [Q931](../../../docs/found/Q931.md) and not
/// closed, because the helper is shared: `ferroan-scene`, `ferroan-region` and
/// `ferroan-services` read wire and database uuid text through it, and a parse
/// that truncates would widen what every one of those readers accepts. The
/// divergence is narrow too: this field arrives from `line.split_whitespace()`,
/// which cannot carry the padding the two differ on in any case — only an
/// over-length field reaches it, and a viewer does not send one.
///
/// That last sentence is itself a divergence, and the second one from the same
/// line. The pin's `line.Split()` at 590 takes no arguments, and .NET's
/// parameterless `Split()` **preserves empty fields**: a leading space shifts
/// every field one place along, so 592's `new UUID(parts[1])` reads the index
/// text and throws, and a run of separators between the two figures puts `""` in
/// `parts[1]` itself, where `new UUID("")` throws — the empty spelling is one of
/// the twenty-one the fixture measures, and both faces refuse it. Either way
/// 630-633's per-line `catch` swallows the throw and skips the whole line
/// without decrementing `textures`. `split_whitespace` drops the empty fields
/// instead and reads the two real ones, so the port is the more permissive of
/// the two: a padded line costs it a permission lookup, a `textures--` and
/// possibly the `return 0` at 619-620, none of which the pin reaches. A trailing
/// space alone is harmless on both sides, appending an empty field past
/// `parts[1]` that neither read looks at. [`extract_textures_from_old_data`]
/// splits the same two fields at 681-685 and diverges the same way, where the
/// skipped line is one pair the old text contributes to `allowed` and not two.
///
/// Recorded and not closed, which is what
/// `a_padded_texture_line_is_read_where_the_pin_skips_it` witnesses on the port's
/// side: closing it means replacing both splits with one that preserves empty
/// fields and adding a padded case to the oracle's probe, which regenerates
/// `fixtures/xfer-upload/asset-upload.json` whole.
///
/// `permissions_of` is the inventory service's `GetAssetPermissions`; the old
/// asset's textures come from [`extract_textures_from_old_data`] and are allowed
/// only at the index they were already at (596). `old_textures` is an
/// [`OldTextures`] and not a bare list of pairs because the pairs are the
/// exemption only while they are the **whole** mapping: a mapping either ceiling
/// cut short may hold an index the old text assigned again past the cut, and
/// 596 comparing against a superseded pair exempts a texture the pin would ask
/// of the inventory service. A lookup that **throws** is
/// the pin's `catch` at 630-633 and skips its line without decrementing, which
/// leaves the count above the textures left to read; that looseness is the
/// pin's and is kept, and [`PermissionsUnavailable`] is its face here.
pub fn validate_assets(
    asset_type: i8,
    data: &[u8],
    old_textures: &OldTextures,
    library_owner: Uuid,
    agent: Uuid,
    required: u32,
    permissions_of: PermissionsOf<'_>,
) -> u32 {
    const FULL: u32 = 0x7fff_ffff;
    if asset_type != asset_types::CLOTHING && asset_type != asset_types::BODYPART {
        return FULL;
    }

    let content = String::from_utf8_lossy(data);
    let mut ret_perms = FULL;
    let mut textures: i32 = 0;

    // 577 and 596: the old asset's textures, keyed by the index they were read
    // at. The pin's `Dictionary<int, UUID>` holds one entry per index and
    // `result[id] = tx` (685) replaces whatever a repeated index already held,
    // so the *last* pair an old text read at an index is the one 596 compares
    // against and an earlier one at that index is not. The pin's own lookup is
    // O(1) on a `Dictionary`; a scan of the pairs per line is what this port did
    // before the map, and it would answer "does any pair at this index match"
    // instead as well as being quadratic in the two texts together. The map
    // makes each line O(1) whatever the cap is.
    //
    // [`OldTextures::established`] is the figure the pin's dictionary does not
    // carry, because the pin bounds nothing and so always has the whole mapping.
    // A mapping either ceiling cut short is keyed from no pairs at all, which is
    // 663-665's empty dictionary as far as 596 is concerned: the exemption at
    // 595-599 then degrades to the check it exists to skip and every texture the
    // wearable names is asked at 602. The alternative — keying the map from a
    // prefix and exempting on a pair whose index may have been assigned again
    // beyond the cut — grants the exemption on the strength of a texture the old
    // asset no longer holds at that index.
    let allowed: HashMap<i32, Uuid> = if old_textures.established {
        old_textures.pairs.iter().copied().collect()
    } else {
        HashMap::new()
    };

    for line in content.split('\n') {
        // 585-586: `textures N`, the count taken from the ninth byte on.
        if let Some(rest) = line.strip_prefix("textures ") {
            // `Convert.ToInt32` on anything that is not a number throws, and the
            // catch at 630 skips the line, leaving the count where it was. The
            // read is `ferroan_services::parse_i32` and not
            // `rest.trim().parse()`: .NET's `NumberStyles.Integer` strips
            // U+0009 through U+000D and U+0020 and nothing else, while
            // `str::trim` strips every character `char::is_whitespace` counts,
            // so `textures \u{a0}8002` took the count 8002 here and left it at 0
            // at the pin, and a trailing NUL went the other way, `"8002\0"` being
            // refused here and read as 8002 at the pin.
            // `ferroan_services::dotnet` records the probe that settles which
            // characters belong: `int.TryParse`, `uint.TryParse` and
            // `Convert.ToInt32` were each asked on the .NET 10 the pin ships and
            // all three allow the same six, so the port of `Int32.TryParse` is
            // the port of this read too. Both of the module's count reads are
            // driven over all twenty recorded spellings by
            // `a_texture_count_is_read_as_the_pins_integer_parser_reads_it`.
            if let Some(parsed) = ferroan_services::parse_i32(rest) {
                textures = parsed;
            }
            continue;
        }
        if textures <= 0 {
            continue;
        }
        // 590-593: `Split()` on whitespace, then the index and the uuid. The
        // index is read with the same port as the count above and not with
        // `parse()`: `split_whitespace` leaves a trailing NUL in the field where
        // .NET's parameterless `Split()` does not split one out, so a line of
        // `"0\0 <uuid>"` was skipped here and read as index 0 at the pin.
        let mut parts = line.split_whitespace();
        let (Some(index_text), Some(texture_text)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(index) = ferroan_services::parse_i32(index_text) else {
            continue;
        };
        let Some(texture) = crate::objects::omv_uuid_parsed(texture_text) else {
            continue;
        };

        // 595-599: the viewer's defaults, a zero id, and a texture the old asset
        // already carried at this index all pass without asking. 598's
        // `continue` jumps over the `textures--` at 627, so a line that passes
        // here leaves the count where it was and every line after it is still
        // read against the count the `textures` line set. The pin's own comment
        // at 576 gives the reason — "on current requiriment of full rigths
        // assume old assets where accepted" — and the consequence is the pin's
        // too: a `textures 1` over a default texture and then a texture the agent
        // does not hold is read at 602 and answered `return 0` at 620, because
        // nothing decremented the count to stop it being read.
        if DEFAULT_IDS.contains(&texture)
            || texture.is_nil()
            || allowed.get(&index) == Some(&texture)
        {
            continue;
        }

        // 602-625: the agent's own permissions for the texture.
        let Ok(perms) = permissions_of(agent, texture) else {
            // 630-633: the lookup threw, the per-line catch swallows it, the
            // `textures--` at 627 is skipped and the count stays where it was,
            // so the lines after this one are read against a count that is now
            // too large. The pin behaves the same way and so does this.
            continue;
        };
        if (perms & required) != required {
            // 606-617: a library texture is not the resident's and never will
            // be, so asking under the resident's id returns nothing and rejects
            // every wearable built on one. Ask again as the library's owner.
            match is_library_texture(texture, library_owner, required, permissions_of) {
                Some(true) => {
                    textures -= 1;
                    continue;
                }
                // 630-633 again: the library lookup threw as well, and the
                // throw leaves the whole line to the catch.
                None => continue,
                Some(false) => {}
            }
            // 619-620: rejected, and the whole validation returns 0.
            return 0;
        }
        ret_perms &= perms;
        textures -= 1;
    }

    ret_perms
}

/// `ExtractTexturesFromOldData` (660-696)'s answer, and the one figure the
/// pin's `Dictionary<int, UUID>` does not have to carry.
///
/// The pin bounds nothing. `m_oldData` is decoded whole (103) and 688's loop
/// walks every line of it, so the dictionary 685 fills is the complete mapping
/// and 596's `allowed[id] == tx` compares against it without qualification.
/// Ferroan puts a ceiling on each half of that walk — [`MAX_OLD_TEXT_BYTES`] on
/// the bytes read and [`MAX_OLD_TEXTURES`] on the pairs retained — and either one
/// can stop the walk before an index is assigned again. A mapping cut short still
/// holds every pair it did read, but a pair it holds is no longer proof that the
/// index sits *at* that texture: the last assignment the text made can be one the
/// ceiling never saw, and 685 would have replaced the pair this side kept. So
/// [`validate_assets`] keys its map only while the mapping is established, and an
/// unestablished one is 663-665's empty dictionary as far as 596 is concerned —
/// every texture the wearable names is asked of the inventory service at 602,
/// which is the check 595-599 exists to skip. The port of 596 stays the port of
/// 596 and does not become a second rule.
///
/// The fallback is the dearer of the two outcomes and it is the one to take: a
/// false exemption grants a texture the resident may not hold and the upload
/// lands, a false question costs a save only where the service answers that they
/// do not. Both ceilings sit far above any rig an editor saves — 256 pairs
/// against `AvatarWearable.MAX_WEARABLES`' 17 (`AvatarWearable.cs` 75, and not
/// the 16 `MAX_WEARABLES_PV7` is at 72) — so the path is the rare one.
///
/// `None` old data is established and empty, which is 663-665's empty dictionary
/// and not a cut: there is no old asset to have a mapping of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldTextures {
    /// The pairs the old text named, in the order it named them, retained to
    /// [`MAX_OLD_TEXTURES`].
    pub pairs: Vec<(i32, Uuid)>,
    /// Whether the pairs are the whole mapping the old text holds. `false` when
    /// [`MAX_OLD_TEXT_BYTES`] cut the bytes or [`MAX_OLD_TEXTURES`] stopped the
    /// retention, either of which reports through `ferroan_diag` under its own
    /// id, and either of which can leave a pair in [`Self::pairs`] whose index
    /// the text assigned again past the cut.
    pub established: bool,
}

impl OldTextures {
    /// An established mapping with no pairs: 663-665's answer over `null` old
    /// data, and what a caller holding no old asset hands [`validate_assets`].
    pub const fn none() -> Self {
        Self {
            pairs: Vec::new(),
            established: true,
        }
    }
}

/// `ExtractTexturesFromOldData` (660-696): the textures the asset being replaced
/// already carried, as `(index, uuid)` pairs in the order the old text names
/// them. The same loose parse as [`validate_assets`], and the same rule: a line
/// that does not parse is skipped. 681 splits the same two fields with the same
/// parameterless `Split()`, so the padded-line divergence [`validate_assets`]
/// records applies here too, and a padded line costs the old asset one pair in
/// `allowed` that the port keeps.
///
/// The pin's own collection is a `Dictionary<int, UUID>` and holds one entry per
/// index, last read wins (685); [`validate_assets`] keys these pairs the same
/// way. The order is kept here because the fixture replay reads its first pair
/// from it.
///
/// Two figures the pin has no bound on and Ferroan puts one on each, and each can
/// stop the walk before an index is assigned again, which is why the answer is an
/// [`OldTextures`] and not a bare list of pairs.
/// [`MAX_OLD_TEXTURES`] and `asset-xfer.old-textures` bound how many pairs a text
/// contributes: the parse still runs to the end of the text, so the reported
/// observed value is the number the text really held and not the first line past
/// the bound. [`MAX_OLD_TEXT_BYTES`] and `asset-xfer.old-text-bytes` bound how
/// many bytes of it are read at all, which bounds the cost of the parse rather
/// than what it collects: a text longer than the ceiling is cut, and the observed
/// value reported under either id is the one for the part that was read. A text
/// that reached either bound is reported under that id and comes back
/// `established: false` with the pairs it did retain, which are not the mapping
/// 685's dictionary would have held.
pub fn extract_textures_from_old_data(old_data: Option<&[u8]>) -> OldTextures {
    let Some(old_data) = old_data else {
        return OldTextures::none();
    };
    // [`MAX_OLD_TEXT_BYTES`]: the parse's cost is the stored asset's length and
    // nothing on this route caps it, so the ceiling is put on the bytes before
    // they are decoded rather than on the lines they turn out to be. The ceiling
    // is bytes and not characters, so a cut landing inside a multi-byte `char`
    // is the lossy decode's own case — one `U+FFFD` at the seam — and not a
    // panic, and the pairs after it are the only ones the cut can cost. The cut
    // is also what makes the mapping unestablished: the lines past it are ones
    // the parse never walked, an index one of them assigns again is an assignment
    // 685 applied and this side cannot see, and a line the cut ends inside reads
    // as a complete field it is not.
    let cut = old_data.len() > MAX_OLD_TEXT_BYTES;
    let read: &[u8] = if cut {
        ferroan_diag::drop_bound(
            ferroan_diag::ASSET_XFER_OLD_TEXT_BYTES,
            Kind::Hard,
            MAX_OLD_TEXT_BYTES as u64,
            old_data.len() as u64,
            ROUTE,
        );
        &old_data[..MAX_OLD_TEXT_BYTES]
    } else {
        old_data
    };
    let content = String::from_utf8_lossy(read);
    let mut result: Vec<(i32, Uuid)> = Vec::new();
    let mut found: u64 = 0;
    let mut textures: i32 = 0;
    for line in content.split('\n') {
        if let Some(rest) = line.strip_prefix("textures ") {
            // 677's `Convert.ToInt32`, read with the same port as
            // `validate_assets`'s count at 586 and for the same reason.
            if let Some(parsed) = ferroan_services::parse_i32(rest) {
                textures = parsed;
            }
            continue;
        }
        if textures <= 0 {
            continue;
        }
        // 681-684 splits the same two fields and 684 reads the index with the
        // same `Convert.ToInt32`, so the same port reads it here.
        let mut parts = line.split_whitespace();
        let (Some(index_text), Some(texture_text)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(index) = ferroan_services::parse_i32(index_text) else {
            continue;
        };
        // The pin's own parse, and the two things it is for here: a field
        // `new UUID` throws on is a line 689's `catch` skips, and a field that
        // parses to the zero id is a zero the extraction must not carry as a
        // texture the old asset holds. `omv_uuid_parsed` keeps the two apart,
        // which `omv_uuid`'s nil collapse would not.
        let Some(texture) = crate::objects::omv_uuid_parsed(texture_text) else {
            continue;
        };
        found += 1;
        // [`MAX_OLD_TEXTURES`]: the parse runs to the end of the text so the
        // figure reported is the one this text really held and not the first line
        // past the bound; only what is retained stops.
        if result.len() < MAX_OLD_TEXTURES {
            result.push((index, texture));
        }
        textures -= 1;
    }
    // [`MAX_OLD_TEXTURES`]: the retention stops at the bound and the parse runs
    // on, so a text past it can have assigned an index again among the pairs it
    // dropped, and the half retained is not the mapping 685's dictionary held.
    let stopped = found > MAX_OLD_TEXTURES as u64;
    if stopped {
        ferroan_diag::drop_bound(
            ferroan_diag::ASSET_XFER_OLD_TEXTURES,
            Kind::Hard,
            MAX_OLD_TEXTURES as u64,
            found,
            ROUTE,
        );
    }
    OldTextures {
        pairs: result,
        established: !cut && !stopped,
    }
}

/// One agent's uploader for one transaction — the pin's `AssetXferUploader`
/// (37-697), minus the scene, the client and the service calls it reaches for.
#[derive(Debug)]
pub struct AssetXferUploader {
    state: UploadState,
    transaction: Uuid,
    full_id: Uuid,
    type_: i8,
    creator: Uuid,
    data: Vec<u8>,
    local: bool,
    temporary: bool,
    name: String,
    description: String,
    xfer_id: u64,
    /// `m_updateItem` and `m_updateItemData` (86-87, 382-383).
    held: Option<HeldItem>,
    /// `m_oldData` (103), set by `SetOldData` 655-658 before the update is held.
    old_data: Option<Vec<u8>>,
    /// When the last datagram arrived, for [`IDLE_MS`]. Ferroan's own.
    last_activity_ms: i64,
    /// Whether [`MAX_UPLOAD_BYTES`] refused this transaction — a datagram that
    /// would have carried the assembled buffer past it, or a request whose own
    /// `AssetData` was past it — which makes it unable to complete or be stored.
    /// Ferroan's own, and the pin has no counterpart: the pin grows the buffer
    /// without end, so nothing it does can leave bytes out. See
    /// [`AssetXferUploader::refused`].
    refused: bool,
}

impl AssetXferUploader {
    /// The constructor (120-129) plus the transaction id, which the pin's
    /// constructor takes as its third argument (121) and stores at 126.
    pub fn new(transaction: Uuid, now_ms: i64) -> Self {
        Self {
            state: UploadState::New,
            transaction,
            // `new AssetBase()` (123) leaves `FullID` at the zero uuid, which is
            // what 368 compares against.
            full_id: Uuid::nil(),
            type_: 0,
            creator: Uuid::nil(),
            data: Vec::new(),
            local: false,
            temporary: false,
            name: String::new(),
            description: String::new(),
            // 104: the field starts at 0 and `RequestStartXfer` 239 fills it.
            xfer_id: 0,
            held: None,
            old_data: None,
            last_activity_ms: now_ms,
            refused: false,
        }
    }

    /// `StartUpload` (194-235). `data` is the request's own `AssetData`, which
    /// is the whole asset when it fits in the packet and empty when the viewer
    /// means to stream it.
    ///
    /// # Errors
    ///
    /// [`Refusal::AlreadyStarted`] when the uploader is not in
    /// [`UploadState::New`] (204-211), which is the pin's warning-and-return.
    ///
    /// [`Refusal::TooLarge`] when the request's own `AssetData` is past
    /// [`MAX_UPLOAD_BYTES`], the ceiling's second door. Ferroan's own, and the
    /// only refusal here that leaves the uploader in [`UploadState::New`] with
    /// `full_id` still nil, because 213 and the assignments around it have not
    /// run: the transaction is poisoned, and a later `UpdateInventoryItem` on it
    /// answers [`Held::Poisoned`] rather than writing the item under an id whose
    /// bytes were never accepted.
    pub fn start_upload(
        &mut self,
        full_id: Uuid,
        type_: i8,
        creator: Uuid,
        data: &[u8],
        store_local: bool,
        temp_file: bool,
    ) -> Result<(), Refusal> {
        // 204-211: the state check runs under the lock and nothing else does.
        if self.state != UploadState::New {
            return Err(Refusal::AlreadyStarted);
        }
        // [`MAX_UPLOAD_BYTES`] over the request's own `AssetData`, checked on the
        // length and **before any copy**, so the inline path cannot carry the
        // same over-limit asset the chunked path refuses. Ferroan's own: the pin
        // assigns `m_asset.Data = data` at 221 with no ceiling, and its only
        // bound is the circuit's one-datagram cap, which bounds a packet and not
        // an upload. The transaction is poisoned by the refusal, as a datagram
        // that crosses the ceiling poisons it ([`Self::refused`]), so the item a
        // later `UpdateInventoryItem` names is not repointed at an id whose
        // bytes were never accepted.
        if data.len() > MAX_UPLOAD_BYTES {
            self.refused = true;
            ferroan_diag::refuse(
                ferroan_diag::ASSET_XFER_UPLOAD_BYTES,
                Kind::Hard,
                MAX_UPLOAD_BYTES as u64,
                data.len() as u64,
                ROUTE,
            );
            return Err(Refusal::TooLarge {
                max: MAX_UPLOAD_BYTES,
            });
        }
        self.state = UploadState::Uploading;

        self.full_id = full_id;
        self.type_ = type_;
        self.creator = creator;
        self.data = data.to_vec();
        self.local = store_local;
        self.temporary = temp_file;
        Ok(())
    }

    /// 227-234: `m_asset.Data.Length > 2` completes at once and anything shorter
    /// asks the viewer to start an xfer.
    pub fn has_inline_data(&self) -> bool {
        self.data.len() > 2
    }

    /// `RequestStartXfer` (237-246): take the next id from the region's counter
    /// — the pin's `Util.GetNextXferID` (239), the same counter the terrain
    /// uploader draws from — and build the ask.
    ///
    /// The five fields `SendXferRequest` writes (`LLClientView.cs` 6047-6057)
    /// are the id, `VFileType` the asset's type, `VFileID` the asset's full id,
    /// `FilePath` 0 and the file name; the pin passes `Array.Empty<byte>()` for
    /// the name, so `Filename` is empty and `DeleteOnCompletion` and
    /// `UseBigPackets` stay at their defaults, which the pin leaves unset too.
    pub fn request_start_xfer(
        &mut self,
        ids: &mut XferIdSource,
    ) -> ferroan_protocol::msgs::RequestXfer {
        self.xfer_id = ids.next_xfer_id();
        ferroan_protocol::msgs::RequestXfer {
            xfer_id: ferroan_protocol::msgs::request_xfer::XferID {
                id: self.xfer_id,
                filename: Vec::new(),
                file_path: 0,
                delete_on_completion: false,
                use_big_packets: false,
                v_file_id: self.full_id,
                v_file_type: self.type_ as i16,
            },
        }
    }

    /// `HandleXferPacket` (138-179). `packet_id` is the viewer's number with its
    /// high bit still on, as `HandleSendXferPacket` (10354-10358) reads it.
    pub fn handle_xfer_packet(
        &mut self,
        xfer_id: u64,
        packet_id: u32,
        data: &[u8],
        now_ms: i64,
    ) -> PacketReply {
        // 144: not this upload's id, so nothing happens at all.
        if self.xfer_id != xfer_id {
            return PacketReply::Foreign;
        }
        self.last_activity_ms = now_ms;

        // Ferroan's own, and the pin has no counterpart: a transaction any of
        // whose datagrams crossed the ceiling is out of the question for
        // completion and for storage, and every later datagram is refused
        // without being appended. Without this the transfer can still finish —
        // the refused bytes are gone, a smaller datagram carrying the
        // last-packet bit completes it, and the caller is handed an asset that
        // is short by however much was refused and is told it is whole. The
        // pin cannot get here because it grows `m_asset.Data` without end
        // (151-157), so nothing it does leaves bytes out.
        //
        // The confirm goes out on this path for the same reason it does on the
        // refusal below: the pin's confirm has no refusal path and a viewer
        // that is not confirmed waits forever. `asset-xfer.upload-bytes` is
        // **not** reported again here — the crossing datagram reported it, the
        // ceiling is a property of this transaction now and not a fresh
        // observation, and a viewer streaming past the ceiling would otherwise
        // turn one refusal into one readout per datagram.
        if self.refused {
            return PacketReply::Refused {
                confirm: confirm_packet(xfer_id, packet_id),
                refusal: Refusal::TooLarge {
                    max: MAX_UPLOAD_BYTES,
                },
            };
        }

        // 148-166: append when there is more than one byte already, and
        // otherwise replace the buffer with everything past the first four. The
        // pin's `else` has no inner `else`, so a first datagram of four bytes or
        // fewer stores nothing at all.
        // Each refusal carries the length it would have reached, so the one
        // readout below can report the observed figure and not only the ceiling.
        let mut crossed: Option<(Refusal, usize)> = None;
        if self.data.len() > 1 {
            let want = self.data.len().saturating_add(data.len());
            if want > MAX_UPLOAD_BYTES {
                crossed = Some((
                    Refusal::TooLarge {
                        max: MAX_UPLOAD_BYTES,
                    },
                    want,
                ));
            } else {
                self.data.extend_from_slice(data);
            }
        } else if data.len() > 4 {
            let rest = &data[4..];
            let want = self.data.len().saturating_add(rest.len());
            if want > MAX_UPLOAD_BYTES {
                crossed = Some((
                    Refusal::TooLarge {
                        max: MAX_UPLOAD_BYTES,
                    },
                    want,
                ));
            } else {
                self.data.clear();
                self.data.extend_from_slice(rest);
            }
        }

        // 169: the confirm goes out whatever happened to the bytes, and carries
        // the number the viewer sent with its high bit intact.
        let confirm = confirm_packet(xfer_id, packet_id);
        if let Some((refusal, want)) = crossed {
            // Ferroan's own ceiling and the readout the pin cannot give: the
            // bytes are refused, the upload is not retired by this and the
            // viewer is still confirmed. The transaction is poisoned by the
            // same refusal, so the last-packet bit below cannot take it. The
            // report is made here and not by the caller, which is why
            // `PacketReply::Refused`'s doc says so, and the upload stays open
            // past it: `the_byte_ceiling_refuses_and_still_confirms` reads the
            // uploader back at `MAX_UPLOAD_BYTES` after both of its refusals,
            // and what retires it is `asset-xfer.idle-ms` or the agent's
            // departure — the two `asset-xfer.open` names. Nothing in this crate
            // calls `handle_xfer_packet` outside its own tests and the
            // recording's replay, so no caller owes a retirement today.
            self.refused = true;
            ferroan_diag::refuse(
                ferroan_diag::ASSET_XFER_UPLOAD_BYTES,
                Kind::Hard,
                MAX_UPLOAD_BYTES as u64,
                want as u64,
                ROUTE,
            );
            return PacketReply::Refused { confirm, refusal };
        }
        // 171-175: the last-packet bit is the viewer's, high bit and all, and
        // what it calls is `SendCompleteMessage` — which at 254 moves the state
        // to `Complete` *before* the four-way choice at 256-272 and the send at
        // 273. The state therefore moves here and not in the caller: a
        // caller that only took the payload would leave `m_uploadState` at
        // `Uploading`, and a `RequestUpdateInventoryItem` arriving after the
        // transfer ended would then read 361's test as false and run 368-375's
        // store-now branch instead of 361-364's completion.
        // [Q931](../../../docs/found/Q931.md) records the recording that says
        // so: `fixtures/xfer-upload/asset-upload.json` reads `Complete` in
        // `state.uploader.upload_state` on every step whose reply is
        // `completed`, with no step between the packet and the state.
        // A poisoned transaction returned above, so the payload is always there
        // to take and `flatten` only collapses the last-packet bit's own
        // `Option`.
        let taken = (packet_id & LAST_PACKET != 0)
            .then(|| self.send_complete_message())
            .flatten();
        PacketReply::Confirm { confirm, taken }
    }

    /// `SetOldData` (655-658), called by `AgentAssetsTransactions` 200-202 with
    /// the bytes of the asset the item points at now.
    pub fn set_old_data(&mut self, data: Option<Vec<u8>>) {
        self.old_data = data;
    }

    /// `RequestUpdateInventoryItem` (341-389), the holding half. The caller has
    /// already written the item and is asking only that the upload be attached
    /// to it; when the transfer is over this returns the work to do at once
    /// instead.
    ///
    /// # Panics
    ///
    /// Never. Every field it reads is one it owns.
    pub fn request_update_item(&mut self, item: HeldItem) -> Held {
        // Ferroan's own, and ahead of the pin's 348: a transaction the ceiling
        // refused — a datagram that crossed it, or a request whose own
        // `AssetData` did — is ineligible for storage as well as for completion,
        // and what 368-383 would do with it differs by door. The datagram door
        // ran 218, so `full_id` is not nil and 368-375's store-now branch would
        // write the item under an id whose bytes were never accepted, leaving
        // the wearable pointing at an asset the grid does not hold. The inline
        // door is refused before 218 and leaves the state at `New`, so the same
        // ordering reaches `store_now`'s nil test and holds the item under
        // `Held::Held` for a transfer that cannot complete. The check is first
        // on both because the poison outranks the state it forbids: neither
        // `Uploading` nor `New` is `Complete`, so an ordering that read the
        // state first would reach 368-383 either way and the poison would never
        // be asked about. Nothing is assigned and nothing is held, so the
        // uploader stays exactly as the refusal left it.
        if self.refused {
            return Held::Poisoned;
        }

        self.name = item.name.clone();
        self.description = item.description.clone();
        self.type_ = item.asset_type;

        if self.state == UploadState::Complete {
            // 361-364 returns before 382-383, so the pin holds nothing on this
            // path: `CompleteItemUpdate(item)` has the item, sends it and retires
            // the uploader, and `m_updateItem` is never cleared anywhere in the
            // file (86-87 are written at 382 and read at 261-263 only). Setting
            // `held` here would leave an item the pin does not hold, for a reader
            // that the pin's own retirement removes.
            return Held::Complete;
        }

        // 368-375: store the item now even though the asset has not arrived, so
        // the appearance module cannot read the item and miss the new asset id.
        let store_now = !self.full_id.is_nil();
        self.held = Some(item);
        if store_now {
            Held::StoreWithAssetId(self.full_id)
        } else {
            Held::Held
        }
    }

    /// The item this uploader is holding, if any — `m_updateItemData` (87).
    pub fn held_item(&self) -> Option<&HeldItem> {
        self.held.as_ref()
    }

    /// The old asset's bytes, for `AgentAssetsTransactions` 200-202 to fetch and
    /// hand back through [`Self::set_old_data`].
    pub fn old_data(&self) -> Option<&[u8]> {
        self.old_data.as_deref()
    }

    /// `ExtractTexturesFromOldData` (660-696) over the old asset's bytes, and
    /// [`OldTextures::none`] over `None`, which is 663-665's empty dictionary.
    pub fn old_textures(&self) -> OldTextures {
        extract_textures_from_old_data(self.old_data.as_deref())
    }

    /// `SendCompleteMessage`'s asset payload (248-289), with the state moved to
    /// [`UploadState::Complete`] as 254 does.
    ///
    /// `None` instead of the payload when [`MAX_UPLOAD_BYTES`] refused the
    /// transaction, and with the state left where the refusal left it:
    /// `Uploading` when a datagram that crossed the ceiling was refused, `New`
    /// when the request's own `AssetData` was. The bytes in the buffer are short
    /// by whatever was refused, so an asset handed out here would be an asset the
    /// viewer is told is whole and is not. This is the second of the two doors
    /// that close on a poisoned transaction, the first being
    /// [`Self::handle_xfer_packet`]'s short-circuit; a caller holding an
    /// `Uploaders` handle can call this directly, as the recording's replay does
    /// for an inline request, and the door has to close on that call too.
    pub fn send_complete_message(&mut self) -> Option<UploadedAsset> {
        if self.refused {
            return None;
        }
        self.state = UploadState::Complete;
        Some(self.complete_asset())
    }

    /// 218-223 and 317-319: the asset as it stands.
    fn complete_asset(&self) -> UploadedAsset {
        UploadedAsset {
            full_id: self.full_id,
            type_: self.type_,
            creator: self.creator,
            data: self.data.clone(),
            local: self.local,
            temporary: self.temporary,
            name: self.name.clone(),
            description: self.description.clone(),
        }
    }

    /// `CompleteItemUpdate` 423-444's first decision: whether the referenced
    /// textures pass. The pin's own store, repoint and reply run after it and
    /// are the worker's, not this module's.
    pub fn validate(
        &self,
        library_owner: Uuid,
        agent: Uuid,
        required: u32,
        permissions_of: PermissionsOf<'_>,
    ) -> u32 {
        validate_assets(
            self.type_,
            &self.data,
            &self.old_textures(),
            library_owner,
            agent,
            required,
            permissions_of,
        )
    }

    pub fn state(&self) -> UploadState {
        self.state
    }
    /// Ferroan's own, and the pin has no counterpart: whether
    /// [`MAX_UPLOAD_BYTES`] refused this transaction — a datagram that would
    /// have carried the assembled buffer past it, or a request whose own
    /// `AssetData` was past it — which makes it ineligible for completion and
    /// for storage.
    ///
    /// The flag outlives the refusal by design. The transaction is retired by
    /// [`Uploaders::retire_stale`] or by the agent's departure and not by the
    /// refusal, and a retry of the same transaction would have to land on the
    /// same asset id — one derived from the transaction, not from the bytes — so
    /// the id the retry writes the item under is the id the refused bytes were
    /// supposed to fill. [`Self::full_id`] holds that id on the datagram door,
    /// where the request was accepted and 218-223 ran; on the inline door the
    /// ceiling is checked first, so `full_id` is still the zero uuid 123 leaves
    /// and the retry names the id the refused request carried rather than one
    /// this uploader holds. A viewer that means to try again opens a new
    /// transaction and gets a fresh uploader.
    pub fn refused(&self) -> bool {
        self.refused
    }
    pub fn transaction(&self) -> Uuid {
        self.transaction
    }
    pub fn full_id(&self) -> Uuid {
        self.full_id
    }
    /// `m_asset.Type` (219), set by `StartUpload` 216 and replaced by the held
    /// item's at 348.
    ///
    /// [`UploadedAsset`] carries the same figure, but only once an upload has
    /// completed. The recording reads it from the uploader at every step —
    /// `fixtures/xfer-upload/asset-upload.json`'s `state.uploader.asset_type` —
    /// and so does the region's drive, which stores the asset under the type it
    /// holds whether or not the transfer is over.
    pub fn type_(&self) -> i8 {
        self.type_
    }
    /// `m_asset.Local` (222), the request's `StoreLocal`, which 269-272 and
    /// 433 both branch on.
    pub fn local(&self) -> bool {
        self.local
    }
    pub fn xfer_id(&self) -> u64 {
        self.xfer_id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn last_activity_ms(&self) -> i64 {
        self.last_activity_ms
    }
    pub fn set_last_activity_ms(&mut self, now_ms: i64) {
        self.last_activity_ms = now_ms;
    }
    /// `HandleXfer` 104 compares this against the incoming id.
    pub fn is_xfer(&self, xfer_id: u64) -> bool {
        self.xfer_id == xfer_id
    }
}

/// What `RequestUpdateInventoryItem` (341-389) leaves the caller to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// 368-375 and 382-383: the transfer is still running, the item is held, and
    /// the caller writes the item under the asset id the upload will land on.
    StoreWithAssetId(Uuid),
    /// 382-383 with a zero `FullID`: held, and nothing is written yet.
    Held,
    /// 361-364: the transfer is already over, so the caller does the whole of
    /// `CompleteItemUpdate` now.
    Complete,
    /// [`MAX_UPLOAD_BYTES`] refused the transaction — a datagram that would
    /// have carried the assembled buffer past it, or a request whose own
    /// `AssetData` was past it and that 227-234 would have completed inside the
    /// request without ever reaching a datagram — so it is ineligible for
    /// storage as well as for completion and the caller writes nothing and
    /// holds nothing. Ferroan's own fourth face of `Held`, the pin's three
    /// being the 368-375, 382-383 and 361-364 arms above: the pin has no
    /// ceiling and so cannot refuse either door, and its caller never has to
    /// ask. The item the update named keeps whatever asset id it already had,
    /// which is the id of the asset the item pointed at before the edit — a
    /// stale wearable rather than one pointing at an asset the grid does not
    /// hold.
    Poisoned,
}

/// 169's `SendConfirmXfer` (6059-6066): the id and the number the viewer sent.
fn confirm_packet(xfer_id: u64, packet_id: u32) -> ferroan_protocol::msgs::ConfirmXferPacket {
    ferroan_protocol::msgs::ConfirmXferPacket {
        xfer_id: ferroan_protocol::msgs::confirm_xfer_packet::XferID {
            id: xfer_id,
            packet: packet_id,
        },
    }
}

/// One agent's uploaders, keyed by transaction id — `AgentAssetTransactions`
/// (42-207).
#[derive(Debug, Default)]
pub struct Uploaders {
    by_transaction: Vec<(Uuid, AssetXferUploader)>,
}

impl Uploaders {
    /// `RequestXferUploader` (68-90): the uploader for this transaction,
    /// created when it is not there yet.
    ///
    /// # Errors
    ///
    /// [`Refusal::TooManyOpen`] past [`MAX_OPEN_UPLOADS`], reported as
    /// `asset-xfer.open`. The pin's map grows without end.
    pub fn request_xfer_uploader(
        &mut self,
        transaction: Uuid,
        now_ms: i64,
    ) -> Result<&mut AssetXferUploader, Refusal> {
        // The pin's lazy age check, in the pin's place: `HandleUploadTerrain`
        // (1830-1837) retires a held place whose client is gone or whose
        // `LastActivity` is past `TerrainUploadIdle` when the *next* upload asks,
        // so the room an abandoned upload held is freed before the ceiling counts
        // and not after it refuses.
        self.retire_stale(now_ms, Some(transaction));
        if !self.by_transaction.iter().any(|(id, _)| *id == transaction)
            && self.by_transaction.len() >= MAX_OPEN_UPLOADS
        {
            ferroan_diag::refuse(
                ferroan_diag::ASSET_XFER_OPEN,
                Kind::Hard,
                MAX_OPEN_UPLOADS as u64,
                self.by_transaction.len() as u64,
                ROUTE,
            );
            return Err(Refusal::TooManyOpen {
                max: MAX_OPEN_UPLOADS,
            });
        }
        let position = self
            .by_transaction
            .iter()
            .position(|(id, _)| *id == transaction);
        let Some(position) = position else {
            self.by_transaction
                .push((transaction, AssetXferUploader::new(transaction, now_ms)));
            let last = self.by_transaction.len() - 1;
            return Ok(&mut self.by_transaction[last].1);
        };
        Ok(&mut self.by_transaction[position].1)
    }

    /// The uploader for this transaction, when there is one.
    pub fn get(&self, transaction: Uuid) -> Option<&AssetXferUploader> {
        self.by_transaction
            .iter()
            .find(|(id, _)| *id == transaction)
            .map(|(_, uploader)| uploader)
    }

    /// The same, mutably.
    pub fn get_mut(&mut self, transaction: Uuid) -> Option<&mut AssetXferUploader> {
        self.by_transaction
            .iter_mut()
            .find(|(id, _)| *id == transaction)
            .map(|(_, uploader)| uploader)
    }

    /// `HandleXfer` (92-134): the uploader whose xfer id this is. The pin scans
    /// the whole collection (98-109) and breaks on the first match; the terrain
    /// uploader the scan would have found is the caller's own business, and
    /// `AgentAssetsTransactions` 122-128 answers silently for it.
    pub fn find_by_xfer(&self, xfer_id: u64) -> Option<&AssetXferUploader> {
        self.by_transaction
            .iter()
            .find(|(_, uploader)| uploader.is_xfer(xfer_id))
            .map(|(_, uploader)| uploader)
    }

    /// The same, mutably.
    pub fn find_by_xfer_mut(&mut self, xfer_id: u64) -> Option<&mut AssetXferUploader> {
        self.by_transaction
            .iter_mut()
            .find(|(_, uploader)| uploader.is_xfer(xfer_id))
            .map(|(_, uploader)| uploader)
    }

    /// `RemoveXferUploader` (136-152): whether an uploader was there to remove.
    /// The pin logs a warning when there was not (142-145).
    pub fn remove_xfer_uploader(&mut self, transaction: Uuid) -> bool {
        let before = self.by_transaction.len();
        self.by_transaction.retain(|(id, _)| *id != transaction);
        self.by_transaction.len() != before
    }

    /// [`IDLE_MS`]: the uploaders whose last datagram is older than the figure,
    /// as transaction ids. Ferroan's own; the pin frees them only on departure.
    /// A query and nothing else — [`Self::retire_stale`] is the sweep.
    pub fn stale(&self, now_ms: i64) -> Vec<Uuid> {
        self.by_transaction
            .iter()
            .filter(|(_, uploader)| now_ms - uploader.last_activity_ms() > IDLE_MS)
            .map(|(id, _)| *id)
            .collect()
    }

    /// [`IDLE_MS`] as a sweep: retire every upload [`Self::stale`] names and
    /// report each one under `asset-xfer.idle-ms` with the age that retired it.
    ///
    /// The pin has no counterpart. It retires an uploader by exactly two routes,
    /// `RemoveXferUploader` (136-152) from the three completion paths and
    /// `RemoveAgentAssetTransactions` (131-139) from `Scene.cs` 4096 on
    /// departure, and nothing ages one: the module's three files read a clock
    /// once, at 282, inside `if (m_dumpAssetToFile)` and only to name a debug
    /// dump. So a viewer that vanished mid-transfer without a clean departure
    /// holds its assembled bytes until it reconnects. This closes that, and is
    /// not a substitute for departure, which still ends every upload at once.
    ///
    /// The sweep runs where the pin's own lazy check runs — `HandleUploadTerrain`
    /// (1830-1837) ages the held place when the *next* upload asks rather than on
    /// a timer — so [`Self::request_xfer_uploader`] retires before it counts,
    /// which is what makes room under [`MAX_OPEN_UPLOADS`] rather than refusing
    /// an upload that an abandoned one should have freed.
    ///
    /// `keep` is the transaction the caller is asking for, and it is never
    /// retired whatever its age: `RequestXferUploader` (68-90) hands back the
    /// uploader that is already there and leaves `StartUpload`'s own state check
    /// (204-211) to refuse it, so retiring the asked-for one here would let a
    /// viewer begin again on a transaction the pin refuses as `AlreadyStarted`.
    pub fn retire_stale(&mut self, now_ms: i64, keep: Option<Uuid>) -> Vec<Uuid> {
        let mut dropped = Vec::new();
        self.by_transaction.retain(|(id, uploader)| {
            let age = now_ms - uploader.last_activity_ms();
            if age <= IDLE_MS || Some(*id) == keep {
                return true;
            }
            ferroan_diag::drop_bound(
                ferroan_diag::ASSET_XFER_IDLE_MS,
                Kind::Hard,
                IDLE_MS as u64,
                age as u64,
                ROUTE,
            );
            dropped.push(*id);
            false
        });
        dropped
    }

    pub fn len(&self) -> usize {
        self.by_transaction.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_transaction.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Uuid, AssetXferUploader)> {
        self.by_transaction.iter()
    }
}

/// Every agent's uploaders — `AssetTransactionModule.cs`'s `AgentTransactions`
/// dictionary (108-139), whose `RemoveAgentAssetTransactions` (131-139) the
/// region's departure calls (`Scene.cs` 4096).
#[derive(Debug, Default)]
pub struct AgentUploads {
    by_agent: Vec<(Uuid, Uploaders)>,
}

impl AgentUploads {
    /// `GetUserTransactions` (108-123): the agent's collection, created when it
    /// is not there yet.
    pub fn user_transactions(&mut self, agent: Uuid) -> &mut Uploaders {
        let position = self.by_agent.iter().position(|(id, _)| *id == agent);
        let Some(position) = position else {
            self.by_agent.push((agent, Uploaders::default()));
            let last = self.by_agent.len() - 1;
            return &mut self.by_agent[last].1;
        };
        &mut self.by_agent[position].1
    }

    /// The agent's collection, when there is one.
    pub fn get(&self, agent: Uuid) -> Option<&Uploaders> {
        self.by_agent
            .iter()
            .find(|(id, _)| *id == agent)
            .map(|(_, uploaders)| uploaders)
    }

    /// `RemoveAgentAssetTransactions` (131-139), called when a client leaves the
    /// scene so it makes no more transactions here.
    pub fn remove_agent_asset_transactions(&mut self, agent: Uuid) -> bool {
        let before = self.by_agent.len();
        self.by_agent.retain(|(id, _)| *id != agent);
        self.by_agent.len() != before
    }

    /// The agents whose collection holds nothing left, so the dictionary does
    /// not grow one entry per agent that ever visited. Ferroan's own.
    pub fn retain_live(&mut self) {
        self.by_agent.retain(|(_, uploaders)| !uploaders.is_empty());
    }
}

/// The asset type figures `ValidateAssets` 552-571 compares against.
///
/// `AssetType` is OpenMetaverse's and not the pin's — nothing under the pin's
/// `Source/` declares it — so the figures are the ones this repository already
/// reads off its consumers and records: `oar/save_assets.rs` 119 and 133, and
/// the same two at `ferroan-region`'s `inventory_ops_drive.rs` 1175-1176.
/// `CustomAssetType.AnimationSet` is the pin's own, `CustomTypes.cs` 33, at
/// `0x60`.
pub mod asset_types {
    /// `AssetType.Clothing` (569), as `oar/save_assets.rs` 119 records it.
    pub const CLOTHING: i8 = 5;
    /// `AssetType.Bodypart` (570), as `oar/save_assets.rs` 133 records it.
    pub const BODYPART: i8 = 13;
    /// `CustomAssetType.AnimationSet` (`CustomTypes.cs` 33, `0x60`), named so
    /// the divergence this module records is visible at the one place it matters.
    pub const ANIMATION_SET: i8 = 96;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LLClientView.cs` 10340's `UUID.Combine`, measured against the compiled
    /// OpenMetaverse 1.2.9 the pin links, `UUID` resolving from
    /// `OpenMetaverse.Types` 1.2.0.0. Five rules were tried over four pairs: md5
    /// over the two ids' printed-order bytes or over their `Guid.ToByteArray()`
    /// bytes, the digest then read big-endian or in `ToByteArray` order, and md5
    /// over the two printed forms as ASCII. Only md5 over the printed-order bytes
    /// read big-endian matched, and it matched all four; the first probe for this
    /// question tried only the `ToByteArray` and ASCII rules, so it could not have
    /// settled anything and these figures are from a re-run.
    ///
    /// Zero against zero is the pair every rule agrees on and so witnesses
    /// nothing. The other three each discriminate: for `01020304-…-0f10` the two
    /// input orders differ in their first six bytes, and the two one-sided pairs
    /// also fix the argument order, since a port that swapped the two hash inputs
    /// would answer with the other's measured figure rather than merely a
    /// different one.
    #[test]
    fn the_asset_id_is_the_pins_md5_over_the_two_ids_in_rfc4122_order() {
        let transaction = Uuid::parse_str("01020304-0506-0708-090a-0b0c0d0e0f10").unwrap();
        let session = Uuid::parse_str("10111213-1415-1617-1819-1a1b1c1d1e1f").unwrap();
        let nil = Uuid::nil();
        assert_eq!(
            combined_asset_id(transaction, session),
            Uuid::parse_str("8d43b2fb-ff58-7a8a-872b-86c52c812625").unwrap()
        );
        // The two one-sided figures, which fix the order the pin hashes in.
        assert_eq!(
            combined_asset_id(transaction, nil),
            Uuid::parse_str("7f3ae5a8-3458-833f-fd19-ffa833695820").unwrap()
        );
        assert_eq!(
            combined_asset_id(nil, transaction),
            Uuid::parse_str("b2a465ad-31b3-a72b-cde7-7099ca9bf16b").unwrap()
        );
        // The same non-degenerate pair the other way round, which a swapped port
        // would answer with the figure above.
        assert_ne!(
            combined_asset_id(session, transaction),
            combined_asset_id(transaction, session)
        );
        // Zero against zero, kept because the pin reaches it for a viewer whose
        // session id is zero, and recorded as the one figure every rule agrees on.
        assert_eq!(
            combined_asset_id(nil, nil),
            Uuid::parse_str("70bc8f4b-72a8-6921-468b-f8e8441dce51").unwrap()
        );
    }

    const SESSION: Uuid = uuid::uuid!("11111111-2222-3333-4444-555555555555");
    const AGENT: Uuid = uuid::uuid!("cccccccc-cccc-cccc-cccc-cccccccccccc");
    const TRANSACTION: Uuid = uuid::uuid!("99999999-9999-9999-9999-999999999999");
    const TEXTURE: Uuid = uuid::uuid!("abcdefab-cdef-abcd-efab-cdefabcdefab");
    const OTHER: Uuid = uuid::uuid!("01234567-89ab-cdef-0123-456789abcdef");
    const ITEM: Uuid = uuid::uuid!("0d1b2b3c-4d5e-6f70-8192-a3b4c5d6e7f8");

    /// One agent, one transaction, an upload begun with no inline bytes — the
    /// shape `StartUpload` 227-233 leaves when the viewer means to stream — and
    /// an xfer asked for, so the uploader holds an id.
    fn begun() -> (Uploaders, Uuid, u64) {
        let full_id = combined_asset_id(TRANSACTION, SESSION);
        let mut uploads = Uploaders::default();
        {
            let uploader = uploads.request_xfer_uploader(TRANSACTION, 0).unwrap();
            uploader
                .start_upload(full_id, asset_types::CLOTHING, AGENT, &[], false, false)
                .unwrap();
        }
        let ask = uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .request_start_xfer(&mut XferIdSource::default());
        (uploads, full_id, ask.xfer_id.id)
    }

    fn feed(uploads: &mut Uploaders, xfer_id: u64, packet: u32, data: &[u8]) -> PacketReply {
        uploads
            .find_by_xfer_mut(xfer_id)
            .unwrap()
            .handle_xfer_packet(xfer_id, packet, data, 0)
    }

    /// 148-157 and 160-165: the first datagram is stored past its first four
    /// bytes and replaces the buffer; every later one appends. The pin's `else`
    /// has no inner `else`, so a first datagram of four bytes or fewer stores
    /// nothing at all and the next one appends to that empty buffer.
    #[test]
    fn the_first_datagram_is_stored_past_its_first_four_bytes_and_later_ones_append() {
        let (mut uploads, full_id, xfer_id) = begun();

        let reply = feed(&mut uploads, xfer_id, 0, &[0xde, 0xad, 0xbe, 0xef, 1, 2, 3]);
        match &reply {
            PacketReply::Confirm { confirm, taken } => {
                assert_eq!(confirm.xfer_id.id, xfer_id);
                assert_eq!(confirm.xfer_id.packet, 0, "169 confirms the number sent");
                assert!(
                    taken.is_none(),
                    "171: no last-packet bit, so nothing is taken"
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data(),
            &[1u8, 2, 3][..],
            "160-164: the buffer is data[4..]"
        );

        // 151-157: two bytes already, so this one appends.
        feed(&mut uploads, xfer_id, 1, &[4, 5]);
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data(),
            &[1u8, 2, 3, 4, 5][..]
        );

        // 171-175: the last-packet bit hands the whole asset over, with the id
        // 10340 derived and the type 219 stored.
        let reply = feed(&mut uploads, xfer_id, 2 | LAST_PACKET, &[6]);
        match reply {
            PacketReply::Confirm {
                taken: Some(asset), ..
            } => {
                assert_eq!(asset.full_id, full_id);
                assert_eq!(asset.type_, asset_types::CLOTHING);
                assert_eq!(asset.creator, AGENT);
                assert_eq!(asset.data, vec![1u8, 2, 3, 4, 5, 6]);
                assert!(!asset.local && !asset.temporary, "222-223 as begun");
            }
            other => panic!("{other:?}"),
        }
    }

    /// 254 runs inside `SendCompleteMessage` and **before** the four-way choice
    /// at 256-272, so taking the asset hands the uploader over as `Complete` and
    /// a `RequestUpdateInventoryItem` that arrives afterwards reads 361's test as
    /// true and returns `CompleteItemUpdate` at 363 instead of running 368-375's
    /// store-now branch. Both halves matter: the state is the pin's, and the
    /// branch it decides is the difference between a wearable repointed when the
    /// transfer ended and one repointed before a byte of it arrived.
    /// [Q931](../../../docs/found/Q931.md) and
    /// `fixtures/xfer-upload/asset-upload.json`'s `upload_state` read the same
    /// fact from the recording.
    #[test]
    fn a_last_packet_moves_the_state_and_decides_the_next_update() {
        let (mut uploads, _, xfer_id) = begun();
        feed(&mut uploads, xfer_id, 0, &[0xde, 0xad, 0xbe, 0xef, 1]);
        assert!(
            matches!(
                feed(&mut uploads, xfer_id, 1 | LAST_PACKET, &[2]),
                PacketReply::Confirm { taken: Some(_), .. }
            ),
            "171-175"
        );
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().state(),
            UploadState::Complete,
            "254"
        );
        // 361-364: the transfer is over, so the caller does the whole of
        // `CompleteItemUpdate` now and nothing is held.
        let held = uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .request_update_item(HeldItem {
                id: ITEM,
                name: "Shirt".to_owned(),
                description: "an edited shirt".to_owned(),
                asset_type: asset_types::CLOTHING,
                asset_id: OTHER,
            });
        assert_eq!(held, Held::Complete);
        assert!(
            uploads.get(TRANSACTION).unwrap().held_item().is_none(),
            "361-364 returns before 382-383, so the pin sets neither `m_updateItem` nor \
             `m_updateItemData` on this path: `CompleteItemUpdate` has the item and retires \
             the uploader, and the comment above this one says the same"
        );
    }

    /// 148-166, and its missing inner `else`: with the buffer at zero bytes the
    /// `length > 1` test at 151 is false, so **every** datagram takes the 160
    /// branch and only one longer than four bytes stores anything at all. A
    /// first datagram of four bytes or fewer therefore stores nothing, the next
    /// one replaces the empty buffer with its own `data[4..]`, and only once the
    /// buffer is over one byte does 151-157 append. The pin's behaviour, kept.
    #[test]
    fn a_short_first_datagram_stores_nothing_and_a_longer_one_replaces_the_empty_buffer() {
        let (mut uploads, _, xfer_id) = begun();
        // 160: `dataLength > 4` is false for four bytes, so nothing is stored.
        feed(&mut uploads, xfer_id, 0, &[1, 2, 3, 4]);
        assert!(uploads.get(TRANSACTION).unwrap().data().is_empty());
        // 160-164: six bytes are more than four, so the buffer becomes `data[4..]`.
        feed(&mut uploads, xfer_id, 1, &[0, 0, 0, 0, 5, 6]);
        assert_eq!(uploads.get(TRANSACTION).unwrap().data(), &[5u8, 6][..]);
        // 151-157: two bytes is not more than one... it is, so this one appends.
        feed(&mut uploads, xfer_id, 2, &[7]);
        assert_eq!(uploads.get(TRANSACTION).unwrap().data(), &[5u8, 6, 7][..]);
    }

    /// 144: an id that is not this upload's does nothing at all — no bytes and
    /// no confirm — and `AgentAssetsTransactions.HandleXfer` 98-109 scans the
    /// agent's collection for it and finds none, which for a terrain xfer is the
    /// silent return at 122-128.
    ///
    /// The id an uploader holds before it has asked is 0 (104), so 144 also
    /// matches a datagram that carries 0. The pin does the same and the window
    /// is narrow — `RequestStartXfer` 239 fills the field before any datagram can
    /// be answered, and the region's counter starts at 5000
    /// (`xfer_upload.rs` `FIRST_XFER_ID`) — so the comparison is the pin's and
    /// not a Ferroan one.
    #[test]
    fn a_foreign_id_is_ignored_wholly() {
        let (mut uploads, _, xfer_id) = begun();
        assert_eq!(
            uploads.get_mut(TRANSACTION).unwrap().handle_xfer_packet(
                xfer_id + 1,
                0,
                &[1, 2, 3, 4, 5],
                0
            ),
            PacketReply::Foreign
        );
        assert!(
            uploads.get(TRANSACTION).unwrap().data().is_empty(),
            "144: nothing is stored"
        );
        assert!(
            uploads.find_by_xfer(xfer_id + 1).is_none(),
            "104: no uploader holds that id"
        );
        // 104 and 144 with the id an uploader has not asked for yet.
        let mut never_asked = Uploaders::default();
        never_asked
            .request_xfer_uploader(TRANSACTION, 0)
            .unwrap()
            .start_upload(Uuid::nil(), asset_types::CLOTHING, AGENT, &[], false, false)
            .unwrap();
        assert_eq!(never_asked.get(TRANSACTION).unwrap().xfer_id(), 0);
        assert_eq!(
            never_asked
                .get_mut(TRANSACTION)
                .unwrap()
                .handle_xfer_packet(1, 0, &[1, 2, 3, 4, 5], 0),
            PacketReply::Foreign
        );
    }

    /// 204-211: a second `AssetUploadRequest` for a transaction already
    /// uploading is refused and the upload is left as it was.
    #[test]
    fn a_second_start_for_one_transaction_is_refused() {
        let (mut uploads, full_id, _) = begun();
        let refusal = uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .start_upload(OTHER, asset_types::BODYPART, AGENT, b"abc", true, true)
            .unwrap_err();
        assert_eq!(refusal, Refusal::AlreadyStarted);
        let uploader = uploads.get(TRANSACTION).unwrap();
        assert_eq!(uploader.full_id(), full_id, "218-223 never ran");
        assert_eq!(uploader.state(), UploadState::Uploading);
        assert!(uploader.data().is_empty());
    }

    /// 227-230: an inline `AssetData` of more than two bytes completes at once
    /// and asks for no xfer, so the uploader holds no id and 144 refuses every
    /// datagram.
    #[test]
    fn inline_data_completes_at_once_and_asks_for_no_xfer() {
        let mut uploads = Uploaders::default();
        {
            let uploader = uploads.request_xfer_uploader(TRANSACTION, 0).unwrap();
            uploader
                .start_upload(
                    combined_asset_id(TRANSACTION, SESSION),
                    asset_types::BODYPART,
                    AGENT,
                    b"notecard",
                    false,
                    false,
                )
                .unwrap();
            assert!(uploader.has_inline_data(), "227: length > 2");
        }
        let uploader = uploads.get_mut(TRANSACTION).unwrap();
        assert_eq!(uploader.xfer_id(), 0, "239 never ran");
        assert_eq!(
            uploader.handle_xfer_packet(1, 0, &[1, 2, 3, 4, 5], 0),
            PacketReply::Foreign,
            "144: the id is still 0, so no real datagram carries it"
        );
        let asset = uploader
            .send_complete_message()
            .expect("8 bytes of inline data, under the ceiling");
        assert_eq!(asset.data, b"notecard");
        assert_eq!(uploader.state(), UploadState::Complete, "254");
    }

    /// `MAX_UPLOAD_BYTES`: the ceiling refuses, and 169's confirm still goes out
    /// because the pin's confirm has no refusal path and a viewer that is not
    /// confirmed waits for ever. The bytes past the ceiling are not stored.
    #[test]
    fn the_byte_ceiling_refuses_and_still_confirms() {
        let (mut uploads, _, xfer_id) = begun();

        // 160-164: a first datagram one datagram-width wider than the ceiling
        // fills the buffer to exactly the ceiling, because the four bytes it
        // discards are not charged against it.
        let mut first = vec![0u8; 4];
        first.extend_from_slice(&vec![7u8; MAX_UPLOAD_BYTES]);
        match feed(&mut uploads, xfer_id, 0, &first) {
            PacketReply::Confirm { taken, .. } => assert!(taken.is_none(), "171"),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data().len(),
            MAX_UPLOAD_BYTES,
            "160-164 stores data[4..] whole"
        );

        // 151-157: the buffer is over one byte, so the next datagram appends and
        // would cross. The confirm still goes out — 169 sits outside every
        // branch — and the bytes are not stored.
        match feed(&mut uploads, xfer_id, 1, &[1, 2]) {
            PacketReply::Refused { confirm, refusal } => {
                assert_eq!(confirm.xfer_id.id, xfer_id);
                assert_eq!(confirm.xfer_id.packet, 1, "169 confirms the number sent");
                assert_eq!(
                    refusal,
                    Refusal::TooLarge {
                        max: MAX_UPLOAD_BYTES
                    }
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data().len(),
            MAX_UPLOAD_BYTES,
            "the refused bytes are not stored"
        );

        // 171-175: the last-packet bit on a refused datagram does not hand over
        // an asset that crossed the ceiling.
        match feed(&mut uploads, xfer_id, 2 | LAST_PACKET, &[3]) {
            PacketReply::Refused { .. } => {}
            other => panic!("{other:?}"),
        }
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data().len(),
            MAX_UPLOAD_BYTES
        );
    }

    /// [`MAX_UPLOAD_BYTES`] over the request's own `AssetData`, the ceiling's
    /// second door. 227-234 completes a request that carries the whole asset
    /// inside the packet without ever reaching `HandleXferPacket`, so a ceiling
    /// that only bounded the datagrams could be stepped over by sending the same
    /// over-limit asset inline and taking the completion at 233. Ferroan's own —
    /// the pin assigns `m_asset.Data = data` at 221 with no ceiling at all — and
    /// the check runs on the length and **before any copy**, so the refusal
    /// cannot be bought with a 6 MB allocation.
    #[test]
    fn an_over_limit_inline_asset_is_refused_before_it_is_copied() {
        let full_id = combined_asset_id(TRANSACTION, SESSION);
        let mut uploads = Uploaders::default();
        let refusal = {
            let uploader = uploads.request_xfer_uploader(TRANSACTION, 0).unwrap();
            let data = vec![9u8; MAX_UPLOAD_BYTES + 1];
            uploader
                .start_upload(full_id, asset_types::CLOTHING, AGENT, &data, false, false)
                .unwrap_err()
        };
        assert_eq!(
            refusal,
            Refusal::TooLarge {
                max: MAX_UPLOAD_BYTES
            }
        );

        let uploader = uploads.get(TRANSACTION).unwrap();
        assert!(uploader.refused(), "the inline refusal poisoned it too");
        assert_eq!(
            uploader.state(),
            UploadState::New,
            "213 never runs, so the uploader is still the one 204-211 accepted"
        );
        assert!(
            uploader.data().is_empty(),
            "221 never ran, so nothing was stored"
        );
        assert_eq!(uploader.full_id(), Uuid::nil(), "218-223 never ran");
        assert!(!uploader.has_inline_data(), "227 sees an empty AssetData");
    }

    /// [`MAX_UPLOAD_BYTES`] poisons the transaction: a chunk refused at the
    /// ceiling makes the transfer unable to complete, so the bytes the refusal
    /// dropped cannot be made whole again by a smaller final chunk.
    ///
    /// The sequence is the one [Q931](../../../docs/found/Q931.md)'s review
    /// reports, and its total is the review's: **6,001,024** bytes fed in
    /// ordinary 1,024-byte datagrams, 5,860 of them plus a last 384. The first
    /// spends its four-byte length prefix at 160-164 and stores 1,020, so after
    /// 5,859 datagrams the buffer holds `1020 + 5858 * 1024` = **5,999,612**;
    /// the 5,860th would reach 6,000,636 and is refused. The viewer then sends
    /// its last 384 bytes carrying `LAST_PACKET`, which fit under the ceiling at
    /// **5,999,996**.
    ///
    /// Before this test the uploader accepted those 384 bytes and 171-175 handed
    /// back a completed asset of 5,999,996 bytes, short by the 1,024 the refusal
    /// dropped and stored under an id the viewer had already been confirmed for.
    /// The review measured 6,000,000 from the same sequence; the four bytes are
    /// its first datagram, which stored the whole 1,024 instead of spending four
    /// on the length prefix.
    #[test]
    fn a_refused_chunk_makes_the_transaction_unable_to_complete() {
        let (mut uploads, _, xfer_id) = begun();
        let chunk = [7u8; 1024];

        // 5,860 ordinary datagrams; the last one crosses the ceiling.
        let mut refused_at: Option<u32> = None;
        for index in 0..5860u32 {
            if matches!(
                feed(&mut uploads, xfer_id, index, &chunk),
                PacketReply::Refused { .. }
            ) {
                refused_at = Some(index);
                break;
            }
        }
        assert_eq!(
            refused_at,
            Some(5859),
            "the 5,860th datagram is the one that would reach 6,000,636"
        );
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data().len(),
            5_999_612,
            "1020 + 5858 * 1024: the refused datagram stored nothing"
        );

        // The viewer's last 384 bytes, carrying the last-packet bit. They fit
        // under the ceiling, so 171-175 would complete the transfer here.
        match feed(&mut uploads, xfer_id, LAST_PACKET, &chunk[..384]) {
            PacketReply::Confirm { taken, .. } => panic!(
                "a refused chunk left the transaction able to complete: it handed back {} bytes of the {} fed",
                taken.as_ref().map_or(0, |asset| asset.data.len()),
                6_001_024
            ),
            PacketReply::Refused { confirm, refusal } => {
                assert_eq!(
                    confirm.xfer_id.packet, LAST_PACKET,
                    "169 confirms the number sent"
                );
                assert_eq!(
                    refusal,
                    Refusal::TooLarge {
                        max: MAX_UPLOAD_BYTES
                    }
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().data().len(),
            5_999_612,
            "the bytes after a refusal are not stored either"
        );
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().state(),
            UploadState::Uploading,
            "254 never runs, so the state never moves to Complete"
        );
        assert!(
            uploads.get(TRANSACTION).unwrap().refused(),
            "the refusal poisoned the transaction"
        );

        // The other door to the same completion: a caller holding the uploader
        // can ask for the payload directly, as the recording's replay does for an
        // inline request, and that call answers nothing and moves no state.
        assert!(
            uploads
                .get_mut(TRANSACTION)
                .unwrap()
                .send_complete_message()
                .is_none(),
            "254 never runs from here either"
        );
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().state(),
            UploadState::Uploading,
            "the refused completion left the state where it was"
        );
    }

    /// `MAX_OPEN_UPLOADS` and `RemoveXferUploader` 136-152, plus `IDLE_MS`.
    #[test]
    fn the_open_upload_ceiling_and_the_removal_and_the_idle_rule() {
        let mut uploads = Uploaders::default();
        for index in 0..MAX_OPEN_UPLOADS {
            let transaction = Uuid::from_u128(u128::from(index as u8) + 1);
            assert!(
                uploads.request_xfer_uploader(transaction, 0).is_ok(),
                "{index} of {MAX_OPEN_UPLOADS} opens"
            );
        }
        let extra = Uuid::from_u128(u128::from(MAX_OPEN_UPLOADS as u8) + 1);
        assert_eq!(
            uploads.request_xfer_uploader(extra, 0).unwrap_err(),
            Refusal::TooManyOpen {
                max: MAX_OPEN_UPLOADS
            }
        );
        assert_eq!(uploads.len(), MAX_OPEN_UPLOADS);

        // 142-145: a removal with nothing there to remove answers false and the
        // pin logs a warning; the map is untouched.
        assert!(!uploads.remove_xfer_uploader(extra));
        let first = Uuid::from_u128(1);
        assert!(uploads.remove_xfer_uploader(first), "140: removed");
        assert_eq!(uploads.len(), MAX_OPEN_UPLOADS - 1);

        // IDLE_MS: an upload whose last datagram is past the figure is stale and
        // one with traffic is not.
        assert_eq!(uploads.stale(IDLE_MS + 1).len(), MAX_OPEN_UPLOADS - 1);
        assert!(uploads.stale(0).is_empty());
    }

    /// [`IDLE_MS`] as the sweep the pin has no counterpart for, and the lazy
    /// place the pin puts it in: `HandleUploadTerrain` (1830-1837) ages the held
    /// place when the *next* upload asks rather than on a timer, so an abandoned
    /// upload frees its room before [`MAX_OPEN_UPLOADS`] counts and not after it
    /// refuses. The exemption is the second half — `RequestXferUploader` 68-90
    /// hands back the uploader that is already there and `StartUpload` 204-211
    /// refuses it, so retiring the asked-for one would let a viewer begin again
    /// on a transaction the pin refuses as `AlreadyStarted`.
    #[test]
    fn an_abandoned_upload_frees_its_place_when_the_next_one_asks() {
        let mut uploads = Uploaders::default();
        for index in 0..MAX_OPEN_UPLOADS {
            uploads
                .request_xfer_uploader(Uuid::from_u128(u128::from(index as u8) + 1), 0)
                .unwrap();
        }

        // At the ceiling and asked for at the same instant, so nothing is stale
        // and the refusal stands.
        assert!(matches!(
            uploads.request_xfer_uploader(Uuid::from_u128(900), 0),
            Err(Refusal::TooManyOpen { .. })
        ));

        // Two minutes later all 32 are abandoned, so the sweep runs first, frees
        // the room and the upload is taken: one entry, not 33 and not a refusal.
        let late_at = IDLE_MS + 1;
        let late = Uuid::from_u128(901);
        assert!(uploads.request_xfer_uploader(late, late_at).is_ok());
        assert_eq!(uploads.len(), 1);

        // The asked-for transaction survives its own age, and the same instant
        // without the exemption retires it.
        let after = late_at + IDLE_MS + 1;
        assert!(uploads.retire_stale(after, Some(late)).is_empty());
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads.retire_stale(after, None), vec![late]);
        assert!(uploads.is_empty());
    }

    /// `AgentUploads`: `GetUserTransactions` 108-123 creates on demand and
    /// `RemoveAgentAssetTransactions` 131-139 — the departure call `Scene.cs`
    /// 4096 makes — empties an agent's collection, which is the bound the brief
    /// asks for when it says a circuit's uploads end with it.
    #[test]
    fn an_agents_uploads_end_with_the_agent() {
        let mut agents = AgentUploads::default();
        {
            let uploads = agents.user_transactions(AGENT);
            uploads
                .request_xfer_uploader(TRANSACTION, 0)
                .unwrap()
                .start_upload(Uuid::nil(), asset_types::CLOTHING, AGENT, &[], false, false)
                .unwrap();
        }
        assert_eq!(agents.get(AGENT).unwrap().len(), 1);
        assert!(agents.remove_agent_asset_transactions(AGENT));
        assert!(!agents.remove_agent_asset_transactions(AGENT));
        assert!(agents.get(AGENT).is_none());
        agents.retain_live();
        assert!(agents.get(TRANSACTION).is_none());
    }

    /// The pin's `GetNextXferID` over the region's counter: the asset uploader
    /// draws from the same counter the terrain uploader does
    /// (`AssetXferUploader.cs` 239 and `Util.cs` 691-700), so the two routes
    /// never hand out the same id and `AgentAssetsTransactions.HandleXfer` 104
    /// cannot mistake one for the other.
    #[test]
    fn the_ask_carries_the_regions_next_id_and_the_assets_own_fields() {
        let (mut uploads, full_id, xfer_id) = begun();
        assert_eq!(xfer_id, 5000, "FIRST_XFER_ID");
        let ask = uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .request_start_xfer(&mut XferIdSource::default());
        assert_eq!(ask.xfer_id.id, 5000, "a second ask from a fresh counter");
        assert_eq!(ask.xfer_id.v_file_id, full_id, "245: VFileID is FullID");
        assert_eq!(ask.xfer_id.v_file_type, i16::from(asset_types::CLOTHING));
        assert_eq!(ask.xfer_id.file_path, 0, "245: FilePath 0");
        assert!(ask.xfer_id.filename.is_empty(), "245: Array.Empty<byte>()");
        assert!(!ask.xfer_id.delete_on_completion && !ask.xfer_id.use_big_packets);
        assert_eq!(uploads.get(TRANSACTION).unwrap().xfer_id(), 5000);
    }

    /// `ValidateAssets` 569-635, the wearable branch. `required` stands in for
    /// the pin's `PermissionMask.Modify | Transfer | Copy` (572); what these
    /// cases witness is the rule and not the mask's figures, and the closure
    /// answers `Ok(required)` exactly when the agent holds the texture.
    #[test]
    fn a_wearable_whose_texture_the_agent_does_not_hold_is_refused() {
        const REQUIRED: u32 = 0x0000_0017;
        const LIBRARY: Uuid = uuid::uuid!("dedede00-0000-0000-0000-000000000000");
        // The closures answer the pin's `GetAssetPermissions`: the mask when the
        // principal named holds the texture and `Ok(0)` when nothing is held,
        // which 542 and 602 turn into a refusal. None of them throws — the
        // throw face is its own case below.
        let holds = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == AGENT && texture == TEXTURE {
                REQUIRED
            } else {
                0
            })
        };
        let library_only = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == LIBRARY && texture == TEXTURE {
                0x7fff_ffff
            } else {
                0
            })
        };
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        let unheld = format!("textures 1\n0 {OTHER}\n");
        let held = format!("textures 1\n0 {TEXTURE}\n");

        // 602-621: not held, not a default, not the old asset's and not the
        // library's, so the whole validation answers 0 and the caller alerts.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                unheld.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &holds
            ),
            0
        );

        // 602-625: held with the mask, so the running total narrows to what the
        // agent actually holds and the validation passes.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &holds
            ),
            REQUIRED
        );

        // 595: a default id and a zero id both pass without asking, so a lookup
        // that holds nothing at all still answers the full mask.
        for text in [
            format!("textures 1\n0 {}\n", DEFAULT_IDS[3]),
            "textures 1\n0 00000000-0000-0000-0000-000000000000\n".to_owned(),
        ] {
            assert_eq!(
                validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &nothing
                ),
                0x7fff_ffff,
                "{text:?}"
            );
        }

        // 596: the texture the old asset already carried at this index passes at
        // that index and nowhere else.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures {
                    pairs: vec![(0, TEXTURE)],
                    established: true
                },
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff
        );
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures {
                    pairs: vec![(1, TEXTURE)],
                    established: true
                },
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0
        );

        // 606-617: refused as the resident's, the same texture passes as the
        // library owner's, and the running total is untouched because the retry
        // decrements the count and continues.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures::none(),
                LIBRARY,
                AGENT,
                REQUIRED,
                &library_only
            ),
            0x7fff_ffff
        );
        // 539: a zero library owner is no library at all.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &library_only
            ),
            0
        );

        // 569-571: any other type validates nothing and answers the full mask.
        assert_eq!(
            validate_assets(
                asset_types::ANIMATION_SET,
                held.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff
        );

        // 630-633: a malformed line is skipped and not fatal, so the well-formed
        // one after it still decides.
        let malformed = format!("textures 1\nnot a uuid line\n0 {OTHER}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                malformed.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0
        );
    }

    /// 630-633 on the lookup itself rather than on a malformed line: a
    /// `GetAssetPermissions` that **throws** is swallowed per line, so the
    /// wearable is accepted and the running total keeps 548's figure.
    ///
    /// This is the face the recording witnesses. The asset-upload oracle's scene
    /// reaches `TestXInventoryDataPlugin.GetAssetPermissions`
    /// (`Tests/OpenSim.Tests.Common/Mock/TestXInventoryDataPlugin.cs` 190), which
    /// throws `NotImplementedException`, so
    /// [`fixtures/xfer-upload/asset-upload.json`](../../../fixtures/xfer-upload/asset-upload.json)'s
    /// `wearable_texture_the_agent_does_not_hold` records a reply the viewer got
    /// and a `validate_assets_returned` of 2147483647 for a texture the agent
    /// does not hold. [`PermissionsUnavailable`] is the face it arrives as; the
    /// `Option<u32>` this type used to have turned it into 0 and refused the
    /// wearable, which is the divergence [Q931](../../../docs/found/Q931.md)
    /// records and this case closes.
    #[test]
    fn a_wearable_whose_lookup_throws_is_accepted_as_the_pins_catch_leaves_it() {
        const REQUIRED: u32 = 0x0000_0017;
        const LIBRARY: Uuid = uuid::uuid!("dedede00-0000-0000-0000-000000000000");
        let threw = |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Err(PermissionsUnavailable)
        };

        // 602 asks, because the texture is neither a default nor the old asset's,
        // and the ask throws: `return 0` at 620 is unreachable.
        let unheld = format!("textures 1\n0 {OTHER}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                unheld.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &threw
            ),
            0x7fff_ffff
        );

        // 627 skipped: the count stays at 1, so the second texture line is read
        // against a count that is now too large and its throw is swallowed the
        // same way. The pin leaves the count above the lines left and so does
        // this; what the extra read costs is one more swallowed line, and a
        // wearable that names two textures neither throw refuses.
        let two = format!("textures 1\n0 {OTHER}\n1 {TEXTURE}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                two.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &threw
            ),
            0x7fff_ffff
        );

        // 606-617 with the retry throwing instead of the first lookup: the agent
        // answers 0, so the mask test fails and the library is asked, and that
        // ask throws. 630-633 skips the line, so 619-620 is not reached and the
        // wearable is not refused.
        let retry_threw = |agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            if agent == AGENT {
                Ok(0)
            } else {
                Err(PermissionsUnavailable)
            }
        };
        let held = format!("textures 1\n0 {TEXTURE}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures::none(),
                LIBRARY,
                AGENT,
                REQUIRED,
                &retry_threw
            ),
            0x7fff_ffff
        );

        // And the contrast that makes the case worth having: the same text with a
        // lookup that answers 0 instead of throwing is refused at 619-620. The
        // two faces are told apart only by what the lookup does, which is the
        // whole point of the type.
        let answered_zero = |agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            let _ = agent;
            Ok(0)
        };
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                held.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &answered_zero
            ),
            0
        );
    }

    /// `ExtractTexturesFromOldData` 660-696 and `SetOldData` 655-658.
    #[test]
    fn the_old_assets_textures_are_read_at_the_index_they_were_at() {
        let old = format!("textures 2\n0 {TEXTURE}\n1 {OTHER}\n");
        let parsed = extract_textures_from_old_data(Some(old.as_bytes()));
        assert_eq!(parsed.pairs, vec![(0, TEXTURE), (1, OTHER)]);
        // No old data is 663-665's empty dictionary and not a cut, so the two
        // figures come apart here: no pairs, and a mapping nothing stopped.
        let none = extract_textures_from_old_data(None);
        assert!(none.pairs.is_empty(), "663-665");
        assert!(
            none.established,
            "663-665 is no cut and exempts nothing twice"
        );
        // 679: a line after the count runs out is not a texture.
        let short = format!("textures 1\n0 {TEXTURE}\n1 {OTHER}\n");
        assert_eq!(
            extract_textures_from_old_data(Some(short.as_bytes())).pairs,
            vec![(0, TEXTURE)]
        );

        let (mut uploads, _, _) = begun();
        assert!(uploads.get(TRANSACTION).unwrap().old_data().is_none());
        uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .set_old_data(Some(old.into_bytes()));
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().old_textures().pairs,
            vec![(0, TEXTURE), (1, OTHER)]
        );
    }

    /// 598's `continue` jumps over 627's `textures--`, so a line that passes as a
    /// default, a zero id or the old asset's leaves the count where it was and
    /// every line after it is still read against the count the `textures` line
    /// set. The pin's own reason is its comment at 576 — "on current requiriment
    /// of full rigths assume old assets where accepted" — and the consequence is
    /// the pin's too.
    #[test]
    fn a_line_that_passes_without_asking_does_not_spend_the_count() {
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        let holds = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == AGENT && texture == TEXTURE {
                REQUIRED
            } else {
                0
            })
        };

        // 595 then 602: a default texture and a zero id both pass at 598 without
        // decrementing, so the count is still 1 when the next line is read and the
        // texture the agent does not hold is refused at 620. A port that decremented
        // at 598 would have run the count out, skipped this line whole and answered
        // the full mask — a wearable the pin refuses, accepted.
        for first in [
            format!("0 {}", DEFAULT_IDS[3]),
            "0 00000000-0000-0000-0000-000000000000".to_owned(),
        ] {
            let text = format!("textures 1\n{first}\n1 {OTHER}\n");
            assert_eq!(
                validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &nothing
                ),
                0,
                "{text:?}"
            );
        }

        // 596 the same: a texture the old asset carried at index 0 passes at 598
        // and leaves the count at 1, so index 1 is still read and still refused.
        let text = format!("textures 1\n0 {TEXTURE}\n1 {OTHER}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                text.as_bytes(),
                &OldTextures {
                    pairs: vec![(0, TEXTURE)],
                    established: true
                },
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0
        );

        // 627 is the other end of the same count, and the text with a lookup that
        // holds the second texture shows it: 624 narrows the total, 627 spends the
        // count and the loop ends. Drop 627's decrement and this answers 0 instead,
        // because the second line would be read once more against a count that
        // never ran out — which is what the two cases above measure from the other
        // side.
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                text.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &holds
            ),
            REQUIRED
        );
    }

    /// 596's `allowed.ContainsKey(id) && allowed[id] == tx` reads a
    /// `Dictionary<int, UUID>`, and 685's `result[id] = tx` replaces whatever a
    /// repeated index already held — so the **last** pair an old text read at an
    /// index is the one a new line is compared against, and an earlier pair at
    /// that index is not. Ferroan keys the pairs the same way, which also makes
    /// each line O(1) rather than a scan of the whole collection per line.
    #[test]
    fn the_old_textures_are_matched_at_the_index_the_last_pair_held() {
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };

        // An old asset that names two textures at one index. 685's dictionary
        // keeps the second; both pairs are read, in the order the text names them.
        let old = format!("textures 2\n0 {OTHER}\n0 {TEXTURE}\n");
        let pairs = extract_textures_from_old_data(Some(old.as_bytes()));
        assert_eq!(pairs.pairs, vec![(0, OTHER), (0, TEXTURE)]);

        // 596 with the pair the dictionary kept: the new text's texture is the old
        // asset's at that index, so it passes without asking.
        let kept = format!("textures 1\n0 {TEXTURE}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                kept.as_bytes(),
                &pairs,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff
        );

        // 596 with the pair 685 replaced: the index matches and the uuid does not,
        // so 602 asks, the agent holds nothing and 620 refuses. A port that
        // compared the collection rather than the entry at the index would let
        // this one pass and accept a wearable the pin refuses.
        let replaced = format!("textures 1\n0 {OTHER}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                replaced.as_bytes(),
                &pairs,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0
        );

        // And the index still has to be the one the pair was read at: the texture
        // the dictionary kept at another index is not the old asset's there.
        let other_index = format!("textures 1\n1 {TEXTURE}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                other_index.as_bytes(),
                &pairs,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0
        );
    }

    /// [`MAX_OLD_TEXTURES`] and `asset-xfer.old-textures`: an old asset's text is
    /// parsed to its end and only what is retained stops, so the figure the bound
    /// reports is the number the text really held and not the first line past it.
    ///
    /// The test's second half measures what being past the cap costs beyond that
    /// figure: a repeated index whose second assignment is among the dropped
    /// pairs, so the pair retained at that index is one 685 replaced, and the same
    /// pairs keyed as established and as the text produced them answer 596
    /// differently. It lands after the test's own readout assertion because it
    /// reports this id a second time, and the ring holds one line per id per
    /// [`ferroan_diag::RATE_INTERVAL`].
    ///
    /// The pin counts nothing. `ExtractTexturesFromOldData` (660-696) writes one
    /// entry per well-formed line into a `Dictionary<int, UUID>` whose size comes
    /// from the stored asset and not from the upload: 35 bytes is the shortest
    /// line that yields a pair — `0 `, a 32-character compact uuid and the
    /// newline — so a 6 MB text, the figure [`MAX_UPLOAD_BYTES`] puts on an
    /// upload and [`MAX_OLD_TEXT_BYTES`] now puts on the bytes of an old one this
    /// parse reads, yields 171,428 entries and the pin's collection is that large
    /// with no ceiling on it. The bound is on
    /// retention and not on time; the pin's own lookup at 596 is O(1) on a
    /// `Dictionary`, and the per-line scan that made *this* port's check
    /// quadratic is gone with the map.
    ///
    /// The boundary is measured at both ends, because the figure is fifteen times
    /// `AvatarWearable.MAX_WEARABLES` and not a measurement of anything: at the
    /// cap nothing is dropped and nothing is reported, and one pair past it the
    /// first 256 are retained whole and the readout carries 300.
    #[test]
    fn the_old_textures_past_the_cap_are_dropped_and_the_total_is_reported() {
        use crate::parcels::{limit_hits, limits_lock};
        let _guard = limits_lock();
        let reported = || limit_hits(ferroan_diag::ASSET_XFER_OLD_TEXTURES, "drop");

        // The compact spelling, witnessed rather than trusted: the same id as
        // `TEXTURE` with the hyphens out, and 35 bytes as a line.
        let compact = "abcdefabcdefabcdefabcdefabcdefab";
        assert_eq!(compact.len(), 32);
        assert_eq!(Uuid::parse_str(compact).unwrap(), TEXTURE);
        assert_eq!(
            format!("0 {compact}\n").len(),
            35,
            "the shortest line a pair can occupy, which is the figure the bound's arithmetic uses"
        );

        let before = reported();

        // One text of 300 well-formed pair lines, and the same text cut to the
        // cap. Both name the count first, so neither runs out of it.
        let mut whole = String::from("textures 300\n");
        for index in 0..300_u32 {
            whole.push_str(&format!("{index} {compact}\n"));
        }
        let at_cap: String = whole
            .lines()
            .take(MAX_OLD_TEXTURES + 1)
            .map(|line| format!("{line}\n"))
            .collect();

        // Exactly at the cap: retained whole, in the order the text names them,
        // and silent.
        let old = extract_textures_from_old_data(Some(at_cap.as_bytes()));
        assert_eq!(old.pairs.len(), MAX_OLD_TEXTURES);
        assert_eq!(old.pairs.first(), Some(&(0, TEXTURE)));
        assert_eq!(
            old.pairs.last(),
            Some(&((MAX_OLD_TEXTURES as i32) - 1, TEXTURE))
        );
        assert!(old.established, "the cap is the cap and not past it");
        assert_eq!(reported(), before, "a text at the cap reports nothing");

        // One past it: the same 256 pairs retained, and the readout carrying the
        // total the text really held rather than the bound that stopped it — which
        // is what the parse running to the end of the text is for.
        let old = extract_textures_from_old_data(Some(whole.as_bytes()));
        assert_eq!(old.pairs.len(), MAX_OLD_TEXTURES, "the cap holds");
        assert_eq!(old.pairs.first(), Some(&(0, TEXTURE)));
        assert_eq!(
            reported(),
            before + 1,
            "the bound reports once for the text and not once per line past it"
        );
        let readout = ferroan_diag::render();
        assert!(
            readout.contains(&format!(
                "limit {} hard drop configured={} observed=300 route={ROUTE}",
                ferroan_diag::ASSET_XFER_OLD_TEXTURES,
                MAX_OLD_TEXTURES
            )),
            "the readout carries the total the text held: {:?}",
            readout
                .lines()
                .filter(|line| line.contains(ferroan_diag::ASSET_XFER_OLD_TEXTURES))
                .collect::<Vec<_>>()
        );

        // **A repeated index spanning the cap**, which is the shape the two
        // figures come apart in. The text names index 0 twice, and 685's
        // `result[id] = tx` keeps the second while the retention keeps the first,
        // so past the cap the pair held at index 0 is one the old text has since
        // replaced. 596 comparing against it exempts a texture the old asset no
        // longer holds at that index and the wearable lands on it without the
        // inventory service ever being asked; [`OldTextures::established`] is what
        // closes that, the mapping not being the whole one, and the texture is
        // asked at 602 instead.
        //
        // The witness is the same pairs keyed both ways, because the flag is the
        // only thing between the two answers. This section reports the cap's id a
        // second time and lands after the readout assertion above for the reason
        // the two bounds are in separate tests: the ring holds one line per id per
        // `RATE_INTERVAL`, so a second reporter would take the first's line.
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        // Two pairs of the text are the repeat itself, so the fillers are the cap
        // less those two, and one more pair is what crosses it.
        let repeat = |fillers: u32| {
            let mut text = format!("textures {}\n", fillers + 2);
            text.push_str(&format!("0 {compact}\n"));
            for index in 1..=fillers {
                text.push_str(&format!("{index} {compact}\n"));
            }
            text.push_str(&format!("0 {OTHER}\n"));
            text
        };
        let before = reported();

        // At the cap: nothing dropped, the mapping established, and the index
        // keyed at the second assignment, which is 685's last write.
        let kept =
            extract_textures_from_old_data(Some(repeat(MAX_OLD_TEXTURES as u32 - 2).as_bytes()));
        assert!(
            kept.established,
            "two hundred and fifty-six pairs is the cap"
        );
        assert_eq!(kept.pairs.len(), MAX_OLD_TEXTURES);
        assert_eq!(kept.pairs[0], (0, TEXTURE));
        assert_eq!(kept.pairs[MAX_OLD_TEXTURES - 1], (0, OTHER));
        assert_eq!(reported(), before, "a text at the cap reports nothing");

        // One past it: the repeat is the pair the retention dropped. The text
        // still names it, 685 still applied it, and the mapping is not the whole
        // one, so nothing is exempted and the bound reports the total.
        let stale =
            extract_textures_from_old_data(Some(repeat(MAX_OLD_TEXTURES as u32 - 1).as_bytes()));
        assert!(
            !stale.established,
            "the dropped pair is an assignment 685 applied"
        );
        assert_eq!(stale.pairs.len(), MAX_OLD_TEXTURES);
        assert_eq!(
            stale.pairs[0],
            (0, TEXTURE),
            "the stale pair is the one the retention kept"
        );
        assert_eq!(reported(), before + 1, "reported once for the text");

        // The wearable naming the texture the old asset holds *first* at index 0.
        // Asked of a service holding nothing, 602-620 refuses it, and that is the
        // answer when a cut mapping is not trusted; the same wearable against the
        // same pairs keyed as established is exempted at 596 and returns the full
        // mask. That one call is the stale exemption the flag closes.
        let first = format!("textures 1\n0 {compact}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                first.as_bytes(),
                &stale,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0,
            "596 exempts nothing, because the mapping is not the whole one"
        );
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                first.as_bytes(),
                &OldTextures {
                    pairs: stale.pairs.clone(),
                    established: true,
                },
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff,
            "the same pairs keyed as established exempt the stale texture, which is \
             what the flag closes"
        );

        // And the established mapping does exempt, so the two calls above are not
        // a pair of refusals: this is the wearable naming the texture 685 kept.
        let second = format!("textures 1\n0 {OTHER}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                second.as_bytes(),
                &kept,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff,
            "596 exempts the texture 685 kept at the index"
        );
    }

    /// [`MAX_OLD_TEXT_BYTES`] and `asset-xfer.old-text-bytes`: the cost of the
    /// parse is the stored asset's length, and the ceiling is on the bytes and
    /// not on the lines, so what the cut costs is a pair the text names and the
    /// read never reaches. [`MAX_OLD_TEXTURES`] bounds what a text contributes
    /// and this bounds what it costs to read, and the two are kept apart here by
    /// naming fewer pairs than the cap's 256: the cut is then witnessed by the
    /// pairs the function returns and not by a readout figure. That is not
    /// fastidiousness — `ferroan_diag` pushes one ring line per limit id per
    /// [`ferroan_diag::RATE_INTERVAL`], sixty seconds, and suppresses the rest,
    /// so two tests of this module reporting one id would leave the second
    /// reading the first's line out of the readout. `asset-xfer.old-textures`
    /// belongs to the test above and `asset-xfer.old-text-bytes` to this one.
    ///
    /// Each of the two tests' second halves measures a repeated index spanning
    /// its own bound, which is the shape that turns a short mapping into a wrong
    /// one: the pair retained at the index is the one 685 replaced, and 596
    /// exempts on it a texture the old asset no longer holds there. Both land
    /// after the readout assertion of the test they are in, each reporting its
    /// own id a second time.
    ///
    /// The pin cuts nothing. `ExtractTexturesFromOldData` (660-696) decodes all
    /// of `m_oldData` (103) and walks every line of it, and `m_oldData` is the
    /// asset the item pointed at before the update
    /// (`AgentAssetsTransactions.cs` 200-202), so a resident whose saved assets
    /// grew the text of the one being replaced past the figure this route will
    /// itself upload has the whole of it decoded and walked on every wearable
    /// save. `asset.remote-body` (16 MiB) bounds a hypergrid hop and
    /// `http.asset-body` (50,000,000) a bake read, and neither is on this route.
    ///
    /// Two texts one filler line apart, and the pair the extra filler pushes
    /// across the ceiling is the pair the cut costs. Every figure is derived
    /// from the ceiling rather than written down twice: the fillers are 99 bytes
    /// and the tails 35, so `(ceiling - header) / filler` is how many fillers
    /// fit and `(ceiling - header) % filler` is what they leave for the tails,
    /// and both texts' lengths follow from that. A filler is a line of one
    /// field, which 681-684 skips, so 60,605 of them cost the parse their
    /// walking and nothing else.
    #[test]
    fn an_old_text_past_the_byte_ceiling_is_cut_and_the_cut_is_reported() {
        use crate::parcels::{limit_hits, limits_lock};
        let _guard = limits_lock();
        let bytes_reported = || limit_hits(ferroan_diag::ASSET_XFER_OLD_TEXT_BYTES, "drop");
        let pairs_reported = || limit_hits(ferroan_diag::ASSET_XFER_OLD_TEXTURES, "drop");

        // The header names a count the text cannot run out of. The filler is a
        // line of one field, and the tail is a pair line of the same 35 bytes
        // the test above measures.
        let header = "textures 1000000\n";
        let filler = format!("{}\n", "x".repeat(98));
        let tail = |index: i32| format!("{index} abcdefabcdefabcdefabcdefabcdefab\n");
        assert_eq!((header.len(), filler.len()), (17, 99));
        assert_eq!(tail(0).len(), 35, "the shortest line a pair can occupy");

        // What the ceiling leaves after the fillers, and how many whole tails
        // that is room for: the remainder is what straddles the cut.
        let room = MAX_OLD_TEXT_BYTES - header.len();
        let fillers = room / filler.len();
        let left = room % filler.len();
        let whole_tails = left / tail(0).len();
        let straddled = left % tail(0).len();
        assert!(
            whole_tails >= 1 && straddled > 0,
            "the ceiling leaves {left} bytes after {fillers} fillers: {whole_tails} \
             whole tails and {straddled} left over, so one more straddles the cut"
        );
        let tails = (0..=whole_tails as i32).map(tail).collect::<String>();
        assert_eq!(tails.len(), (whole_tails as usize + 1) * tail(0).len());

        let control = format!("{header}{}{tails}", filler.repeat(fillers - 1));
        let cut = format!("{header}{}{tails}", filler.repeat(fillers));
        assert!(
            control.len() <= MAX_OLD_TEXT_BYTES,
            "the control fits the ceiling: {} of {}",
            control.len(),
            MAX_OLD_TEXT_BYTES
        );
        assert!(
            cut.len() > MAX_OLD_TEXT_BYTES,
            "one filler more crosses it, so the boundary is measured where the \
             arithmetic puts it: {} past by {}",
            cut.len(),
            cut.len() - MAX_OLD_TEXT_BYTES
        );

        let before_bytes = bytes_reported();
        let before_pairs = pairs_reported();
        let wanted: Vec<(i32, Uuid)> = (0..=whole_tails as i32)
            .map(|index| (index, TEXTURE))
            .collect();

        // The control, one filler shorter: every tail the text names is a pair,
        // and nothing is cut, so the byte bound is silent.
        let old = extract_textures_from_old_data(Some(control.as_bytes()));
        assert_eq!(
            old.pairs, wanted,
            "the text under the ceiling yields every pair it names"
        );
        assert!(
            old.established,
            "a text under the ceiling is the whole mapping"
        );
        assert_eq!(
            bytes_reported(),
            before_bytes,
            "a text under the ceiling reports nothing under the byte id"
        );

        // The cut text, one filler longer: the ceiling falls inside the last
        // tail, its uuid field loses characters, 683's read refuses it and the
        // pair is gone — the text names it and the parse never reaches it. The
        // retention bound stays silent too, because the text names
        // `whole_tails + 1` pairs and not more than 256.
        let old = extract_textures_from_old_data(Some(cut.as_bytes()));
        assert_eq!(
            old.pairs,
            wanted[..wanted.len() - 1],
            "the cut costs the last pair the text named"
        );
        assert!(
            !old.established,
            "the cut is also an assignment the parse never walked, whether or not \
             it cost a pair"
        );
        assert_eq!(
            bytes_reported(),
            before_bytes + 1,
            "reported once for the cut"
        );
        assert_eq!(
            pairs_reported(),
            before_pairs,
            "and the retention bound is silent"
        );

        let readout = ferroan_diag::render();
        assert!(
            readout.contains(&format!(
                "limit {} hard drop configured={} observed={} route={ROUTE}",
                ferroan_diag::ASSET_XFER_OLD_TEXT_BYTES,
                MAX_OLD_TEXT_BYTES,
                cut.len()
            )),
            "the byte bound carries the text's true length and not the ceiling that \
             cut it: {:?}",
            readout
                .lines()
                .filter(|line| line.contains(ferroan_diag::ASSET_XFER_OLD_TEXT_BYTES))
                .collect::<Vec<_>>()
        );

        // **A repeated index spanning the cut**, which is the other half of what
        // the cut costs. Index 0 is assigned twice and the second assignment is
        // past the ceiling, so the parse never walks it: the pair retained at
        // index 0 is the one 685 replaced, and 596 comparing against that stale
        // pair exempts a texture the old asset no longer holds at that index. The
        // pair the text above loses is a cut ending inside a field; this is a cut
        // ending after a whole field, and it grants an exemption the whole text
        // would have superseded. Both are why the cut makes the mapping
        // unestablished and not merely short.
        //
        // The one-filler step and the derived arithmetic are the above section's
        // again, with the two tails' 70 bytes taken off the budget first. This
        // section reports the byte id a second time and lands after the readout
        // assertion above for the reason the two bounds are in separate tests: the
        // ring holds one line per id per `RATE_INTERVAL`, so a second reporter
        // would take the first's line.
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        let other = "0123456789abcdef0123456789abcdef";
        assert_eq!(Uuid::parse_str(other).unwrap(), OTHER);
        assert_eq!(
            format!("0 {other}\n").len(),
            tail(0).len(),
            "the second assignment occupies the same 35 bytes as the first, so the \
             arithmetic below does not move with it"
        );
        let repeat = |count: usize| {
            let mut text = String::from(header);
            text.push_str(&tail(0));
            text.push_str(&filler.repeat(count));
            text.push_str(&format!("0 {other}\n"));
            text
        };
        let budget = MAX_OLD_TEXT_BYTES - header.len() - 2 * tail(0).len();
        let fits = budget / filler.len();
        let under = repeat(fits);
        let over = repeat(fits + 1);
        assert!(
            under.len() <= MAX_OLD_TEXT_BYTES,
            "the control fits the ceiling: {} of {}",
            under.len(),
            MAX_OLD_TEXT_BYTES
        );
        assert!(
            over.len() > MAX_OLD_TEXT_BYTES,
            "one filler more crosses it: {} past by {}",
            over.len(),
            over.len() - MAX_OLD_TEXT_BYTES
        );

        let before_bytes = bytes_reported();

        // The control: both assignments read, nothing cut, the mapping established
        // and index 0 keyed at 685's last write.
        let kept = extract_textures_from_old_data(Some(under.as_bytes()));
        assert!(
            kept.established,
            "a text under the ceiling is the whole mapping"
        );
        assert_eq!(kept.pairs, vec![(0, TEXTURE), (0, OTHER)]);
        assert_eq!(
            bytes_reported(),
            before_bytes,
            "a text under the ceiling reports nothing under the byte id"
        );

        // The cut text: the second assignment is past the ceiling and never read,
        // so index 0 is retained at the texture 685 replaced.
        let stale = extract_textures_from_old_data(Some(over.as_bytes()));
        assert!(!stale.established, "the second assignment is past the cut");
        assert_eq!(
            stale.pairs,
            vec![(0, TEXTURE)],
            "the stale pair is the one the parse retained"
        );
        assert_eq!(
            bytes_reported(),
            before_bytes + 1,
            "reported once for the cut"
        );
        assert_eq!(
            pairs_reported(),
            before_pairs,
            "and the retention bound is silent, two pairs being nowhere near it"
        );

        // The wearable naming the texture the old asset holds *first* at index 0.
        // Asked of a service holding nothing, 602-620 refuses it, and that is the
        // answer when a cut mapping is not trusted; the same wearable against the
        // same pairs keyed as established is exempted at 596 and returns the full
        // mask. The one figure between the two is the flag.
        let wearable = format!("textures 1\n0 {TEXTURE}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                wearable.as_bytes(),
                &stale,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0,
            "596 exempts nothing, because the cut left a pair the text replaced"
        );
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                wearable.as_bytes(),
                &OldTextures {
                    pairs: stale.pairs.clone(),
                    established: true,
                },
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff,
            "the same pairs keyed as established exempt the stale texture, which is \
             what the flag closes"
        );

        // And the established mapping exempts what 685 kept, so the two calls
        // above are not a pair of refusals.
        let wearable_last = format!("textures 1\n0 {other}\n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                wearable_last.as_bytes(),
                &kept,
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &nothing
            ),
            0x7fff_ffff,
            "596 exempts the texture 685 kept at the index"
        );
    }

    /// The uuid field 592 and 683 both read, spelling for spelling, through the
    /// two functions that consume it. Both take the field from a whitespace
    /// split, so what reaches the parse is the field's own characters and not the
    /// padding around them. The accepted and refused sets are the recording's —
    /// `fixtures/xfer-upload/asset-upload.json`'s `uuid_spellings`, twenty-one
    /// spellings run through `new UUID(parts[1])` against the pinned assembly —
    /// and `tests/asset_upload_fixture.rs` compares all twenty-one against
    /// [`crate::objects::omv_uuid_parsed`] directly; these are the same spellings
    /// run through the machine, so a refusal is witnessed as a line 630-633 skips
    /// and not only as a `None`.
    #[test]
    fn a_uuid_field_is_read_by_both_texts_the_same_way() {
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        let holds = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == AGENT && texture == TEXTURE {
                REQUIRED
            } else {
                0
            })
        };

        // The compact spelling and both dashed cases are the pin's and read as the
        // same id, so a wearable naming one in either form is one wearable.
        let compact = "abcdefabcdefabcdefabcdefabcdefab";
        assert_eq!(Uuid::parse_str(compact).unwrap(), TEXTURE);
        for field in [
            compact.to_owned(),
            TEXTURE.to_string(),
            TEXTURE.to_string().to_uppercase(),
        ] {
            let text = format!("textures 1\n0 {field}\n");
            assert_eq!(
                validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &holds
                ),
                REQUIRED,
                "{field}"
            );
            assert_eq!(
                extract_textures_from_old_data(Some(text.as_bytes())).pairs,
                vec![(0, TEXTURE)],
                "{field}"
            );
        }

        // The padding `omv_uuid_parsed` trims never reaches either function: both
        // take the field from a whitespace split, which strips it first, so a
        // padded field and an unpadded one are the same line here. The helper
        // itself does take the padding, which is what the recording's
        // space-padded rows witness.
        let padded = format!("textures 1\n0   {TEXTURE}  \n");
        assert_eq!(
            validate_assets(
                asset_types::CLOTHING,
                padded.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                REQUIRED,
                &holds
            ),
            REQUIRED
        );
        assert_eq!(
            crate::objects::omv_uuid_parsed(&format!("  {TEXTURE}  ")),
            Some(TEXTURE)
        );

        // Braced and `urn:uuid:` are refused by the pin's constructor and by
        // `Uuid::parse_str` alike, and by `omv_uuid_parsed` because it accepts
        // only a field of exactly 32 or 36 characters. A refusal here is a line
        // 630-633 skips: the count is not spent, so a text whose only texture line
        // is one of these reads nothing and answers the full mask — the same
        // answer a default texture gets and for the opposite reason.
        for field in [
            format!("{{{TEXTURE}}}"),
            format!("urn:uuid:{TEXTURE}"),
            format!("urn:UUID:{TEXTURE}"),
        ] {
            assert!(crate::objects::omv_uuid_parsed(&field).is_none(), "{field}");
            let text = format!("textures 1\n0 {field}\n");
            assert_eq!(
                validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &nothing
                ),
                0x7fff_ffff,
                "{field}: nothing is asked, because nothing parsed"
            );
            assert!(
                extract_textures_from_old_data(Some(text.as_bytes()))
                    .pairs
                    .is_empty(),
                "{field}"
            );
        }

        // The one recorded divergence, and these two are Ferroan's answer today
        // and not the pin's. The constructor trims spaces and then takes the first
        // 36 characters when they are dashed and the first 32 when they are compact
        // hex, **over-length fields included**, so the pin reads both of these and
        // 630-633 does not skip them; `omv_uuid_parsed` accepts only a field of
        // exactly 32 or 36 characters and refuses both, so Ferroan skips the line.
        // [Q931](../../../docs/found/Q931.md) records the decision: the helper is
        // shared by three crates that read wire and database uuid text through it,
        // a truncating parse would widen what all of them accept, and no viewer
        // sends an over-length field. Revisiting it reddens these two assertions,
        // which is what they are for.
        for field in [format!("{TEXTURE}x"), format!("{compact}x")] {
            assert!(crate::objects::omv_uuid_parsed(&field).is_none(), "{field}");
            let text = format!("textures 1\n0 {field}\n");
            assert_eq!(
                validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &nothing
                ),
                0x7fff_ffff,
                "{field}: Ferroan skips the line the pin reads"
            );
        }
    }

    /// A padded texture line, over both texts and both figures: the pin's
    /// parameterless `Split()` (590 and 681) **preserves empty fields**, so a
    /// leading space shifts every field one place along and a run of separators
    /// inserts an empty one, and 592's `new UUID(parts[1])` or 593's
    /// `Convert.ToInt32(parts[0])` throws on whatever lands in the wrong slot.
    /// 630-633's per-line `catch` swallows the throw and skips the whole line
    /// without decrementing `textures`. `split_whitespace` drops the empty
    /// fields instead and the port reads the two real ones.
    ///
    /// This test witnesses the port's face only. The pin's is read from 590-594
    /// and 681-685 and **not measured**: the oracle's probe invokes
    /// `ValidateAssets` over the fixture's own texts, and a padded case would
    /// mean regenerating `fixtures/xfer-upload/asset-upload.json`, which is why
    /// the divergence is recorded rather than closed. See the paragraph on
    /// [`validate_assets`]' uuid field and
    /// [Q931](../../../docs/found/Q931.md).
    ///
    /// A trailing space alone reaches nothing on either side — it appends an
    /// empty field past `parts[1]`, which neither read looks at — so the padding
    /// that matters is a leading one or a run of separators between the two.
    #[test]
    fn a_padded_texture_line_is_read_where_the_pin_skips_it() {
        let holds_nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };
        let validate = |text: &str| {
            validate_assets(
                asset_types::CLOTHING,
                text.as_bytes(),
                &OldTextures::none(),
                Uuid::nil(),
                AGENT,
                0x7fff_ffff,
                &holds_nothing,
            )
        };

        // A leading space. The pin's fields are `["", "0", "<uuid>"]`, so 592
        // reads `"0"` as the uuid and throws; the port's are `["0", "<uuid>"]`
        // and it reads both. 660-696 and 546-637 over the same text.
        let leading = format!("textures 1\n 0 {TEXTURE}\n");
        assert_eq!(
            extract_textures_from_old_data(Some(leading.as_bytes())).pairs,
            vec![(0, TEXTURE)],
            "681-685: the port contributes the pair the pin's skipped line costs `allowed`"
        );
        assert_eq!(
            validate(&leading),
            0,
            "619-620 refuses the wearable whose one texture line the pin skips, \
             where the pin's `textures` stays at 1 and 636 returns the full mask"
        );

        // A run of separators between the two figures, which is the shape that
        // puts `""` in `parts[1]` itself.
        let run = format!("textures 1\n0  {TEXTURE}\n");
        assert_eq!(
            extract_textures_from_old_data(Some(run.as_bytes())).pairs,
            vec![(0, TEXTURE)],
            "the same line with the empties between the figures reads the same"
        );
        assert_eq!(validate(&run), 0, "and is refused the same way");

        // The same text unpadded: the pair is read and the wearable is refused
        // for the texture and not for the padding. This is the figure both sides
        // agree on, and the control the two above are read against.
        let plain = format!("textures 1\n0 {TEXTURE}\n");
        assert_eq!(
            extract_textures_from_old_data(Some(plain.as_bytes())).pairs,
            vec![(0, TEXTURE)]
        );
        assert_eq!(validate(&plain), 0, "the control: refused for the texture");
    }

    /// `RequestUpdateInventoryItem` 341-389's three outcomes and the fourth
    /// [`MAX_UPLOAD_BYTES`] adds.
    #[test]
    fn a_held_update_writes_now_waits_completes_or_stores_nothing() {
        let item = || HeldItem {
            id: OTHER,
            name: "shirt".to_owned(),
            description: String::new(),
            asset_type: asset_types::CLOTHING,
            asset_id: Uuid::nil(),
        };

        // 368-375: the upload has begun, so FullID is not zero and the item is
        // written under the asset id the transfer will land on.
        let (mut uploads, full_id, _) = begun();
        let held = uploads
            .get_mut(TRANSACTION)
            .unwrap()
            .request_update_item(item());
        assert_eq!(held, Held::StoreWithAssetId(full_id));
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().held_item().unwrap().id,
            OTHER
        );
        assert_eq!(
            uploads.get(TRANSACTION).unwrap().name(),
            "shirt",
            "346: the item's name becomes the asset's"
        );

        // 382-383 with a zero FullID: held, and nothing written.
        let mut fresh = Uploaders::default();
        let held = fresh
            .request_xfer_uploader(TRANSACTION, 0)
            .unwrap()
            .request_update_item(item());
        assert_eq!(held, Held::Held);

        // 361-364: the transfer is already over, so the whole of
        // `CompleteItemUpdate` runs now.
        let mut done = Uploaders::default();
        {
            let uploader = done.request_xfer_uploader(TRANSACTION, 0).unwrap();
            uploader
                .start_upload(full_id, asset_types::CLOTHING, AGENT, b"abc", false, false)
                .unwrap();
            uploader
                .send_complete_message()
                .expect("3 bytes of inline data, under the ceiling");
        }
        let held = done
            .get_mut(TRANSACTION)
            .unwrap()
            .request_update_item(item());
        assert_eq!(held, Held::Complete);

        // A datagram refused at the ceiling: the transaction is ineligible for
        // storage as well as for completion, so the item is not written under an
        // id whose bytes were never accepted and nothing is held for it. Poisoned
        // here through the request's own `AssetData`, the ceiling's second door;
        // the chunked one is
        // `a_refused_chunk_makes_the_transaction_unable_to_complete`.
        let mut poisoned = Uploaders::default();
        {
            let uploader = poisoned.request_xfer_uploader(TRANSACTION, 0).unwrap();
            let data = vec![9u8; MAX_UPLOAD_BYTES + 1];
            assert!(
                matches!(
                    uploader.start_upload(
                        full_id,
                        asset_types::CLOTHING,
                        AGENT,
                        &data,
                        false,
                        false
                    ),
                    Err(Refusal::TooLarge { .. })
                ),
                "the request is the one the ceiling refused"
            );
        }
        let held = poisoned
            .get_mut(TRANSACTION)
            .unwrap()
            .request_update_item(item());
        assert_eq!(held, Held::Poisoned);
        assert!(
            poisoned.get(TRANSACTION).unwrap().held_item().is_none(),
            "nothing is held for a transaction that cannot store"
        );
        assert_eq!(
            poisoned.get(TRANSACTION).unwrap().name(),
            "",
            "346 never ran, so the item's name never became the asset's"
        );
    }

    /// `IsLibraryTexture` 537-544 on its own, the way the pin's static sibling
    /// is a plain unit test (532-536).
    #[test]
    fn a_library_texture_needs_the_owners_own_full_rights() {
        const LIBRARY: Uuid = uuid::uuid!("dedede00-0000-0000-0000-000000000000");
        let full = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == LIBRARY && texture == TEXTURE {
                0x7fff_ffff
            } else {
                0
            })
        };
        // The library owner holds it with the mask but not with every bit a
        // caller might require.
        let partial = |agent: Uuid, texture: Uuid| -> Result<u32, PermissionsUnavailable> {
            Ok(if agent == LIBRARY && texture == TEXTURE {
                0x0000_0017
            } else {
                0
            })
        };
        assert_eq!(
            is_library_texture(TEXTURE, LIBRARY, 0x17, &full),
            Some(true)
        );
        assert_eq!(
            is_library_texture(TEXTURE, LIBRARY, 0x18, &partial),
            Some(false),
            "543: every bit of the mask must be there"
        );
        assert_eq!(
            is_library_texture(TEXTURE, LIBRARY, 0x17, &partial),
            Some(true)
        );
        assert_eq!(is_library_texture(OTHER, LIBRARY, 0x17, &full), Some(false));
        assert_eq!(
            is_library_texture(TEXTURE, Uuid::nil(), 0x17, &full),
            Some(false),
            "539: a zero library owner is no library at all"
        );
        assert_eq!(
            is_library_texture(TEXTURE, LIBRARY, 0x17, &|_, _| Ok(0)),
            Some(false),
            "542: nothing held answers 0"
        );
        // 542 throws instead, and the rule cannot answer: the throw leaves
        // `IsLibraryTexture` for 630-633 to swallow, so the line is skipped and
        // not refused.
        assert_eq!(
            is_library_texture(TEXTURE, LIBRARY, 0x17, &|_, _| Err(PermissionsUnavailable)),
            None,
            "630-633"
        );
    }

    /// [fixtures/friends/dotnet-parse.json](../../../fixtures/friends/dotnet-parse.json)
    /// — the twenty integer spellings the pin answers `Int32.TryParse` and
    /// `Convert.ToInt32` over, recorded at the revision this port names. Included
    /// rather than restated because the four reads below are the reads the fixture
    /// measures, and a test carrying its own copy of the twenty answers would not
    /// redden when `cargo xtask friends parse-generate` regenerated them at a
    /// moved pin.
    const PARSE_FIXTURE: &str = include_str!("../../../fixtures/friends/dotnet-parse.json");
    const PARSE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// The fixture's document at the revision, and its twenty cases.
    fn recorded_integer_cases() -> Vec<serde_json::Value> {
        let document: serde_json::Value =
            serde_json::from_str(PARSE_FIXTURE).expect("the dotnet-parse fixture parses");
        assert_eq!(
            document["revision"].as_str(),
            Some(PARSE_PIN),
            "the answers are the pin's at the revision this port records"
        );
        let cases = document["integer_cases"]
            .as_array()
            .unwrap_or_else(|| panic!("the recorded integer spellings"));
        assert_eq!(cases.len(), 20, "every recorded spelling compared");
        cases.clone()
    }

    /// 586 and 677 both read the `textures N` count with `Convert.ToInt32`, and
    /// both read it with `rest.trim().parse::<i32>()`. The strip is the
    /// divergence and it is Ferroan's, not the pin's: .NET's `NumberStyles.Integer`
    /// allows U+0009 through U+000D and U+0020 and nothing else, while
    /// `str::trim` strips every character `char::is_whitespace` counts. Of the
    /// twenty recorded spellings **seven** answer differently — the four Unicode
    /// whitespace ones (`nbsp-leading`, `nbsp-trailing`, `nel-leading`,
    /// `figure-space-trailing`) were taken here and refused at the pin, and the
    /// three trailing-NUL ones (`trailing-nul`, `double-nul`, `space-then-nul`)
    /// were refused here and taken at the pin — and `ferroan_services::parse_i32`
    /// is the port both answers come from. This drives all twenty through **both**
    /// count reads, under both cultures the fixture probed.
    ///
    /// A spelling is fed as the count line of a text with exactly one well-formed
    /// texture line under it, so the count's answer is observable twice: as the
    /// pairs the old-texture read keeps, and as the mask `validate_assets` answers
    /// when the one texture is one the agent holds nothing of. A count the pin
    /// took and that is positive reads the line and spends one; a count the pin
    /// refused, or took as zero or less, never reads it. `tab-nl-padded-plus` is
    /// the one spelling carrying a newline; the text's own `split('\n')` consumes
    /// it on both sides and .NET strips a trailing newline either way, so the
    /// recorded answer is the answer to the text this builds.
    #[test]
    fn a_texture_count_is_read_as_the_pins_integer_parser_reads_it() {
        const REQUIRED: u32 = 0x0000_0017;
        let nothing =
            |_agent: Uuid, _texture: Uuid| -> Result<u32, PermissionsUnavailable> { Ok(0) };

        for case in recorded_integer_cases() {
            let label = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("a label: {case}"));
            let spelling = case["spelling"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: the spelling"));
            for (culture, answer) in [
                ("invariant", &case["answers"]["invariant"]),
                ("en-us", &case["answers"]["en_us"]),
            ] {
                let ok = answer["ok"]
                    .as_bool()
                    .unwrap_or_else(|| panic!("{label}/{culture}: the pin's answer"));
                let value = answer["value"]
                    .as_i64()
                    .unwrap_or_else(|| panic!("{label}/{culture}: the pin's value"));
                // A negative count opens no line either, `textures <= 0` at 546
                // and the pin's own test at 588.
                let taken = ok && value > 0;
                let what = format!("{spelling:?} ({label}/{culture})");

                let old = format!("textures {spelling}\n0 {TEXTURE}\n");
                let OldTextures { pairs, .. } =
                    extract_textures_from_old_data(Some(old.as_bytes()));
                assert_eq!(
                    pairs.len(),
                    usize::from(taken),
                    "{what}: 681-685's read kept {} pair(s) where the pin's count of \
                     {value}{}",
                    pairs.len(),
                    if taken { "" } else { " opens none" }
                );

                let text = format!("textures {spelling}\n0 {OTHER}\n");
                let mask = validate_assets(
                    asset_types::CLOTHING,
                    text.as_bytes(),
                    &OldTextures::none(),
                    Uuid::nil(),
                    AGENT,
                    REQUIRED,
                    &nothing,
                );
                assert_eq!(
                    mask,
                    if taken { 0 } else { 0x7fff_ffff },
                    "{what}: 602-620 answers 0 for a texture the count opens and the \
                     agent holds nothing of"
                );
            }
        }
    }

    /// 593 and 684 read the index field with the same `Convert.ToInt32`, and the
    /// field arrives from a split that leaves a trailing NUL in it where .NET's
    /// parameterless `Split()` does not split one out.
    ///
    /// The six spellings named here carry no whitespace character at all, under
    /// `char::is_whitespace` and under .NET's strip alike, so the field reaches
    /// the parse unchanged on both sides and the integer read is the only read
    /// that can differ; a spelling carrying whitespace would be moved by the
    /// split first and the recorded answer would no longer be the answer to the
    /// text this builds. Each is fed as the index of an old text's one texture
    /// line, so the pin's answer is observable as the pair's index or as the
    /// line's absence.
    #[test]
    fn a_texture_index_is_read_as_the_pins_integer_parser_reads_it() {
        const UNSTRIPPED: [&str; 6] = [
            "plain",
            "trailing-nul",
            "double-nul",
            "leading-nul",
            "file-separator-leading",
            "unit-separator-trailing",
        ];
        let mut seen = Vec::new();
        for label in UNSTRIPPED {
            let case = recorded_integer_cases()
                .into_iter()
                .find(|case| case["label"].as_str() == Some(label))
                .unwrap_or_else(|| panic!("{label} is among the recorded spellings"));
            let spelling = case["spelling"]
                .as_str()
                .unwrap_or_else(|| panic!("{label}: the spelling"));
            assert!(
                !spelling.contains(char::is_whitespace),
                "{spelling:?} ({label}): a split moves a field carrying whitespace, so the \
                 recorded answer is not the answer to the text this builds"
            );
            let answer = &case["answers"]["invariant"];
            let ok = answer["ok"]
                .as_bool()
                .unwrap_or_else(|| panic!("{label}: the pin's answer"));
            let value = answer["value"]
                .as_i64()
                .unwrap_or_else(|| panic!("{label}: the pin's value"));
            assert!(
                (i32::MIN as i64..=i32::MAX as i64).contains(&value),
                "{label}: the index this reads is an i32 and {value} is not one"
            );

            let old = format!("textures 1\n{spelling} {TEXTURE}\n");
            let OldTextures { pairs, .. } = extract_textures_from_old_data(Some(old.as_bytes()));
            if ok {
                assert_eq!(
                    pairs,
                    vec![(value as i32, TEXTURE)],
                    "{spelling:?} ({label}): 684's index is what the pin's \
                     Convert.ToInt32 read"
                );
            } else {
                assert!(
                    pairs.is_empty(),
                    "{spelling:?} ({label}): 689's catch skipped this line at the pin and \
                     the port read an index it threw on"
                );
            }
            seen.push(label);
        }
        assert_eq!(
            seen.len(),
            UNSTRIPPED.len(),
            "every named spelling compared"
        );
    }
}
