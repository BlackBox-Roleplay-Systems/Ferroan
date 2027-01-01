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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/Phlox.ScriptEngine/PhloxEngine.cs,
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/OsslGate.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q371's two calls: `llMessageLinked` and `osMessageObject` (P4.F3.7), the
//! call side of the link-message delivery Q243 landed. The pin's bodies are
//! `LSLSystemAPI.cs` 3076-3089 and 13047-13058 at Pin10 7dbaf74dd6, with
//! `GetLinkParts` (7050-7079), `PostObjectEvent` and `DrainPrimLane`
//! (`PhloxEngine.cs` 1968-2059) and the gate the object call opens with
//! (`OsslGate.cs` 121-128, the shipped `Allow_` line
//! `osslDefaultEnable.ini` 122). Each method lives here and not in
//! `frame.rs`, whose dispatch carries the two arms; the recording's chain is
//! `docs/found/Q371.md`.
//!
//! The 50 ms back-pressure the link call can raise after its posts
//! (`LinkMessageBackPressure`, `LSLSystemAPI.cs` 305-323) is P4.23/Q275's,
//! which has landed since: `llMessageLinked` walks its receivers under
//! `[InWorldz.Phlox] LinkMessageThrottle` and answers with the pause
//! [`crate::sleeps::LINK_BACK_PRESSURE_SLEEP_MS`] carries. `osMessageObject`
//! does not — the pin's `PostObjectEvent` path runs no back-pressure
//! (13047-13058) — and it answers without one. YEngine's single-prim link
//! number 0 (`LSL_Api.cs` 5815-5817) is a divergence the Phlox reference does
//! not have and this row does not reproduce (D124).

use super::*;
use crate::sleeps::link_back_pressure_sleep;
use ferroan_diag::SCRIPT_LINK_MESSAGE_FANOUT;

/// The items one `llMessageLinked` call may reach (Q275), the fan-out's count
/// bound beside [`POST_LINK_TEXT_BYTES`]'s text bound. 4,096 is the region's
/// script capacity at one instant — `script.region-held`'s 64 held scripts
/// times `script.event-queue`'s 64 queued events, and a `link_message` is an
/// ordinary event, the kind the pin drops past that depth while it keeps
/// `ON_REZ`, `STATE_ENTRY`, `STATE_EXIT` and `TIMER` (`OverflowsQueueLimit`,
/// `PhloxExecutionScheduler.cs` 1995-1997 at Pin10) — so a walk past it offers
/// the message to a region that cannot hold the offers: the command channel
/// takes 64 (`script.command-queue`) and refuses the rest, each reporting on
/// that id where the post is made. The pin caps no count — `ScriptItemsIn`
/// appends every LSL item of every targeted prim to a `List<UUID>`
/// (`LSLSystemAPI.cs` 326-338 at Pin10) — so this is Ferroan's own bound,
/// reported on `script.link-message-fanout`, the same figure and arithmetic
/// `scene_linkset_data_write_read.rs`'s `LINKSET_DATA_FANOUT` carries for the
/// other event of this shape, and the
/// message is dropped rather than cut —
/// [`docs/limits/script.link-message-fanout.md`](../../../../docs/limits/script.link-message-fanout.md)
/// holds the row and the arithmetic.
pub(crate) const LINK_MESSAGE_FANOUT: usize = 4_096;

