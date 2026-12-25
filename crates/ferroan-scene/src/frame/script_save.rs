// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q802's (P4.27c) saved-script pair: the stop's bounded save and the
//! restart's restore, both riding the frame. The region hands the frame its
//! [`ScriptStore`] — the payloads a stop's save wrote, kept for the next
//! start's walk — and the run loop's exit hook
//! ([`save_at_stop`], called by `run.rs` after it drops the request channel)
//! writes the save's answers into it under [`SAVE_BOUND`], the pin's 5 s
//! master-scheduler join's own bound (`PhloxMasterScheduler.cs` 93-97).
//! The restart's walk then takes each item's entry
//! ([`TerrainFrame::take_saved_script`]), restores the entries whose asset
//! still matches ([`TerrainFrame::restore_region_script`]) and prunes the rest
//! ([`TerrainFrame::prune_saved_scripts`]).
//!
//! This file is the row's own, declared by the one `mod script_save;` line
//! in the parent: the row's busy-file rule keeps its bodies out of
//! `frame.rs`, which carries only the four `Request` variants, their dispatch
//! arms, the two imports those variants' fields and replies name and the one
//! hook call in `run.rs`.
//! The restore's body is [`restore_at_restart`], the arm's delegation; the four
//! `TerrainFrame` methods below are the store's install, take and prune doors
//! and the restore's own, the shape `scene_key_value.rs`'s install pair set.
//! It is not a Q795 move: the row
//! adds no `impl Scene` banner group.
//!
//! The save's window is the run loop's exit, the pin's shutdown and final save
//! (`PhloxEngine.cs` 942-981: `OnShutdown` 942-951 and `SaveStateAtStop`
//! 958-981) at the frame's own scale: `run.rs` drops the request channel first,
//! so a script parked in a scene call answers its call's failure and the
//! command loop frees, then this hook waits the bound for the loop to answer
//! with every held session's payload. A script still inside an execute call
//! holds the loop until its call returns — a body that will not finish — and an
//! expired save carries nothing new: the entries an earlier answering save left
//! in the store stand, and only an item the store holds no entry for begins
//! fresh (`script.save-bound` reports the wait).

use std::sync::Arc;

use ferroan_scripting::{BoundedSave, RestoreRouting, SAVE_BOUND, SavedScript, yengine_only};

use super::*;

/// The run loop's exit hook (Q802, P4.27c): the region stop's bounded save.
///
/// A thread or a store the frame holds none of saves nothing and answers
/// silently — a frame that ran no scripts, and a frame whose region installs
/// no store, have nothing for a restart's walk to read. Every other answer
/// logs: the saved count on the success path, the refusal's text when the
/// thread answered, and the expiry's meaning when the bound ran out (the
/// diag readout `script.save-bound` carries the elapsed milliseconds).
pub(super) fn save_at_stop(clock: &FrameScriptClock) {
    let (Some(thread), Some(store)) = (clock.thread.as_ref(), clock.store.as_ref()) else {
        return;
    };
    match thread.save_scripts_within(SAVE_BOUND) {
        BoundedSave::Saved(entries) => {
            let count = entries.len();
            store.save(entries);
            log::info!("ferroan-scene: region stop: saved {count} script state(s) for the restart");
        }
        BoundedSave::Refused(error) => {
            log::warn!("ferroan-scene: region stop: the script save was refused: {error}");
        }
        BoundedSave::Expired => {
            log::warn!(
                "ferroan-scene: region stop: the script save crossed its bound; a script \
                 still inside a call holds the command loop, so nothing new was saved and \
                 the entries an earlier save left stand"
            );
        }
    }
}

