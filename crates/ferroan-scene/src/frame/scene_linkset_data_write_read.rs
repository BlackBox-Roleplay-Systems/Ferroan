// Copyright (c) 2015, InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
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
// Cite LSLSystemAPI.cs 1–7 and 9–37 and PhloxEngine.cs 1–29. The full Halcyon
// terms are also in licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The Q440 linkset data bindings: the five `llLinksetData*` scene calls
//! and the `linkset_data` fan-out the write and the reset post.
//!
//! The row's busy-file rule puts these `impl Scene` methods here and not in
//! `frame.rs`: frame.rs's only edits for them are the `mod` line beside
//! `mod scene_state;`, the five `SCENE_*` imports, and the five dispatch
//! arms in `scene_call`. The store's rules — the pin's answer codes, the
//! lazy store creation, the stamps and the link merge — are the Q440 block
//! in `crate::stored_scene`, over [`LinksetStore`](crate::linkset_store::LinksetStore);
//! the event's shape is `ferroan_scripting`'s [`LinksetDataPost`].
//!
//! The pin's bodies are the Phlox shim's `LSLSystemAPI.cs` 17112-17117
//! (`llLinksetDataAvailable`), 17119-17124 (`llLinksetDataCountKeys`),
//! 17126-17131 (`llLinksetDataRead`), 17156-17183
//! (`llLinksetDataWrite`) and 17244-17255 (`llLinksetDataReset`) at Pin10
//! 7dbaf74dd6, with the fan-out at `PostLinksetData` 17147-17154 and
//! `PhloxEngine.cs` 2070-2088 (`PostObjectLinksetDataEvent`) and
//! 2022-2058 (`DrainPrimLane`). Nothing on this row is viewer-visible: the
//! stage-2 plan's section 3 says so, and no handler here offers a script
//! effect or schedules an update.

use crate::stored_scene::{LinksetPost, LinksetWriteAnswer};
use ferroan_diag::{SCRIPT_LINKSET_DATA_FANOUT, SCRIPT_LINKSET_DATA_POST};
use ferroan_scripting::{LinksetDataPost, POST_LINKSET_BYTES};

use super::*;

/// The items one `linkset_data` event may reach (Q440), the fan-out's count
/// bound beside [`POST_LINKSET_BYTES`]'s two text bounds. 4,096 is the
/// region's script capacity at one instant — `script.region-held`'s 64 held
/// scripts times `script.event-queue`'s 64 queued events, and a `linkset_data`
/// is an ordinary event, the kind the pin drops past that depth while it keeps
/// `ON_REZ`, `STATE_ENTRY`, `STATE_EXIT` and `TIMER` (`OverflowsQueueLimit`,
/// `PhloxExecutionScheduler.cs` 1995-1997 at Pin10) — so a walk past it offers
/// the event to a region that cannot hold the offers: the command channel takes
/// 64 (`script.command-queue`) and refuses the rest, one readout per refusal
/// and one line for the whole event carrying the count of them, and the walk
/// reads every part's script-item ids — cloning neither the part nor its
/// inventory — however many of its items are refused. The pin caps no count
/// (`PhloxEngine.cs` 2070-2088 walks `group.Parts` and posts to every LSL item
/// of each), so this is Ferroan's own bound, reported on
/// `script.linkset-data-fanout`, and the event is dropped rather than cut —
/// [`docs/limits/script.linkset-data-fanout.md`](../../../../docs/limits/script.linkset-data-fanout.md)
/// holds the row and the arithmetic.
pub(crate) const LINKSET_DATA_FANOUT: usize = 4_096;

