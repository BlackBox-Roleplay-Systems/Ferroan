// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q451 (P4.G6.5), the derez and transfer-ownership row: `llDerezObject`'s
//! two forms and `llTransferOwnership`'s two.
//!
//! The row lands here and not in `frame.rs` because that file is busy: this
//! module is one `impl Scene` block beside the others Q795c split out, with
//! the three-argument transfer's lane body and factory, and `frame.rs`
//! carries the one `mod` line, the `Request::TransferOwnership` variant and
//! its answer arm, the three dispatch arms and the `mod tests` line.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 6576-6587 (`llDerezObject`'s void
//! form), 21622-21647 (the two-argument form), 10615-10652 (the
//! three-argument `llTransferOwnership`) and 21668-21706 (the one-argument
//! form) at Pin10 `7dbaf74dd6`, with `GiveToTempWearer` 3977-4010 behind the
//! flags-0 leg and the answer codes and flags at 10330-10332. The
//! three-argument form is the pin's one deferred shim (`SyscallShim.cs`
//! 7547-7552's `Defer`), so it parks on Ferroan's service lane and the frame
//! thread answers it late; the one-argument form runs inline
//! (`SyscallShim.cs` 7156-7160) and so do both derez forms, and their scene
//! calls are answered inside the call.
//!
//! The deletes ride the frame's own doors. `DeleteSceneObject(sog, false)`
//! (6586, 21634, 10650) is `delete_without_trash`'s path — the group leaves
//! the scene, the sitters stand, the claims retire and the viewer wires are
//! cut — and `StoredScene::remove_group` records the group's script ends on
//! the way (Q841), so a script that derez's the object it lives in ends with
//! the object and the recording's state line reads `(no interpreter)`. The
//! pin's `CopyToInventory` leg (10642) is `enqueue_derez_copies` — the
//! derez-copy door Q456's return and Q657's parcel return use — which runs
//! the Take's delete inline, as the pin's 10650 does once the agent has the
//! object. The temp leg is `StoredScene::set_temporary_on_rez`'s and the
//! one-argument transfer's write is `StoredScene::transfer_ownership_direct`'s,
//! each on the stored scene's own change path, with the frame's every-part
//! full offer behind the group schedule the pin calls.

use super::*;

use ferroan_scripting::{
    LaneAnswer, LaneArg, LaneFault, LaneKind, LaneOutcome, LaneRegistration, ServiceHost,
    TransferLaneFactory,
};

/// The pin's answer codes (`LSLSystemAPI.cs` 10330-10331 at Pin10): the row's
/// three-argument body answers one of these and nothing else, and the lane's
/// failure value is the pin's `Defer` default, `TRANSFER_NO_PERMS`.
const TRANSFER_OK: i32 = 0;
const TRANSFER_BAD_OPTS: i32 = -1;
const TRANSFER_NO_TARGET: i32 = -2;
const TRANSFER_NO_PERMS: i32 = -6;
const TRANSFER_NO_ATTACHMENT: i32 = -7;

/// The pin's two transfer flags (10332): TAKE puts the object in the agent's
/// inventory and removes it from the region, COPY gives the agent a copy and
/// the object stays.
const TRANSFER_FLAG_TAKE: i32 = 2;
const TRANSFER_FLAG_COPY: i32 = 4;

/// The pin's three derez flags (21624): DIE deletes, MAKE_TEMP marks the
/// object temporary so the simulator removes it later, TO_INVENTORY needs a
/// viewer session and is refused and logged.
const DEREF_DIE: i32 = 0;
const DEREF_MAKE_TEMP: i32 = 1;
const DEREF_TO_INVENTORY: i32 = 2;

/// `Changed.OWNER` (the enum member Q478's row declares at
/// `scene_script_attach.rs`): the flag `GiveToTempWearer` fires per part
/// through `TriggerScriptChangedEvent` (3999) when the temp wearer takes the
/// group, and the flags-0 leg posts it the way that row's does. The
/// associated const is private to its module, so the value stands here too.
const CHANGED_OWNER: i32 = 128;

impl Scene {
    // ── Q451's derez calls ─────────────────────────────────────────────────