impl TerrainFrame {
    /// Install the region's saved-script store (Q802, P4.27c), after the
    /// terrain loads and before the script walk starts an item: the run
    /// loop's exit hook writes the stop's save's payloads here, and the next
    /// start's walk reads them back through [`Self::take_saved_script`],
    /// [`Self::restore_region_script`] and [`Self::prune_saved_scripts`].
    /// The install runs while the script thread is idle, so the request runs
    /// at once, as [`Self::set_simulator_geo`]'s does. A frame that installs
    /// none saves nowhere and its walk takes nothing.
    pub fn set_script_store(&self, store: Arc<ScriptStore>) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::SetScriptStore { store, reply })?;
        Ok(answer)
    }

    /// One item's saved entry from the store (Q802, P4.27c), or `None` when
    /// the store holds none: no save ran, the save crossed its bound and wrote
    /// nothing new, or an earlier walk consumed the entry. Taking removes the
    /// entry, so an item never restores twice. The region's walk calls this
    /// per running item whose fetch answered, before its restore attempt; the
    /// walk compares the entry's asset against the stored item's and restores
    /// only a match, the pin's `LoadState` discarding a row saved under
    /// another asset (`StateManager.cs` 518-530).
    pub fn take_saved_script(
        &self,
        item: Uuid,
    ) -> Result<Pending<Option<SavedScript>>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::TakeSavedScript { item, reply })?;
        Ok(answer)
    }

    /// Prune the store (Q802, P4.27c): every entry whose item is not in
    /// `keep` is dropped, and the answer is how many went. The region's walk
    /// calls this after the walk — and on the scripts-disabled early return —
    /// with the item ids of every LSL item the stored groups hold, so an
    /// entry for an item the region no longer holds does not outlive the
    /// restart that passed over it.
    pub fn prune_saved_scripts(&self, keep: HashSet<Uuid>) -> Result<Pending<usize>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::PruneSavedScripts { keep, reply })?;
        Ok(answer)
    }

    /// One loaded prim's LSL item restored from the stop's save (Q802,
    /// P4.27c): the restart's walk hands the item, its fetched source and the
    /// payload the store held for it, and the frame rebuilds the session on
    /// the script thread where the payload left it. `source`, `parcel_allows`,
    /// `sink` and `layout` answer exactly as [`Self::start_region_script`]'s
    /// do, including the re-read, and the reply is the outcome:
    /// [`RegionScriptOutcome::Restored`] when the session came back, and the
    /// item's ordinary outcomes when it did not.
    pub fn restore_region_script(
        &self,
        item: RegionScriptItem,
        source: &[u8],
        state: &[u8],
        parcel_allows: bool,
        sink: RegionSink,
        layout: EngineLayout,
    ) -> Result<Pending<RegionScriptOutcome>, TerrainError> {
        let (reply, answer) = pending();
        // Q802's review round admits both halves here, before either is copied,
        // which is what `admit_saved_len` asks of every caller: `state` is the
        // store's own payload, bounded by `script.state-bytes` when the save
        // wrote it and admitted again by the thread before it queues, so this
        // makes the bound local to the copy rather than inferred from the writer.
        let admitted = ferroan_scripting::admit_source_len(source.len())
            .and_then(|()| ferroan_scripting::admit_state_len(state.len()));
        if let Err(error) = admitted {
            let _ = reply.send(RegionScriptOutcome::Refused(error.to_string()));
            return Ok(answer);
        }
        self.request(Request::RestoreRegionScript {
            item,
            source: source.to_vec(),
            state: state.to_vec(),
            parcel_allows,
            sink,
            layout,
            reply,
        })?;
        Ok(answer)
    }
}

