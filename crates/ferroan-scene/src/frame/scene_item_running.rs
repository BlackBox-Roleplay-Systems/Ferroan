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
// Cite PhloxEngine.cs 1–29.
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (SetItemRunningFlag 1000-1008. This file is the frame's entry to it:
//     the local-id keying at 1000-1002 and the return for a session with no
//     part. The body, 1003-1007, is ported in StoredScene::set_item_running,
//     whose file header carries the grant below.)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q878's running-flag door: the frame half of `SetItemRunningFlag`
//! (`PhloxEngine.cs` 1000-1008 at Pin10 `7dbaf74dd6`), reached from the
//! script thread through [`ferroan_scripting::SceneBridge::set_item_running`]
//! and [`crate::frame::Request::SetItemRunningFlag`].
//!
//! The pin's engine owns the item's stored Running flag — the word the
//! viewer's checkbox and `llSetScriptState` persist — and its scheduler
//! pushes it off or on at the three acts that move a script's running state:
//! `TerminateWithError`'s kill (`PhloxExecutionScheduler.cs` 3463),
//! `ResetNow`'s crashed arm (866) and the restore of a stopped row (488,
//! whose own comment at 485-489 records that the region database never stores
//! the flag, so the row comes out of the database at the default and the pin
//! writes it off again to agree with the saved engine choice). Ferroan wrote
//! those three acts on the session alone, which left the inventory row reading
//! running while the session was correctly frozen — the gap
//! `crates/ferroan-scripting/entries/script-lifecycle-p4-g12-12a-q799.md`
//! names as the scene's half.
//!
//! The write itself is [`StoredScene::set_item_running`]'s, in the store
//! because the store is what holds the row: this file is the frame's entry to
//! it, the same split
//! [`StoredScene::set_item_grant`] and `frame/scene_permissions.rs` take. The
//! pin's three guards and its two endings are the store's, cited there; what
//! is here is the one thing only the frame can answer, which is the local id.
//!
//! `None` is a session with no part: a restore the region's restart carried no
//! routing for, and a part the scene no longer holds. The pin meets the same
//! case as `m_Scene?.GetSceneObjectPart(localId)` answering null (1002) and
//! returns without writing (1004), so `None` writes nothing here either and
//! the reply still lands — the flag is not the session's business, and a
//! session whose act happened is not un-happened by the row it could not read.
//!
//! Nothing is posted and no viewer is told. The pin ends the write with
//! `ForceInventoryPersistence` and `HasGroupChanged = true` (1006-1007) and
//! schedules no update, and the store's counterpart of the persistence call is
//! the persistence stamp (D222's reading, docs/found/Q496.md); the group flag
//! has no aggregate here to flip. The flag is not part of the part's update
//! block, so the block is not revised either, which is why a script the owner
//! stops does not put the object's own update on the wire.

use super::*;

impl Scene {
    /// One script item's stored Running flag written to the value the
    /// script's act left it at (Q878, P4.G12.12a1).
    ///
    /// [`Self::scene_controls_release`] and [`Self::scene_controls_retake`]
    /// take the item alone, because the pin's holder scan reads the record and
    /// the avatars and not the part; this takes the part's local id, because
    /// `SetItemRunningFlag` is keyed by one (1000-1002) and the script thread
    /// resolves it at the start the way the frame's scene-call handler does
    /// (Q372's review FIX). The id rides on the session, not on an owner, so
    /// no owner is asked for here.
    pub(super) fn scene_set_item_running(&self, local: Option<u32>, item: Uuid, running: bool) {
        let Some(local) = local else {
            return;
        };
        self.objects.set_item_running(local, item, running);
    }
}
