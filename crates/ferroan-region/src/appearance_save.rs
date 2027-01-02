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
//   Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs
//     (SaveAppearance 884, SetAppearanceAssets 940)
//   Source/OpenSim.Services.Connectors/Avatar/AvatarServicesConnector.cs
//     (SetAppearance 93, SetAvatar 142, the `setavatar` form)
//   Source/OpenSim.Services.Interfaces/IAvatarService.cs (AvatarData 139,
//     ToKeyValuePairs, ToAvatarAppearance)
//   Source/OpenSim.Framework/AvatarAppearance.cs (the merge Q887 lands:
//     AppendAttachment 582, ReplaceAttachment 607, SetAttachment 634 and
//     DetachAttachment 724, at Pin10 7dbaf74dd6)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
//     (AvatarFactoryModule.cs, AvatarServicesConnector.cs, IAvatarService.cs
//      and AvatarServerPostHandler.cs — the reply forms the tests below
//      drive — are byte-identical at Pin10 7dbaf74dd6, verified 9 December
//      2026; the connector's `setavatar`/`getavatar` forms and the reply
//      acceptance are observed at Pin10 by fixtures/avatar/connector.json,
//      recorded by `cargo xtask avatar connector-generate`)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's appearance save worker (Q52, P2.3c2).
//!
//! One task drains the save channel the frame's appearance timer fills, the way
//! `take_drive` drains the copy channel. Each job is one agent's deferred row
//! write (`SaveAppearance`): the worker re-reads the stored appearance
//! (`getavatar`), replaces its visual parameters, its height and its attachment
//! rows with the values the save fired on, and writes the row back through
//! `setavatar` (`AvatarServicesConnector.SetAvatar`'s form).
//!
//! C# resolves the `ScenePresence` when the timer fires and saves the appearance
//! it holds, resolving each worn item's asset id through the inventory service
//! first (`SetAppearanceAssets`). Ferroan keeps no per-agent record, so it reads
//! the stored row at save time instead and takes the outfit from the job: the
//! frame folds every `AgentIsNowWearing` the viewer sent into the rows it seeded
//! at login and carries the result on the job (Q917), and
//! [`resolve_assets`] resolves it the way the pin does. The outfit is not empty
//! for a viewer who arrived: the region posts those rows between the attach and
//! the arrival (`crates/ferroan-region/src/circuit_dispatch.rs` 1356-1360), and
//! what it posts is never an empty list — a login the avatar service answered
//! nothing for posts the constructor's fifteen layers, and a failed read posts
//! the admitted appearance or the same defaults (`avatar::login_outfit`,
//! `crates/ferroan-region/src/avatar.rs` 145-169). An `AgentSetAppearance`-only
//! change therefore carries the seeded outfit and the worker resolves and writes
//! it, as any other change does. The job's rows are empty only for an agent the
//! frame's window holds nothing for — one that never arrived, or whose post was
//! refused by a frame that had stopped — and then the stored rows stand.
//!
//! The attachments are the one part of the appearance the job carries rather
//! than reads, because the service's write replaces the stored rows instead of
//! adding to them: `AvatarService.SetAvatar` deletes every appearance row the
//! new appearance does not have
//! (`Source/OpenSim.Services.AvatarService/AvatarService.cs` 92 at Pin10
//! `7dbaf74dd6`, the delete at 112), so the rows the wearer has on travel on the
//! job and the ones a stored row holds but the presence does not are deleted, as
//! they are on the pin. A job carrying `None` instead is the one exception: the
//! frame never read that presence's rows — the login `getavatar` failed — so the
//! rows this worker read above are the only ones that know what the resident
//! wears, and they stand (Q571g). A failed read or write is logged and the worker
//! keeps draining, as C# ignores the `SetAppearance` result. Shutdown abandons a
//! write in flight, as it abandons a take copy.
//!
//! Standing is the right answer to a save nothing changed and the wrong one to a
//! save that did (Q887): a wear made after the failed read lives in the presence's
//! model and nowhere this worker can reach, so the job also carries the explicit
//! changes the wearer made — one per wear and per take-off, in order — and this
//! worker merges them into the rows it read back before it writes. The pin needs
//! no merge, because `SaveAppearance` persists the same appearance object
//! `ShowAttachInUserInventory` already wrote (`AvatarFactoryModule.cs` 923 over
//! `AttachmentsModule.cs` 1414); the merge is the price of Ferroan reading the row
//! back instead of holding one per agent. A job carrying neither a list nor a
//! change — the look-only save on a presence whose rows were never read — goes on
//! preserving the stored rows, as Q571g made it.

use std::collections::{BTreeMap, HashSet};

use ferroan_http::{Field, FieldMap};
use ferroan_scene::AttachmentChange;
use ferroan_scene::set_appearance::{AppearanceSave, WornAttachment};
use ferroan_services::avatar::{
    AppearanceItem, AvatarAppearance, AvatarData, DEFAULT_ITEMS, WearableLayers,
};
use ferroan_services::parse_i32;
use std::sync::Arc;

use crate::grid::{GridError, service_fields, service_form};
use crate::inventory::InventoryClient;

/// One save job that could not be written. The worker logs it and continues.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Http(#[from] GridError),
    #[error("avatar service reply has no appearance record")]
    Record,
    #[error("avatar service refused the row")]
    Refused,
}

/// Spawn the save worker. It drains `inbox` until the frame drops its sender,
/// then stops.
///
/// `inventory` resolves the outfit's item ids to assets
/// (`SetAppearanceAssets`, Q917). `None` is a region with no inventory service
/// URI: the worker then writes the stored outfit and none of what the viewer
/// listed, because resolving nothing would store an item with no asset and the
/// row would draw nothing.
///
/// `frame` takes the resolutions back (Q917 FIX 4). The pin's
/// `SetAppearanceAssets` writes them onto the presence's own appearance, so they
/// outlive the save that resolved them; a worker that kept them to itself left
/// the frame holding the zero asset the viewer sent, and the next save wrote
/// that zero over the stored one. The handle is the same one
/// [`crate::set_home_drive::spawn`] takes, and what the worker reaches through it
/// is the frame's live outfit map (`TerrainFrame::outfit_window`), which it both
/// stamps and reads: a job already in the queue has to see the asset the job
/// before it resolved, and waiting for the frame thread to drain its inbound
/// queue is not a way of seeing it.
/// It also hands out the count of queued row writes this worker lowers (Q917
/// FIX 6), the one [`after_queued_writes`] waits on from a login.
pub fn spawn(
    inbox: tokio::sync::mpsc::Receiver<AppearanceSave>,
    uri: String,
    inventory: Option<InventoryClient>,
    frame: Arc<ferroan_scene::TerrainFrame>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(inbox, uri, inventory, frame).await })
}

async fn run(
    mut inbox: tokio::sync::mpsc::Receiver<AppearanceSave>,
    uri: String,
    inventory: Option<InventoryClient>,
    frame: Arc<ferroan_scene::TerrainFrame>,
) {
    // Q917 FIX 6: the count the frame thread raised when it handed each job over,
    // and the one this worker lowers. The pin writes the row inside the close,
    // before it returns (`AvatarFactoryModule.cs` 148 into 921 and 923, both
    // synchronous), so a relog cannot read a row the previous session had not
    // written; Ferroan's frame thread does not block on HTTP (D6) and acknowledges
    // the removal at once, so the login is what waits.
    let writes = frame.pending_writes();
    // Q917 FIX 4: the map the frame thread holds the outfit in, reached from
    // this task as well as from the frame's. The pin's `SetAppearanceAssets`
    // writes an asset onto the presence it mutates
    // (`AvatarFactoryModule.cs` 970, over the appearance `SaveAppearance`'s 921
    // hands it), so the next save reads it back from there however the frame has
    // ticked since. A job already in the queue has to see it, and the frame's
    // inbound queue is not where a queued job looks: the second of two changes
    // made back to back is snapshotted before the first one's resolution exists.
    let window = frame.outfit_window();
    while let Some(job) = inbox.recv().await {
        // Filled by the resolution whether or not the write is accepted, as the
        // pin's 921 runs before its 923 and mutates the presence either way.
        let mut resolved: Vec<(uuid::Uuid, uuid::Uuid)> = Vec::new();
        if let Err(error) = save(&uri, &job, inventory.as_ref(), &window, &mut resolved).await {
            tracing::warn!("ferroan-region: appearance save for {}: {error}", job.agent);
        }
        if !resolved.is_empty() {
            window.resolve(job.agent, &resolved);
        }
        // Last, and for every job rather than only the ones a close queued: the
        // row is off the queue and written, refused or not, and a login waiting
        // for this agent's count to reach zero is waiting for the write and not
        // for its verdict.
        writes.finish(job.agent);
        // And the departure this may have been holding open (Q917 finding 6):
        // the frame thread left the departing viewer's outfit standing while
        // that job was in flight, because the pin's own close stores the row
        // before it returns and this one acknowledges the removal at once (D6).
        // The count is read after the lowering above, so a second job the frame
        // raised for this agent in the gap holds the entry as well, and an entry
        // that is not a departure — one a session that has arrived seeded over —
        // is left alone by `settled` whatever the count says.
        window.settled(job.agent, writes.queued(job.agent) > 0);
    }
}

/// How long a login waits for the row writes its previous session left queued
/// (`region.appearance-save-wait`).
///
/// Five seconds is the figure the pin itself allows between a change and its row
/// write — `APPEARANCE_SAVE_DELAY` (`frame.rs`'s own five seconds, from
/// `AvatarFactoryModule`'s appearance timer) — so a write that has not landed by
/// then has outlasted the pin's own patience with an unwritten change. It is also
/// `region.stop-bound`'s and `region.attachment-save-drain`'s figure, the one this
/// codebase gives a wait on a worker.
///
/// The bound is short because what a crossing buys is not correctness: the row is
/// left as the pin would leave it when its own `SetAppearance` times out (the
/// connector's 30000 ms, `WebUtil.cs` 297), and a login that waited the whole
/// queue behind it — `region.appearance-saves` holds 64 jobs, each with its own
/// 30 second legs — would be a login that never answers.
pub const WAIT_BOUND: std::time::Duration = std::time::Duration::from_secs(5);

/// Q917 FIX 6: order this login's appearance read after the row writes its
/// previous session left queued.
///
/// The pin has no wait here because it has no race: `FlushAppearanceSaveOnClose`
/// (`AvatarFactoryModule.cs` 129-148) writes the row synchronously on the close's
/// own thread, so the presence is gone and the row is stored before the close
/// returns and a relog's `GetAvatar` can run. Ferroan hands that write to the save
/// worker and acknowledges the removal at once, which leaves the worker inside the
/// inventory read while the viewer is already back: the read answers the row the
/// write has not reached, and the new shirt is stored a moment after the login
/// that asked for it read the old one.
///
/// The wait is off the frame thread and off the scene's lock — the count is a
/// `Mutex<HashMap<Uuid, (u32, watch::Sender<()>)>>` the frame thread raises, the
/// worker lowers and this task waits on — so no service I/O reaches the frame and
/// no second writer reaches the scene (D6).
///
/// The answer is whether the bound **ran out** before the count reached zero
/// (Q917 FIX 6): `true` is a crossing, `false` a wait that ended inside it, and
/// that is the reading the caller binds to its `crossed`. A crossing reports
/// `region.appearance-save-wait` and the login goes on, because
/// the login must not be refused on a service hiccup — the same divergence
/// `set_appearance.rs` records for the attachment half of this save, and the one
/// the pin has no cause to make because its close writes the row synchronously.
/// What the crossing does change is that the row this login is about to read is
/// **not trusted as a baseline**: the caller seeds the frame's outfit window with
/// it marked unreadable, so the slots the viewer's own `AgentIsNowWearing` names
/// are the only ones a later save writes over the row, and every slot the viewer
/// did not name is taken from whatever the service holds when that save reads it.
/// The stale row still answers the look the viewer arrives in — throwing it away
/// would seat them in the constructor's defaults, which the pin never does — but
/// it can no longer be written back over the write it waited for.
///
/// The crossing is not by itself the mark, though (Q917 FIX 6). What marks a row
/// is a row write the service had not copied before this login's read was served,
/// and the caller reads **two** figures at both ends of that read and not one:
/// `PendingWrites::queued`, the depth `region.appearance-save-wait` bounds, and
/// `PendingWrites::settles`, the per-agent counter `region.appearance-settles`
/// bounds and `docs/limits/region.appearance-settles.md` explains.
///
/// The depth alone cannot mark every case it looks for, and the first version of
/// this paragraph said it could. A count above zero when the read starts is a
/// write the service had not taken; a count above zero when it ends is one queued
/// inside the read's flight. But a write that **both** starts and finishes inside
/// the flight leaves the depth at zero at either end, and is then
/// indistinguishable from a row that was always fresh. The counter is raised once
/// by every row write the worker settles and never lowered, so a counter that
/// moved across the read says a row was written inside it however short the gap
/// was; and a counter that did not move, with the depth at zero at both ends, is
/// the write having landed before the service copied the row — which the worker's
/// own order guarantees, it raising the counter after `save`'s POST returned.
///
/// This function reports the bound and warns; the admission decides, and the two
/// figures it decides from are sampled around the avatar read in
/// `crates/ferroan-region/src/circuit_dispatch.rs`.
pub async fn after_queued_writes(frame: &ferroan_scene::TerrainFrame, agent: uuid::Uuid) -> bool {
    let writes = frame.pending_writes();
    // `timeout` answers `Ok(())` when the count reached zero inside the bound and
    // `Err(Elapsed)` when it did not, so the crossing is the error and the answer
    // is whether it fired. The value is held in one name and returned from one
    // place rather than spread over two exits, because two exits are two places to
    // get the polarity wrong and the version this replaces got it wrong in both:
    // it branched on `.is_ok()` and returned `true` from inside the branch, so the
    // login that waited fine answered with the same `true` the caller reads as
    // "the wait ran out". An agent with no write queued is waited for
    // immediately, so every login in the region came back crossed, seeded the
    // fold's baseline unreadable and dropped its attachment rows with it.
    let crossed = tokio::time::timeout(WAIT_BOUND, writes.wait(agent))
        .await
        .is_err();
    if crossed {
        let millis = u64::try_from(WAIT_BOUND.as_millis()).unwrap_or(u64::MAX);
        ferroan_diag::drop_bound(
            ferroan_diag::REGION_APPEARANCE_SAVE_WAIT,
            ferroan_diag::Kind::Hard,
            millis,
            millis,
            "appearance-save-wait",
        );
        tracing::warn!(
            "ferroan-region: the login for {agent} waited {millis} ms for its previous session's row write, which may still be inside its thirty second service budget; the row is read for the look the viewer arrives in and marked unreadable, so a later save writes only the slots the viewer names over it"
        );
    }
    crossed
}

/// `SaveAppearance` for one agent: read the stored row, apply the change, write
/// it back. The endpoint is the same `/avatar` the login `getavatar` uses.
///
/// `resolved` collects the item-to-asset pairs the inventory named an asset for,
/// in the resolution's own order, and is left empty by every leg that resolves
/// nothing. It is an out parameter rather than part of the `Result` because the
/// pairs are reported to the frame even when the write itself is refused.
///
/// `window` is the frame's live outfit map, and the resolution's own source: on a
/// lookup miss the "KEEP the slot" leg keeps the asset the map holds for the item
/// in that same slot (Q917 FIX 4), which is the asset an earlier job resolved and
/// the presence at `AvatarFactoryModule.cs` 970 would still be carrying.
async fn save(
    uri: &str,
    job: &AppearanceSave,
    inventory: Option<&InventoryClient>,
    window: &ferroan_scene::outfit_window::OutfitWindow,
    resolved: &mut Vec<(uuid::Uuid, uuid::Uuid)>,
) -> Result<(), SaveError> {
    let endpoint = format!("{}/avatar", uri.trim_end_matches('/'));
    let mut appearance = stored(&endpoint, job.agent).await?;
    appearance.visual_params = job.visual_params.clone();
    appearance.height = job.height;
    if !job.wearables.is_empty() {
        // `SaveAppearance` runs `SetAppearanceAssets` (921) before
        // `AvatarService.SetAppearance` (923), and the first rewrites the
        // appearance in place, so the row written below carries the resolved
        // assets. Q917: the job carries the outfit the frame folded, which for
        // a viewer who arrived is the stored rows the region seeded at the
        // attach and every list they sent since. An empty one is an agent the
        // window holds nothing for, and leaves the stored rows as they are.
        match inventory {
            None => tracing::warn!(
                "ferroan-region: no inventory service; the outfit {agent} listed was not written and the stored rows stand",
                agent = job.agent
            ),
            Some(inventory) => {
                let (wearables, found) =
                    resolve_assets(job.agent, &job.wearables, inventory, window).await;
                // Q917 FIX 3: the folded set replaces the stored row's wearable
                // slots whole only when the baseline it was folded into *was*
                // that row. When the login read did not answer, the baseline is
                // the admitted appearance or the constructor's own and every
                // slot the viewer did not list is still at it — writing that
                // over a row that has since answered would take the resident's
                // stored pants down with the shirt they changed. The slots are
                // the ones the viewer's own packets named, carried on the job and
                // not read back off two layers: a comparison of the folded layer
                // with the baseline calls an unlisted slot named the moment the
                // resolution writes an inventory asset into it, and calls a
                // cleared slot unnamed the moment the clear empties it to what
                // the baseline already held.
                appearance.wearables = if job.unreadable {
                    protect_unlisted(&appearance.wearables, &wearables, &job.named)
                } else {
                    wearables
                };
                resolved.extend(found);
            }
        }
    }

    // `m_scene.AvatarService.SetAppearance(id, sp.Appearance)` (923): the
    // presence's own worn rows, which replace what the stored row holds. The
    // service deletes every row the written appearance does not carry
    // (`AvatarService.SetAvatar` 92, the delete at 112), so an agent who took an
    // attachment off loses it here and one who put it on keeps it, as on the
    // pin. `None` is a presence whose rows were never read (Q571g) — the login
    // `getavatar` failed and the frame had nothing to wear — and the read above
    // is then the only thing that knows what the resident wears, so the stored
    // rows stand and this write replaces the look alone.
    //
    // Q887: standing is not the whole of that answer. A wear made after the
    // failed read is in the presence's model and not in the rows read above, so
    // the job carries the explicit changes the wearer made beside the `None`, and
    // they are merged into the rows read back before the write. A job carrying
    // neither — the look-only save on an unread presence — goes on preserving
    // them, as Q571g made it.
    if let Some(rows) = &job.attachments {
        appearance.attachments = attachment_rows(rows);
    } else if !job.changes.is_empty() {
        apply_changes(&mut appearance.attachments, &job.changes);
    }
    let data = AvatarData::from_appearance(&appearance).map_err(|_| SaveError::Record)?;
    let mut fields = service_fields("setavatar");
    fields.insert("UserID".into(), Field::Str(job.agent.to_string()));
    fields.insert(
        "AvatarType".into(),
        Field::Str(data.avatar_type.to_string()),
    );
    for (name, value) in &data.fields {
        fields.insert(name.clone(), Field::Str(value.clone()));
    }
    let reply = service_form(&endpoint, &fields).await?;
    // The connector's own acceptance (`AvatarServicesConnector.SetAvatar`):
    // the reply's `result` equals `success` ignoring case. A missing field, an
    // empty reply or a transport failure returns false there, and each is
    // `Refused` here for the worker to log. The handler's forms are
    // `<result>Success</result>` / `<result>Failure</result>`
    // (`AvatarServerPostHandler`'s `SuccessResult`/`FailureResult`); the tests
    // below drive both over a stub endpoint.
    match reply.get("result") {
        Some(Field::Str(result)) if result.eq_ignore_ascii_case("success") => Ok(()),
        _ => Err(SaveError::Refused),
    }
}