impl Scene {
    /// `llMessageLinked` (Q371, P4.F3.7): the pin's body at
    /// `LSLSystemAPI.cs` 3076-3089 — a null host or a deleted group returns
    /// (3078-3079), the params are `m_host.LinkNum`, `num`,
    /// `str ?? string.Empty` and `id ?? UUID.Zero.ToString()` with the empty
    /// detect array (3081-3083), `GetLinkParts(linknum)` (7050-7079) resolves
    /// the link number to the targeted prims and each one goes to
    /// `PostObjectEvent` (3085-3086), which answers before the prim's lane
    /// delivers (`PhloxEngine.cs` 1968-2016). The lane's walk
    /// (`DrainPrimLane`, 2022-2059) then clones the prim's task inventory and
    /// posts to every `AssetType.LSLText` item in it, in the clone's order and
    /// not sorted by name; Q243's seam is that walk and that post, and this
    /// handler is the call in front of it.
    ///
    /// The sender's own script hears the message: there is no self-filter, and
    /// `LINK_THIS`, `LINK_SET`, `0` and `LINK_ROOT` all select the sender's own
    /// prim when the sender is in it. The sender's link number in the params is
    /// `m_host.LinkNum` as Phlox sends it — YEngine's single-prim 0
    /// (`LSL_Api.cs` 5815-5817, 5836) is the divergence
    /// `docs/found/Q371.md` records and this row does not reproduce.
    ///
    /// `OfferToOtherEngines` (3093-3126) has no other engine to offer:
    /// Ferroan runs one script engine per region, and the posts below reach
    /// every item of every targeted prim. `LinkMessageBackPressure`
    /// (305-323) runs after that walk, under `[InWorldz.Phlox]
    /// LinkMessageThrottle`: the pin's `ScriptItemsIn(targets)` (3087) is the
    /// list of LSL items the posts went to, and the first of them whose event
    /// queue has 20% or less free leaves the call asleep for 50 ms
    /// ([`crate::sleeps::LINK_BACK_PRESSURE_SLEEP_MS`]). The depth read is the
    /// script thread's own publication for that item
    /// ([`SharedRuntime::queue_depth`]), the reading Q372's queue-pressure
    /// sleep takes for the same figure, and `docs/found/Q372.md` records how
    /// it differs: two queues here, one at the pin, each capped, so the sum
    /// can read twice its figure. The thread publishes as each post lands and
    /// not only at a drive's start — and only on the paths that go through
    /// `post_region_event`, whose four branches each publish
    /// (`crates/ferroan-scripting/src/thread.rs` 5381, 5390, 5405 and 5436),
    /// beside `drive_held`'s own figure at the drive's start (4250) and the
    /// end-of-pass sweep over every held session (5592). The command posts
    /// `script_main` pushes beside the link message's own publish (10856)
    /// publish nothing at their push and are counted by the pass that
    /// follows, so the window between an asynchronous post and that pass is
    /// uncounted; the entry records both readings and `docs/found/Q275.md`
    /// carries the bullet that first stated only the first of them.
    /// `sleeps_run.rs` witnesses the wiring on the recording's two figures,
    /// filling the receiver with real posts.
    pub(super) fn scene_message_linked(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let (Some(str_text), Some(id_text)) = (call.args.texts.first(), call.args.texts.get(1))
        else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its two texts is the shape that check cannot
            // produce.
            return SceneAnswer::Failed("llMessageLinked arrived without its str and id".into());
        };
        let (Some(link), Some(num)) = (call.args.ints.first(), call.args.ints.get(1)) else {
            // As above for the two integers.
            return SceneAnswer::Failed(
                "llMessageLinked arrived without its link number and num".into(),
            );
        };
        // The pin's first guard: a null host (3078). A part the region no
        // longer holds resolves no owner, and its group with it, so the call
        // posts nothing here as the pin's return does. A deleted group (3079)
        // is the same shape: the stored scene holds no such group, and
        // `link_parts` below selects nothing from it.
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        // The params (3081-3082). The sender's link number is the part's own;
        // a stored part answers the row's own, and a part the stores nowhere
        // — none this resolution reaches — answers the field's own default, 0,
        // as the pin's unset `m_linkNum` (`SceneObjectPart.cs` 365) is. The
        // link number never changes at runtime, so the stored row is the
        // reading.
        let sender_link = self.objects.part_link_num(host).unwrap_or(0);
        let text: Arc<[u8]> = str_text.clone().into();
        // The cap lands once, in front of the fan-out, as
        // `TerrainFrame::post_link_message`'s does: the thread enforces the
        // same bound on every post it takes, and one refusal here is the one
        // readout one oversized call can leave. The post's text is shared
        // rather than copied per item (`LinkMessagePost`'s `Arc`), so the
        // copies the bound protects are the items' own; and a script-supplied
        // str is already bounded by the text reader's own bound — the chunk
        // bound the cap reuses — so this is the defense the seam's other
        // callers need. A refusal leaves the call answering as the pin's
        // returns do, and the message goes no further.
        let configured = u64::try_from(POST_LINK_TEXT_BYTES).unwrap_or(u64::MAX);
        let text_len = u64::try_from(text.len()).unwrap_or(u64::MAX);
        if text_len > configured {
            refuse(
                SCRIPT_LINK_MESSAGE_POST,
                Kind::Hard,
                configured,
                text_len,
                "link-message-post",
            );
            log::warn!(
                "ferroan-scene: an llMessageLinked str over the link-message post cap was \
                 refused before the fan-out; no script hears it"
            );
            return gone;
        }
        // The id: the pin coalesces only a null (3082,
        // `id ?? UUID.Zero.ToString()`), and a script's key argument never
        // reaches this handler as null — the binding's key reader answers
        // every key as its own text, a compressed key's canonical spelling
        // and an LSL-mode key's raw text alike, bounded by
        // `script.scene-key-bytes` where the call crossed it. The text
        // crosses whole: the delivery's push is the engine's string-to-key
        // cast (`luaSL_pushuuidlstring`, in `push_link_message_args`), which
        // compresses the canonical dashed spelling to the engine's 16-byte
        // key — `NULL_KEY` among them, its zero text compressing back to the
        // zero key — and keeps every other text as the LSL-mode key the pin's
        // own delivery makes. Substituting the zero key for a text the engine
        // does not compress would lose the id the pin delivers; the old
        // grammar-refused-to-zero-key rule was that substitution, and
        // `docs/found/Q371.md` records the correction.
        let key: Arc<[u8]> = id_text.clone().into();
        let post = LinkMessagePost {
            sender_link,
            num: *num,
            text,
            key,
        };
        // GetLinkParts (7050-7079): the stored scene's own port of the
        // resolver — `LINK_SET` every part ordered by link number,
        // `LINK_ALL_OTHERS` but the sender's, `LINK_ALL_CHILDREN` but the
        // root's, `LINK_THIS` the sender's, `0` and `LINK_ROOT` the root's,
        // a number past the last prim and an unknown negative number nothing.
        // The same resolver `llGetLinkNumberOfSides` and the link colour
        // writes ride.
        let targets = self.objects.link_parts(host, *link);
        let Some(thread) = self.script_clock.thread.as_ref() else {
            if !targets.is_empty() {
                log::warn!(
                    "ferroan-scene: the region's script thread is not open, so the link message \
                     reached none of the {} prims it targeted",
                    targets.len()
                );
            }
            return gone;
        };
        // The pin's `ScriptItemsIn(targets)` (3087, 326-338): the LSL items of
        // the targeted prims, in the same order the posts below go to them,
        // and the list `LinkMessageBackPressure` walks after them. An item
        // whose post was refused stays on it — the pin builds the list from
        // the inventory and ignores `PostObjectEvent`'s answer — and so does
        // one whose depth the thread publishes nothing for.
        //
        // The pin appends to that list with no cap, and the two bounds that do
        // exist cap neither their product nor the list it makes: the link
        // argument is the caller's own, `LINK_SET` selects its whole linkset of
        // up to `region.linkset-prims` parts, and one stored part may carry
        // `object.task-items` items. So the walk collects under
        // [`LINK_MESSAGE_FANOUT`] and refuses before the first post, as
        // `fan_out_linkset_data` refuses the other event of this shape, and the
        // message is dropped rather than cut. Each part is read through
        // `StoredScene::script_item_ids` — the resolution `script_part` runs
        // and the pin's own `AssetType.LSLText` filter (`PhloxEngine.cs`
        // 2036-2044) — which clones neither the part nor its inventory: a group
        // ten thousand parts wide must not cost the frame thread a snapshot per
        // part to read one column off it.
        let mut receivers: Vec<Uuid> = Vec::new();
        for target in &targets {
            // The pin's `PostObjectEvent` answers false for a part the world
            // does not have (`PhloxEngine.cs` 1970-1971), and its callers
            // ignore the answer; a part the stored scene does not resolve
            // posts nothing here, as that answer's silence is. A hidden part
            // answers `None` from both reads, as `script_item_ids`'s own note
            // says.
            let Some(item_ids) = self.objects.script_item_ids(*target) else {
                continue;
            };
            for item_id in item_ids {
                if receivers.len() >= LINK_MESSAGE_FANOUT {
                    let cap = u64::try_from(LINK_MESSAGE_FANOUT).unwrap_or(u64::MAX);
                    refuse(
                        SCRIPT_LINK_MESSAGE_FANOUT,
                        Kind::Hard,
                        cap,
                        cap.saturating_add(1),
                        "link-message-fanout",
                    );
                    log::warn!(
                        "ferroan-scene: an llMessageLinked fan-out passed its item bound; it was \
                         refused before the first post and no script of the linkset hears it"
                    );
                    return gone;
                }
                receivers.push(item_id);
            }
        }
        // The lane's walk (2022-2059), behind the bound now: every item the
        // collection took, in the group's own order, each its own post, as the
        // lane makes each item its own `PostScriptEvent`. A refusal is logged
        // and the message goes no further to that item, as the pin's pump
        // ignores `PostScriptEvent`'s answer — and one line for the whole
        // fan-out and not one per item, since the call may now offer four
        // thousand and change posts and the recent-events ring holds a thousand
        // lines. Each refusal still reports on `script.command-queue` inside
        // `post_link_message`, whose readout suppresses the repeats within its
        // minute.
        let offered = receivers.len();
        let mut refused = 0usize;
        let mut first = None;
        for item_id in receivers.iter().copied() {
            match thread.post_link_message(item_id, post.clone()) {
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
                "ferroan-scene: {refused} of {offered} link message posts did not reach the \
                 script thread; the first refusal was {error}"
            );
        }
        // `LinkMessageBackPressure` (305-323), after the walk and under the
        // engine's switch. The pin returns at the first low receiver, so this
        // walks in the pin's order and stops at the first `Some`; the free
        // space and the 50 ms are [`crate::sleeps`]'s.
        if self.link_message_throttle {
            let runtime = self.script_runtime.as_ref();
            if let Some(sleep_ms) = link_back_pressure_sleep(receivers.iter().map(|item| {
                runtime.and_then(|runtime| runtime.queue_depth(SessionId::Item(*item)))
            })) {
                return SceneAnswer::ValueDelayed {
                    value: SceneValue::Void,
                    sleep_ms,
                    shout: None,
                };
            }
        }
        gone
    }

    /// `osMessageObject` (Q371, P4.F3.7): the pin's body at
    /// `LSLSystemAPI.cs` 13047-13058 (OSSL_Api.cs:2164-2192, threat Low) —
    /// the `OsslCheck(TlLow, "osMessageObject")` gate first, then a key
    /// `UUID.TryParse` refuses shouting `osMessageObject() cannot send
    /// messages to objects with invalid UUIDs` and returning (13050), then a
    /// missing object shouting the not-found line naming the parsed key and
    /// returning (13052). `ShoutError` does not sleep (426, 437), so both
    /// refusals ride the call's own shout with no pause and the script goes
    /// on. A found prim gets `PostObjectEvent` with a `dataserver` event
    /// carrying the sender prim's key and the message and the empty detect
    /// array, on that prim only (13053-13057) — not a link message, and not
    /// the notecard fan-out's path either: the mark and the Name sort belong
    /// to `PostDataserverToPrim` (`PhloxEngine.cs` 2137-2163), while this
    /// post rides `PostObjectEvent`'s lane and its walk marks nothing and
    /// keeps the stored order.
    ///
    /// The gate runs here as Q546's stamps run theirs: the generated arm's
    /// master-switch test first, then this handler's full check — the pin runs
    /// `OsslCheck` inside the engine before the body reaches `World` — and a
    /// denial stops the script with the pin's thrown text (D181). The caller
    /// carries the calling part's owner as the pin's `Test` reads
    /// `m_host.OwnerID` through an `OWNERUUID` grant line
    /// (`OsslGate.cs` 217-218), which is what makes the row's allowed-owner
    /// case readable at all.
    pub(super) fn scene_message_object(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        if let Err(error) = self.scene_ossl_check(ThreatLevel::Low, "osMessageObject", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let (Some(target_text), Some(message)) = (call.args.texts.first(), call.args.texts.get(1))
        else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its two texts is the shape that check cannot
            // produce.
            return SceneAnswer::Failed(
                "osMessageObject arrived without its target and message".into(),
            );
        };
        // UUID.TryParse (13050), the pin's own grammar — leading and trailing
        // spaces, hyphenated or not — which `try_parse_uuid` carries.
        let Some(target) = try_parse_uuid(&String::from_utf8_lossy(target_text)) else {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "osMessageObject() cannot send messages to objects with invalid UUIDs",
                )),
            };
        };
        // GetSceneObjectPart (13051): the stored map first, the runtime layer
        // second, as `local_of_uuid` resolves — a prim rezzed in this session
        // is live for the pin's lookup. The not-found line names the parsed
        // key: the pin concatenates the `UUID`, whose `ToString` is the
        // canonical lowercase-hyphenated text Rust's `Display` is.
        let Some(local) = self.objects.local_of_uuid(target) else {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(&format!(
                    "osMessageObject() cannot send message to {target}, object was not found in scene."
                ))),
            };
        };
        // The sender's key is `m_host.UUID` (13055), the calling prim's own
        // global id. A host the region no longer holds sends nothing, the
        // frame's established answer for a part gone before its script runs
        // (Q432c): the pin's body would dereference the null `m_host` there
        // and die, and `docs/found/Q371.md` records the gap — the pin's
        // harness cannot rez a script into a part that is not there, so the
        // recording carries no such section.
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(host_part) = self.objects.script_part(host) else {
            return gone;
        };
        let sender_key = *host_part.uuid.as_bytes();
        let data = message.clone();
        // The cap lands once, in front of the copies, as `notecard_fanout`'s
        // does and for the same reason: the thread's own check would refuse an
        // over-bound message once per script of the prim. A script-supplied
        // message is already bounded by the text reader's own bound, so this
        // is the defense the post's other callers need; the refusal leaves the
        // call answering as the pin's posts do and no script hears an event.
        let configured = u64::try_from(POST_DATASERVER_BYTES).unwrap_or(u64::MAX);
        let data_len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        if data_len > configured {
            refuse(
                SCRIPT_DATASERVER_POST,
                Kind::Hard,
                configured,
                data_len,
                "dataserver-post",
            );
            log::warn!(
                "ferroan-scene: an osMessageObject message over the dataserver post cap was \
                 refused before the fan-out; no script of the target prim hears it"
            );
            return gone;
        }
        // OfferToOtherEngines (13058) has no other engine to offer: Ferroan
        // runs one script engine per region.
        let Some(thread) = self.script_clock.thread.as_ref() else {
            log::warn!(
                "ferroan-scene: the region's script thread is not open, so the object message \
                 reached none of the scripts of {target}"
            );
            return gone;
        };
        // The target's walk: every LSL item of the prim, in the stored order
        // the lane's clone keeps, each its own post — the same shape
        // `scene_message_linked`'s fan-out makes, through the thread's
        // `post_dataserver`, which never waits for the reason that post
        // states. Every copy is unmarked: the `answersOtherScript` mark
        // belongs to the notecard fan-out's path, and this post is not that
        // path (13053-13057).
        let Some(target_part) = self.objects.script_part(local) else {
            return gone;
        };
        for item in target_part
            .items
            .iter()
            .filter(|item| item.asset_type == ASSET_TYPE_LSL_TEXT)
        {
            let post = DataserverPost {
                other_script: false,
                key: sender_key,
                data: data.clone(),
            };
            if let Err(error) = thread.post_dataserver(item.item_id, post) {
                log::warn!(
                    "ferroan-scene: the object message did not reach {}: {error}",
                    item.item_id
                );
            }
        }
        gone
    }
}