    /// `llDerezObject(key id)` — the void form (`LSLSystemAPI.cs`
    /// 6576-6587 at Pin10): the gates in the body's own order, then
    /// `World.DeleteSceneObject(sog, false)`. The answer is the pin's
    /// `void` whatever the gates did.
    ///
    /// The delete rides `delete_without_trash`, the frame's
    /// `DeleteSceneObject(g, false)` path, which records the group's script
    /// ends through `StoredScene::remove_group` (Q841). The scene call
    /// answers before the frame loop drains those ends, so a script that
    /// derez's the object it lives in finishes the event first — the
    /// recording's own-void section carries both markers and then its
    /// `(no interpreter)` state — and the session ends with the object.
    pub(super) fn scene_derez_object(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        // 6579: the null host first, then the parse and the zero test, bare.
        let Some(host_local) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llDerezObject arrived without its id".into());
        };
        let Ok(text) = std::str::from_utf8(target) else {
            return silent();
        };
        let Some(target_id) = crate::descendents::try_parse_uuid(text) else {
            return silent();
        };
        if target_id.is_nil() {
            return silent();
        }
        // 6580-6583: the part, its group, the deleted and attachment tests.
        // The pin's `sop == null` and `IsDeleted` answer the resolution miss
        // and the `describe` miss the same way, as Q478's row records.
        let Some(local_id) = self.objects.local_id_of_uuid(target_id) else {
            return silent();
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        if facts.attachment {
            return silent();
        }
        // 6585: the owner test — the group's live owner against the host
        // part's own, both read at the call.
        let Some(host_part) = self.objects.script_part(host_local) else {
            return silent();
        };
        if facts.owner_id != host_part.owner_id {
            return silent();
        }
        // 6586: the delete. The answer ignores it, as the pin's `void` does.
        self.delete_without_trash(facts.root_local_id);
        silent()
    }