/// The folded outfit written over the row the service holds, keeping every slot
/// the viewer's own packets did not name (Q917 FIX 3).
///
/// `AvatarFactoryModule.MergeNowWearing` collects the packet's slot types into
/// `listedTypes` at `AvatarFactoryModule.cs` 1379 — every `wear.Type` it is
/// handed, before it looks at an item — skips a listed slot at 1388 so the
/// unlisted ones keep what the agent already has (1391-1396), and applies the
/// listed items at 1405. `Client_OnAvatarNowWearing` 1344 assigns the merged set
/// to the presence's own appearance, so the pin's write carries the resident's
/// stored clothes in every slot they did not touch. Ferroan's baseline is not
/// always that row: a login whose `getavatar` failed folds into the admitted
/// appearance or the constructor's own (`LLLoginService.cs` 1070-1073), and a
/// login whose wait ran out `region.appearance-save-wait` folds into a row the
/// previous session's write has not reached. Both leave the unnamed slots at
/// something other than what the resident wears, and the row read above is the
/// first one that knows.
///
/// `named` is that same set, carried from the packets rather than derived here,
/// and the derivation it replaces — a folded layer read against the baseline it
/// was folded into — answered both of the reviewer's probes wrongly, in opposite
/// directions:
///
/// * a slot the viewer **cleared** read as unnamed, because the clear emptied it
///   to exactly what the constructor's own baseline held there, and the stored
///   item came back over the packet. The pin lists the slot at 1379 whatever the
///   item is and applies the zero at 1405, whose own comment is "Add() ignores
///   UUID.Zero, so a Zero entry clears".
/// * a slot the viewer never listed read as named on the **second** save, because
///   the first one's resolution had written an inventory asset into it
///   (`SetAppearanceAssets` 970, stamped onto the frame's copy by
///   [`crate::appearance_save::run`]) and the item and asset pair no longer
///   matched the baseline. The pin keeps that slot at 1391.
///
/// A named slot takes the **resolved** layer, empty ones included: the resolution
/// is the pin's 921, which runs before 923 and rewrites the asset leg of every
/// slot it can resolve, so a named slot written with the fold's own zero asset
/// would store an item with no asset and the row would draw nothing. An unnamed
/// slot takes the row the service holds, and a slot that row does not reach —
/// past its end, or one storage answered with nothing — takes the **empty** layer
/// and not the resolved one. The pin's `MergeNowWearing` takes `int length =
/// existing.Length` (1375) and copies an unlisted slot only `if (i < existing.Length
/// && existing[i] != null)` (1391-1396), so a slot the existing appearance does not
/// reach stays at the `new AvatarWearable()` its own 1387 initialised; the writer
/// loops the appearance's own length (`IAvatarService.cs` 231) and emits a field per
/// item inside a layer (236-238), so an empty layer writes no `Wearable <slot>:0` at
/// all. Taking the resolved layer there put a field on the wire for a pair the
/// resident never had, which is the save the review reproduced at slot sixteen
/// (Q917 FIX 3). An absence in storage and a slot past the end of storage are one
/// branch and not two, because the pin answers both with the same empty wearable.
///
/// A slot past the end of the **resolved** set is the other edge and keeps what the
/// row holds rather than taking an empty layer that `AvatarService.SetAvatar`'s
/// delete (112) would read as "not worn".
///
/// The index is tested against the set's end and not cast: the packet's slot is a
/// `u8` and `named` is therefore `HashSet<u8>`, while the avatar service's own
/// reader grows the stored set past 255 slots and `avatar.rows` bounds it at
/// 4,096 (`docs/limits/avatar.rows.md`). A slot that wide was never listed by a
/// packet and keeps what the row holds, which is the pin's 1391 answering.
///
/// `resolved` and the job's own `wearables` are the same set at the same width —
/// the resolution pushes one layer per layer it is given — and differ only in the
/// asset leg; `stored` may be narrower or wider than either, which is what the
/// two edges above are for.
fn protect_unlisted(
    stored: &[WearableLayers],
    resolved: &[WearableLayers],
    named: &HashSet<u8>,
) -> Vec<WearableLayers> {
    let mut next = Vec::with_capacity(resolved.len().max(stored.len()));
    for slot in 0..resolved.len().max(stored.len()) {
        let Some(listed) = resolved.get(slot) else {
            next.push(stored.get(slot).cloned().unwrap_or_default());
            continue;
        };
        let listed_by_viewer = u8::try_from(slot)
            .ok()
            .is_some_and(|slot| named.contains(&slot));
        if listed_by_viewer {
            next.push(listed.clone());
            continue;
        }
        next.push(stored.get(slot).cloned().unwrap_or_default());
    }
    next
}

/// `AvatarFactoryModule.SetAppearanceAssets` (940-1182, whose live body is
/// 940-1002 and whose rest is commented out): resolve every worn item
/// id to the asset the inventory names for it, in the order the layers and the
/// items inside them run.
///
/// Every leg leaves the item as it stands rather than dropping it. A zero item
/// id is logged and skipped (950-957). A default item — one of the six the
/// pin's `DefaultWearables` fills, "ruth's assets" (959-964) — is skipped whole,
/// keeping the asset the stored row already holds. And an item this region's
/// inventory cannot resolve keeps the wearable already in the slot (974-991),
/// the change whose own comment records that removing it emptied the slot and
/// `AvatarService.SetAvatar`'s delete-then-rewrite then took it out of the
/// stored record altogether.
///
/// The pin's "ruth" guard reads `DefaultWearables[i][0].ItemID` for every
/// `i < 15`, and `AvatarWearable`'s indexer answers a zero item past the end of
/// a layer (210-219), so slots 6 to 14 compare against zero — which the zero leg
/// has already taken. `DEFAULT_ITEMS`'s six are therefore the whole of the
/// guard's effect.
///
/// `GetRootFolder` answering null (944) skips the resolution and logs the pin's
/// "appearance isn't going to work": the inventory service is not there, and the
/// rows the job carries are the better answer than unresolved ones. The
/// connector answers null for a refusal (`XInventoryServicesConnector.cs`
/// 180-188, the `CheckReturn` leg at 184-185 over 131-146) and for an exception
/// it catches one level down, which `MakePostDicRequest` turns into the empty
/// reply `CheckReturn` refuses (844 and 862), and the client maps a transport
/// failure to the same leg as `get_item`'s, so both are this branch.
///
/// The answer carries the resolved layers and, beside them, every pair the
/// inventory named an asset for (Q917 FIX 4). The pin keeps that pair on the
/// presence — `appearance.Wearables[i].Add(itemID, baseItem.AssetID)` at 970
/// writes into `sp.Appearance` itself — so the next save reads it back from the
/// presence and the "KEEP the slot" leg keeps a good asset where this port's
/// snapshot would keep the zero the viewer sent. `window` is where that pair
/// lives here: [`crate::appearance_save::run`] stamps it from the worker's own
/// task as each job finishes, so a job that was already in the queue when the
/// earlier one resolved keeps the asset the pin's presence would still be
/// carrying. Nothing here bounds the count: it is one pair per item the job
/// listed, and the job's rows are the ones `avatar.rows` bounds.
///
/// Both root exits keep it too (Q917 FIX 4), and for the reason the pin gives:
/// 944's null skips the whole loop at 946-998 and reaches the `else` at
/// 999-1002, which only logs and rewrites nothing, so 923 stores the appearance
/// 921 was handed — the one the *preceding* save's 970 wrote its asset into. The
/// job's own snapshot is a copy taken when the change was queued and carries the
/// zero asset the viewer sent, so returning it verbatim writes that zero over
/// the asset the previous save stored. [`preserve_resolved`] is the same read the
/// "KEEP the slot" leg makes, one layer at a time and under one lock.
async fn resolve_assets(
    agent: uuid::Uuid,
    wearables: &[WearableLayers],
    inventory: &InventoryClient,
    window: &ferroan_scene::outfit_window::OutfitWindow,
) -> (Vec<WearableLayers>, Vec<(uuid::Uuid, uuid::Uuid)>) {
    match inventory.root_folder(agent).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            tracing::warn!(
                "ferroan-region: user {agent} has no inventory, appearance isn't going to work"
            );
            return (window.preserve_resolved(agent, wearables), Vec::new());
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: user {agent} has no inventory, appearance isn't going to work: {error}"
            );
            return (window.preserve_resolved(agent, wearables), Vec::new());
        }
    }
    let mut resolved = Vec::with_capacity(wearables.len());
    // The pairs the inventory named an asset for, in the resolution's own order.
    let mut pairs: Vec<(uuid::Uuid, uuid::Uuid)> = Vec::new();
    for (slot, layer) in wearables.iter().enumerate() {
        let mut next = WearableLayers::default();
        for (index, worn) in layer.items().iter().enumerate() {
            if worn.item.is_nil() {
                tracing::warn!(
                    "ferroan-region: wearable item {slot}:{index} for user {agent} unexpectedly UUID.Zero.  Ignoring."
                );
                continue;
            }
            if slot < DEFAULT_ITEMS.len() && worn.item == DEFAULT_ITEMS[slot].item {
                next.add(*worn);
                continue;
            }
            // 966: `invService.GetItem(userID, ...)`, whose null is a refusal,
            // a caught exception and a transport failure alike.
            match inventory.get_item(agent, worn.item).await {
                Ok(Some(found)) => {
                    next.add(AppearanceItem {
                        item: worn.item,
                        asset: found.asset_id,
                    });
                    pairs.push((worn.item, found.asset_id));
                }
                Ok(None) | Err(_) => {
                    tracing::warn!(
                        "ferroan-region: agent {agent} slot {slot} names item {item}, which this region cannot resolve; keeping the wearable already in the slot and leaving it out of this save's asset resolution",
                        item = worn.item
                    );
                    // Q917 FIX 4: "the wearable already in the slot" is the one
                    // the frame's copy holds now, not the one this job's snapshot
                    // held when the change was queued. Two changes made back to
                    // back are both snapshotted before either is resolved, and
                    // the second's copy still carries the zero asset the viewer
                    // sent for the first's item — which the write would then put
                    // over the asset the first one resolved and stored, the
                    // erasure the pin's own presence cannot make because 970
                    // wrote the asset onto it. The slot goes with the item, as
                    // the pin's own `existing[wear.Type].GetAsset(wear.ItemID)`
                    // reads it (`AvatarFactoryModule.cs` 1403-1404): one item id
                    // under two wearable types keeps each slot's own asset, and
                    // a scan of every layer would answer both with the first
                    // one's. A nil answer is that slot holding nothing for the
                    // item — another slot holds it, or the rows are shorter than
                    // this job's snapshot — and the snapshot's own asset stands.
                    let held = window.asset_in_slot(agent, slot, worn.item);
                    next.add(AppearanceItem {
                        item: worn.item,
                        asset: if held.is_nil() { worn.asset } else { held },
                    });
                }
            }
        }
        resolved.push(next);
    }
    (resolved, pairs)
}

/// The presence's worn rows as the appearance record holds them, grouped by
/// point the way `IAvatarService.ToKeyValuePairs` groups them (258–271 at Pin10)
/// before it writes one `_ap_<point>` row per point. The order inside a point is
/// the presence's own — `GetAttachments` (568–580) walks the point keys in order
/// and each list in insertion order — and the write emits it in that order,
/// because the service's reader appends (`AvatarAppearance.SetAttachment(point |
/// 0x80, …)` 411) and so a list's order is the order the avatar wears them in.
///
/// The asset is nil on every row the row can carry: `_ap_` holds item ids only,
/// and the pin's own reader answers the asset back as `UUID.Zero` (411), which
/// is what [`AppearanceItem`] holds here too.
fn attachment_rows(rows: &[WornAttachment]) -> BTreeMap<i32, Vec<AppearanceItem>> {
    let mut points: BTreeMap<i32, Vec<AppearanceItem>> = BTreeMap::new();
    for row in rows {
        points.entry(row.point).or_default().push(AppearanceItem {
            item: row.item,
            asset: uuid::Uuid::nil(),
        });
    }
    points
}

/// `AvatarAppearance.SetAttachment`'s append bit (675), which the change carries
/// in the point exactly as the write was given. `ferroan_scene::attachments`
/// keeps its own copy crate-private, so the merge names the bit here with its
/// citation rather than widening that module for one caller in another crate.
const APPEND_BIT: i32 = 0x80;
/// The mask `SetAttachment` strips the append bit with (661, 678), which recovers
/// the key the pin's reader writes the row under — it ORs the same bit back on
/// (`IAvatarService.cs` 411, `appearance.SetAttachment(point | 0x80, …)`), and
/// the reader before it clears the point's whole list through 646.
const POINT_MASK: i32 = 0x7F;

/// The explicit changes a presence made while its stored rows were unknown
/// (Q887), applied to the rows this worker read back.
///
/// The rules are `AvatarAppearance`'s own, run in the order the wearer made the
/// changes, because the merge has to reach the state the presence's model would
/// have reached had it started from these rows — and the pin's own model starts
/// from nothing, which is why Q571g's `None` and this merge are both needed:
/// the pin persists the object 1414 wrote, and Ferroan reads the row back.
///
/// * A wear runs `SetAttachment` (634–688). Its own lift of the record the item
///   already sits at (668–670, which is `DetachAttachment` 724–745 — the FIRST
///   match in key order) comes first, so an item moved from one point to another
///   leaves the point it was on; then the append bit at 675 picks
///   `AppendAttachment` (582–605), which skips a point that already carries the
///   item, or `ReplaceAttachment` (607–617), which drops the point's whole list
///   and leaves the record alone on it. The key is the point with `0x80`
///   stripped either way (678–684). The already-attached refusal at 661–665
///   cannot fire on these rows: the reader answers a stored row's asset back as
///   `UUID.Zero` (`IAvatarService.cs` 411), so the first of that line's two
///   conditions is false and 670's lift runs — which is the lift above.
/// * A take-off runs `DetachAttachment` (724–745) alone, which lifts by item and
///   not by point and takes the point's entry with it once the list runs empty
///   (736–738). The change's own point is not consulted, because the pin's lift
///   consults none; it rides for the readout and for the frame's own record.
///
/// 645–646's zero-item removal is not one of the merge's branches, because no
/// recorded change carries a nil item: the wear path refuses one at 1397–1401
/// before it reaches 1414, and `scene_attachments.rs` 1374–1379 ports that
/// refusal, while a take-off lifts by an item the frame's model never holds as
/// nil because its own reader skips one (`IAvatarService.cs` 409–411, 411 sitting
/// inside the `TryParse`). The reader's clear at 406 is the one nil-item call the
/// pin makes, and it is the login replay's, not a change the wearer made.
///
/// The merge is idempotent, so a second save for the same presence writes the
/// same rows: a wear whose item already sits at its point is skipped by
/// `AppendAttachment` or dropped by `ReplaceAttachment`, and a take-off whose
/// item is gone finds nothing to lift.
fn apply_changes(rows: &mut BTreeMap<i32, Vec<AppearanceItem>>, changes: &[AttachmentChange]) {
    for change in changes {
        // 668–670's lift for a wear, and 859–861's for a take-off.
        lift_item(rows, change.item);
        if !change.worn {
            continue;
        }
        let point = change.point & POINT_MASK;
        if change.point & APPEND_BIT == 0 {
            // 615: `m_attachments[attach.AttachPoint] = new List<…> { attach }`
            // is an indexer store, so the point's whole list is dropped.
            rows.insert(
                point,
                vec![AppearanceItem {
                    item: change.item,
                    asset: uuid::Uuid::nil(),
                }],
            );
        } else {
            let list = rows.entry(point).or_default();
            if !list.iter().any(|prev| prev.item == change.item) {
                list.push(AppearanceItem {
                    item: change.item,
                    asset: uuid::Uuid::nil(),
                });
            }
        }
    }
}

/// `AvatarAppearance.DetachAttachment` (724–745) over the rows this worker read
/// back: the first record in key order whose item matches leaves its list, and
/// the point's entry leaves with it once the list runs empty (736–738). It
/// answers nothing: whether a record was there is the frame's own answer, given
/// when it recorded the change, and the point the record sat at is re-read here
/// because the search and the lift are two borrows of the same map, as
/// `AppearanceAttachments::detach_attachment` makes them in `ferroan-scene`.
///
/// 736–738's removal has no readout, and the pin says why: `AvatarData`'s own
/// constructor builds the `_ap_` keys from `GetAttachments()` keeping only a
/// non-zero item and creating a point's list inside that test
/// (`IAvatarService.cs` 259–271, the guard at 263 and the list at 265–266), so a
/// point left behind holding an empty list posts no `_ap_<point>` key at all —
/// the same form as one taken away, and a later wear at the point reaches the
/// same list through `entry(..).or_default()` either way.
/// `AvatarData::from_appearance`
/// (`crates/ferroan-services/src/avatar/appearance.rs` 325–340, the nil filter
/// at 327 and the `if !ids.is_empty()` at 337) keeps both halves of it. No
/// posted form can tell the two apart, so
/// `a_lift_takes_the_emptied_point_with_it_and_a_later_wear_lands_in_one_list`
/// below runs `apply_changes` over the map itself and reads it back; that is the
/// only witness the branch has.
fn lift_item(rows: &mut BTreeMap<i32, Vec<AppearanceItem>>, item: uuid::Uuid) {
    let Some((&point, _)) = rows
        .iter()
        .find(|(_, list)| list.iter().any(|row| row.item == item))
    else {
        return;
    };
    let Some(list) = rows.get_mut(&point) else {
        return;
    };
    if let Some(index) = list.iter().position(|row| row.item == item) {
        list.remove(index);
    }
    if list.is_empty() {
        rows.remove(&point);
    }
}

/// `GetAvatar` (`AvatarServicesConnector.GetAvatar`) read back as the appearance
/// record. The write replaces the visual parameters, the height and the
/// attachment rows from the job and keeps this row's wearable set and serial.
async fn stored(endpoint: &str, agent: uuid::Uuid) -> Result<AvatarAppearance, SaveError> {
    let mut fields = service_fields("getavatar");
    fields.insert("UserID".into(), Field::Str(agent.to_string()));
    let reply = service_form(endpoint, &fields).await?;
    record(&reply)
}

/// The `result` map of a `getavatar` reply, through the avatar service's own
/// reader so the row Ferroan writes is the row the service stores.
fn record(reply: &FieldMap) -> Result<AvatarAppearance, SaveError> {
    let Some(Field::Map(data)) = reply.get("result") else {
        return Err(SaveError::Record);
    };
    // The reply is outside input, and the pinned handler always carries the
    // field: `AvatarServerPostHandler.GetAvatar` (114) puts
    // `avatar.ToKeyValuePairs()` in the `result` element, and
    // `ToKeyValuePairs` (`IAvatarService.cs` 182) writes `AvatarType`
    // unconditionally — the capture's stored replies carry
    // `<AvatarType>1</AvatarType>`. C#'s own reader is lenient (165–166:
    // an absent field keeps the default, an unparseable value is zeroed by
    // `Int32.TryParse`), but C# never writes a read-back `AvatarType` — its
    // writer builds from the appearance and sets 1 (215) — so no pinned
    // behaviour backs a default here, and writing one back would corrupt the
    // stored row. A missing or unparseable `AvatarType` therefore fails the
    // save (`SaveError::Record`, which `run` logs). The parse is the pin's
    // `Int32.TryParse` itself (`ferroan_services::parse_i32`): it strips the
    // edges .NET's integer parsers strip — the whitespace U+0009 through
    // U+000D and U+0020, then trailing NULs, then the whitespace again — and
    // no others, so a value padded with the Unicode whitespace .NET refuses
    // (`char::is_whitespace` counts it, the parsers do not) fails the save
    // rather than being trimmed and written back.
    let avatar_type = match data.get("AvatarType") {
        Some(field) => parse_i32(&field_text(field)?).ok_or(SaveError::Record)?,
        None => return Err(SaveError::Record),
    };
    let mut fields = Vec::with_capacity(data.len());
    for (name, field) in data {
        if name == "AvatarType" {
            continue;
        }
        fields.push((name.clone(), field_text(field)?));
    }
    let data = AvatarData {
        avatar_type,
        fields,
    };
    data.to_appearance()
        .map_err(|_| SaveError::Record)?
        .ok_or(SaveError::Record)
}

