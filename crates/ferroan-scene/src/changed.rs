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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/World/Media/Moap/MoapModule.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `changed` mask values of LSL's `changed(integer mask)` event, and the
//! write that raises each one (Q848, P4.20e).
//!
//! The pin declares the fifteen flags in one `[Flags] enum Changed : uint`
//! (`SceneObjectPart.cs` 47–65 at Pin10 `7dbaf74dd6`) and a part fires
//! `TriggerScriptChangedEvent` from the setter that applied the write
//! (`SceneObjectPart.cs` 4751–4756), so one write fires one event carrying the
//! flags that write changed and no others. `UpdateTextureEntry` is the clearest
//! statement of that rule: it accumulates `Changed.TEXTURE` and `Changed.COLOR`
//! into one local as it compares the faces, returns without firing when the
//! local is still zero, and fires the accumulated mask once when the entry was
//! written (`SceneObjectPart.cs` 5295–5384, and its `Primitive.TextureEntry`
//! overload at 5390–5413 with `GetDirtyFlags`'s RGBA bit in place of the
//! per-face compare).
//!
//! This module names the five flags the appearance and media writes raise. The
//! six an earlier row already raised keep the private constant beside their own
//! raiser — moving those would churn files this row does not own, and
//! `CHANGED_OWNER` is declared once per raiser on purpose. `INVENTORY` is
//! declared twice since Q897, and its second copy is a module constant rather
//! than an associated one: two associated constants of one inherent `impl Scene`
//! collide however far apart the modules declaring them are. `CHANGED_OWNER`
//! escapes that because only one of its three declarations is associated. Q897
//! added the third raiser, `frame/scene_rez_new_script.rs`, so the flag now
//! stands in three files: `frame/scene_object_owner.rs` and
//! `frame/scene_rez_new_script.rs` hold it as module constants and
//! `frame/scene_script_attach.rs` as the associated one. The
//! list below carries all fifteen with both halves so the two are read as one
//! vocabulary:
//!
//! - `INVENTORY` 1 — `AddInventoryItem`'s not-allowed-drop branch
//!   (`SceneObjectPartInventory.cs` 1097–1105); the region raises it from
//!   `frame/scene_inventory_edits.rs` on a removal and from
//!   `frame/scene_rez_new_script.rs` on Q897's add, the second raiser holding the
//!   value as a module constant and not an associated one.
//! - `COLOR` 2 — [`CHANGED_COLOR`], raised with [`CHANGED_TEXTURE`] below.
//! - `SHAPE` 4 — [`CHANGED_SHAPE`], from `UpdateShape`'s unconditional trigger
//!   (`SceneObjectPart.cs` 5240).
//! - `SCALE` 8 — `frame.rs`'s `CHANGED_SCALE`, on the scale setter the pin fires
//!   at `SceneObjectPart.cs` 1273.
//! - `TEXTURE` 16 — [`CHANGED_TEXTURE`], raised with [`CHANGED_COLOR`].
//! - `LINK` 32 — `frame.rs`'s `CHANGED_LINK`, through `link::LslFire`.
//! - `ALLOWED_DROP` 64 — `AddInventoryItem`'s allowed-drop branch, carrying the
//!   added item's key (`SceneObjectPartInventory.cs` 1102). No raiser yet: the
//!   pin's `llAllowInventoryDrop` sets the flag and fires nothing
//!   (`LSLSystemAPI.cs` 5692–5699), and the region's inventory adds carry no
//!   allowed-drop decision to read. `docs/found/Q848.md` records the gap.
//! - `OWNER` 128 — `frame/scene_object_owner.rs`,
//!   `frame/scene_script_attach.rs` and `frame/scene_rez_new_script.rs`, each
//!   beside its own raiser.
//! - `REGION` 256 and `TELEPORT` 512 — Q236 (P4.1f), from
//!   `PhloxExecutionScheduler.ArrivalChange` on the crossing channel; neither
//!   rides `Scene::post_part_changed`.
//! - `REGION_RESTART` 1024 — `region_start.rs`'s `REGION_START_ARRIVAL`, on the
//!   arrival channel rather than a part post.
//! - `MEDIA` 2048 — [`CHANGED_MEDIA`], from `MoapModule.SetMediaEntry`
//!   (`MoapModule.cs` 200, and its two siblings at 446 and 531).
//! - `MATERIAL` 4096 — [`CHANGED_MATERIAL`], from the two script-engine
//!   `SetPartRenderMaterial` raisers (`LSL_Api.cs` 21901,
//!   `LSLSystemAPI.cs` 19887), each behind a write that changed something. The
//!   legacy `Material` property setter (`SceneObjectPart.cs` 1806) fires none,
//!   so `AppearanceEdit::Material` raises none either.
//! - `ANIMATION` 16384 — `ScenePresence.SendScriptChangedEventToAttachments`
//!   (`ScenePresence.cs` 6257–6269) from the two default-animation arms of
//!   `ScenePresenceAnimator` (222 and 237), posted to every part of every worn
//!   attachment. No raiser yet: the region's default-animation change happens
//!   in `animation.rs` and `motion.rs`, which hold neither the scene nor the
//!   wearer's attachment list. `docs/found/Q848.md` records the gap.
//! - `POSITION` 32768 — `frame.rs`'s `CHANGED_POSITION`, through
//!   `link::LslFire`, from the pin's `OffsetPosition` setter
//!   (`SceneObjectPart.cs` 969).
//!
//! A mask is a bit set, never a sequence: the pin fires one event per write with
//! the bits that write changed OR-ed together, and a script's `changed` handler
//! tests the bits it cares about. Two flags from one write therefore arrive as
//! one post carrying both, as `UpdateTextureEntry`'s accumulated local does.