/// The `Request::RestoreRegionScript` arm's body (Q802, P4.27c): the
/// restart's restore of one loaded prim's LSL item from the stop's save.
/// Eight arguments, each naming a different part of the walk's view of one
/// item: the scene, the item, its fetched source, the payload the store held
/// for it, the parcel's answer (the fresh-start fallthrough's), the sink, the
/// engine layout and the reply.
///
/// The re-read runs as the fresh start's does (Q450b's live layers): a stopped
/// or gone item is not restored, and an empty source is the pin's missing
/// asset. The engine decision then runs as the restart's own: an item only
/// YEngine can compile is not restored — its payload can only have come from a
/// start whose engine choice has since moved — and the fresh start machinery
/// starts it as a fresh start would, so the item answers as a fresh start
/// answers. Every other item takes the thread's restore on the completion
/// form ([`ferroan_scripting::ScriptThread::restore_script_async`], Q432c's
/// reason applied to the restore by Q802): this frame loop does not wait
/// here. A previously-started session's continuation drive can be parked in a
/// scene call whose answer this loop owes, and the script thread takes
/// commands only between drive passes — so a loop blocked on the restore's
/// answer freezes the very thread that would answer, with no timeout on
/// either side. The completion runs on the worker with the record instead and
/// the held reply rides it; the session comes back seated as a fresh start
/// seats its own — the part as its owner, the service bodies and the gate
/// facts aboard (`thread.rs`'s restore, Q347's facts and Q372's local).
#[allow(clippy::too_many_arguments)]
pub(super) fn restore_at_restart(
    scene: &Scene,
    item: RegionScriptItem,
    source: &[u8],
    state: &[u8],
    parcel_allows: bool,
    sink: RegionSink,
    layout: EngineLayout,
    reply: oneshot::Sender<RegionScriptOutcome>,
) {
    let held = Arc::new(Mutex::new(Some(reply)));
    match scene.script_clock.thread.as_ref() {
        Some(thread) => {
            match scene.objects.live_item(item.part_id, item.item_id) {
                None => {
                    if let Some(reply) = take_reply(&held) {
                        let _ = reply.send(RegionScriptOutcome::Stopped);
                    }
                }
                Some((_, _, stored)) if !stored.running => {
                    if let Some(reply) = take_reply(&held) {
                        let _ = reply.send(RegionScriptOutcome::Stopped);
                    }
                }
                Some((_, _, _)) if source.is_empty() => {
                    if let Some(reply) = take_reply(&held) {
                        let _ = reply.send(RegionScriptOutcome::MissingAsset);
                    }
                }
                Some((part, root, stored)) => {
                    let item_id = item.item_id;
                    // The part's local id, resolved as the fresh start's arm
                    // resolves it (Q372's review FIX): a part the scene no
                    // longer holds answers `None`, and the restored session
                    // releases nothing at its reset.
                    let local = scene.objects.local_id_of_uuid(item.part_id);
                    let facts = root
                        .as_ref()
                        .map(|root| gate_facts_from(&part, root, &stored));
                    if yengine_only(source, stored.flags, &layout) {
                        // The fresh start's own fallthrough: the item is not
                        // restored, and the restart starts it as a fresh start
                        // starts it — the YEngine-only refusal, if the compile
                        // still refuses, arrives as a fresh start's does, under
                        // `script.yengine-only` (D125).
                        let done = Arc::clone(&held);
                        let sent = decide_async(
                            thread,
                            item,
                            source,
                            REGION_START_ARRIVAL,
                            parcel_allows,
                            sink,
                            stored.flags,
                            layout,
                            facts,
                            local,
                            Box::new(move |outcome| {
                                if let Some(reply) = take_reply(&done) {
                                    let _ = reply.send(outcome);
                                }
                            }),
                        );
                        if let Err(error) = sent {
                            log::warn!("ferroan-scene: region restart {item_id}: {error}");
                            if let Some(reply) = take_reply(&held) {
                                let _ = reply.send(RegionScriptOutcome::Refused(error.to_string()));
                            }
                        }
                    } else {
                        // The restore itself, on the completion form: this
                        // frame loop must not wait here, because a
                        // previously-started session's drive can be parked in
                        // a scene call this loop owes the answer to, and the
                        // script thread takes commands only between drive
                        // passes — a blocked loop freezes the very thread
                        // that would answer, with no timeout on either side
                        // (the function doc names the window). The held
                        // reply rides the completion instead.
                        let routing = RestoreRouting {
                            object: item.part_id,
                            facts,
                            local,
                        };
                        let done = Arc::clone(&held);
                        let sent = thread.restore_script_async(
                            item.item_id,
                            item.asset_id,
                            source,
                            state,
                            sink,
                            Some(routing),
                            Box::new(move |result| {
                                let outcome = match result {
                                    Ok(start) => RegionScriptOutcome::from_restore(start),
                                    Err(error) => {
                                        log::warn!(
                                            "ferroan-scene: region restart restore {item_id}: {error}"
                                        );
                                        RegionScriptOutcome::Refused(error.to_string())
                                    }
                                };
                                if let Some(reply) = take_reply(&done) {
                                    let _ = reply.send(outcome);
                                }
                            }),
                        );
                        if let Err(error) = sent {
                            log::warn!("ferroan-scene: region restart restore {item_id}: {error}");
                            if let Some(reply) = take_reply(&held) {
                                let _ = reply.send(RegionScriptOutcome::Refused(error.to_string()));
                            }
                        }
                    }
                }
            }
        }
        None => {
            if let Some(reply) = take_reply(&held) {
                let _ = reply.send(RegionScriptOutcome::Refused(
                    "the region's script thread is not open".to_owned(),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame admits both halves of a restore before it copies either, so an
    /// over-cap payload is refused by the frame itself and never reaches the
    /// item lookup. The item is one the frame does not hold, and that is what
    /// decides between the two answers: with the admission in place the reply
    /// is the cap's own refusal, and without it the payload is copied and
    /// queued, the lookup answers `Stopped`, and this reddens. Both halves are
    /// witnessed because they carry different caps — `script.chunk-bytes` for
    /// the source and `script.state-bytes` for the state — and the state half
    /// is the one the save already bounds before the entry lands
    /// (`executor.rs` 4018, 4067-4087), so no production payload reaches it and
    /// nothing else in the tree can witness it.
    #[test]
    fn an_over_cap_restore_is_refused_by_the_frame_before_the_item_lookup() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let layout = || EngineLayout::from_region("InWorldz.Phlox", true, true);
        let item = |id: u128| RegionScriptItem {
            item_id: Uuid::from_u128(id),
            part_id: Uuid::from_u128(id + 1),
            asset_id: Uuid::from_u128(id + 2),
        };

        let long_source = vec![b' '; ferroan_scripting::CHUNK_BYTES as usize + 1];
        let refused = frame
            .restore_region_script(
                item(80201),
                &long_source,
                b"",
                true,
                Box::new(|_| {}),
                layout(),
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        assert_eq!(
            refused,
            RegionScriptOutcome::Refused(format!(
                "script chunk is longer than {} bytes",
                ferroan_scripting::CHUNK_BYTES
            )),
            "the frame refuses the over-cap source itself"
        );

        let long_state = vec![0u8; ferroan_scripting::STATE_BYTES as usize + 1];
        let refused = frame
            .restore_region_script(
                item(80204),
                b"default {}",
                &long_state,
                true,
                Box::new(|_| {}),
                layout(),
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        assert_eq!(
            refused,
            RegionScriptOutcome::Refused(
                "saved script state or asset is past its byte cap".to_owned()
            ),
            "the frame refuses the over-cap state itself"
        );
    }
}