fn field_text(field: &Field) -> Result<String, SaveError> {
    match field {
        Field::Str(text) => Ok(text.clone()),
        Field::Int(number) => Ok(number.to_string()),
        Field::Uuid(text) => Ok(text.clone()),
        _ => Err(SaveError::Record),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outfit window holding nothing, which is what a job built by hand has:
    /// no frame holds an outfit for it, so the resolution's lookup leg has
    /// nothing to keep (Q917 FIX 4) and the snapshot's own asset stands.
    fn no_outfit() -> ferroan_scene::outfit_window::OutfitWindow {
        ferroan_scene::outfit_window::OutfitWindow::new()
    }

    /// The `result` map a `getavatar` reply carries is read back as the
    /// record. A constructed reply: the two wearable rows carry the pinned
    /// `DEFAULT_BODY_ITEM`/`DEFAULT_SKIN_ITEM` pairs (`AvatarWearable.cs`
    /// 78–85), and the `VisualParams` list is a short synthetic one — the
    /// pinned default (`SetDefaultParams`) is the long array
    /// `ferroan_types::DEFAULT_VISUAL_PARAMS` carries, which the
    /// connector-capture test in `fixtures/avatar/connector.json` exercises
    /// for real.
    #[test]
    fn a_getavatar_reply_reads_as_the_stored_record() {
        let reply: FieldMap = FieldMap::from([(
            "result".into(),
            Field::Map(FieldMap::from_iter([
                ("AvatarType".into(), Field::Str("1".into())),
                ("Serial".into(), Field::Str("0".into())),
                ("AvatarHeight".into(), Field::Str("1.9".into())),
                (
                    "VisualParams".into(),
                    Field::Str("128,128,128,64,32,16,8,4,2,1,0,0,0,0,0,0,0,0,0,0,0".into()),
                ),
                (
                    "Wearable 0:0".into(),
                    Field::Str(
                        "66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73"
                            .into(),
                    ),
                ),
            ])),
        )]);
        let appearance = record(&reply).unwrap();
        assert_eq!(appearance.serial, 0);
        assert_eq!(appearance.height, 1.9);
        assert_eq!(appearance.wearables[0].items().len(), 1);
        assert!(!appearance.visual_params.is_empty());
    }

    /// A reply with no `result` map, one the service cannot read, or a row
    /// whose `AvatarType` is unparseable or absent is a record error the
    /// worker logs; it never panics on the reply, and it never writes a
    /// default `AvatarType` back into the stored row.
    #[test]
    fn a_malformed_reply_is_a_record_error() {
        let empty: FieldMap = FieldMap::new();
        assert!(matches!(record(&empty), Err(SaveError::Record)));
        let null: FieldMap = FieldMap::from([("result".into(), Field::Null)]);
        assert!(matches!(record(&null), Err(SaveError::Record)));
        let row = |avatar_type: Option<Field>| {
            let mut data = FieldMap::from([
                ("Serial".into(), Field::Str("0".into())),
                ("AvatarHeight".into(), Field::Str("1.9".into())),
            ]);
            if let Some(field) = avatar_type {
                data.insert("AvatarType".into(), field);
            }
            FieldMap::from([("result".into(), Field::Map(data))])
        };
        assert!(matches!(
            record(&row(Some(Field::Str("one".into())))),
            Err(SaveError::Record)
        ));
        assert!(matches!(record(&row(None)), Err(SaveError::Record)));
    }

    /// The pin's `Int32.TryParse` edges decide what counts as unparseable:
    /// the ASCII-space padding and the trailing NUL parse here as they parse
    /// there (probed on .NET 10, `crates/ferroan-services/src/dotnet.rs`),
    /// and a value padded with the Unicode whitespace .NET's integer parsers
    /// refuse fails the save instead of being trimmed and written back.
    #[test]
    fn the_avatar_type_parse_uses_the_pinned_int32_edges() {
        let reply = |avatar_type: &str| -> FieldMap {
            FieldMap::from([(
                "result".into(),
                Field::Map(FieldMap::from_iter([
                    ("AvatarType".into(), Field::Str(avatar_type.to_owned())),
                    ("Serial".into(), Field::Str("0".into())),
                ])),
            )])
        };
        for ok in [" 1 ", "\t1\r\n", "1\0", "0001"] {
            assert!(
                record(&reply(ok)).is_ok(),
                "{ok:?}: the pin parses it, so the save must continue"
            );
        }
        for refused in ["1\u{a0}", "\u{a0}1", "1\u{200b}", "\0 1", "1,024"] {
            assert!(
                matches!(record(&reply(refused)), Err(SaveError::Record)),
                "{refused:?}: the pin refuses it, so the save must fail"
            );
        }
    }

    use std::sync::{Arc, Mutex};

    /// The two `setavatar` reply forms the pinned handler writes:
    /// `AvatarServerPostHandler.SuccessResult` (224) and `FailureResult` (246),
    /// both `Util.DocToBytes` of a `<ServerResponse><result>…</result>` document
    /// — the same bytes `ferroan-services`' `griduser::wire` SUCCESS_XML and
    /// FAILURE_XML carry. The connector accepts only `result` equal to `success`
    /// ignoring case (AvatarServicesConnector.cs 170), so `Success` passes and
    /// `Failure` does not.
    const SUCCESS_XML: &str =
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Success</result>\n</ServerResponse>";
    const FAILURE_XML: &str =
        "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <result>Failure</result>\n</ServerResponse>";

    /// The agents the stub answers for: the write succeeds, the write is
    /// refused, the write carries no `result` field, the read carries no
    /// record, and the read carries an unreadable `AvatarType`.
    const WRITTEN: u128 = 101;
    const REFUSED: u128 = 102;
    const RESULTLESS: u128 = 103;
    const UNREADABLE: u128 = 104;
    const BAD_TYPE: u128 = 105;
    /// The agent whose stored row carries an attachment the wearer has taken
    /// off and whose job carries one they have put on (Q571g's first FIX).
    const WORN: u128 = 106;
    /// The agent whose stored row carries an attachment and whose job carries no
    /// list at all, because the login read failed (Q571g's third FIX).
    const UNREAD: u128 = 107;

    /// One inventory item id of an attachment row, in the `00000000-0000-4000-
    /// 8000-…` shape `fixtures/avatar/appearance.json`'s write cases use.
    fn worn_id(n: u128) -> uuid::Uuid {
        uuid::Uuid::from_u128(0x5711_0000_0000_4000_8000_0000_0000_0000 | n)
    }

    /// A constructed stored row the stub reads back for the failure-path
    /// tests, in the wire form the pinned C# writes:
    /// `AvatarServerPostHandler.GetAvatar` puts `avatar.ToKeyValuePairs()` in
    /// a `result` element typed `List`, and `ServerUtils.BuildXmlData` (441)
    /// encodes every element name with `XmlConvert.EncodeLocalName`, so the
    /// space and colon of `Wearable 0:0` travel as `_x0020_` and `_x003a_` —
    /// the escaping `parse_xml_response` decodes back. Its row content is
    /// synthetic; the pinned-form test serves the capture's `stored_reply`
    /// instead, and `fixtures/avatar/connector.json` is the reference for the
    /// row's real shape.
    const STORED_XML: &str = concat!(
        "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\">",
        "<AvatarType>1</AvatarType><Serial>0</Serial><AvatarHeight>1.9</AvatarHeight>",
        "<VisualParams>128,128,128,64,32,16,8,4,2,1,0,0,0,0,0,0,0,0,0,0,0</VisualParams>",
        "<Wearable_x0020_0_x003a_0>66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73</Wearable_x0020_0_x003a_0>",
        "<Wearable_x0020_1_x003a_0>77c41e39-38f9-f75a-024e-585989bfabc9:77c41e39-38f9-f75a-024e-585989bbabbb</Wearable_x0020_1_x003a_0>",
        "</result></ServerResponse>"
    );

    /// A reply with no `result` field: the connector logs "does not contain
    /// result field" and returns false (AvatarServicesConnector.cs 168..177).
    const NO_RESULT_XML: &str =
        "<?xml version=\"1.0\"?><ServerResponse><note>1</note></ServerResponse>";

    /// The stub `/avatar` endpoint's state.
    #[derive(Default)]
    struct Stub {
        /// The `setavatar` forms received, decoded, in arrival order.
        posts: Vec<Vec<(String, String)>>,
        /// The `getavatar` forms received, decoded, in arrival order.
        reads: Vec<Vec<(String, String)>>,
        /// The agents whose `setavatar` reply is the failure form.
        refuse: Vec<String>,
        /// The agents whose `setavatar` reply carries no `result` field.
        resultless: Vec<String>,
        /// The agents whose `getavatar` reply carries no record.
        unreadable: Vec<String>,
        /// The `getavatar` reply the pinned-form test serves instead of
        /// `STORED_XML`: the capture's `stored_reply`.
        stored_reply: Option<String>,
        /// The `setavatar` reply it serves instead of the built-in forms: the
        /// capture's `write_reply`.
        write_reply: Option<String>,
        /// `getavatar` reads back the row the last `setavatar` wrote instead of
        /// `STORED_XML` (Q917 FIX 4). `AvatarService.SetAvatar` deletes every row
        /// before rewriting it (`AvatarService.cs` 93, quoted by the "KEEP the
        /// slot" comment at `AvatarFactoryModule.cs` 981-984), so a service that
        /// answered a fixed row would let a save write a zero asset over one it
        /// had just resolved without the read-back ever showing it.
        echo: bool,
        /// A semaphore every `setavatar` waits on before it answers, with no
        /// permits held back the worker inside the write and past the record of
        /// the post (Q917 FIX 4). That is the interleaving the pin has no cause
        /// to reach — its close writes the row synchronously
        /// (`AvatarFactoryModule.cs` 129-148) — and the only one in which a job
        /// the frame queues next holds a copy taken before the resolution exists.
        /// `add_permits` lets the write through; the wait is past the lock on the
        /// state, so a test can still read the posts while it is held.
        hold: Option<Arc<tokio::sync::Semaphore>>,
    }

    /// A stub avatar service on loopback. `getavatar` reads back
    /// `STORED_XML` (or the `stored_reply` override the pinned-form test
    /// supplies), except for an `unreadable` agent. `setavatar` is recorded —
    /// with its form — and answered with the pinned reply forms,
    /// `SUCCESS_XML`/`FAILURE_XML` (or the `write_reply` override), the
    /// `Util.DocToBytes` of `<result>Success</result>` / `<result>Failure</result>`
    /// that `AvatarServerPostHandler`'s `SuccessResult` (224) and
    /// `FailureResult` (246) build, and that the connector accepts at
    /// `AvatarServicesConnector.cs` 170 (`result.ToString().ToLower() ==
    /// "success"`). Returns the base uri, the shared state and the serve task.
    async fn spawn_stub(stub: Stub) -> (String, Arc<Mutex<Stub>>, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let stub = Arc::new(Mutex::new(stub));
        let handler_state = Arc::clone(&stub);
        let app = axum::Router::new().route(
            "/avatar",
            axum::routing::post(move |body: String| {
                let stub = Arc::clone(&handler_state);
                async move {
                    let fields = form_fields(&body);
                    // The lock is taken and let go inside the block, so nothing it
                    // borrows is live across the wait below: a `MutexGuard` is not
                    // `Send`, and a handler's future has to be for `axum` to take
                    // the closure as one.
                    let (reply, hold) = {
                        let mut state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
                        let value = |name: &str| {
                            fields
                                .iter()
                                .find(|(key, _)| key == name)
                                .map(|(_, value)| value.clone())
                                .unwrap_or_default()
                        };
                        match value("METHOD").as_str() {
                            "getavatar" => {
                                let unreadable = state
                                    .unreadable
                                    .iter()
                                    .any(|agent| *agent == value("UserID"));
                                state.reads.push(fields);
                                let stored = state.stored_reply.clone();
                                if unreadable {
                                    (NO_RESULT_XML.to_owned(), None)
                                } else {
                                    (stored.unwrap_or_else(|| STORED_XML.to_owned()), None)
                                }
                            }
                            "setavatar" => {
                                let user = value("UserID");
                                state.posts.push(fields.clone());
                                if state.echo {
                                    state.stored_reply = Some(echoed_row(&fields));
                                }
                                let refused = state.refuse.contains(&user);
                                let resultless = state.resultless.contains(&user);
                                let write = state.write_reply.clone();
                                let reply = if refused {
                                    FAILURE_XML.to_owned()
                                } else if resultless {
                                    NO_RESULT_XML.to_owned()
                                } else {
                                    write.unwrap_or_else(|| SUCCESS_XML.to_owned())
                                };
                                // The post and the echo above are recorded before
                                // the hold, so a test reading them is not held
                                // behind the write it is waiting for (Q917 FIX 4).
                                (reply, state.hold.clone())
                            }
                            _ => (NO_RESULT_XML.to_owned(), None),
                        }
                    };
                    if let Some(semaphore) = hold {
                        let _ = semaphore.acquire().await;
                    }
                    reply
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (format!("http://127.0.0.1:{port}"), stub, task)
    }

    /// The percent-decoded form fields of a posted body: `build_query_string`
    /// writes `+` for a space and `%xx` (lowercase) for every other unsafe byte.
    fn form_fields(body: &str) -> Vec<(String, String)> {
        body.split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (decode_form(name), decode_form(value))
            })
            .collect()
    }

    fn decode_form(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'+' => {
                    out.push(b' ');
                    index += 1;
                }
                b'%' if index + 3 <= bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
                    out.push(u8::from_str_radix(hex, 16).unwrap());
                    index += 3;
                }
                byte => {
                    out.push(byte);
                    index += 1;
                }
            }
        }
        String::from_utf8(out).unwrap()
    }

    /// The `fixtures/avatar/connector.json` capture, with its pin: the
    /// recorded forms, replies and rows the pinned connector ran against the
    /// pinned Robust avatar service.
    fn connector_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/avatar/connector.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        fixture
    }

    /// A recorded form's `fields` as ordered (name, value) pairs.
    fn pairs(value: &serde_json::Value) -> Vec<(String, String)> {
        value
            .as_array()
            .expect("a recorded form's fields")
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().expect("a field name").to_owned(),
                    pair[1].as_str().expect("a field value").to_owned(),
                )
            })
            .collect()
    }

    /// `save()` posts the `setavatar` form the pinned connector posts
    /// (`AvatarServicesConnector.cs` 142: VERSIONMIN, VERSIONMAX, METHOD,
    /// UserID, then the row's key-value pairs), field for field, in the
    /// connector's order and count, and takes its `Success` reply.
    ///
    /// The expectations are the reference's, not this run's: the stub serves
    /// the capture's `stored_reply` and `write_reply`, and the worker's read
    /// and write forms must equal the capture's `read_form` and `write_form`
    /// exactly. The capture is recorded by `cargo xtask avatar
    /// connector-generate`: the pinned `AvatarServicesConnector`, pointed at
    /// a recording handler in front of the pinned Robust avatar service
    /// (`AvatarServerPostHandler` + `AvatarService` + the SQLite plugin) at
    /// Pin10 `7dbaf74dd6`, runs the deferred-save scenario end to end — seed
    /// the row, read it back, apply the packet's visual parameters and size,
    /// write it back, read it back — so the stored wearable rows, the default
    /// slots C#'s `ToAvatarAppearance` fills, the field count and the reply
    /// bytes are all the pinned C#'s own. A worker that wrote a form the
    /// pinned service would reject, or one that dropped or added a field,
    /// diverges from the capture and fails here. The capture's fifth step, the
    /// read-back after the write, is not consulted here: every value an
    /// assertion on it could take is already pinned by those exact comparisons,
    /// and `the_capture_stores_the_job_it_records` checks that row against the
    /// job on its own terms. The two scenarios differ:
    /// "partial" stores only the two default wearable rows, so the form must
    /// carry the HAIR and EYES defaults C# fills into the empty slots;
    /// "defaults" stores the whole default appearance, so every stored row
    /// must survive and no slot be filled.
    #[tokio::test]
    async fn a_save_posts_the_pinned_setavatar_form_and_takes_success() {
        let fixture = connector_fixture();
        let scenarios = fixture["scenarios"].as_array().expect("the scenarios");
        assert_eq!(scenarios.len(), 2, "two recorded scenarios");
        for scenario in scenarios {
            let name = scenario["name"].as_str().expect("a scenario name");
            assert_eq!(
                scenario["write_accepted"],
                serde_json::json!(true),
                "{name}: the pinned service did not accept its own captured form"
            );
            let agent = uuid::Uuid::parse_str(scenario["agent"].as_str().expect("the agent"))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let job = AppearanceSave {
                agent,
                visual_params: scenario["job"]["visual_params"]
                    .as_array()
                    .expect("the job's visual parameters")
                    .iter()
                    .map(|value| value.as_u64().expect("a parameter byte") as u8)
                    .collect(),
                height: scenario["job"]["height"]
                    .as_f64()
                    .expect("the job's height") as f32,
                // Neither recorded scenario wears an attachment, so neither
                // its stored reply nor its write form carries an `_ap_` row
                // and the job has read them and none to hand on. Neither job
                // carries a change either: a presence whose rows were read
                // records none (Q887).
                attachments: Some(Vec::new()),
                changes: Vec::new(),
                wearables: Vec::new(),
                named: HashSet::new(),
                unreadable: false,
            };
            let stub = Stub {
                stored_reply: Some(
                    scenario["stored_reply"]
                        .as_str()
                        .expect("the captured stored reply")
                        .to_owned(),
                ),
                write_reply: Some(
                    scenario["write_reply"]
                        .as_str()
                        .expect("the captured write reply")
                        .to_owned(),
                ),
                ..Default::default()
            };
            let (uri, stub, task) = spawn_stub(stub).await;
            save(&uri, &job, None, &no_outfit(), &mut Vec::new())
                .await
                .unwrap_or_else(|error| panic!("{name}: the save failed: {error}"));
            task.abort();

            let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(state.reads.len(), 1, "{name}: one read arrives");
            assert_eq!(state.posts.len(), 1, "{name}: one write arrives");
            assert_eq!(
                state.reads[0],
                pairs(&scenario["read_form"]["fields"]),
                "{name}: the getavatar form differs from the connector's"
            );
            let write = &scenario["write_form"];
            assert_eq!(
                write["method"].as_str(),
                Some("setavatar"),
                "{name}: the capture's write form is not a setavatar"
            );
            assert_eq!(
                state.posts[0].len(),
                write["count"].as_u64().expect("the count") as usize,
                "{name}: the form count differs from the connector's"
            );
            assert_eq!(
                state.posts[0],
                pairs(&write["fields"]),
                "{name}: the setavatar form differs from the connector's"
            );
            // The capture's fifth step — the row the pinned service read back
            // after the write — is deliberately not consulted here. Every value
            // an assertion on it could take is already pinned by the two exact
            // comparisons above, so such an assertion cannot fail for anything
            // `save()` does; `the_capture_stores_the_job_it_records` below checks
            // that row on its own terms, against the job.
        }
    }

    /// The capture's own consistency, not the worker's: the row the pinned
    /// service read back after the write carries the job's height and visual
    /// parameters. This test cannot fail for anything `save()` does, and that is
    /// its purpose — a regenerated capture that recorded the read before the
    /// write, or from another agent, fails here instead of leaving the test above
    /// to pass against a row that never happened. Numeric rather than textual,
    /// because `1.95` and `1.950` are the same height and a string comparison
    /// would call them different.
    #[test]
    fn the_capture_stores_the_job_it_records() {
        let fixture = connector_fixture();
        let scenarios = fixture["scenarios"].as_array().expect("the scenarios");
        assert_eq!(scenarios.len(), 2, "two recorded scenarios");
        for scenario in scenarios {
            let name = scenario["name"].as_str().expect("a scenario name");
            let reply = ferroan_http::parse_xml_response(
                scenario["stored_after_reply"]
                    .as_str()
                    .expect("the captured stored-after reply"),
            )
            .unwrap_or_else(|error| panic!("{name}: {error}"));
            let result = match reply.get("result") {
                Some(Field::Map(map)) => map,
                other => panic!("{name}: the stored-after reply has no result map: {other:?}"),
            };
            let stored = |field: &str| match result.get(field) {
                Some(Field::Str(text)) => text.as_str(),
                other => panic!("{name}: the stored row has no readable {field}: {other:?}"),
            };
            let stored_height = stored("AvatarHeight")
                .parse::<f64>()
                .unwrap_or_else(|error| panic!("{name}: AvatarHeight is not a number: {error}"));
            let job_height = scenario["job"]["height"]
                .as_f64()
                .expect("the job's height");
            assert!(
                (stored_height - job_height).abs() < 1e-6,
                "{name}: the row the service stored is height {stored_height}, not the job's {job_height}"
            );
            let stored_params: Vec<u64> = stored("VisualParams")
                .split(',')
                .map(|part| part.trim().parse::<u64>().ok())
                .collect::<Option<Vec<u64>>>()
                .unwrap_or_else(|| panic!("{name}: VisualParams is not a list of bytes"));
            let job_params: Vec<u64> = scenario["job"]["visual_params"]
                .as_array()
                .expect("the job's visual parameters")
                .iter()
                .map(|value| value.as_u64().expect("a parameter byte"))
                .collect();
            assert_eq!(
                stored_params, job_params,
                "{name}: the row the service stored is not the job's parameters"
            );
        }
    }

    /// The presence's worn rows replace the stored row's, which is what the
    /// pin's write does. `SaveAppearance` hands the service the presence's own
    /// appearance (`AvatarFactoryModule.cs` 923 at Pin10 `7dbaf74dd6`), and
    /// `AvatarService.SetAvatar` deletes every appearance row the written
    /// appearance does not carry
    /// (`Source/OpenSim.Services.AvatarService/AvatarService.cs` 92), because
    /// `ToAvatarAppearance` reads them additively (its own comment at 100–105
    /// names the shirt that has been taken off). So the posted form carries the
    /// job's `_ap_` rows and none of
    /// the stored row's: the item the wearer put on arrives, and the one they
    /// took off is left for the service to delete.
    ///
    /// The rows themselves are the pinned C#'s: `fixtures/avatar/appearance.json`'s
    /// "constructed" write case records `ToKeyValuePairs` (`IAvatarService.cs`
    /// 258–271) writing `_ap_7` as two comma-joined item ids in the presence's
    /// own order and `_ap_3` alone, and
    /// `constructed_appearances_write_the_pin8_rows`
    /// (`crates/ferroan-services/src/avatar/appearance_tests.rs`) holds
    /// `AvatarData::from_appearance` and the service's own stored row to those
    /// bytes. An `_ap_` name needs no `XmlConvert.EncodeLocalName` escape — an
    /// underscore and digits are already legal — so the stub serves the key as
    /// the pinned handler writes it.
    #[tokio::test]
    async fn a_save_writes_the_presence_s_attachment_rows_over_the_stored_ones() {
        let taken_off = worn_id(0xa1);
        let worn = [worn_id(7), worn_id(8)];
        let stored = STORED_XML.replace(
            "</result></ServerResponse>",
            &format!("<_ap_5>{taken_off}</_ap_5></result></ServerResponse>"),
        );
        let job = AppearanceSave {
            agent: uuid::Uuid::from_u128(WORN),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            // Two rows at one point, in the presence's own order, as
            // `GetAttachments` (568–580) hands them and `ToKeyValuePairs`
            // writes them.
            attachments: Some(
                worn.iter()
                    .map(|item| WornAttachment {
                        point: 7,
                        item: *item,
                    })
                    .collect(),
            ),
            changes: Vec::new(),
            wearables: Vec::new(),
            named: HashSet::new(),
            unreadable: false,
        };
        let stub = Stub {
            stored_reply: Some(stored),
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        save(&uri, &job, None, &no_outfit(), &mut Vec::new())
            .await
            .expect("the write is accepted");
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(posts.len(), 1, "one write arrives");
        let field = |name: &str| {
            posts[0]
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            field("_ap_7").as_deref(),
            Some(format!("{},{}", worn[0], worn[1]).as_str()),
            "the presence's two rows at one point travel in its own order"
        );
        assert_eq!(
            field("_ap_5"),
            None,
            "the row the wearer took off is not written back, so the service's \
             delete-every-row write removes it"
        );
        assert_eq!(
            field("Wearable 0:0").as_deref(),
            Some("66c41e39-38f9-f75a-024e-585989bfaba9:66c41e39-38f9-f75a-024e-585989bfab73"),
            "the overwrite reaches the attachment rows and not the stored wearable set"
        );
    }

    /// A job carrying `None` keeps the stored rows instead of replacing them
    /// (Q571g's third FIX). `None` is a presence whose rows were never read —
    /// the login `getavatar` failed — so the read this worker makes above is the
    /// only thing that knows what the resident wears, and writing an empty set
    /// over it would take the saved attachments off: the service deletes every
    /// appearance row the written one does not carry (`AvatarService.cs` 112 at
    /// Pin10 `7dbaf74dd6`). The pin has no such write to make, its connector
    /// answering a failed call with `null` (`AvatarServicesConnector.cs` 99–140)
    /// and the appearance never built from it, and it states the same rule for
    /// the wearable half of this same save: an item this region cannot resolve
    /// "is a statement about the inventory lookup, not about what the avatar is
    /// wearing", and the slot keeps the wearable already in it
    /// (`AvatarFactoryModule.cs` 968–985, the rule at 979).
    ///
    /// Q887 keeps this leg exactly as it is and adds the one beside it: a job
    /// carrying `None` **and** a change merges that change into the rows read
    /// back, and a job carrying `None` and no change — the look-only save below,
    /// which is what an unread presence that wore and took nothing off sends —
    /// goes on preserving them.
    #[tokio::test]
    async fn a_save_with_rows_never_read_keeps_the_stored_ones() {
        let held = worn_id(0xb5);
        let stored = STORED_XML.replace(
            "</result></ServerResponse>",
            &format!("<_ap_5>{held}</_ap_5></result></ServerResponse>"),
        );
        let job = AppearanceSave {
            agent: uuid::Uuid::from_u128(UNREAD),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: None,
            changes: Vec::new(),
            wearables: Vec::new(),
            named: HashSet::new(),
            unreadable: false,
        };
        let stub = Stub {
            stored_reply: Some(stored),
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        save(&uri, &job, None, &no_outfit(), &mut Vec::new())
            .await
            .expect("the write is accepted");
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(posts.len(), 1, "one write arrives");
        let field = |name: &str| {
            posts[0]
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            field("_ap_5").as_deref(),
            Some(held.to_string().as_str()),
            "the stored row stands, because no list was read over it"
        );
        assert_eq!(
            field("VisualParams").as_deref(),
            Some("9,8,7"),
            "and the look the job carries is still written"
        );

        // The read-back is not run here. Q887's review FIX 3 named this exact
        // shape — the posted fields handed to Ferroan's own decoder — as the
        // reason a broken relog path could still pass a closing test, and the
        // decoder is the product under test rather than a witness of it. The
        // look-only save's next login is witnessed instead by
        // `a_failed_login_read_saves_a_wear_a_take_off_and_a_look` in `main.rs`,
        // where a real second admission reads the rows back out of what a real
        // worker wrote and compares them against the pin's own `relog`
        // observation for the same operation.
    }

    /// The saved attachment rows for every operation Q887's deferred save can
    /// make, each one compared against the pin's own observation of it.
    ///
    /// Q887's review FIX 3 named the shape this replaces: these tests built
    /// their jobs by hand, served rows of their own construction and read the
    /// relog back through Ferroan's own decoder, so a worker that wrote the
    /// wrong row — or none — could still pass. Every input and every
    /// expectation here comes from `fixtures/avatar/appearance.json`'s
    /// `operations`, which `cargo xtask avatar appearance-generate` records at
    /// Pin10 `7dbaf74dd6` by running the pin's own reader
    /// (`IAvatarService.ToAvatarAppearance` 398–412) and the pin's own writer
    /// (`AvatarData(AvatarAppearance)` 213–275) over the same stored fields: the
    /// fields the service holds before the operation, the form the write then
    /// persists, and the appearance the next login reads back out of them. The
    /// job is built from the recorded `kind`, `point` and `item` — which are
    /// Ferroan's `AttachmentChange`'s own three fields, the append bit riding in
    /// the point exactly as it does there — and not restated here, so no id or
    /// point exists on only one side of the comparison.
    ///
    /// Three tests went with it, and the coverage they carried is the fixture's:
    /// `a_wear_after_a_failed_read_reaches_the_rows_the_next_login_reads` and
    /// `a_take_off_after_a_failed_read_does_not_come_back_at_the_relog` read the
    /// relog back through the helper `relog`, which handed the posted fields to
    /// Ferroan's own `AvatarData::to_appearance` — the round trip FIX 3 names —
    /// and both operations are recorded here at the pin and walked for real in
    /// `main.rs`; `a_wear_with_no_append_bit_replaces_the_whole_point` is the
    /// fifth operation, "wear replacing the stored item", whose recorded fields
    /// keep only the replacement at `_ap_5` where the stored pair held two
    /// items. The helpers `stored_at_5`, `stored_at_points`, `field_of`,
    /// `relog` and `items_at` went with them, each used by those three alone.
    ///
    /// What is compared is the attachment rows and nothing else. The rest of the
    /// posted form — the wearable slots C# fills into the empty ones, the field
    /// count, the reply bytes — is the connector capture's, compared term for
    /// term by `a_save_posts_the_pinned_setavatar_form_and_takes_success`, and
    /// restating it here would put a second copy of that observation in the
    /// fixture for no new witness.
    ///
    /// The relog is not run here either: it needs a decoder, and the one this
    /// crate has is the product under test. `main.rs`'s
    /// `a_failed_login_read_saves_a_wear_a_take_off_and_a_look` admits a real
    /// second session, lets a real stub serve a real worker's write back, and
    /// compares the rows that arrival reads against the pin's `relog` for the
    /// same operation.
    #[tokio::test]
    async fn the_worker_writes_the_attachment_rows_the_pin_writes_for_each_operation() {
        let fixture = appearance_fixture();
        let operations = fixture["operations"]
            .as_array()
            .expect("the recorded operations");
        assert_eq!(operations.len(), 6, "the six recorded operations");
        for operation in operations {
            let name = operation["name"].as_str().expect("an operation name");
            let kind = operation["kind"].as_str().expect("an operation kind");
            let point = operation["point"].as_i64().expect("an operation point") as i32;
            let item = operation["item"].as_str();
            // The three doors a wearer's packet reaches, as the pin recorded
            // them. A look records no change at all: it is the save an unread
            // presence that wore and took nothing off sends.
            let changes = match kind {
                "wear" => vec![AttachmentChange::worn(point, recorded_item(name, item))],
                "take-off" => vec![AttachmentChange::taken_off(
                    point,
                    recorded_item(name, item),
                )],
                "look" => Vec::new(),
                other => panic!("{name}: no door for the recorded kind {other}"),
            };
            let job = AppearanceSave {
                agent: uuid::Uuid::from_u128(UNREAD),
                visual_params: vec![9, 8, 7],
                height: 1.95,
                attachments: None,
                changes,
                wearables: Vec::new(),
                named: HashSet::new(),
                unreadable: false,
            };
            let (uri, stub, task) = spawn_stub(stored_stub(&operation["stored"])).await;
            save(&uri, &job, None, &no_outfit(), &mut Vec::new())
                .await
                .unwrap_or_else(|error| panic!("{name}: the write was refused: {error:?}"));
            task.abort();

            let posts = stub
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .posts
                .clone();
            assert_eq!(posts.len(), 1, "{name}: one write arrives");
            // Both directions, because the two take-offs and the look-only save
            // differ from every other operation by a key the pin does not write
            // at all: a row the pin posts must be there with its value, and a
            // row it does not post must not be invented.
            let written = rows_of(&posts[0]);
            let expected = rows_of_object(operation["fields"].as_object().expect("the form"));
            assert_eq!(
                written, expected,
                "{name} ({kind} at {point}): the saved attachment rows"
            );
        }
    }

    /// The `fixtures/avatar/appearance.json` observations, with its pin: what the
    /// pinned reader and the pinned writer do to a set of stored fields.
    fn appearance_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/avatar/appearance.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION
        );
        fixture
    }

    /// The `getavatar` reply the stub serves for one recorded operation: the
    /// stored fields the pin read before it, written the way the pinned handler
    /// writes them — `AvatarServerPostHandler.GetAvatar` puts
    /// `avatar.ToKeyValuePairs()` in a `result` element typed `List`. The rows
    /// are the pin's own and not a Ferroan construction, which is the other half
    /// of what FIX 3 asked for: the read the worker makes is the read the
    /// service makes, over the fields the service was recorded as holding.
    fn stored_stub(stored: &serde_json::Value) -> Stub {
        let mut rows = String::new();
        for pair in stored.as_array().expect("the stored fields") {
            let key = pair[0].as_str().expect("a stored field name");
            let value = pair[1].as_str().expect("a stored field value");
            // `_ap_<point>` and nothing else. The rows are spliced into
            // `STORED_XML` rather than written through
            // `ferroan_http::build_xml_response`, which is the only writer that
            // runs `encode_local_name` over a name, so a recorded key carrying a
            // space or a colon would go out as an invalid element name, the
            // reader's `catch` would answer the empty map and the save would
            // fail on a read that looks like it succeeded. That is the shape
            // `main.rs`'s `stored_avatar_xml` hit and this refuses by name
            // instead.
            assert!(
                key.bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
                "{key}: a stored key this reply cannot name without escaping"
            );
            rows.push('<');
            rows.push_str(key);
            rows.push('>');
            rows.push_str(value);
            rows.push_str("</");
            rows.push_str(key);
            rows.push('>');
        }
        Stub {
            stored_reply: Some(STORED_XML.replace(
                "</result></ServerResponse>",
                &format!("{rows}</result></ServerResponse>"),
            )),
            ..Default::default()
        }
    }

    /// One recorded item id, with the operation's name in the panic: an id the
    /// pin could not have parsed would otherwise surface further down as a
    /// comparison against a row nothing wrote.
    fn recorded_item(operation: &str, item: Option<&str>) -> uuid::Uuid {
        let item = item.expect("a wear and a take-off each name an item");
        uuid::Uuid::parse_str(item).unwrap_or_else(|error| {
            panic!("{operation}: the recorded item {item:?} is not a uuid: {error}")
        })
    }

    /// The attachment rows of one posted form, in key order: every `_ap_` key
    /// and its comma-joined ids, which is the whole of what the service stores
    /// about what the avatar wears.
    fn rows_of(post: &[(String, String)]) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = post
            .iter()
            .filter(|(key, _)| key.starts_with("_ap_"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        rows.sort();
        rows
    }

    /// The same rows read out of one recorded form.
    fn rows_of_object(
        fields: &serde_json::Map<String, serde_json::Value>,
    ) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = fields
            .iter()
            .filter(|(key, _)| key.starts_with("_ap_"))
            .map(|(key, value)| {
                (
                    key.clone(),
                    value.as_str().expect("a recorded row").to_owned(),
                )
            })
            .collect();
        rows.sort();
        rows
    }
    /// The merge's own two rules off the rows map and not off the wire, because
    /// one of them has no readout: a posted form cannot tell a point whose entry
    /// 736–738 took away from one left behind holding an empty list, since the
    /// writer posts no key for an empty list either way. The map can, and this
    /// is the only test that reads it.
    #[test]
    fn a_lift_takes_the_emptied_point_with_it_and_a_later_wear_lands_in_one_list() {
        let held = worn_id(0xb5);
        let put_on = worn_id(0xc1);
        let mut rows = std::collections::BTreeMap::from([(
            5,
            vec![AppearanceItem {
                item: held,
                asset: uuid::Uuid::nil(),
            }],
        )]);

        // The take-off's lift, and 736–738 with it: the last record leaves and
        // so does the point.
        apply_changes(&mut rows, &[AttachmentChange::taken_off(5, held)]);
        assert!(
            rows.is_empty(),
            "736–738 takes the point's entry with the last record"
        );

        // A wear at that point now starts from nothing, and `AppendAttachment`
        // 582–605 creates the point with the record rather than finding a list
        // already there.
        apply_changes(&mut rows, &[AttachmentChange::worn(0x80 | 5, put_on)]);
        assert_eq!(
            rows.get(&5).map(|list| list.len()),
            Some(1),
            "the wear lands in one list, not in two"
        );
        assert_eq!(rows.get(&5).map(|list| list[0].item), Some(put_on));
    }

    /// A refused write (the `Failure` form) and a write reply with no `result`
    /// field are both `Refused`: the connector returns false in either case
    /// (AvatarServicesConnector.cs 168..177) and the worker logs it. The
    /// acceptance is the connector's own — `result` equal to `success`,
    /// compared without regard to case, which the pinned `Success` spelling
    /// passes.
    #[tokio::test]
    async fn a_refused_or_resultless_write_is_a_save_error() {
        let stub = Stub {
            refuse: vec![uuid::Uuid::from_u128(REFUSED).to_string()],
            resultless: vec![uuid::Uuid::from_u128(RESULTLESS).to_string()],
            ..Default::default()
        };
        let (uri, _stub, task) = spawn_stub(stub).await;
        let job = |agent: u128| AppearanceSave {
            agent: uuid::Uuid::from_u128(agent),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: Vec::new(),
            named: HashSet::new(),
            unreadable: false,
        };
        assert!(matches!(
            save(&uri, &job(REFUSED), None, &no_outfit(), &mut Vec::new()).await,
            Err(SaveError::Refused)
        ));
        assert!(matches!(
            save(&uri, &job(RESULTLESS), None, &no_outfit(), &mut Vec::new()).await,
            Err(SaveError::Refused)
        ));
        task.abort();
    }

    /// A `getavatar` reply whose `AvatarType` is unparseable or absent fails
    /// the save before any write goes out: the reply is outside input, and
    /// the pinned handler always carries the field (`ToKeyValuePairs`,
    /// `IAvatarService.cs` 182 — the capture's stored replies carry
    /// `<AvatarType>1</AvatarType>`), so a row without a readable one is
    /// corrupt, and writing a default back would replace the stored value
    /// with the worker's guess. The worker logs the error and the row is
    /// left as it is.
    #[tokio::test]
    async fn an_unreadable_avatar_type_fails_the_save_and_posts_nothing() {
        let unparseable =
            STORED_XML.replace("<AvatarType>1</AvatarType>", "<AvatarType>one</AvatarType>");
        let absent = STORED_XML.replace("<AvatarType>1</AvatarType>", "");
        for (name, reply) in [("unparseable", unparseable), ("absent", absent)] {
            let job = AppearanceSave {
                agent: uuid::Uuid::from_u128(BAD_TYPE),
                visual_params: vec![9, 8, 7],
                height: 1.95,
                attachments: Some(Vec::new()),
                changes: Vec::new(),
                wearables: Vec::new(),
                named: HashSet::new(),
                unreadable: false,
            };
            let stub = Stub {
                stored_reply: Some(reply),
                ..Default::default()
            };
            let (uri, stub, task) = spawn_stub(stub).await;
            let result = save(&uri, &job, None, &no_outfit(), &mut Vec::new()).await;
            task.abort();
            assert!(
                matches!(result, Err(SaveError::Record)),
                "{name}: {result:?}"
            );
            let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(state.reads.len(), 1, "{name}: the read arrives");
            assert!(
                state.posts.is_empty(),
                "{name}: no setavatar form is posted"
            );
        }
    }

    /// The worker keeps draining after a failed read or write: a job whose
    /// `getavatar` carries no record and a job whose write is refused are both
    /// logged, and the next job is still written — C# ignores the
    /// `SetAppearance` result and continues.
    #[tokio::test]
    async fn the_worker_keeps_draining_after_a_failed_read_or_write() {
        let stub = Stub {
            unreadable: vec![uuid::Uuid::from_u128(UNREADABLE).to_string()],
            refuse: vec![uuid::Uuid::from_u128(REFUSED).to_string()],
            ..Default::default()
        };
        let (uri, stub, task) = spawn_stub(stub).await;
        let job = |agent: u128| AppearanceSave {
            agent: uuid::Uuid::from_u128(agent),
            visual_params: vec![9, 8, 7],
            height: 1.95,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: Vec::new(),
            named: HashSet::new(),
            unreadable: false,
        };
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(job(UNREADABLE)).await.unwrap();
        tx.send(job(REFUSED)).await.unwrap();
        tx.send(job(WRITTEN)).await.unwrap();
        drop(tx);
        // `run` returns once the frame's sender is gone.
        run(rx, uri, None, test_frame()).await;
        task.abort();

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(
            posts.len(),
            2,
            "the failed read posted nothing; the refused and good writes did"
        );
        let user = |fields: &[(String, String)]| {
            fields
                .iter()
                .find(|(key, _)| key == "UserID")
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        assert_eq!(user(&posts[0]), uuid::Uuid::from_u128(REFUSED).to_string());
        assert_eq!(user(&posts[1]), uuid::Uuid::from_u128(WRITTEN).to_string());
    }

    /// A frame the worker can post its resolutions to (Q917 FIX 4). No viewer is
    /// attached, so a post reaches a scene that holds no outfit for the agent and
    /// the scene leaves it alone; the tests below that observe a resolution build
    /// their own attached frame.
    fn test_frame() -> Arc<ferroan_scene::TerrainFrame> {
        Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap())
    }

    /// `fixtures/viewer-bakes/cases.json`, held to the pin this crate's reader
    /// is written against.
    fn viewer_bakes_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/viewer-bakes/cases.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["revision"],
            ferroan_http::REFERENCE_TRANQUILLITY_REVISION,
            "the recording was not made at the pin this crate reads against"
        );
        fixture
    }

    /// A recorded row list as the layers the pin's writer was handed, at the
    /// width it recorded. The rows are the non-empty slots only, so the width
    /// cannot be read back off them: `AvatarAppearance.Wearables` is a plain
    /// array (`AvatarAppearance.cs` 160) and its length is what the resolution
    /// loop at `AvatarFactoryModule.cs` 946 runs over and what
    /// [`resolve_assets`] answers with.
    fn layers_from(rows: &serde_json::Value, width: usize) -> Vec<WearableLayers> {
        let mut layers = vec![WearableLayers::default(); width];
        for row in rows.as_array().unwrap() {
            let ty = row["type"].as_u64().unwrap() as usize;
            assert!(
                ty < width,
                "a recorded row names slot {ty} of a set {width} wide"
            );
            layers[ty].add(AppearanceItem {
                item: uuid::Uuid::parse_str(row["item"].as_str().unwrap()).unwrap(),
                asset: uuid::Uuid::parse_str(row["asset"].as_str().unwrap()).unwrap(),
            });
        }
        layers
    }

    /// A recorded row list as the `Wearable <slot>:<index>` fields the pinned
    /// writer puts on the `setavatar` form (`IAvatarService.cs` 231, whose loop
    /// runs the array's own length), in the order it puts them.
    fn wearable_fields(rows: &serde_json::Value) -> Vec<(String, String)> {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    format!(
                        "Wearable {}:{}",
                        row["type"].as_u64().unwrap(),
                        row["index"].as_u64().unwrap()
                    ),
                    format!(
                        "{}:{}",
                        row["item"].as_str().unwrap(),
                        row["asset"].as_str().unwrap()
                    ),
                )
            })
            .collect()
    }

    /// The replies the stub inventory service answers. `RESULT` is the
    /// connector's `CheckReturn` (`XInventoryServicesConnector.cs` 132-146) and
    /// the two element names are the ones `build_folder` and `build_item` read;
    /// a refusal is `RESULT` false, which is the connector's null at 180-188
    /// (`GetRootFolder`) and 536-560 (`GetItem`).
    fn inventory_reply(folder: bool, asset: Option<uuid::Uuid>) -> String {
        if !folder {
            return "<?xml version=\"1.0\"?><ServerResponse><RESULT>False</RESULT></ServerResponse>".to_owned();
        }
        match asset {
            Some(asset) => format!(
                "<?xml version=\"1.0\"?><ServerResponse><RESULT>True</RESULT>\
                 <item type=\"List\"><ID>{asset}</ID><AssetID>{asset}</AssetID>\
                 <AssetType>6</AssetType><InvType>6</InvType><Name>the worn item</Name>\
                 <Owner>00000000-0000-0000-0000-000000000000</Owner></item></ServerResponse>"
            ),
            None => "<?xml version=\"1.0\"?><ServerResponse><RESULT>True</RESULT>\
                     <folder type=\"List\"><ID>00000000-0000-0000-0000-000000000001</ID>\
                     <Owner>00000000-0000-0000-0000-000000000001</Owner><Name>root</Name>\
                     <Type>0</Type><Version>1</Version></folder></ServerResponse>"
                .to_owned(),
        }
    }

    /// A stub `xinventory` on loopback. `GETROOTFOLDER` answers a root folder
    /// for every principal in `rooted` and a refusal for the rest; `GETITEM`
    /// answers the `assets` table and a refusal for an item it does not hold.
    /// The pin's own resolution runs against it, so the row it writes is the
    /// pin's. Which items the pin asked for is **not** recorded: the rig hands
    /// `SetAppearanceAssets` a scene inventory service and no decoration on it,
    /// so a test that named the asked set would have to derive it from the rule
    /// under test. The written row is the witness instead, and it is enough —
    /// a guard that did not `continue` before the lookup at 966 writes the
    /// table's asset for a default item where the pin writes the stored one.
    ///
    /// The table is shared rather than moved in (Q917 FIX 4) so a test can take
    /// an item out of it between two saves, which is the "an inventory service
    /// that answered late or not at all" leg the pin's own comment at
    /// `AvatarFactoryModule.cs` 974-991 names as one of the causes of a miss.
    async fn spawn_inventory(
        assets: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>>,
        rooted: Vec<uuid::Uuid>,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let rooted = Arc::new(rooted);
        let app = axum::Router::new().route(
            "/xinventory",
            axum::routing::post(move |body: String| {
                let assets = Arc::clone(&assets);
                let rooted = Arc::clone(&rooted);
                async move {
                    let fields = ferroan_http::parse_query_string(&body)
                        .unwrap_or_else(|error| panic!("the posted form will not parse: {error}"));
                    let value = |name: &str| match fields.get(name) {
                        Some(ferroan_http::Field::Str(text)) => text.clone(),
                        _ => String::new(),
                    };
                    match value("METHOD").as_str() {
                        "GETROOTFOLDER" => {
                            let principal = uuid::Uuid::parse_str(&value("PRINCIPAL")).ok();
                            inventory_reply(
                                principal.is_some_and(|agent| rooted.contains(&agent)),
                                None,
                            )
                        }
                        "GETITEM" => {
                            let id = uuid::Uuid::parse_str(&value("ID")).ok();
                            let held = assets.lock().unwrap_or_else(|poison| poison.into_inner());
                            let asset = id.and_then(|item| {
                                held.iter()
                                    .find(|(known, _)| *known == item)
                                    .map(|(_, asset)| *asset)
                            });
                            drop(held);
                            inventory_reply(true, asset)
                        }
                        _ => inventory_reply(false, None),
                    }
                }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (format!("http://127.0.0.1:{port}"), task)
    }

    /// The outfit the viewer listed, resolved through the inventory service and
    /// written back through the avatar service
    /// (`AvatarFactoryModule.SetAppearanceAssets` 940-1182, called at 921
    /// before `AvatarService.SetAppearance` at 923).
    ///
    /// Every expectation is the pinned C#'s own: `is_now_wearing.resolution` in
    /// `fixtures/viewer-bakes/cases.json` holds the outfit the pin's writer was
    /// handed, the inventory table it was handed and the rows it answered with,
    /// recorded at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
    ///
    /// Four of the cases are the ones a port gets wrong, and each is witnessed
    /// by the row the pin wrote:
    ///
    /// * `a-default-item-is-skipped-whole` — the pin's "Ignore ruth's assets"
    ///   guard (959-964) `continue`s at 963 *before* `GetItem` (966), so the table's
    ///   asset for that item is never consulted. The table names one, which is
    ///   what makes the skip observable: a port that resolves first and then
    ///   compares would write 0919 where the pin writes the stored 0916.
    /// * `an-empty-default-slot-is-not-guarded` and
    ///   `a-slot-past-the-legacy-bound-is-not-guarded` — the guard compares
    ///   against `DefaultWearables[i][0].ItemID`, and `AvatarWearable`'s indexer
    ///   answers a zero item past the end of a layer (210-219) while
    ///   `DefaultWearables` holds six (BODY, HAIR, SKIN, EYES, SHIRT, PANTS).
    ///   So slots 6 to 14 and every slot past fifteen compare against zero,
    ///   which the zero leg at 950-957 has already taken, and resolve. A port
    ///   that guarded "any slot the defaults name" or "every slot" would keep
    ///   0916 here.
    /// * `a-stranger-has-no-inventory` — `GetRootFolder` answering null (944)
    ///   skips the resolution whole and logs the pin's "appearance isn't going
    ///   to work" (1001), so the recorded rows stand untouched.
    ///
    /// `an-unknown-item-keeps-its-slot` is the change whose own comment (974-991)
    /// records that dropping it emptied the slot and `AvatarService.SetAvatar`'s
    /// delete-then-rewrite (`AvatarService.cs` 93) then took it out of the
    /// stored record altogether; `two-known-items-in-one-slot` is the index the
    /// written fields carry, which is why the row's second item resolves to its
    /// own asset rather than the first's.
    #[tokio::test]
    async fn an_outfit_the_viewer_listed_is_resolved_before_the_row_is_written() {
        let fixture = viewer_bakes_fixture();
        let resolution = &fixture["is_now_wearing"]["resolution"];
        let table = resolution["inventory"].as_array().unwrap();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = table
            .iter()
            .map(|pair| {
                (
                    uuid::Uuid::parse_str(pair["item"].as_str().unwrap()).unwrap(),
                    uuid::Uuid::parse_str(pair["asset"].as_str().unwrap()).unwrap(),
                )
            })
            .collect();
        let cases = resolution["cases"].as_array().unwrap();
        assert!(!cases.is_empty(), "the recording carries resolution cases");
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();

        for case in cases {
            let name = case["name"].as_str().unwrap();
            let agent = uuid::Uuid::parse_str(case["agent"].as_str().unwrap()).unwrap();
            let rooted = case["rooted"].as_bool().unwrap();
            let before = layers_from(&case["before"], case["worn_len"].as_u64().unwrap() as usize);
            assert_eq!(
                before
                    .iter()
                    .map(|layer| layer.items().len())
                    .sum::<usize>(),
                case["before"].as_array().unwrap().len(),
                "{name}: every recorded row reached the outfit the pin was handed"
            );

            let (uri, stub, task) = spawn_stub(Stub::default()).await;
            let (inventory_uri, inventory_task) = spawn_inventory(
                Arc::new(Mutex::new(assets.clone())),
                if rooted { vec![agent] } else { Vec::new() },
            )
            .await;
            let inventory = InventoryClient::new(&inventory_uri, http.clone()).unwrap();
            let job = AppearanceSave {
                agent,
                visual_params: vec![1, 2, 3],
                height: 1.9,
                // The rows are not what this test holds: the presence read them
                // and wore no attachment, and `STORED_XML` carries no `_ap_` key
                // either, so the write replaces none with none.
                attachments: Some(Vec::new()),
                changes: Vec::new(),
                wearables: before,
                named: HashSet::new(),
                unreadable: false,
            };
            save(&uri, &job, Some(&inventory), &no_outfit(), &mut Vec::new())
                .await
                .unwrap_or_else(|error| panic!("{name}: the save failed: {error}"));
            task.abort();
            inventory_task.abort();

            let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(state.posts.len(), 1, "{name}: one write arrives");
            let written: Vec<(String, String)> = state.posts[0]
                .iter()
                .filter(|(key, _)| key.starts_with("Wearable "))
                .cloned()
                .collect();
            drop(state);
            assert_eq!(
                written,
                wearable_fields(&case["after"]),
                "{name}: the row written is not the row the pin resolved to"
            );
        }
    }

    /// `ServerUtils.BuildXmlData`'s `XmlConvert.EncodeLocalName` (441) for the
    /// two characters a wearable key carries, so a form the stub received can be
    /// written back as the document `parse_xml_response` decodes.
    fn encode_key(name: &str) -> String {
        let mut out = String::with_capacity(name.len());
        for character in name.chars() {
            match character {
                ' ' => out.push_str("_x0020_"),
                ':' => out.push_str("_x003a_"),
                _ => out.push(character),
            }
        }
        out
    }

    /// The `getavatar` document the stub serves when [`Stub::echo`] is set: the
    /// row the last `setavatar` wrote, in the form the pinned handler answers
    /// with (`AvatarServerPostHandler.GetAvatar` 114 puts
    /// `avatar.ToKeyValuePairs()` in a `result` element typed `List`).
    fn echoed_row(fields: &[(String, String)]) -> String {
        let value = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        let mut document =
            String::from("<?xml version=\"1.0\"?><ServerResponse><result type=\"List\">");
        for name in ["AvatarType", "Serial", "AvatarHeight", "VisualParams"] {
            let text = value(name);
            if !text.is_empty() {
                document.push_str(&format!("<{name}>{text}</{name}>"));
            }
        }
        for (key, text) in fields {
            if key.starts_with("Wearable ") {
                document.push_str(&format!("<{key}>{text}</{key}>", key = encode_key(key)));
            }
        }
        document.push_str("</result></ServerResponse>");
        document
    }

    /// The asset one write carries for a slot, read off the `Wearable <slot>:0`
    /// field the pinned writer puts on the form (`IAvatarService.cs` 231, whose
    /// loop runs the array's own length). The field is `item:asset`, so the asset
    /// is the second half.
    fn worn_asset(post: &[(String, String)], slot: usize) -> Option<uuid::Uuid> {
        post.iter()
            .find(|(key, _)| key == &format!("Wearable {slot}:0"))
            .and_then(|(_, value)| value.split(':').nth(1))
            .and_then(|asset| uuid::Uuid::parse_str(asset).ok())
    }

    /// The nth `setavatar` form the stub received, polled to a deadline. The row
    /// write fires at the first frame tick past `APPEARANCE_SAVE_DELAY` on the
    /// frame's own thread and the worker's write follows it over HTTP, so neither
    /// lands at an instant a test can name.
    async fn next_write(stub: &Arc<Mutex<Stub>>, index: usize) -> Vec<(String, String)> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let posts = stub
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .posts
                .clone();
            if posts.len() > index {
                return posts[index].clone();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no {}th appearance write reached the avatar service in 30 s; {} arrived",
                index + 1,
                posts.len()
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Poll the frame's live outfit map until `item` holds `asset`, which is the
    /// resolution the worker reported back (Q917 FIX 4). The map is the one the
    /// region's circuits read for the wearables reply, so what it holds is also
    /// what the next reply names.
    async fn wait_for_outfit(
        frame: &ferroan_scene::TerrainFrame,
        agent: uuid::Uuid,
        item: uuid::Uuid,
        asset: uuid::Uuid,
    ) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let held = frame.outfit_window().get(agent);
            if held.is_some_and(|rows| {
                rows.iter().any(|layer| {
                    layer
                        .items()
                        .iter()
                        .any(|worn| worn.item == item && worn.asset == asset)
                })
            }) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the frame never held {item} at the asset the save resolved; the resolution did not reach it"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Poll until the frame holds `count` queued or in-flight writes for `agent`
    /// (Q917 finding 6). The row write fires at the first frame tick past
    /// `APPEARANCE_SAVE_DELAY` on the frame's own thread and `queue_save` raises
    /// the count before it hands the job over, so neither lands at an instant a
    /// test can name.
    async fn wait_for_queued(
        frame: &ferroan_scene::TerrainFrame,
        agent: uuid::Uuid,
        count: u32,
        what: &str,
    ) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while frame.pending_writes().queued(agent) != count {
            assert!(
                std::time::Instant::now() < deadline,
                "{what}: the frame never held {count} queued writes for {agent} in 30 s; it held {}",
                frame.pending_writes().queued(agent)
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Poll until the frame holds nothing for `agent` (Q917 finding 6): the
    /// retained entry going when the save worker settled the job that held it.
    async fn wait_for_gone(frame: &ferroan_scene::TerrainFrame, agent: uuid::Uuid, what: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while frame.outfit_window().held(agent).is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "{what}: the worker settled the job and the entry it held for {agent} is still in the window; the settling took nothing"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Attach a viewer so the frame holds a viewer link, which `queue_save` reads
    /// the look off and `now_wearing` refuses a post without
    /// (`attachment_save.rs`'s helper, which `buy_drive.rs`'s tests copy too).
    async fn attach(frame: &ferroan_scene::TerrainFrame, agent: uuid::Uuid) {
        use ferroan_scene::{AvatarLook, DeleteRights, ViewerLink};
        use std::sync::atomic::{AtomicBool, AtomicU32};

        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Wearer".to_owned(),
                last_name: "Outfit".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        let _local_id = frame.attach(agent, link).unwrap().wait().await.unwrap();
    }

    /// Q917 FIX 4. A save that resolved an item's asset leaves it on the outfit
    /// the frame holds, the way `SetAppearanceAssets` leaves it on the presence
    /// it mutates (`AvatarFactoryModule.cs` 921 and 970), or the next save writes
    /// the zero the viewer sent over the good stored asset.
    ///
    /// The walk is the frame's own and not a job built by hand: a viewer attached
    /// and logged in, the stored outfit seeded, a shirt change folded and queued
    /// at `APPEARANCE_SAVE_DELAY`, the write read off the wire, then a pants
    /// change with the inventory no longer holding the shirt — the "an inventory
    /// service that answered late or not at all, or an item from another grid" leg
    /// the pin's own comment at 974-991 names — and the second write read off the
    /// wire beside the first.
    ///
    /// The two assertions are the pinned C#'s. The shirt's asset survives the
    /// second save because the pin's presence holds it and the "KEEP the slot" leg
    /// keeps "the wearable the agent already has" (974-991); the pants keep the
    /// zero the viewer sent, because nothing ever resolved them and the fold's own
    /// `GetAsset` (1402-1404) answers zero for an item the slot did not hold. A
    /// worker that kept the resolution to itself reddens the first assertion and
    /// leaves the second green, which is why both are here.
    #[tokio::test]
    async fn a_later_save_keeps_the_asset_an_earlier_one_resolved() {
        let agent = uuid::Uuid::from_u128(0x0917_0004);
        let shirt = uuid::Uuid::from_u128(0x5171);
        let shirt_asset = uuid::Uuid::from_u128(0xa557);
        let pants = uuid::Uuid::from_u128(0x9a05);

        let (uri, stub, stub_task) = spawn_stub(Stub {
            echo: true,
            ..Default::default()
        })
        .await;
        let table: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>> =
            Arc::new(Mutex::new(vec![(shirt, shirt_asset)]));
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::clone(&table), vec![agent]).await;
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let inventory = InventoryClient::new(&inventory_uri, http).unwrap();

        let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap());
        // The worker the region's own startup installs, over the frame's queue:
        // the job the first change queues is taken here and not by this test.
        let worker = spawn(
            frame
                .appearance_inbox()
                .expect("the frame hands out its save inbox"),
            uri,
            Some(inventory),
            Arc::clone(&frame),
        );
        attach(&frame, agent).await;
        // `arrive` and not `post_login`: the login hold's body is not an actor
        // (`motion.rs` 672-674, `is_child` is `child || !actor`), and both the
        // fold's child guard and `queue_save`'s authoritative write barrier read
        // that. The region seats the arrival the same way
        // (`circuit_dispatch.rs`'s `Request::Arrive`).
        frame
            .arrive(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [0.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        // The seed rides the request queue and the fold the inbound one, so a
        // reply-bearing door between them is the barrier: the loop drains the
        // inbound queue before it answers a request ("A call sees every post its
        // caller made before it", `run.rs` 666), so awaiting `frames()` here puts
        // the seed in the scene before the first change is posted.
        frame
            .stored_wearables(agent, AvatarAppearance::default().wearables, false)
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();

        frame
            .now_wearing(
                agent,
                vec![ferroan_scene::now_wearing::Wearing {
                    item: shirt,
                    slot: 4,
                }],
            )
            .unwrap();
        let first = next_write(&stub, 0).await;
        assert_eq!(
            worn_asset(&first, 4),
            Some(shirt_asset),
            "the first save resolved the shirt through the inventory"
        );

        // The inventory no longer holds the shirt: a late answer, an answer that
        // never comes, or an item from another grid, the three the pin's own
        // comment at 974-991 names as the causes of a miss.
        table
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|(item, _)| *item != shirt);

        frame
            .now_wearing(
                agent,
                vec![ferroan_scene::now_wearing::Wearing {
                    item: pants,
                    slot: 5,
                }],
            )
            .unwrap();
        // No barrier between the two changes and the second write: the job is
        // built when the timer fires five seconds after the fold, not at the
        // fold, so the resolution the first save reported — posted as its write
        // completed — has reached the frame's copy by then in either order.
        let second = next_write(&stub, 1).await;
        assert_eq!(
            worn_asset(&second, 4),
            Some(shirt_asset),
            "the second save wrote a zero asset over the one the first resolved, which is the erasure the pin's own presence cannot make"
        );
        assert_eq!(
            worn_asset(&second, 5),
            Some(uuid::Uuid::nil()),
            "the pants the inventory never named an asset for keep the zero the viewer sent, as 974-991 keeps"
        );
        // The frame's copy holds the resolution too, which is the pin's presence
        // holding it at 970 and what the next job and the next wearables reply
        // carry. This is the same map the region's circuits read.
        wait_for_outfit(&frame, agent, shirt, shirt_asset).await;

        // The worker holds the frame's `Arc`, so it goes first: dropping it is
        // what lets the frame stop and join.
        worker.abort();
        stub_task.abort();
        inventory_task.abort();
    }

    /// A `getavatar` document carrying a recorded row list, in the form the
    /// pinned handler answers with: `AvatarServerPostHandler.GetAvatar` 114 puts
    /// `avatar.ToKeyValuePairs()` in a `result` element typed `List`, and
    /// `ServerUtils.BuildXmlData` 441 encodes every element name, which is the
    /// `_x0020_`/`_x003a_` escaping `parse_xml_response` decodes back. This is
    /// what [`Stub::stored_reply`] serves.
    fn stored_reply(rows: &serde_json::Value) -> String {
        let mut document = String::from(
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\">\
             <AvatarType>1</AvatarType><Serial>0</Serial><AvatarHeight>1.9</AvatarHeight>\
             <VisualParams>128,128,128,64,32,16,8,4,2,1,0,0,0,0,0,0,0,0,0,0,0</VisualParams>",
        );
        for (key, text) in wearable_fields(rows) {
            document.push_str(&format!("<{key}>{text}</{key}>", key = encode_key(&key)));
        }
        document.push_str("</result></ServerResponse>");
        document
    }

    /// The recorded `AgentIsNowWearing` merge case the FIX 3 tests fold. The
    /// capture's own: a fifteen-slot stored set, one listed slot and the merged
    /// set the pinned `MergeNowWearing` (1370-1410) produced from the two.
    fn merge_case(fixture: &serde_json::Value, name: &str) -> serde_json::Value {
        fixture["is_now_wearing"]["merge"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the capture carries the merge case {name}"))
            .clone()
    }

    /// The recorded resolution case, whose `before` is a row the pinned
    /// `SetAppearanceAssets` (940-1002) was handed and whose slot is past the
    /// six `AvatarWearable.DefaultWearables` fills.
    fn resolution_case(fixture: &serde_json::Value, name: &str) -> serde_json::Value {
        fixture["is_now_wearing"]["resolution"]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the recording carries the resolution case {name}"))
            .clone()
    }

    /// The recorded stored-row case: `read` is what the service answered the
    /// login's `getavatar` with and `read_len` the width of the set it answers.
    fn stored_case(fixture: &serde_json::Value, name: &str) -> serde_json::Value {
        fixture["is_now_wearing"]["stored"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the capture carries the stored case {name}"))
            .clone()
    }

    /// The recorded `AgentIsNowWearing` list the FIX 3 tests fold: one row, slot
    /// four, the item the recording's own inventory names an asset for.
    fn listed_rows(fixture: &serde_json::Value) -> Vec<ferroan_scene::now_wearing::Wearing> {
        fixture["is_now_wearing"]["merge"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some("a-changed-shirt"))
            .expect("the capture carries the changed-shirt case")["listed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| ferroan_scene::now_wearing::Wearing {
                item: uuid::Uuid::parse_str(row["item"].as_str().expect("an item id"))
                    .expect("a uuid"),
                slot: row["type"].as_u64().expect("a slot") as u8,
            })
            .collect()
    }

    /// Q917 FIX 3, the rule on its own. A slot the viewer's list did not name
    /// keeps the row the service holds, and the slot it named takes the fold's.
    ///
    /// Expectation source: the pinned C# and the capture. `MergeNowWearing`
    /// (`AvatarFactoryModule.cs` 1391-1396) leaves an unlisted slot at what the
    /// agent already has, `Client_OnAvatarNowWearing` 1344 assigns the merged set
    /// to the presence, and `AvatarService.SetAvatar` deletes every row the
    /// written appearance does not carry (`AvatarService.cs` 112 at Pin10
    /// `7dbaf74dd6`), so a slot the write leaves empty is a slot the resident
    /// loses. `fixtures/viewer-bakes/cases.json` records the fold the pin made:
    /// `a-changed-shirt` replaces slot 4 and keeps slots 0 to 3 and 5, and
    /// `an-empty-default-slot-is-not-guarded` records an item at slot 6, past the
    /// six `AvatarWearable.DefaultWearables` fills.
    #[test]
    fn a_fold_onto_an_unreadable_baseline_keeps_the_row_the_service_holds() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let past_the_six = resolution_case(&fixture, "an-empty-default-slot-is-not-guarded");
        let listed = listed_rows(&fixture);
        // The row the service holds at save time: the recorded fifteen-slot set
        // with the recorded slot-six item beside it. Both rows are the capture's.
        let mut rows = changed["stored"]
            .as_array()
            .expect("the stored rows")
            .clone();
        rows.extend(
            past_the_six["before"]
                .as_array()
                .expect("the recorded row")
                .clone(),
        );
        let held = layers_from(
            &serde_json::Value::Array(rows),
            changed["stored_len"].as_u64().expect("the width") as usize,
        );
        // The baseline a failed `getavatar` leaves: the constructor's own, over
        // `SetDefaultWearables` (`LLLoginService.cs` 1070-1073,
        // `AvatarAppearance.cs` 180-185), which the viewer's list folds into.
        let seed = AvatarAppearance::default().wearables;
        let (folded, moved) = ferroan_scene::now_wearing::merge_now_wearing(&seed, &listed);
        assert!(
            moved,
            "the listed shirt is not the constructor's, so the fold moves"
        );

        // What makes the rule observable: the fold's slot six is empty, because
        // the baseline had nothing there and the list did not name it, while the
        // row holds a recorded item. Writing the fold over the row takes it down.
        assert!(
            folded[6].items().is_empty(),
            "the fold has nothing at slot six"
        );
        assert!(
            !held[6].items().is_empty(),
            "the recorded row has an item at slot six"
        );

        // Nothing resolved over this fold: the same set is the resolution, which
        // is the one layer a unit test of the rule has to hand it. The slots are
        // the packet's own, which is what `fold` records and `seed` clears.
        let named: HashSet<u8> = listed.iter().map(|worn| worn.slot).collect();
        assert_eq!(
            named,
            HashSet::from([4u8]),
            "the recorded list names one slot, and the fixture is the source of that"
        );
        let kept = protect_unlisted(&held, &folded, &named);
        assert_eq!(
            kept.len(),
            folded.len().max(held.len()),
            "the write is as wide as the wider of the fold and the row"
        );
        assert_eq!(
            kept[4].items(),
            folded[4].items(),
            "the slot the list named takes the fold's layer"
        );
        for slot in [0usize, 1, 2, 3, 5, 6] {
            assert_eq!(
                kept[slot].items(),
                held[slot].items(),
                "slot {slot} was not listed and the write did not keep what the service holds"
            );
        }

        // The capture's own fold, reproduced: off the row as its baseline the
        // rule is the identity, and the fold Ferroan runs is the one the pin
        // recorded. This is the leg that keeps a login whose read *did* answer
        // writing exactly what it read.
        let baseline = layers_from(
            &changed["stored"],
            changed["stored_len"].as_u64().expect("the width") as usize,
        );
        let recorded = layers_from(
            &changed["merged"],
            changed["merged_len"].as_u64().expect("the width") as usize,
        );
        let (mine, _) = ferroan_scene::now_wearing::merge_now_wearing(&baseline, &listed);
        assert_eq!(
            mine, recorded,
            "the fold reproduces the capture's own answer"
        );
        assert_eq!(
            protect_unlisted(&baseline, &recorded, &named),
            recorded,
            "a baseline that is the row changes nothing, named slot or not"
        );
    }

    /// Q917 FIX 3, walked through the worker's own save rather than through the
    /// rule. A login whose `getavatar` failed folds the viewer's list into the
    /// constructor's own, and the row the service holds by save time is the first
    /// one that knows what the resident wears.
    ///
    /// Expectation source: the pinned C#, the capture and the recording's own
    /// resolution table — `AvatarFactoryModule.cs` 1391-1396 for the unlisted
    /// slots, `AvatarService.cs` 112 for what an empty slot costs, and
    /// `fixtures/viewer-bakes/cases.json`'s `is_now_wearing.resolution` for the
    /// asset the inventory names for the listed item and the recorded slot-six
    /// item the row carries. The slot-six item is the one the recording put at a
    /// slot past the six `DefaultWearables` fills, which is a slot
    /// `a-changed-shirt`'s list does not name.
    ///
    /// The control is the same fold saved with the baseline taken off the job:
    /// the write then replaces the row whole and the recorded slot-six item is not
    /// in it at all, which is the erasure the rule exists to stop.
    #[tokio::test]
    async fn a_save_after_a_failed_login_read_keeps_the_slots_the_viewer_did_not_name() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let past_the_six = resolution_case(&fixture, "an-empty-default-slot-is-not-guarded");
        let listed = listed_rows(&fixture);
        let mut rows = changed["stored"]
            .as_array()
            .expect("the stored rows")
            .clone();
        rows.extend(
            past_the_six["before"]
                .as_array()
                .expect("the recorded row")
                .clone(),
        );
        let pair = |row: &serde_json::Value| {
            format!(
                "{}:{}",
                row["item"].as_str().expect("an item id"),
                row["asset"].as_str().expect("an asset id")
            )
        };
        let recorded_six = pair(&past_the_six["before"][0]);
        let shirt = changed["listed"][0]["item"]
            .as_str()
            .expect("the listed item")
            .to_owned();
        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let listed_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() == Some(shirt.as_str()))
            .map(pair)
            .unwrap_or_else(|| panic!("the recording's inventory names the listed item {shirt}"));
        let agent = uuid::Uuid::from_u128(0x0917_0003);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub {
            stored_reply: Some(stored_reply(&serde_json::Value::Array(rows))),
            ..Default::default()
        })
        .await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        let seed = AvatarAppearance::default().wearables;
        let (folded, moved) = ferroan_scene::now_wearing::merge_now_wearing(&seed, &listed);
        assert!(
            moved,
            "the listed shirt is not the constructor's, so the fold moves"
        );
        // The slots the viewer's own packet listed, which is what `fold` records
        // (`now_wearing::Wearing::slot`, one per entry) and what the save reads.
        let named: HashSet<u8> = listed.iter().map(|worn| worn.slot).collect();
        let job = |unreadable: bool| AppearanceSave {
            agent,
            visual_params: vec![1, 2, 3],
            height: 1.9,
            // The presence read the rows and wore no attachment, and the recorded
            // reply carries no `_ap_` key either, so the write replaces none with
            // none and the wearable fields below are the whole of the difference.
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: folded.clone(),
            named: named.clone(),
            unreadable,
        };
        save(
            &uri,
            &job(true),
            Some(&inventory_client),
            &no_outfit(),
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the save failed: {error}"));
        save(
            &uri,
            &job(false),
            Some(&inventory_client),
            &no_outfit(),
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the control save failed: {error}"));

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        let (protected, control) = (
            posts
                .first()
                .expect("the save the job carried a baseline for"),
            posts.get(1).expect("the control save"),
        );
        let worn = |post: &[(String, String)], slot: u8| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            worn(protected, 4).as_deref(),
            Some(listed_asset.as_str()),
            "the slot the viewer listed takes the fold's item and the asset the inventory resolved for it; the fields written were {protected:?}"
        );
        assert_eq!(
            worn(control, 4).as_deref(),
            Some(listed_asset.as_str()),
            "the control resolves the same slot, so the two writes differ only where the rule does; the fields written were {control:?}"
        );
        assert_eq!(
            worn(protected, 6).as_deref(),
            Some(recorded_six.as_str()),
            "the slot the viewer did not list keeps the row the service holds, which is what `MergeNowWearing` 1391-1396 keeps on the presence; the fields written were {protected:?}"
        );
        assert_eq!(
            worn(control, 6),
            None,
            "the control replaces the row whole, so the recorded item at slot six is not in the write and `AvatarService.SetAvatar`'s delete (112) takes it out of the record; the fields written were {control:?}"
        );

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 3's rule read like with like: a slot the viewer's packets did not
    /// name keeps the row the service holds *even where the resolution rewrote the
    /// asset the baseline held there*. The naming is the packet's own slot list and
    /// not a comparison of two layers, so a resolved layer written over an
    /// unlisted slot cannot make the slot read as named — which is what the
    /// comparison this replaces did, wherever the inventory named an asset the
    /// baseline did not hold. That is the erasure the rule exists to stop, and it
    /// costs an item and not only an asset.
    ///
    /// The baseline is what a failed `getavatar` leaves: the constructor's fifteen
    /// layers with the recorded item the login packed at slot six beside them, and
    /// that item is one the recording's inventory table names an asset for, so the
    /// resolution answers a layer for slot six that the baseline does not hold. The
    /// row the service holds by save time is the recorded seventeen-slot set, whose
    /// slot six carries another recorded item.
    ///
    /// Expectation source: the pinned C# and the capture. `MergeNowWearing`
    /// 1391-1396 leaves an unlisted slot at what the presence already has,
    /// `SaveAppearance` runs `SetAppearanceAssets` 921 after it and 940-1002
    /// rewrites the asset leg of every slot it resolves, and
    /// `AvatarService.SetAvatar`'s delete (112 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is what writing the baseline's
    /// item over the row's costs. Every id and asset is the recording's:
    /// `an-empty-default-slot-is-not-guarded`'s `before` for what the login packed
    /// at slot six and its `after` — which the inventory table names too — for what
    /// the resolution answers, and `a-slot-past-fifteen`'s `read` for the row the
    /// service holds, whose slot six is a recorded item the login never packed.
    #[tokio::test]
    async fn a_resolved_asset_does_not_name_a_slot_the_viewer_did_not_list() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let past_the_six = resolution_case(&fixture, "an-empty-default-slot-is-not-guarded");
        let held_case = stored_case(&fixture, "a-slot-past-fifteen");
        let listed = listed_rows(&fixture);
        let pair = |row: &serde_json::Value| {
            format!(
                "{}:{}",
                row["item"].as_str().expect("an item id"),
                row["asset"].as_str().expect("an asset id")
            )
        };
        let uuid_of = |row: &serde_json::Value, key: &str| {
            uuid::Uuid::parse_str(row[key].as_str().expect("an id")).expect("a uuid")
        };
        // The row the service holds: the recorded seventeen-slot set, whose slot
        // six carries an item the login never packed there.
        let held_rows = held_case["read"]
            .as_array()
            .expect("the recorded read")
            .clone();
        let held_rows = serde_json::Value::Array(held_rows);
        let held = layers_from(
            &held_rows,
            held_case["read_len"].as_u64().expect("the width") as usize,
        );
        // The row's own layer at that slot. Its item is another recorded item, so
        // what the pre-fix comparison writes over it takes an item out of the
        // record and not only an asset.
        let held_six_row = held_case["read"]
            .as_array()
            .expect("the recorded read")
            .iter()
            .find(|row| row["type"].as_u64() == Some(6))
            .unwrap_or_else(|| panic!("the recorded set carries a row at slot six"));
        let held_six = pair(held_six_row);
        // The baseline a failed `getavatar` leaves: the constructor's own, with the
        // recorded slot-six item the login packed and the asset that row held.
        let baseline_six_item = uuid_of(&past_the_six["before"][0], "item");
        let mut seed = AvatarAppearance::default().wearables;
        seed[6].add(AppearanceItem {
            item: baseline_six_item,
            asset: uuid_of(&past_the_six["before"][0], "asset"),
        });

        let (folded, moved) = ferroan_scene::now_wearing::merge_now_wearing(&seed, &listed);
        assert!(
            moved,
            "the listed shirt is not the constructor's, so the fold moves"
        );
        // The two premises that make the rule observable: the fold left slot six at
        // the baseline, and the row holds another item there.
        assert_eq!(
            folded[6], seed[6],
            "the list did not name slot six, so the fold left it at the baseline"
        );
        assert_ne!(
            held[6], folded[6],
            "the row the service holds carries another item at that slot"
        );
        assert_ne!(
            uuid_of(held_six_row, "item"),
            baseline_six_item,
            "the row's item at slot six is another recorded item, so what the pre-fix comparison writes over it is the erasure of an item and not only of an asset"
        );
        let resolved_six = pair(&past_the_six["after"][0]);
        assert_ne!(
            held_six, resolved_six,
            "the row's layer at slot six is not the layer the resolution answers, so the two comparisons write different fields"
        );

        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let shirt = changed["listed"][0]["item"]
            .as_str()
            .expect("the listed item")
            .to_owned();
        let listed_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() == Some(shirt.as_str()))
            .map(pair)
            .unwrap_or_else(|| panic!("the recording's inventory names the listed item {shirt}"));
        // The premise that makes slot six read as named: the inventory names an
        // asset for the item the login packed there, which is the asset the
        // resolution case answers and not the one the row holds. Slot six is past
        // the six `AvatarWearable.DefaultWearables` fills, so the guard
        // `resolve_assets` reads does not skip it and the asset is written.
        assert_eq!(
            assets
                .iter()
                .find(|(item, _)| *item == baseline_six_item)
                .map(|(item, asset)| format!("{item}:{asset}"))
                .as_deref(),
            Some(resolved_six.as_str()),
            "the recording's table and its own resolution case answer the same asset for the item the login packed at slot six"
        );
        let agent = uuid::Uuid::from_u128(0x0917_0006);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub {
            stored_reply: Some(stored_reply(&held_rows)),
            ..Default::default()
        })
        .await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        let named: HashSet<u8> = listed.iter().map(|worn| worn.slot).collect();
        let job = |unreadable: bool| AppearanceSave {
            agent,
            visual_params: vec![1, 2, 3],
            height: 1.9,
            // The presence read the rows and wore no attachment, as above, so the
            // wearable fields are the whole of the difference between the writes.
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: folded.clone(),
            named: named.clone(),
            unreadable,
        };
        save(
            &uri,
            &job(true),
            Some(&inventory_client),
            &no_outfit(),
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the save failed: {error}"));
        save(
            &uri,
            &job(false),
            Some(&inventory_client),
            &no_outfit(),
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the control save failed: {error}"));

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        let (protected, control) = (
            posts
                .first()
                .expect("the save the job carried a baseline for"),
            posts.get(1).expect("the control save"),
        );
        let worn = |post: &[(String, String)], slot: u8| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            worn(protected, 4).as_deref(),
            Some(listed_asset.as_str()),
            "the slot the viewer listed takes the fold's item and the asset the inventory resolved for it; the fields written were {protected:?}"
        );
        assert_eq!(
            worn(protected, 6).as_deref(),
            Some(held_six.as_str()),
            "the slot the viewer did not list keeps the row the service holds, which is what `MergeNowWearing` 1391-1396 keeps on the presence and what the rule is for; the fields written were {protected:?}"
        );
        assert_ne!(
            worn(protected, 6).as_deref(),
            Some(resolved_six.as_str()),
            "the asset the inventory names for the baseline's item is no reason to write the baseline's item over the row: the named set is the packet's own and this fold named slot four alone, whatever the resolution filled in; the control below is the answer writing the resolution whole gives, and it is the wrong one for a row that was read; the fields written were {protected:?}"
        );
        assert_eq!(
            worn(control, 6).as_deref(),
            Some(resolved_six.as_str()),
            "the control carries no baseline, so the write is the resolution whole and the row's own item at slot six is not in it; the fields written were {control:?}"
        );

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 3, the case the review reproduced: an unreadable login whose
    /// admitted outfit is **wider** than the row the service holds, so the extra
    /// slot is past the end of storage and not a slot storage answers an absence
    /// for. The rule this reddens took the resolved layer there, which put a
    /// `Wearable <slot>:0` field on the wire for a pair the resident never had.
    ///
    /// The pin's `MergeNowWearing` (`AvatarFactoryModule.cs` 1370-1410 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) takes `int length =
    /// existing.Length` (1375) and extends it only by the wearable types the
    /// viewer listed, initialises every slot to `new AvatarWearable()` (1387) and
    /// copies the existing layer only `if (i < existing.Length && existing[i] !=
    /// null)` (1391-1396). An unlisted slot past the end of the existing set is
    /// left at the empty wearable it was initialised to, and the writer runs the
    /// array's own length (`IAvatarService.cs` 231) while `from_appearance` emits
    /// no field for an empty layer — so the expected form **omits** the field
    /// rather than writing the pair the login packed there. An absence in storage
    /// is therefore the same answer as a slot storage does not reach, and the two
    /// are one branch and not two.
    ///
    /// There is no control save below, and that is a fact about the case rather
    /// than an omission from it. The control the two tests above run — the same
    /// fold with `unreadable` false — needs a fold no wider than the row, because
    /// a login whose read answered folds into that row and its fold cannot reach a
    /// slot the row does not have. A 17-slot fold marked readable is a state the
    /// admission cannot produce, and writing one here would witness a save this
    /// region never makes.
    ///
    /// Expectation source: the pinned C# and the recording. The seventeen-slot set
    /// is `a-slot-past-fifteen`'s own `read`, whose slot sixteen carries the item
    /// `…0950` at the asset `…0960` the review saw posted as `Wearable 16:0`; the
    /// row the service holds is that set with slot sixteen removed, which is the
    /// reviewer's own arrangement; the change is `a-changed-shirt`'s recorded list
    /// and its asset the recording's inventory table's answer for it. Every id
    /// below is the fixture's and none is invented here.
    #[tokio::test]
    async fn a_slot_past_the_end_of_the_row_is_written_as_absence_and_not_as_the_baselines() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let wide = stored_case(&fixture, "a-slot-past-fifteen");
        let listed = listed_rows(&fixture);
        let pair = |row: &serde_json::Value| {
            format!(
                "{}:{}",
                row["item"].as_str().expect("an item id"),
                row["asset"].as_str().expect("an asset id")
            )
        };
        let uuid_of = |row: &serde_json::Value, key: &str| {
            uuid::Uuid::parse_str(row[key].as_str().expect("an id")).expect("a uuid")
        };
        let wide_rows = wide["read"].as_array().expect("the recorded read").clone();
        let wide_len = wide["read_len"].as_u64().expect("the width") as usize;
        // The slot past the end of the row is the recorded set's own last one, and
        // it is past the constructor's fifteen: that is what makes the baseline
        // wider than a row the login could have read.
        let past = (wide_len - 1) as u64;
        assert!(
            past >= 15,
            "the recorded set's last slot is {past}, which the constructor's fifteen already reach, so this case is not about a slot past the end of storage"
        );
        // The row the service holds: the recorded set with the slot the login
        // packed and the service does not. That absence is the whole of the case.
        let held_rows: Vec<serde_json::Value> = wide_rows
            .iter()
            .filter(|row| row["type"].as_u64().expect("a slot") != past)
            .cloned()
            .collect();
        let held_len = wide_len - 1;
        assert_eq!(
            held_rows.len(),
            held_len,
            "removing one recorded row leaves one row per slot below the past slot"
        );
        let packed = wide_rows
            .iter()
            .find(|row| row["type"].as_u64() == Some(past))
            .unwrap_or_else(|| panic!("the recorded set carries a row at slot {past}"));
        let packed_pair = pair(packed);

        // The baseline a failed `getavatar` leaves: the constructor's fifteen
        // layers with the recorded slot past them the login packed, which is what
        // makes the admitted outfit wider than the row.
        let mut seed = AvatarAppearance::default().wearables;
        assert_eq!(
            seed.len(),
            15,
            "the constructor's own set is the fifteen `AvatarWearable.DefaultWearables` fills"
        );
        seed.resize(wide_len, WearableLayers::default());
        seed[past as usize].add(AppearanceItem {
            item: uuid_of(packed, "item"),
            asset: uuid_of(packed, "asset"),
        });

        let (folded, moved) = ferroan_scene::now_wearing::merge_now_wearing(&seed, &listed);
        assert!(
            moved,
            "the listed shirt is not the constructor's, so the fold moves"
        );
        assert_eq!(
            folded.len(),
            wide_len,
            "the fold is as wide as the baseline it was folded into, which is a slot wider than the row"
        );
        // The two premises that make the case observable: the viewer's list named
        // one slot, and the fold carries the packed pair at a slot the row does not
        // reach.
        let named: HashSet<u8> = listed.iter().map(|worn| worn.slot).collect();
        assert_eq!(
            named,
            HashSet::from([4u8]),
            "the recorded list names one slot, and the fixture is the source of that"
        );
        assert_eq!(
            folded[past as usize].items(),
            seed[past as usize].items(),
            "the list did not name slot {past}, so the fold left it at what the login packed"
        );

        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let shirt = changed["listed"][0]["item"]
            .as_str()
            .expect("the listed item")
            .to_owned();
        let listed_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() == Some(shirt.as_str()))
            .map(pair)
            .unwrap_or_else(|| panic!("the recording's inventory names the listed item {shirt}"));
        let agent = uuid::Uuid::from_u128(0x0917_0016);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub {
            stored_reply: Some(stored_reply(&serde_json::Value::Array(held_rows.clone()))),
            ..Default::default()
        })
        .await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        let job = AppearanceSave {
            agent,
            visual_params: vec![1, 2, 3],
            height: 1.9,
            // The presence read the rows and wore no attachment, as above, so the
            // wearable fields are the whole of what this case is about.
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: folded,
            named,
            unreadable: true,
        };
        save(
            &uri,
            &job,
            Some(&inventory_client),
            &no_outfit(),
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the save failed: {error}"));

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        let protected = posts
            .first()
            .expect("the save the job carried a wider baseline for");
        let worn = |post: &[(String, String)], slot: u64| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        // The field the review saw: the pair the login packed, at a slot the row
        // the service holds never reached.
        assert_eq!(
            worn(protected, past),
            None,
            "the write posted `Wearable {past}:0` for the pair {} the login packed at a slot past the end of the row, which the pin leaves at the empty `AvatarWearable` its 1387 initialises and 1391-1396 copies only when the existing appearance has it; the fields written were {protected:?}",
            packed_pair
        );
        assert_eq!(
            worn(protected, 4).as_deref(),
            Some(listed_asset.as_str()),
            "the slot the viewer listed takes the fold's item and the asset the inventory resolved for it; the fields written were {protected:?}"
        );
        for row in &held_rows {
            let slot = row["type"].as_u64().expect("a slot");
            if slot == 4 {
                continue;
            }
            assert_eq!(
                worn(protected, slot).as_deref(),
                Some(pair(row)).as_deref(),
                "slot {slot} was not listed and the write did not keep the pair the row holds; the fields written were {protected:?}"
            );
        }
        // The whole form, not only the one slot: no field may name a slot the row
        // does not reach, whatever the fold carried there.
        let beyond: Vec<&(String, String)> = protected
            .iter()
            .filter(|(key, _)| {
                key.strip_prefix("Wearable ")
                    .and_then(|rest| rest.split(':').next())
                    .and_then(|slot| slot.parse::<u64>().ok())
                    .is_some_and(|slot| slot >= u64::try_from(held_len).unwrap_or(u64::MAX))
            })
            .collect();
        assert!(
            beyond.is_empty(),
            "the write carries a wearable field at or past slot {held_len}, the width of the row the service holds: {beyond:?}"
        );

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 3's first probe: a slot the viewer's packet listed with **no
    /// item** is a clear, and the clear survives the save.
    ///
    /// The rule this reddens is the one that used to read the slot back off two
    /// layers. With slot six empty in the constructor and occupied in storage, a
    /// packet that changes the shirt and clears slot six leaves the folded layer
    /// and the baseline **equal** at that slot, and a comparison of the two calls
    /// the slot unnamed and writes the stored item back over the clear. The pin
    /// makes no such comparison: `MergeNowWearing` adds every `wear.Type` to
    /// `listedTypes` at `AvatarFactoryModule.cs` 1379 before it looks at an item,
    /// skips the listed slot at 1388 and applies the zero at 1405, whose own
    /// comment is "Add() ignores UUID.Zero, so a Zero entry clears".
    ///
    /// Expectation source: the pinned C# and the capture. The packet is
    /// `a-changed-shirt`'s own list with a zero item at slot six beside it, the
    /// shirt's asset is the recording's inventory table's answer for it, and the
    /// row the service holds is `a-slot-past-fifteen`'s recorded `read` —
    /// seventeen slots, an item at slot six and at slot sixteen, both of them the
    /// recording's. Every id below is the fixture's; none is invented here.
    #[tokio::test]
    async fn an_explicit_clear_of_a_slot_the_row_holds_survives_the_save() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let held_case = stored_case(&fixture, "a-slot-past-fifteen");
        let mut listed = listed_rows(&fixture);
        // The clear, beside the shirt the recorded list carries.
        listed.push(ferroan_scene::now_wearing::Wearing {
            item: uuid::Uuid::nil(),
            slot: 6,
        });
        let pair = |row: &serde_json::Value| {
            format!(
                "{}:{}",
                row["item"].as_str().expect("an item id"),
                row["asset"].as_str().expect("an asset id")
            )
        };
        let recorded_row = |slot: u64| -> String {
            let row = held_case["read"]
                .as_array()
                .expect("the recorded read")
                .iter()
                .find(|row| row["type"].as_u64() == Some(slot))
                .unwrap_or_else(|| panic!("the recorded set carries a row at slot {slot}"));
            pair(row)
        };
        let held_six = recorded_row(6);
        // The premise that makes the clear observable: the row holds an item at
        // the slot the packet cleared, so a write that drops the field is the
        // clear and not an absence the row never had.
        assert!(
            uuid::Uuid::parse_str(held_six.split(':').next().expect("a pair")).expect("an item id")
                != uuid::Uuid::nil(),
            "the recorded row carries an item at slot six, so the write below has something to take out of it"
        );
        let held = layers_from(
            &held_case["read"],
            held_case["read_len"].as_u64().expect("the width") as usize,
        );
        assert!(
            !held[6].items().is_empty(),
            "and the row as layers holds it too, which is the side `protect_unlisted` reads"
        );
        let shirt = changed["listed"][0]["item"]
            .as_str()
            .expect("the listed item")
            .to_owned();
        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let listed_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() == Some(shirt.as_str()))
            .map(pair)
            .unwrap_or_else(|| panic!("the recording's inventory names the listed item {shirt}"));
        let agent = uuid::Uuid::from_u128(0x0917_0007);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub {
            stored_reply: Some(stored_reply(&held_case["read"])),
            ..Default::default()
        })
        .await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        // The window the frame thread would hold for this viewer: the
        // constructor's own rows, because the login's read did not answer, and
        // the one packet the viewer sent.
        let window = ferroan_scene::outfit_window::OutfitWindow::new();
        window.seed(agent, AvatarAppearance::default().wearables, true);
        assert!(
            window.fold(agent, &listed),
            "the packet moves the fold, so the save the timer queues is not the baseline"
        );
        let outfit = window.held(agent).expect("the window holds the viewer");
        assert_eq!(
            outfit.named,
            HashSet::from([4u8, 6]),
            "both slots the packet listed, the zero item's one included"
        );
        assert!(outfit.unreadable, "the login's read did not answer");
        assert!(
            outfit.rows[6].items().is_empty(),
            "and the fold cleared the slot, as `MergeNowWearing` 1405's zero leg does"
        );

        let mut resolved = Vec::new();
        save(
            &uri,
            &AppearanceSave {
                agent,
                visual_params: vec![1, 2, 3],
                height: 1.9,
                // The presence read the rows and wore no attachment, and the
                // recorded reply carries no `_ap_` key either.
                attachments: Some(Vec::new()),
                changes: Vec::new(),
                wearables: outfit.rows.clone(),
                named: outfit.named.clone(),
                unreadable: outfit.unreadable,
            },
            Some(&inventory_client),
            &window,
            &mut resolved,
        )
        .await
        .unwrap_or_else(|error| panic!("the save failed: {error}"));

        let post = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone()
            .into_iter()
            .next()
            .expect("the save wrote a row");
        let worn = |slot: u8| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            worn(4).as_deref(),
            Some(listed_asset.as_str()),
            "the slot the packet listed takes the item and the asset the inventory names for it; the fields written were {post:?}"
        );
        assert_eq!(
            worn(6),
            None,
            "the slot the packet listed with no item is a clear, and `AvatarService.SetAvatar`'s delete (112 at Pin10 `7dbaf74dd6`) is what takes the stored item out of the record; the fields written were {post:?}"
        );
        // The slots the packet did not list keep what the service holds, at the
        // far end of the row as well as beside the clear: the fold is fifteen
        // wide and the row is seventeen, and 1391-1396 keeps 15 and 16 too.
        for slot in [0u8, 1, 5, 15, 16] {
            assert_eq!(
                worn(slot).as_deref(),
                Some(recorded_row(u64::from(slot)).as_str()),
                "slot {slot} was not listed and the write kept what the service holds; the fields written were {post:?}"
            );
        }

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 3's second probe: the **second** save keeps a slot the viewer
    /// never listed, after the first one's resolution has been stamped into the
    /// rows the window holds.
    ///
    /// This is the probe the reviewer walked: the first write preserved the
    /// stored pair ending in `0946:0956`, the worker then stamped the inventory
    /// resolution into the live rows (`run`'s tail), and the second write
    /// replaced slot six with the pair ending in `0920:0930` although the viewer
    /// had never listed it. The comparison this replaces called slot six named the
    /// moment the stamp landed, because the pair no longer equalled the
    /// baseline's; the pin keeps the slot at `AvatarFactoryModule.cs` 1391 and
    /// says nothing about whether the inventory resolved it.
    ///
    /// The walk goes through a real [`OutfitWindow`] and not through two jobs
    /// built by hand, because the stamp is the window's own: `fold` records the
    /// packet's slots, `resolve` rewrites the asset leg and leaves the set alone,
    /// and the second job is built from what the window holds after it.
    ///
    /// Expectation source: the pinned C# and the capture, every id of them.
    /// `an-empty-default-slot-is-not-guarded`'s `before` is what the login packed
    /// at slot six and its `after` is what the inventory answers for it;
    /// `a-slot-past-fifteen`'s `read` is the row the service holds; and
    /// `a-changed-shirt`'s `listed` is the only packet the viewer sent.
    #[tokio::test]
    async fn the_second_save_keeps_a_slot_the_viewer_never_listed() {
        let fixture = viewer_bakes_fixture();
        let changed = merge_case(&fixture, "a-changed-shirt");
        let past_the_six = resolution_case(&fixture, "an-empty-default-slot-is-not-guarded");
        let held_case = stored_case(&fixture, "a-slot-past-fifteen");
        let listed = listed_rows(&fixture);
        let pair = |row: &serde_json::Value| {
            format!(
                "{}:{}",
                row["item"].as_str().expect("an item id"),
                row["asset"].as_str().expect("an asset id")
            )
        };
        let uuid_of = |row: &serde_json::Value, key: &str| {
            uuid::Uuid::parse_str(row[key].as_str().expect("an id")).expect("a uuid")
        };
        // The row the service holds: the recorded seventeen-slot set, whose slot
        // six carries an item the login never packed there.
        let held_six_row = held_case["read"]
            .as_array()
            .expect("the recorded read")
            .iter()
            .find(|row| row["type"].as_u64() == Some(6))
            .unwrap_or_else(|| panic!("the recorded set carries a row at slot six"));
        let held_six = pair(held_six_row);
        // The baseline a failed `getavatar` leaves: the constructor's own, with
        // the recorded slot-six item the login packed and the asset that row
        // held. It is one the recording's inventory table names an asset for,
        // which is what the stamp below writes into it.
        let mut baseline = AvatarAppearance::default().wearables;
        baseline[6].add(AppearanceItem {
            item: uuid_of(&past_the_six["before"][0], "item"),
            asset: uuid_of(&past_the_six["before"][0], "asset"),
        });
        let resolved_six = pair(&past_the_six["after"][0]);
        assert_ne!(
            held_six, resolved_six,
            "the row's pair at slot six is not the resolution's, so the two writes below are distinguishable and the second is not a repeat of the first"
        );
        let shirt = changed["listed"][0]["item"]
            .as_str()
            .expect("the listed item")
            .to_owned();
        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let listed_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() == Some(shirt.as_str()))
            .map(pair)
            .unwrap_or_else(|| panic!("the recording's inventory names the listed item {shirt}"));
        let agent = uuid::Uuid::from_u128(0x0917_0008);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub {
            stored_reply: Some(stored_reply(&held_case["read"])),
            ..Default::default()
        })
        .await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        let window = ferroan_scene::outfit_window::OutfitWindow::new();
        window.seed(agent, baseline, true);
        assert!(
            window.fold(agent, &listed),
            "the packet moves the fold, so a save is queued at all"
        );
        let first = window.held(agent).expect("the window holds the viewer");
        assert_eq!(
            first.named,
            HashSet::from([4u8]),
            "the one packet listed the shirt's slot and nothing else"
        );
        let job = |outfit: &ferroan_scene::outfit_window::Outfit| AppearanceSave {
            agent,
            visual_params: vec![1, 2, 3],
            height: 1.9,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: outfit.rows.clone(),
            named: outfit.named.clone(),
            unreadable: outfit.unreadable,
        };

        let mut resolved = Vec::new();
        save(
            &uri,
            &job(&first),
            Some(&inventory_client),
            &window,
            &mut resolved,
        )
        .await
        .unwrap_or_else(|error| panic!("the first save failed: {error}"));
        assert!(
            !resolved.is_empty(),
            "the first save resolved something, or the stamp below has nothing to write"
        );
        // The worker's own tail, and the reason the second job is different from
        // the first: the rows now hold the inventory's asset for the item the
        // login packed at slot six.
        window.resolve(agent, &resolved);
        let second = window.held(agent).expect("the window holds the viewer");
        assert_eq!(
            second
                .rows
                .get(6)
                .and_then(|layer| layer.items().first())
                .map(|worn| format!("{}:{}", worn.item, worn.asset))
                .as_deref(),
            Some(resolved_six.as_str()),
            "the stamp wrote the inventory's asset into the slot the viewer never listed"
        );
        assert_eq!(
            second.named,
            HashSet::from([4u8]),
            "what the resolution filled in does not count as named, which is the whole of the fix"
        );
        let mut resolved = Vec::new();
        save(
            &uri,
            &job(&second),
            Some(&inventory_client),
            &window,
            &mut resolved,
        )
        .await
        .unwrap_or_else(|error| panic!("the second save failed: {error}"));

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(
            posts.len(),
            2,
            "two saves, one per packet the timer fired for"
        );
        let worn = |post: &[(String, String)], slot: u8| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        for (index, post) in posts.iter().enumerate() {
            assert_eq!(
                worn(post, 4).as_deref(),
                Some(listed_asset.as_str()),
                "write {index}: the slot the viewer listed takes the item and the inventory's asset; the fields written were {post:?}"
            );
            assert_eq!(
                worn(post, 6).as_deref(),
                Some(held_six.as_str()),
                "write {index}: the slot the viewer never listed keeps the pair the row holds, which is what `MergeNowWearing` 1391-1396 keeps on the presence; the fields written were {post:?}"
            );
        }

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 4 on the two root-lookup exits: a change queued while an earlier
    /// write was in flight keeps the asset that write resolved, when the root
    /// look-up the next save makes answers no folder or cannot be served at all.
    ///
    /// `AvatarFactoryModule.cs` 944's null skips the whole resolution loop at
    /// 946-998 and reaches the `else` at 999-1002, which logs and rewrites
    /// nothing, so 923 stores the appearance 921 was handed — the one the
    /// *preceding* save's 970 wrote its asset into. A job the frame queues before
    /// that resolution exists carries the zero asset the viewer sent, and writing
    /// it verbatim puts that zero over the asset the previous save stored. The
    /// "KEEP the slot" leg already answers this for an item the inventory refuses
    /// (`a_later_save_keeps_the_asset_an_earlier_one_resolved`); these are the two
    /// exits that never reach that leg.
    ///
    /// The three saves drive [`save`] directly and share one window, because the
    /// region's worker holds one inventory client for the jobs it drains and the
    /// three exits need three different ones. The queued job's snapshot is the
    /// window's rows as they were before the first save resolved, which is what
    /// the frame's own queue holds when a second change lands while the first
    /// write is still inside its service call.
    ///
    /// Expectation source: the pinned C# and the recording. The shirt and its
    /// asset are ids the sibling test above uses, the root refusal is
    /// `inventory_reply`'s `RESULT` false — the connector's null at
    /// `XInventoryServicesConnector.cs` 180-188 — and the third exit is the
    /// transport failure the same doc maps to that leg.
    #[tokio::test]
    async fn a_queued_change_survives_a_root_lookup_that_answers_no_folder() {
        let agent = uuid::Uuid::from_u128(0x0917_0009);
        let shirt = uuid::Uuid::from_u128(0x5171);
        let shirt_asset = uuid::Uuid::from_u128(0xa558);
        let pants = uuid::Uuid::from_u128(0x9a05);

        let (uri, stub, stub_task) = spawn_stub(Stub::default()).await;
        let table: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>> =
            Arc::new(Mutex::new(vec![(shirt, shirt_asset)]));
        let (rooted_uri, rooted_task) = spawn_inventory(Arc::clone(&table), vec![agent]).await;
        // A root that refuses: the service is up and answers `RESULT` false,
        // which the connector maps to the null at 180-188.
        let (refusing_uri, refusing_task) = spawn_inventory(Arc::clone(&table), vec![]).await;
        // A root that cannot be asked at all: a port nothing listens on.
        let dead_port = {
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            socket.local_addr().unwrap().port()
        };
        let dead_uri = format!("http://127.0.0.1:{dead_port}/xinventory");
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        // `reqwest::Client` is a handle over a shared pool, so the three
        // clients share one and cloning it is a reference count.
        let rooted = InventoryClient::new(&rooted_uri, http.clone()).unwrap();
        let refusing = InventoryClient::new(&refusing_uri, http.clone()).unwrap();
        let dead = InventoryClient::new(&dead_uri, http).unwrap();

        // The snapshot the frame queued when the viewer changed into the shirt:
        // an `AgentIsNowWearing` list carries item ids and no assets
        // (`now_wearing::Wearing`), so both worn items are at zero.
        let mut queued = vec![WearableLayers::default(); 9];
        queued[4].add(AppearanceItem {
            item: shirt,
            asset: uuid::Uuid::nil(),
        });
        queued[5].add(AppearanceItem {
            item: pants,
            asset: uuid::Uuid::nil(),
        });
        let window = ferroan_scene::outfit_window::OutfitWindow::new();
        window.seed(agent, queued.clone(), false);
        let job = AppearanceSave {
            agent,
            visual_params: vec![1, 2, 3],
            height: 1.9,
            attachments: Some(Vec::new()),
            changes: Vec::new(),
            wearables: queued.clone(),
            named: HashSet::new(),
            // The login's read answered, so the resolved set replaces the row
            // whole and the two exits below are the only thing under test.
            unreadable: false,
        };

        let mut resolved = Vec::new();
        save(&uri, &job, Some(&rooted), &window, &mut resolved)
            .await
            .unwrap_or_else(|error| panic!("the first save failed: {error}"));
        assert_eq!(
            resolved,
            vec![(shirt, shirt_asset)],
            "the first save resolved the shirt and nothing else: the pants are not in the table, so the KEEP leg holds them and the pairs stay empty of them"
        );
        window.resolve(agent, &resolved);

        // The queued change, against a root that answers no folder.
        let mut resolved = Vec::new();
        save(&uri, &job, Some(&refusing), &window, &mut resolved)
            .await
            .unwrap_or_else(|error| panic!("the save with no root folder failed: {error}"));
        assert!(
            resolved.is_empty(),
            "the exit resolved nothing, which is the pin's own: 944's null skips 946-998"
        );
        // And against a root that cannot be asked.
        let mut resolved = Vec::new();
        save(&uri, &job, Some(&dead), &window, &mut resolved)
            .await
            .unwrap_or_else(|error| panic!("the save with no inventory service failed: {error}"));
        assert!(
            resolved.is_empty(),
            "a transport failure is the same leg as a refusal, as the connector's own comment at `XInventoryServicesConnector.cs` 180-188 says"
        );

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        assert_eq!(
            posts.len(),
            3,
            "three saves, one per exit, and the wire is the only witness of what each wrote"
        );
        for (index, post) in posts[1..].iter().enumerate() {
            assert_eq!(
                worn_asset(post, 4),
                Some(shirt_asset),
                "write {}: the root-lookup exit wrote the zero asset the queued snapshot carried over the one the save before it resolved and stored, which is the erasure `AvatarFactoryModule.cs` 944 into 999-1002 and 923 cannot make; the fields written were {post:?}",
                index + 2
            );
            assert_eq!(
                worn_asset(post, 5),
                Some(uuid::Uuid::nil()),
                "write {}: the pants were resolved by nothing, so the zero the viewer sent stands, as the sibling test above holds; the fields written were {post:?}",
                index + 2
            );
        }

        stub_task.abort();
        rooted_task.abort();
        refusing_task.abort();
    }

    /// Q917 FIX 4's leg at the call site rather than at the map. `asset_in_slot` is
    /// the whole of that fix, and a test that hands it the slot it wants proves only
    /// that it reads the slot it is given; this drives `save`, so a wrong index at
    /// the call site — or the all-layer scan put back in its place — reddens it. One
    /// item id the inventory refuses, listed under two wearable types, each slot
    /// holding an asset of its own, and the row written keeps each slot's own.
    ///
    /// Expectation source: the pinned C#. `AvatarWearable.GetAsset`
    /// (`AvatarWearable.cs` 221-224 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
    /// is a `TryGetValue` over one `AvatarWearable`'s own `m_items`, and one
    /// `AvatarWearable` is one slot; `MergeNowWearing` 1403-1404 asks
    /// `existing[wear.Type].GetAsset(wear.ItemID)`, the slot it is filling; and
    /// `SetAppearanceAssets` 974-991's "KEEP the slot" leg leaves
    /// `appearance.Wearables[i][j]` where it stands. A scan of every layer answers
    /// both slots with the first one's. The refused item is the recording's own
    /// (`an-unknown-item-keeps-its-slot`), the first asset is the one that case
    /// records for it, and the second is an asset the recording's inventory table
    /// names for another item, placed at the second slot to tell the two apart. The
    /// fold carries no asset for either, as an `AgentIsNowWearing` list carries item
    /// ids only (`now_wearing::Wearing`).
    #[tokio::test]
    async fn one_refused_item_under_two_types_keeps_each_slots_own_asset_in_the_write() {
        let fixture = viewer_bakes_fixture();
        let unknown = resolution_case(&fixture, "an-unknown-item-keeps-its-slot");
        let inventory = fixture["is_now_wearing"]["resolution"]["inventory"]
            .as_array()
            .expect("the recorded inventory")
            .clone();
        let assets: Vec<(uuid::Uuid, uuid::Uuid)> = inventory
            .iter()
            .map(|entry| {
                (
                    uuid::Uuid::parse_str(entry["item"].as_str().expect("an item id")).unwrap(),
                    uuid::Uuid::parse_str(entry["asset"].as_str().expect("an asset id")).unwrap(),
                )
            })
            .collect();
        let refused = unknown["before"][0]["item"]
            .as_str()
            .expect("the recorded item")
            .to_owned();
        let item = uuid::Uuid::parse_str(&refused).expect("a uuid");
        let first_asset = unknown["before"][0]["asset"]
            .as_str()
            .expect("the recorded asset")
            .to_owned();
        // An asset the table names for another item, so the two slots hold two
        // recorded assets and a scan cannot answer both with one of them.
        let second_asset = inventory
            .iter()
            .find(|entry| entry["item"].as_str() != Some(refused.as_str()))
            .and_then(|entry| entry["asset"].as_str())
            .expect("the table carries an item besides the refused one")
            .to_owned();

        // The rows the frame's map holds for the agent: the refused item at slot
        // three and the same item at slot six, each with an asset of its own.
        let held_rows = serde_json::json!([
            { "type": 3, "index": 0, "item": refused, "asset": first_asset },
            { "type": 6, "index": 0, "item": refused, "asset": second_asset },
        ]);
        let agent = uuid::Uuid::from_u128(0x0917_0007);
        let window = ferroan_scene::outfit_window::OutfitWindow::new();
        window.seed(agent, layers_from(&held_rows, 7), false);

        // The fold the list produces, off the constructor's own fifteen layers: the
        // same item id under two types and no asset with either.
        let listed = vec![
            ferroan_scene::now_wearing::Wearing { item, slot: 3 },
            ferroan_scene::now_wearing::Wearing { item, slot: 6 },
        ];
        let (folded, moved) = ferroan_scene::now_wearing::merge_now_wearing(
            &AvatarAppearance::default().wearables,
            &listed,
        );
        assert!(
            moved,
            "the listed item is not the constructor's at slot three, so the fold moves"
        );
        assert!(
            folded[3].get_asset(item).is_nil() && folded[6].get_asset(item).is_nil(),
            "the packet carries no asset for either slot"
        );

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (uri, stub, stub_task) = spawn_stub(Stub::default()).await;
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::new(Mutex::new(assets)), vec![agent]).await;
        let inventory_client = InventoryClient::new(&inventory_uri, http).unwrap();

        save(
            &uri,
            &AppearanceSave {
                agent,
                visual_params: vec![1, 2, 3],
                height: 1.9,
                attachments: Some(Vec::new()),
                changes: Vec::new(),
                wearables: folded,
                // No baseline: this is the resolution's own leg and nothing else.
                named: HashSet::new(),
                unreadable: false,
            },
            Some(&inventory_client),
            &window,
            &mut Vec::new(),
        )
        .await
        .unwrap_or_else(|error| panic!("the save failed: {error}"));

        let posts = stub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .posts
            .clone();
        let post = posts.first().expect("the write");
        let worn = |post: &[(String, String)], slot: u8| -> Option<String> {
            post.iter()
                .find(|(key, _)| key == &format!("Wearable {slot}:0"))
                .map(|(_, value)| value.clone())
        };
        let expected_first = format!("{refused}:{first_asset}");
        let expected_second = format!("{refused}:{second_asset}");
        assert_eq!(
            worn(post, 3).as_deref(),
            Some(expected_first.as_str()),
            "slot three keeps the asset the map holds for the item in that slot; the fields written were {post:?}"
        );
        assert_eq!(
            worn(post, 6).as_deref(),
            Some(expected_second.as_str()),
            "slot six keeps its own, and a scan of every layer would have answered it with slot three's; the fields written were {post:?}"
        );

        stub_task.abort();
        inventory_task.abort();
    }

    /// Q917 FIX 4, the interleaving the walk above cannot reach. Two changes with
    /// the first one's write still parked: the second job is snapshotted off the
    /// frame's map before the first job's resolution exists, so the copy it
    /// carries holds the zero the viewer sent, and the "KEEP the slot" leg has to
    /// read the resolution off the map the worker stamps rather than off the job.
    ///
    /// The hold is what makes the ordering certain rather than probable. The
    /// first write is recorded and then parked inside the avatar service, the
    /// second change is folded and its job queued on the frame's own five-second
    /// timer, and the write is let through only once `queued` reads two — the
    /// count the frame thread raises before `try_send`, so a two is two jobs the
    /// queue holds and not two jobs the timer has armed. A worker that reported
    /// its resolution to the frame's inbound queue instead of stamping the map
    /// leaves the second job's copy stale whatever order the two land in, and the
    /// write below carries the zero.
    ///
    /// Expectation source: the pinned C#. `SetAppearanceAssets` writes the asset
    /// onto the presence it mutates (`AvatarFactoryModule.cs` 970, over the
    /// appearance `SaveAppearance`'s 921 hands it), so the presence the second
    /// save reads still holds the asset the first one resolved, and the "KEEP the
    /// slot" leg (974-991) keeps it where the inventory lookup misses. The zero
    /// the pants keep is the same leg keeping what the fold's own `GetAsset`
    /// (1402-1404) answered for an item the slot never held.
    #[tokio::test]
    async fn a_job_queued_while_the_write_before_it_is_parked_keeps_what_that_write_resolved() {
        let agent = uuid::Uuid::from_u128(0x0917_0005);
        let shirt = uuid::Uuid::from_u128(0x5172);
        let shirt_asset = uuid::Uuid::from_u128(0xa558);
        let pants = uuid::Uuid::from_u128(0x9a06);

        let hold = Arc::new(tokio::sync::Semaphore::new(0));
        let (uri, stub, stub_task) = spawn_stub(Stub {
            echo: true,
            hold: Some(Arc::clone(&hold)),
            ..Default::default()
        })
        .await;
        let table: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>> =
            Arc::new(Mutex::new(vec![(shirt, shirt_asset)]));
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::clone(&table), vec![agent]).await;
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let inventory = InventoryClient::new(&inventory_uri, http).unwrap();

        let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap());
        // The frame thread raises this count before it hands the job over, so it
        // is the witness that the second job is on the queue and not on the
        // timer's face.
        let writes = frame.pending_writes();
        let worker = spawn(
            frame
                .appearance_inbox()
                .expect("the frame hands out its save inbox"),
            uri,
            Some(inventory),
            Arc::clone(&frame),
        );
        attach(&frame, agent).await;
        frame
            .arrive(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [0.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .stored_wearables(agent, AvatarAppearance::default().wearables, false)
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();

        frame
            .now_wearing(
                agent,
                vec![ferroan_scene::now_wearing::Wearing {
                    item: shirt,
                    slot: 4,
                }],
            )
            .unwrap();
        let first = next_write(&stub, 0).await;
        assert_eq!(
            worn_asset(&first, 4),
            Some(shirt_asset),
            "the first save resolved the shirt through the inventory"
        );

        // The inventory no longer holds the shirt, which is the miss the pin's own
        // comment at 974-991 names: a late answer, one that never comes, or an
        // item from another grid.
        table
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|(item, _)| *item != shirt);

        frame
            .now_wearing(
                agent,
                vec![ferroan_scene::now_wearing::Wearing {
                    item: pants,
                    slot: 5,
                }],
            )
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while writes.queued(agent) < 2 {
            assert!(
                std::time::Instant::now() < deadline,
                "the frame never queued the second job inside 30 s; {} write(s) in flight and the first still parked",
                writes.queued(agent)
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        hold.add_permits(1);

        let second = next_write(&stub, 1).await;
        assert_eq!(
            worn_asset(&second, 4),
            Some(shirt_asset),
            "the second job's own copy held the zero the viewer sent, and the write put it over the asset the parked job resolved; the pin's presence still holds it at 970 and 974-991 keeps it"
        );
        assert_eq!(
            worn_asset(&second, 5),
            Some(uuid::Uuid::nil()),
            "the pants the inventory never named an asset for keep the zero the viewer sent"
        );

        worker.abort();
        stub_task.abort();
        inventory_task.abort();
    }

    /// A region with no inventory service stores the rows it read back and
    /// nothing else. This is the `None` leg of the worker's outfit branch, the
    /// one `appearance-save.md` documents as "with none, an outfit the viewer
    /// listed is not written and the stored rows stand", and it is what an ini
    /// naming no `[InventoryService] InventoryServerURI` reaches:
    /// `InventoryClient::new` answers `None` on an empty endpoint
    /// (`crates/ferroan-region/src/inventory.rs` 125-144) and `startup.rs`
    /// hands the worker the `and_then` of that.
    ///
    /// The witness is a control rather than a table, because the leg writes no
    /// row of its own. The same agent is saved twice against two stubs serving
    /// the same stored row: once carrying the outfit the viewer listed and once
    /// carrying none. The two forms must be identical, and neither may carry an
    /// item id from the outfit, since with no inventory service to name an
    /// asset for one an item the viewer has just put on is not written at all.
    /// The empty-outfit save is what keeps the first from passing vacuously —
    /// it is the form a worker that ignored the outfit entirely would produce,
    /// and the assertion is that the listed outfit produces the same one.
    #[tokio::test]
    async fn a_region_with_no_inventory_service_stores_the_rows_it_read_back() {
        let fixture = viewer_bakes_fixture();
        let cases = fixture["is_now_wearing"]["resolution"]["cases"]
            .as_array()
            .unwrap();
        assert!(!cases.is_empty(), "the recording carries resolution cases");

        for case in cases {
            let name = case["name"].as_str().unwrap();
            let agent = uuid::Uuid::parse_str(case["agent"].as_str().unwrap()).unwrap();
            let listed = layers_from(&case["before"], case["worn_len"].as_u64().unwrap() as usize);
            assert!(
                listed.iter().any(|layer| !layer.items().is_empty()),
                "{name}: the outfit the viewer listed carries no item, so the control proves nothing"
            );
            let items: Vec<String> = listed
                .iter()
                .flat_map(|layer| layer.items())
                .map(|worn| worn.item.to_string())
                .collect();

            let (outfit_uri, outfit_stub, outfit_task) = spawn_stub(Stub::default()).await;
            let (plain_uri, plain_stub, plain_task) = spawn_stub(Stub::default()).await;
            for (uri, wearables) in [
                (outfit_uri.as_str(), listed.clone()),
                (plain_uri.as_str(), Vec::new()),
            ] {
                let job = AppearanceSave {
                    agent,
                    visual_params: vec![1, 2, 3],
                    height: 1.9,
                    attachments: Some(Vec::new()),
                    changes: Vec::new(),
                    wearables,
                    named: HashSet::new(),
                    unreadable: false,
                };
                save(uri, &job, None, &no_outfit(), &mut Vec::new())
                    .await
                    .unwrap_or_else(|error| panic!("{name}: the save failed: {error}"));
            }
            outfit_task.abort();
            plain_task.abort();

            let written = |stub: &Mutex<Stub>| -> Vec<Vec<(String, String)>> {
                let state = stub.lock().unwrap_or_else(|poison| poison.into_inner());
                state
                    .posts
                    .iter()
                    .map(|post| {
                        post.iter()
                            .filter(|(key, _)| key.starts_with("Wearable "))
                            .cloned()
                            .collect()
                    })
                    .collect()
            };
            assert_eq!(
                written(&outfit_stub),
                written(&plain_stub),
                "{name}: with no inventory service the listed outfit changed the stored row"
            );
            for fields in written(&outfit_stub) {
                for (_, value) in fields {
                    for item in &items {
                        assert!(
                            !value.contains(item.as_str()),
                            "{name}: an item the viewer listed reached the row with no inventory service to name its asset"
                        );
                    }
                }
            }
        }
    }

    /// `after_queued_writes` answers whether `region.appearance-save-wait` ran
    /// out, and the direction that costs nothing is the one no test reached: a
    /// viewer who never changed its look has no write queued, `wait` ends at once
    /// and the login's stored row is **read**.
    ///
    /// The regression test for the inversion the FIX 6 work introduced.
    /// `tokio::time::timeout` answers `Ok` when the future it wrapped completed,
    /// and the function returned `true` from that branch, so "did the wait run
    /// out" was answered with the value the caller binds to `crossed` and acts on
    /// as though it meant the opposite. An agent with no entry is waited for
    /// immediately, so in a running region **every** login came back crossed: the
    /// fold's baseline was seeded unreadable and the stored attachment rows went
    /// with it under Q571g. No library test called this function at all, which is
    /// why the workspace suite stayed green through the commit that inverted it,
    /// and why the four failures surfaced in `ferroan-region`'s bin target --
    /// `an_arriving_agent_wears_the_rows_the_avatar_service_stored` and the three
    /// arrival-walk cases in that file -- on the first full run afterwards.
    #[tokio::test]
    async fn a_login_with_no_write_queued_reads_its_stored_row() {
        let frame = test_frame();
        let agent = uuid::Uuid::from_u128(9171);
        assert!(
            !after_queued_writes(&frame, agent).await,
            "no write is queued for this agent, so the wait ended inside the bound"
        );
    }

    /// The other direction: a write still queued holds the login past the bound,
    /// and the crossing reports its own limit id.
    ///
    /// `start_paused` is what makes this leg cheap rather than five seconds of
    /// wall clock -- the count never reaches zero, the runtime has nothing else to
    /// do, and the clock advances to the deadline by itself. The limit assertion
    /// is positive only, because `ferroan_diag`'s readout is process-wide and the
    /// test above runs beside this one in the same binary, so a `!contains` here
    /// would be a race against the crossing this test just caused.
    #[tokio::test(start_paused = true)]
    async fn a_write_still_queued_at_the_bound_is_crossed_and_reports_its_limit() {
        let frame = test_frame();
        let agent = uuid::Uuid::from_u128(9172);
        frame.pending_writes().begin(agent);
        assert!(
            after_queued_writes(&frame, agent).await,
            "a queued write holds the login past WAIT_BOUND"
        );
        assert!(
            ferroan_diag::metrics().contains("region.appearance-save-wait"),
            "the crossing reports the limit the row under docs/limits ties to it"
        );
    }

    /// Q917 finding 6, reading (b), the worker's half: a departure that left a row
    /// write queued or in flight holds the viewer's outfit in the frame's window,
    /// and the entry goes when the worker has settled that agent's last job —
    /// **written, refused or failed alike**, because the settling is the worker's
    /// own tail and runs on every one of them.
    ///
    /// The three cases are the three verdicts, and the third fails before any
    /// write: a `getavatar` that answers no record fails the save and writes
    /// nothing (`SaveError::Record`), the leg the entry file already names. A
    /// refused or failed save must not leave the person in clothes the service does
    /// not have for longer than the window, so the entry goes and the stored row
    /// counts again.
    ///
    /// The job is on the queue and no worker has taken it when the departure runs,
    /// which is the state the count of one describes: `queue_save` raises it before
    /// `try_send` and this worker is the only thing that lowers it. The walk in
    /// `main.rs` is the other half of the window — the worker parked inside the
    /// write itself, and a crossing admission laid over what the entry holds.
    #[tokio::test]
    async fn a_retained_entry_goes_when_the_worker_settles_its_last_job() {
        let shirt = uuid::Uuid::from_u128(0x5171);
        // One case per verdict, and the alias is local because the shape is this
        // test's own: a four-item tuple of a seed, a name, a stub constructor and
        // a count is a type worth naming rather than one worth spelling out.
        type Case = (u128, &'static str, fn(&uuid::Uuid) -> Stub, bool);
        let cases: [Case; 3] = [
            (0x0917_0006, "stored", |_| Stub::default(), true),
            (
                0x0917_0007,
                "refused",
                |agent| Stub {
                    refuse: vec![agent.to_string()],
                    ..Default::default()
                },
                true,
            ),
            (
                0x0917_0008,
                "failed",
                |agent| Stub {
                    unreadable: vec![agent.to_string()],
                    ..Default::default()
                },
                false,
            ),
        ];
        for (seed, name, stub_for, writes) in cases {
            let agent = uuid::Uuid::from_u128(seed);
            let (uri, stub, stub_task) = spawn_stub(stub_for(&agent)).await;
            let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap());
            let inbox = frame
                .appearance_inbox()
                .expect("the frame hands out its save inbox");
            attach(&frame, agent).await;
            frame
                .arrive(
                    agent,
                    ferroan_scene::Presence {
                        position: [128.0, 128.0, 25.0],
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        velocity: [0.0, 0.0, 0.0],
                        control_flags: 0,
                        draw_distance: 255.0,
                    },
                    [0.0, 0.0, 0.0],
                )
                .unwrap()
                .wait()
                .await
                .unwrap();
            frame
                .stored_wearables(agent, AvatarAppearance::default().wearables, false)
                .unwrap();
            frame.frames().unwrap().wait().await.unwrap();
            frame
                .now_wearing(
                    agent,
                    vec![ferroan_scene::now_wearing::Wearing {
                        item: shirt,
                        slot: 4,
                    }],
                )
                .unwrap();
            wait_for_queued(&frame, agent, 1, name).await;

            // The departure, with the write still on the queue.
            frame.remove(agent).unwrap().wait().await.unwrap();
            let retained = frame.outfit_window().retained(agent).unwrap_or_else(|| {
                panic!("{name}: the departure took the outfit while its write was still in flight")
            });
            assert!(
                retained
                    .iter()
                    .any(|layer| layer.items().iter().any(|worn| worn.item == shirt)),
                "{name}: the entry stands but does not carry the shirt the viewer put on; the window holds {retained:?}"
            );
            assert!(
                frame.outfit_window().get(agent).is_some(),
                "{name}: and a retained entry is still the entry the save queue and the wearables reply read"
            );

            let worker = spawn(inbox, uri, None, Arc::clone(&frame));
            if writes {
                let _ = next_write(&stub, 0).await;
            }
            wait_for_gone(&frame, agent, name).await;
            assert_eq!(
                stub.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .posts
                    .len(),
                usize::from(writes),
                "{name}: the verdict this case serves is not the one the stub answered"
            );
            worker.abort();
            stub_task.abort();
        }
    }

    /// Q917 finding 6, the two quick relogs: a retained entry is the *previous*
    /// session's, and the session that arrived over it seeded the window with its
    /// own rows and cleared the mark, so the write the previous session left behind
    /// is not a reason to take the new session's outfit away from it when it lands.
    ///
    /// The witness is the resolution the worker stamps rather than the entry's
    /// absence, because an entry that is there and one that is gone both answer
    /// `get` for a moment: the second session's seed carries the shirt with the
    /// zero asset the viewer's packet gave it, the parked write resolves it through
    /// the inventory and stamps the pair onto whatever entry the window holds for
    /// that agent (Q917 FIX 4), and the entry has to still be there when the
    /// settling runs after it. `wait_for_outfit` proves the stamp landed on a live
    /// entry; the count reaching zero and a grace after it prove the settling took
    /// nothing, the two statements running back to back with no await between them.
    #[tokio::test]
    async fn a_relog_that_arrived_keeps_its_own_outfit_when_the_previous_write_settles() {
        let agent = uuid::Uuid::from_u128(0x0917_0009);
        let shirt = uuid::Uuid::from_u128(0x5171);
        let shirt_asset = uuid::Uuid::from_u128(0xa557);
        // No permits: the first session's write parks inside the service with its
        // post already recorded, which is the state the departure and the relog
        // both happen in.
        let hold = Arc::new(tokio::sync::Semaphore::new(0));
        let (uri, stub, stub_task) = spawn_stub(Stub {
            hold: Some(Arc::clone(&hold)),
            ..Default::default()
        })
        .await;
        let table: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>> =
            Arc::new(Mutex::new(vec![(shirt, shirt_asset)]));
        let (inventory_uri, inventory_task) =
            spawn_inventory(Arc::clone(&table), vec![agent]).await;
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let inventory = InventoryClient::new(&inventory_uri, http).unwrap();

        let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap());
        let inbox = frame
            .appearance_inbox()
            .expect("the frame hands out its save inbox");
        attach(&frame, agent).await;
        frame
            .arrive(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                [0.0, 0.0, 0.0],
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .stored_wearables(agent, AvatarAppearance::default().wearables, false)
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();

        // The first session puts on the shirt, and leaves with its write parked.
        frame
            .now_wearing(
                agent,
                vec![ferroan_scene::now_wearing::Wearing {
                    item: shirt,
                    slot: 4,
                }],
            )
            .unwrap();
        wait_for_queued(&frame, agent, 1, "the first relog").await;
        let worker = spawn(inbox, uri, Some(inventory), Arc::clone(&frame));
        let _ = next_write(&stub, 0).await;
        frame.remove(agent).unwrap().wait().await.unwrap();
        assert!(
            frame.outfit_window().retained(agent).is_some(),
            "the departure held the outfit while the write was parked inside the service"
        );

        // The second session arrives over it, and the region posts the stored rows
        // again: the seed takes the entry over and clears the mark.
        let mut layer = WearableLayers::default();
        layer.add(AppearanceItem {
            item: shirt,
            asset: uuid::Uuid::nil(),
        });
        frame.stored_wearables(agent, vec![layer], false).unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        assert!(
            frame.outfit_window().retained(agent).is_none(),
            "the entry the arriving session seeded is not a retained one"
        );

        // The parked write is let through: the worker resolves the shirt, stamps
        // the pair, lowers the count and settles.
        hold.add_permits(1);
        wait_for_outfit(&frame, agent, shirt, shirt_asset).await;
        wait_for_queued(&frame, agent, 0, "the settled write").await;
        // `finish` and `settled` are the worker's last two statements with no await
        // between them, so a settling that took this entry took it within
        // microseconds of the count reaching zero; this is twenty thousand times
        // that, and the entry is still the second session's.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let mut stamped = WearableLayers::default();
        stamped.add(AppearanceItem {
            item: shirt,
            asset: shirt_asset,
        });
        assert_eq!(
            frame.outfit_window().get(agent),
            Some(vec![stamped]),
            "the previous session's write settling took the outfit the session that arrived holds"
        );

        worker.abort();
        stub_task.abort();
        inventory_task.abort();
    }
}