/// `Changed.COLOR` (`SceneObjectPart.cs` 51): a face's RGBA differs.
///
/// The pin raises it only from the texture-entry writes, never from a colour
/// write that left the entry unchanged — `UpdateTextureEntry` returns before
/// firing when its accumulated flags are zero (`SceneObjectPart.cs` 5369), so a
/// `llSetColor` that stores the value the face already carried fires nothing.
pub(crate) const CHANGED_COLOR: i32 = 2;

/// `Changed.SHAPE` (`SceneObjectPart.cs` 52): the shape block was written.
///
/// `UpdateShape` fires this unconditionally, ahead of `ScheduleFullUpdate`
/// (`SceneObjectPart.cs` 5239–5241), and the pin's own comment records why it
/// does not compare first: a script in a child prim re-issues
/// `llSetPrimitiveParams(PRIM_TYPE)` every few seconds, which keeps autoreturn
/// away. So a shape edit that stores the fields it already held still fires.
pub(crate) const CHANGED_SHAPE: i32 = 4;

/// `Changed.TEXTURE` (`SceneObjectPart.cs` 54): a face's texture id, or any of
/// the eleven other per-face fields, differs.
///
/// The pin's compare covers `TextureID` plus Bump, Fullbright, Glow,
/// MediaFlags, OffsetU, OffsetV, RepeatU, RepeatV, Rotation, Shiny and
/// TexMapType, and folds all of them into this one flag
/// (`SceneObjectPart.cs` 5336, 5353–5365).
pub(crate) const CHANGED_TEXTURE: i32 = 16;

/// `Changed.MEDIA` (`SceneObjectPart.cs` 61): the face's media entry was
/// written.
///
/// `SetMediaEntry` fires this after the write, unconditionally
/// (`MoapModule.cs` 191–200); its only early return is a clear with no media
/// list to clear, which writes nothing. Parcel media has no part, so the
/// parcel-media command path has nothing to ride.
pub(crate) const CHANGED_MEDIA: i32 = 2048;

/// `Changed.MATERIAL` (`SceneObjectPart.cs` 62): the face's glTF render
/// material was written.
///
/// Both pin raisers sit behind the write that changed something
/// (`LSL_Api.cs` 21896–21902, `LSLSystemAPI.cs` 19885–19887), so a render
/// material that names the material the face already carries fires nothing.
pub(crate) const CHANGED_MATERIAL: i32 = 4096;