    /// `llDerezObject(key id, integer flag)` — the two-argument form
    /// (`LSLSystemAPI.cs` 21622-21647 at Pin10): the void form's chain plus
    /// the rezzer test at 21630, then the three wiki flags — DIE deletes and
    /// answers 1, MAKE_TEMP marks and answers 1, TO_INVENTORY logs and
    /// answers 0, and every refusal and any other flag answers 0.
    ///
    /// The rezzer test compares the target root's rezzer against the host
    /// part's UUID and the host root's UUID: the pin's `sog.RezzerID` is the
    /// root part's own field (`SceneObjectGroup.cs` 2055-2059) and
    /// `m_host.ParentGroup?.UUID` the root part's UUID (2033-2035). A box
    /// the harness rezzed with the constructor's default rezzer fails it,
    /// which is the recording's own-2arg refusal.
    pub(super) fn scene_derez_object_flags(&mut self, call: &SceneCall) -> SceneAnswer {
        let zero = || SceneAnswer::Value(SceneValue::Int(0));
        // 21625: the host, the parse and the zero test.
        let Some(host_local) = self.scene_owner_local(&call.owner) else {
            return zero();
        };
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llDerezObject arrived without its id".into());
        };
        let Ok(text) = std::str::from_utf8(target) else {
            return zero();
        };
        let Some(target_id) = crate::descendents::try_parse_uuid(text) else {
            return zero();
        };
        if target_id.is_nil() {
            return zero();
        }
        // 21626-21628: the part and its group, the deleted and attachment
        // tests as the void form's are.
        let Some(local_id) = self.objects.local_id_of_uuid(target_id) else {
            return zero();
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return zero();
        };
        if facts.attachment {
            return zero();
        }
        // 21629: the owner test.
        let Some(host_part) = self.objects.script_part(host_local) else {
            return zero();
        };
        if facts.owner_id != host_part.owner_id {
            return zero();
        }
        // 21630: the rezzer test — the target root's rezzer against the host
        // part's UUID and the host root's UUID.
        let Some((_, target_root)) = self.objects.parts_of(facts.root_local_id) else {
            return zero();
        };
        let Some(host_root) = self.objects.root_local(host_local) else {
            return zero();
        };
        let Some(host_root_part) = self.objects.script_part(host_root) else {
            return zero();
        };
        if target_root.rezzer_id != host_part.uuid && target_root.rezzer_id != host_root_part.uuid {
            return zero();
        }
        // 21631: the flag, read where the switch reads it.
        let Some(&flag) = call.args.ints.first() else {
            return SceneAnswer::Failed("llDerezObject arrived without its flag".into());
        };
        match flag {
            // 21633-21635: DIE — the void form's delete, and 1.
            DEREF_DIE => {
                self.delete_without_trash(facts.root_local_id);
                SceneAnswer::Value(SceneValue::Int(1))
            }
            // 21636-21640: MAKE_TEMP — the root's bit, the group's changed
            // flag and the group's full update. The frame's counterpart of
            // the schedule is the every-part full offer the inventory-edit
            // row's drop write sets, root first as the stored group keeps
            // them.
            DEREF_MAKE_TEMP => {
                if self.objects.set_temporary_on_rez(facts.root_local_id) {
                    let offers: Vec<Offer> = self
                        .objects
                        .group_local_ids(facts.root_local_id)
                        .unwrap_or_else(|| vec![facts.root_local_id])
                        .iter()
                        .map(|id| Offer::Full(*id))
                        .collect();
                    self.offer_edit(&offers);
                    SceneAnswer::Value(SceneValue::Int(1))
                } else {
                    // The pin's `AddFlag` cannot fail; the false that remains
                    // is Ferroan's structural one, a hidden or gone root,
                    // which the gates above cannot reach.
                    zero()
                }
            }
            // 21641-21643: TO_INVENTORY — the server-side log no channel
            // carries, the object left in place and 0.
            DEREF_TO_INVENTORY => {
                log::debug!(
                    "ferroan-scene: llDerezObject DEREZ_TO_INVENTORY is not available server-side (needs a viewer session); {target_id} left in place"
                );
                zero()
            }
            // 21644-21645: the wiki's three flags and nothing else.
            _ => zero(),
        }
    }

    // ── Q451's transfer calls ──────────────────────────────────────────────

    /// `llTransferOwnership(string destination)` — the one-argument form
    /// (`LSLSystemAPI.cs` 21668-21706 at Pin10), the pin's inline shim
    /// (`SyscallShim.cs` 7156-7160). The gates in the body's own order: the
    /// null host, the parse — bare, and with **no zero test**, the pin's
    /// `TryParse` admitting a nil destination — the raw part-owner mask's
    /// transfer bit at 21679 (the part's own `OwnerMask`, not the group's
    /// effective perms), the group and its owner test at 21684-21688, then
    /// the write and the group's full update.
    ///
    /// The body has no presence test, no attachment test, no `Changed.OWNER`
    /// event and no sale reset, and answers 1 for a present or an absent
    /// agent alike — the recording's absent-1arg section carries the owner
    /// line moved to an agent that is not in the region. The write is
    /// `StoredScene::transfer_ownership_direct`'s, the pin's bare loop
    /// including its last-owner quirk (`docs/tranquillity-bugs/
    /// tb453-the-one-argument-transfer-writes-the-owner-before-reading-the-last-owner.md`), and the frame's counterpart of
    /// 21698's schedule is the every-part full offer, root first.
    pub(super) fn scene_transfer_ownership_dest(&mut self, call: &SceneCall) -> SceneAnswer {
        let zero = || SceneAnswer::Value(SceneValue::Int(0));
        // 21673: the null host, and with it the null part.
        let Some(host_local) = self.scene_owner_local(&call.owner) else {
            return zero();
        };
        let Some(host_part) = self.objects.script_part(host_local) else {
            return zero();
        };
        // 21676: the destination's parse — the text crosses whole, as the
        // trampoline's one-argument branch carries it.
        let Some(dest) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llTransferOwnership arrived without its destination".into(),
            );
        };
        let Ok(text) = std::str::from_utf8(dest) else {
            return zero();
        };
        let Some(dest_id) = crate::descendents::try_parse_uuid(text) else {
            return zero();
        };
        // 21679: the raw owner mask's transfer bit — the part's own field,
        // which the effective-perms fold never reads here.
        if host_part.owner_mask & ferroan_types::PERM_TRANSFER == 0 {
            return zero();
        }
        // 21684-21688: the group, then the owner test.
        let Some(facts) = self.objects.describe(host_local) else {
            return zero();
        };
        if facts.owner_id != host_part.owner_id {
            return zero();
        }
        // 21691-21699: the write and the group's full update.
        if !self
            .objects
            .transfer_ownership_direct(facts.root_local_id, dest_id)
        {
            // The pin's `group == null` (21685); the false that remains is
            // Ferroan's structural one, which the gates above cannot reach.
            return zero();
        }
        let offers: Vec<Offer> = self
            .objects
            .group_local_ids(facts.root_local_id)
            .unwrap_or_else(|| vec![facts.root_local_id])
            .iter()
            .map(|id| Offer::Full(*id))
            .collect();
        self.offer_edit(&offers);
        SceneAnswer::Value(SceneValue::Int(1))
    }

    /// `llTransferOwnership(key agent, integer flags, list options)` — the
    /// three-argument form (`LSLSystemAPI.cs` 10615-10652 at Pin10), the
    /// row's one lane call: the parked body asks the frame thread for this
    /// chain and the frame answers the code, which the lane carries back to
    /// the script as its integer.
    ///
    /// The gates run in the pin's order. The options argument reached the
    /// handler as the integer the trampoline derived from the list's length
    /// (nil became 0, the pin's `options != null` test letting it through the
    /// length gate), and the agent's text crosses unparsed for the pin's
    /// `UUID.TryParse` at 10624 to run here. The flags-0 leg rides
    /// `give_to_temp_wearer` — the door Q478's attach row uses for the same
    /// `GiveToTempWearer` — with the frame's `Changed.OWNER` posts, the
    /// wearer's properties and the root's full offer behind it. The TAKE and
    /// COPY legs ride `enqueue_derez_copies`, which runs the pin's 10650
    /// delete inline for a Take; the pin's null-module refusal (10636-10640)
    /// has no counterpart, the take machinery being the region's own and
    /// installed with the frame, and the pin's copy failure (10645-10649)
    /// collapses into the refused job — the queue full or closed — with the
    /// pin's shout posted from here, the lane's outcome carrying no shout
    /// slot.
    ///
    /// The Take leg's delete records the group's script ends (Q841), and the
    /// ends drain **before** the answer: the parked call's session is gone by
    /// the time the value lands, which is the recording's take-section
    /// silence and `(no interpreter)` state, and matches the pin's
    /// kill-inside-delete order (Scene.cs 2938-2939). The drain is the
    /// thread's non-blocking post, so a backlogged thread leaves the ends for
    /// the frame loop's next drain and the value can beat them — the load
    /// condition the pin's own ordering cannot show.
    pub(super) fn ll_transfer_ownership(
        &mut self,
        host: Uuid,
        agent: Vec<u8>,
        flags: i32,
        options_nonempty: bool,
        item: Uuid,
    ) -> i32 {
        // 10617-10619: the null host — a session whose part the scene no
        // longer resolves answers it — and the null group with it.
        let Some(host_local) = self.objects.local_id_of_uuid(host) else {
            return TRANSFER_NO_PERMS;
        };
        let Some(host_part) = self.objects.script_part(host_local) else {
            return TRANSFER_NO_PERMS;
        };
        let Some(facts) = self.objects.describe(host_local) else {
            return TRANSFER_NO_PERMS;
        };
        // 10620: the attachment.
        if facts.attachment {
            return TRANSFER_NO_ATTACHMENT;
        }
        // 10621: the options' length, derived into the integer the wire
        // carries.
        if options_nonempty {
            return TRANSFER_BAD_OPTS;
        }
        // 10622-10623: the reserved and combined flags.
        if flags & !(TRANSFER_FLAG_TAKE | TRANSFER_FLAG_COPY) != 0
            || (flags & TRANSFER_FLAG_TAKE != 0 && flags & TRANSFER_FLAG_COPY != 0)
        {
            return TRANSFER_BAD_OPTS;
        }
        // 10624: the agent's parse and the zero test, on the text the lane
        // carried whole.
        let agent_id = std::str::from_utf8(&agent)
            .ok()
            .and_then(crate::descendents::try_parse_uuid);
        let Some(agent_id) = agent_id else {
            return TRANSFER_NO_TARGET;
        };
        if agent_id.is_nil() {
            return TRANSFER_NO_TARGET;
        }
        // 10625-10626: the presence, and a child agent.
        let Some(avatar) = self.presences.get(&agent_id) else {
            return TRANSFER_NO_TARGET;
        };
        if avatar.body.is_child() {
            return TRANSFER_NO_TARGET;
        }
        // 10628-10629: the owner test — the group's live owner against the
        // host part's own — then the transfer right on the effective owner
        // perms, the buy path's own reading Q478's row cites.
        if facts.owner_id != host_part.owner_id {
            return TRANSFER_NO_PERMS;
        }
        let Some((root_part, children)) = self.objects.buy_parts(facts.root_local_id) else {
            return TRANSFER_NO_PERMS;
        };
        let masks = LinksetPermissions::from_parts(&root_part, &children);
        if masks.effective_owner & ferroan_types::PERM_TRANSFER == 0 {
            return TRANSFER_NO_PERMS;
        }
        // 10630: the copy right, for the COPY flag.
        if flags & TRANSFER_FLAG_COPY != 0 && masks.effective_owner & ferroan_types::PERM_COPY == 0
        {
            return TRANSFER_NO_PERMS;
        }
        // 10632-10633: flags 0 — the temp wearer, the way the scene sells an
        // object "Original".
        if flags & (TRANSFER_FLAG_TAKE | TRANSFER_FLAG_COPY) == 0 {
            let propagated = self.objects.propagate_permissions();
            let bypass = self.objects.bypass_permissions();
            if !self.objects.give_to_temp_wearer(
                facts.root_local_id,
                agent_id,
                // The packet-less group id, as Q478's row passes it: Ferroan's
                // frame tracks no active group.
                Uuid::nil(),
                propagated,
                bypass,
            ) {
                // The pin's false is the transfer right the gate above read
                // (3979); the false that remains is Ferroan's structural one,
                // which the gates cannot reach. Nothing committed, so nothing
                // is offered.
                return TRANSFER_NO_PERMS;
            }
            // 3999's `Changed.OWNER` per part, then the root's properties
            // and full update (4007-4008) — the frame's counterparts of the
            // event and the schedules, as Q478's row's are.
            for part in std::iter::once(&root_part).chain(children.iter()) {
                self.post_part_changed(part.local_id, CHANGED_OWNER);
            }
            self.offer_properties(agent_id, facts.root_local_id);
            self.offer_edit(&[Offer::Full(facts.root_local_id)]);
            return TRANSFER_OK;
        }
        // 10635-10649: the TAKE and COPY legs. The pin's module refusal has
        // no counterpart and the pin's copy failure is the refused job, the
        // object staying in the region either way the shout says.
        let take = flags & TRANSFER_FLAG_TAKE != 0;
        let action = if take {
            crate::take::DerezAction::Take
        } else {
            crate::take::DerezAction::TakeCopy
        };
        if !self.enqueue_derez_copies(
            agent_id,
            action,
            // 10642's destination: `UUID.Zero`, which a Take never reads.
            Uuid::nil(),
            vec![facts.root_local_id],
        ) {
            let Some(thread) = self.script_clock.thread.as_ref() else {
                return TRANSFER_NO_PERMS;
            };
            if let Err(error) = thread.post_shout(
                item,
                script_error_shout(
                    "llTransferOwnership: the object could not be put in the agent's inventory",
                ),
            ) {
                log::warn!(
                    "ferroan-scene: the transfer refusal shout did not reach the script thread: {error}"
                );
            }
            return TRANSFER_NO_PERMS;
        }
        // 10650: the Take leg's delete — the door ran it inline with the
        // copy, and the group's script ends went with it (Q841). Drain them
        // before the answer, so the parked session is gone by the time the
        // value lands, as the pin's kill-inside-delete order makes it.
        if take {
            super::script_ends::drain_script_ends(self);
        }
        TRANSFER_OK
    }
}