impl Scene {
    /// `llLinksetDataAvailable` (Q440): the pin's body at
    /// `LSLSystemAPI.cs` 17112-17117 — a null host answers
    /// `LinksetDataLimit` (17110), `LinksetData.LINKSETDATA_MAX`
    /// (131072, `LinksetData.cs` 15), and a live store answers the Phlox
    /// `Free` extension over `BytesFree`. The store's rules are the Q440
    /// block in `crate::stored_scene`; the null host is the missing part
    /// the bridge's owner resolves to nothing.
    pub(super) fn scene_linksetdata_available(&self, call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Int(
            self.objects
                .linkset_available(self.scene_owner_local(&call.owner)),
        ))
    }

    /// `llLinksetDataCountKeys` (Q440): the pin's body at 17119-17124 — a
    /// null host answers 0, and a live store the store's own `Count`
    /// (`LinksetData.cs` 52-58).
    pub(super) fn scene_linksetdata_count_keys(&self, call: &SceneCall) -> SceneAnswer {
        SceneAnswer::Value(SceneValue::Int(
            self.objects
                .linkset_count_keys(self.scene_owner_local(&call.owner)),
        ))
    }

    /// `llLinksetDataRead` (Q440): the pin's body at 17126-17131 — a null
    /// host, a null store or a null/empty name answers the empty text, and
    /// a live store the stored value, the empty text for a key it does not
    /// hold.
    pub(super) fn scene_linksetdata_read(&self, call: &SceneCall) -> SceneAnswer {
        let Some(name) = call.args.texts.first() else {
            // The generated arm checked the marker's counts before the
            // bridge ran; a call without its name is the shape that check
            // cannot produce.
            return SceneAnswer::Failed("llLinksetDataRead arrived without its name".into());
        };
        let name = String::from_utf8_lossy(name);
        SceneAnswer::Value(SceneValue::Text(
            self.objects
                .linkset_read(self.scene_owner_local(&call.owner), &name)
                .into_bytes(),
        ))
    }

    /// `llLinksetDataWrite` (Q440): the pin's body at 17156-17183 — the
    /// empty name's `ENOKEY`, the empty value's delete, the lazy store and
    /// the `AddOrUpdate` under the Phlox extension's SL code map are all
    /// the Q440 block in `crate::stored_scene`; a 0 posts `linkset_data`
    /// and the fan-out below carries it.
    pub(super) fn scene_linksetdata_write(&self, call: &SceneCall) -> SceneAnswer {
        let (Some(name), Some(value)) = (call.args.texts.first(), call.args.texts.get(1)) else {
            // The generated arm checked the marker's counts before the
            // bridge ran; a call without its texts is the shape that check
            // cannot produce.
            return SceneAnswer::Failed(
                "llLinksetDataWrite arrived without its name or value".into(),
            );
        };
        let name = String::from_utf8_lossy(name);
        let value = String::from_utf8_lossy(value);
        let answer: LinksetWriteAnswer =
            self.objects
                .linkset_write(self.scene_owner_local(&call.owner), &name, &value);
        if let Some(post) = answer.posted {
            self.fan_out_linkset_data(post, &name, &value);
        }
        SceneAnswer::Value(SceneValue::Int(answer.code))
    }

    /// `llLinksetDataReset` (Q440): the pin's body at 17244-17255 — a null
    /// store returns without posting and without changing the group; a
    /// store that held keys is dropped and posts `linkset_data` RESET with
    /// both texts empty; an empty store's reset is silent.
    pub(super) fn scene_linksetdata_reset(&self, call: &SceneCall) -> SceneAnswer {
        if let Some(post) = self
            .objects
            .linkset_reset(self.scene_owner_local(&call.owner))
        {
            self.fan_out_linkset_data(post, "", "");
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// The pin's `PostLinksetData` fan-out (17147-17154 →
    /// `PhloxEngine.cs` 2070-2088 → `DrainPrimLane` 2022-2058): every LSL
    /// item of every part of the group hears the event, the writing
    /// script's own included — "SL fires linkset_data in EVERY script in
    /// the linkset, not only the prim that changed the store"
    /// (`PhloxEngine.cs` 2076-2078). The pin dispatches one thread-pool
    /// lane per prim and the lanes run concurrently, so the order across
    /// prims is the pin's race and the order within a prim its inventory's;
    /// Ferroan posts the parts in the group's order, root first, on each
    /// item's own queue, and a script whose state holds no `linkset_data`
    /// handler drops the event at delivery as the pin's `FindEventHandler`
    /// does. The post does not wait: the writing script sits inside this
    /// scene call, and its thread's command loop runs only between
    /// executes (`ScriptThread::post_linkset_data`).
    ///
    /// Two bounds land before the first post, as the dataserver fan-out's does
    /// (`notecard_fanout`): the two texts on `script.linkset-data-bytes` —
    /// Ferroan's own bound, above every text the scene-call bridge can hand a
    /// handler, and the second line `ScriptThread::post_linkset_data` carries
    /// for a post that reaches the thread from elsewhere — and the walk's own
    /// count on [`LINKSET_DATA_FANOUT`], the items one event may reach. Each is
    /// one refusal for the event, not one per item, and each leaves every
    /// script of the linkset with nothing to hear rather than a cut fan-out.
    /// A gone or hidden part posts nothing, as the pin's clone of a part that
    /// no longer exists posts nothing.
    fn fan_out_linkset_data(&self, post: LinksetPost, name: &str, value: &str) {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            return;
        };
        let name_len = name.len();
        let value_len = value.len();
        if name_len > POST_LINKSET_BYTES || value_len > POST_LINKSET_BYTES {
            refuse(
                SCRIPT_LINKSET_DATA_POST,
                Kind::Hard,
                POST_LINKSET_BYTES as u64,
                name_len.max(value_len) as u64,
                "linkset-data-post",
            );
            log::warn!(
                "ferroan-scene: a linkset_data text over the post cap was refused before the fan-out; no script of the linkset hears it"
            );
            return;
        }
        let Some(ids) = self.objects.group_locals(post.root) else {
            return;
        };
        // The walk collects the items before the first post, so the count bound
        // is decided before anything is copied or queued: the refusal leaves
        // the event's texts uncopied and no script of the linkset holding a
        // post. The order is the group's own — the parts in the group's order,
        // root first, the items in each part's inventory order — which is the
        // order the posts below take. Each part is read through
        // `StoredScene::script_item_ids`, which takes the ids of the part's
        // `AssetType.LSLText` rows without cloning the part or its inventory:
        // the walk runs once per write over a group of up to
        // `region.linkset-prims` parts, and the pin's own lane clones the
        // part's whole task inventory per prim (`PhloxEngine.cs` 2036-2044 at
        // Pin10), so a read of the ids and nothing else is what keeps the
        // frame thread's per-event work inside the group's stored inventory —
        // bounded by `region.linkset-prims` parts and `object.task-items`
        // items per part, each a reported bound at its own enforcement point
        // — with the ids the event holds bounded by the 4,096 above.
        let mut reached: Vec<Uuid> = Vec::new();
        for id in ids {
            let Some(item_ids) = self.objects.script_item_ids(id) else {
                continue;
            };
            for item_id in item_ids {
                if reached.len() >= LINKSET_DATA_FANOUT {
                    let cap = u64::try_from(LINKSET_DATA_FANOUT).unwrap_or(u64::MAX);
                    refuse(
                        SCRIPT_LINKSET_DATA_FANOUT,
                        Kind::Hard,
                        cap,
                        cap.saturating_add(1),
                        "linkset-data-fanout",
                    );
                    log::warn!(
                        "ferroan-scene: a linkset_data event's fan-out passed its item bound; it was refused before the first post and no script of the linkset hears it"
                    );
                    return;
                }
                reached.push(item_id);
            }
        }
        // The texts are shared, not copied per item: the fan-out holds each
        // text once and every item's post carries a reference count
        // (`LinksetDataPost`'s fields).
        let event = LinksetDataPost {
            action: post.action,
            name: Arc::from(name.as_bytes()),
            value: Arc::from(value.as_bytes()),
        };
        // One line for the whole fan-out and not one per item. The refusal's
        // own text names no item — it is the command channel's state, the same
        // for every post it turned away — and a script may ask for this event
        // again and again, so a per-item line would let one call write up to
        // the bound's 4,096 lines into a ring that holds 1000. Each refusal
        // still reports on `script.command-queue` inside `post_linkset_data`,
        // whose readout suppresses the repeats within its minute; this line is
        // the scene's own summary of the event, with the count of the posts the
        // channel turned away and the first refusal's text.
        let offered = reached.len();
        let mut refused = 0usize;
        let mut first = None;
        for item in reached {
            match thread.post_linkset_data(item, event.clone()) {
                Ok(()) => {}
                Err(error) => {
                    refused += 1;
                    if first.is_none() {
                        first = Some(error);
                    }
                }
            }
        }
        if let Some(error) = first {
            log::warn!(
                "ferroan-scene: {refused} of {offered} linkset_data posts did not reach the script thread; the first refusal was {error}"
            );
        }
    }
}