// ── The three-argument form's lane body (Q451) ─────────────────────────────

/// The factory the region frame installs on the script thread at startup
/// (Q451), on Q474's damage factory's shape: one body for
/// `llTransferOwnership`'s three-argument form, built over the frame's own
/// request channel because the body carries the host and the item the script
/// runs on and the frame thread owns the scene state (D39). The pin's shim
/// defers that form to the service lane (`SyscallShim.cs` 7547-7552,
/// `Defer(self, "llTransferOwnership", args, body, -6, false)`), so the
/// registration is a service lane with the pin's `-6` as its failure value;
/// the one-argument form is no lane call at all — its shim runs inline and
/// the scene call answers it. A name the row does not register answers
/// `None`, and the thread registers no body for it, so a script calling one
/// faults with the lane's own message.
pub(crate) fn transfer_lane_factory(requests: Sender<Request>) -> TransferLaneFactory {
    Arc::new(move |name: &str, host: &ServiceHost| {
        // The part the script runs on and the script's own item: the pin's
        // body reads `m_host` off the per-script `LSLSystemAPI`, and the
        // handler posts the take refusal's shout to `m_itemID`'s session.
        let host = (host.prim, host.item);
        // One clone of the channel per registration: the factory is an `Fn`,
        // so it cannot move the one it holds, and every body it builds owns a
        // sender of its own.
        match name {
            "llTransferOwnership" => {
                let requests = requests.clone();
                Some(LaneRegistration {
                    kind: LaneKind::Service,
                    failure: LaneAnswer::Int(TRANSFER_NO_PERMS as i64),
                    body: Arc::new(move |args: &[LaneArg]| {
                        ll_transfer_ownership_body(args, "llTransferOwnership", &requests, host)
                    }),
                })
            }
            _ => None,
        }
    })
}

/// The lane's failure outcome: the pin's `Defer` default and the null world's
/// answer (10617), so a frame that has stopped answers what the pin's null
/// world answers — the send failed, or the frame dropped the reply without
/// answering, and both read as the guard.
fn transfer_failure_outcome() -> LaneOutcome {
    LaneOutcome {
        value: LaneAnswer::Int(TRANSFER_NO_PERMS as i64),
        delay_ms: 0,
        event: None,
        email: None,
    }
}

/// `llTransferOwnership(key agent, integer flags, list options)`'s body
/// (Q451): the trampoline parks the call on the service lane with the three
/// arguments the wire carries — the agent's text, the flags and the options'
/// derived integer — and the frame answers the pin's chain. The agent rides
/// unparsed: the pin's `UUID.TryParse` (10624) runs in the handler, on the
/// text the handler answers, as both derez forms' id does.
///
/// The body blocks on the frame's answer — the pin's deferred delegate runs
/// on the pool worker and the script's continuation waits for it
/// (`PhloxExecutionScheduler.cs` 3480-3497), and the service lane's worker is
/// Ferroan's counterpart — so the script resumes with the code the handler
/// ran, as the pin's `CompleteSyscall` following the deferred body does.
fn ll_transfer_ownership_body(
    args: &[LaneArg],
    name: &str,
    requests: &Sender<Request>,
    host: (Uuid, Uuid),
) -> Result<LaneOutcome, LaneFault> {
    // The agent's text, unparsed. A missing or wrongly typed argument is the
    // wiring's bug and faults the session with the call's name, the shape
    // Q474's readers take; a text the pin's parser refuses is not the
    // wiring's bug and crosses for the handler's `-2`.
    let agent = match args.first() {
        Some(LaneArg::Key(text)) => text.clone(),
        _ => {
            return Err(LaneFault {
                message: format!("{name} arrived without its key"),
            });
        }
    };
    let flags = int_arg(args, name, 1)?;
    let options = int_arg(args, name, 2)?;
    let (host, item) = host;
    let (reply, answered) = std::sync::mpsc::channel();
    if requests
        .send(Request::TransferOwnership {
            host,
            agent,
            flags,
            options_nonempty: options != 0,
            item,
            reply,
        })
        .is_err()
    {
        return Ok(transfer_failure_outcome());
    }
    let Ok(answer) = answered.recv() else {
        return Ok(transfer_failure_outcome());
    };
    Ok(LaneOutcome {
        value: LaneAnswer::Int(answer as i64),
        delay_ms: 0,
        event: None,
        email: None,
    })
}

/// The integer argument at `index`. The narrowing is Q474's: the pin's
/// `ConvToInt` (`SyscallShim.cs` 59-65) answers an `int` for an LSL integer
/// and the engine boxes one as 32 bits, while the wire carries the VM's 64-bit
/// reading, so the cast is the one a C# `(int)` takes — the low 32 bits,
/// wrapping — and the two agree on every value the pin's own box can hold. A
/// missing or wrongly typed argument faults the session.
fn int_arg(args: &[LaneArg], name: &str, index: usize) -> Result<i32, LaneFault> {
    match args.get(index) {
        Some(LaneArg::Int(value)) => Ok(*value as i32),
        _ => Err(LaneFault {
            message: format!("{name} arrived without its integer"),
        }),
    }
}
