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
//! derez-copy door Q456's return and Q657's parcel return use — which for a
//! parked leg leaves the group in the region and asks the copy worker for its
//! verdict, so that 10650's delete runs only once the agent has the object and
//! a failed copy keeps it, as 10645-10649 does. The temp leg is
//! `StoredScene::set_temporary_on_rez`'s and the one-argument transfer's write
//! is `StoredScene::transfer_ownership_direct`'s, each on the stored scene's
//! own change path, with the frame's every-part full offer behind the group
//! schedule the pin calls.

use super::*;

use ferroan_scripting::{
    LaneAnswer, LaneArg, LaneFault, LaneKind, LaneOutcome, LaneRegistration, ServiceHost,
    StatsError, TransferLaneFactory,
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

/// The lifetime the MAKE_TEMP leg starts: the pin's `ResetExpire` stamps
/// `DateTime.UtcNow + new TimeSpan(600000000)` — 60 seconds
/// (`SceneObjectPart.cs` 2153-2156 at Pin10 `7dbaf74dd6`) — and
/// [`Scene::clean_temp_objects`] deletes what the clock has reached, on the
/// frame loop's `TEMP_CLEAN_EVERY_FRAMES` gate.
const TEMP_ON_REZ_LIFETIME: Duration = Duration::from_secs(60);

/// `Changed.OWNER` (the enum member Q478's row declares at
/// `scene_script_attach.rs`): the flag `GiveToTempWearer` fires per part
/// through `TriggerScriptChangedEvent` (3999) when the temp wearer takes the
/// group, and the flags-0 leg posts it the way that row's does. The
/// associated const is private to its module, so the value stands here too.
const CHANGED_OWNER: i32 = 128;

/// What [`Scene::ll_transfer_ownership`] answers. `Value` is the pin's code
/// for a leg that finished inside the call. `Pending` is a TAKE or COPY leg
/// whose copy is on the region's worker: the frame holds the lane's reply
/// until [`Scene::take_verdict`] brings the verdict back, because the pin's
/// `CopyToInventory` (10642) is synchronous and answers before it deletes
/// (10650), while Ferroan's copy cannot run on the frame thread (D6).
#[derive(Debug)]
pub(super) enum TransferVerdict {
    /// The pin's answer code, published now.
    Value(i32),
    /// The copy is queued. `call` is the frame's identifier of this one call,
    /// which keys the parked entry and the verdict that answers it; `root` is
    /// the group the leg parks on and the successful TAKE deletes; `item` is
    /// the script's own session — which the pin's two failure shouts post to,
    /// and whose script end the successful TAKE has to publish before the
    /// value lands; and `take` says whether the leg deletes the group once the
    /// copy ran.
    Pending {
        call: u64,
        root: u32,
        item: Uuid,
        take: bool,
    },
}

impl Scene {
    /// The pin's `sog.OwnerID` and `group.OwnerID`: the group's **root part's
    /// live** owner, which is what all four owner tests compare
    /// (`LSLSystemAPI.cs` 6585, 21629, 21688 and 10628 at Pin10, the property
    /// being `SceneObjectGroup.cs` 2062-2067's `m_rootPart.OwnerID`).
    ///
    /// It is not [`StoredScene::describe`]'s `owner_id`: that answers the
    /// startup row for a stored group and its runtime branch never consults the
    /// posed overlay, while a transfer writes the new owner to the overlay
    /// ([`StoredScene::transfer_ownership_direct`]). Reading the snapshot would
    /// compare the previous owner, so a transferred object refuses its new
    /// owner's own calls and a former owner's script keeps passing the derez
    /// test. [`StoredScene::script_part`] is the one accessor that resolves
    /// runtime, posed and snapshot in that order, and a root it cannot resolve
    /// is the structural miss the gates above answer the same way.
    fn live_root_owner(&self, root: u32) -> Option<Uuid> {
        self.objects.script_part(root).map(|part| part.owner_id)
    }

    /// The recipient's active group, the second argument of 3981's
    /// `SetOwner(wearer.UUID, wearer.ControllingClient.ActiveGroupId)`, which
    /// `SceneObjectGroup.SetOwner` (3918-3929) writes to **every** part's
    /// `GroupID` through [`crate::buy::apply_set_owner`].
    ///
    /// The pin reads that value off one field, the wearer's controlling client
    /// view, and Ferroan holds two carriers of it because it holds two kinds of
    /// wearer. An NPC's is its seat record's
    /// ([`crate::npc::NpcRecord::active_group_id`]), written from the NPC's own
    /// create input at `create_npc`; a viewer's is `Avatar.active_group`
    /// (`frame/scene_active_group.rs`), written from the 387 the region's
    /// circuit sends it and the group `group_bridge.rs` 86 resolved for it
    /// before it built that packet. The record is read first and the presence
    /// second, so an NPC keeps the group it arrived with whether or not a 387
    /// ever named one for it, and a viewer keeps the group its circuit last
    /// named.
    ///
    /// A nil answer therefore means only what the pin's means: this wearer was
    /// never told a group. It is not the viewer's answer by default, as it was
    /// before Q451's review FIX B, when the frame held no viewer's group at all
    /// and every flags-0 deed to a viewer dropped it to nil — the divergence
    /// `the_flags_zero_leg_deeds_the_object_to_the_recipients_own_group`
    /// refuses for an NPC and `the_flags_zero_leg_deeds_a_viewer_to_its_posted_group`
    /// refuses for a viewer.
    fn recipient_active_group(&self, agent: Uuid) -> Uuid {
        if let Some(record) = self.npcs.get(&agent) {
            return record.active_group_id;
        }
        self.presences
            .get(&agent)
            .map_or(Uuid::nil(), |avatar| avatar.active_group)
    }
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
        // 6585: the owner test — the group's live root owner against the host
        // part's own, both read at the call.
        let Some(host_part) = self.objects.script_part(host_local) else {
            return silent();
        };
        let Some(target_owner) = self.live_root_owner(facts.root_local_id) else {
            return silent();
        };
        if target_owner != host_part.owner_id {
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
        // 21629: the owner test, on the group's live root owner.
        let Some(host_part) = self.objects.script_part(host_local) else {
            return zero();
        };
        let Some(target_owner) = self.live_root_owner(facts.root_local_id) else {
            return zero();
        };
        if target_owner != host_part.owner_id {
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
                // The pin starts the lifetime on the first transition to the
                // bit only — `AddFlag` calls `ResetExpire` when
                // `(m_flags & flag) == 0` (2158-2169) — so a repeated call
                // leaves the running clock alone and the object dies 60
                // seconds after the first, not the last.
                let was_temporary = self.objects.root_is_temporary(facts.root_local_id);
                if self.objects.set_temporary_on_rez(facts.root_local_id) {
                    if was_temporary == Some(false) {
                        self.temp_expiry
                            .insert(facts.root_local_id, Instant::now() + TEMP_ON_REZ_LIFETIME);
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

    /// `Scene.CleanTempObjects` (`Scene.cs` 6010-6030 at Pin10 `7dbaf74dd6`):
    /// every temporary object whose expiry has passed leaves the region once
    /// nothing sits on it.
    ///
    /// The clock is [`Scene::temp_expiry`], which the MAKE_TEMP leg above
    /// starts. The pin's is the part's own `m_expires`, stamped by
    /// `SceneObjectPart.ResetExpire` (2153-2156) on the first transition to the
    /// bit — `AddFlag` (2158-2169) calls it only when `(m_flags & flag) == 0`,
    /// so a repeated call leaves a running clock alone — and read by the sweep's
    /// `grp.RootPart.Expires <= now` at 6024. Ferroan keeps the instant on the
    /// frame instead of on the part because the part is stored-scene state
    /// shared with the persistence side, which has no clock and no column for
    /// it; the observable behavior is the same. The pin's `m_cleaningTemps`
    /// guard (1859, 1861) exists because its sweep runs on the thread pool
    /// beside the next frame's; this one runs on the frame thread and cannot
    /// overlap itself.
    ///
    /// The sitter test is the pin's `grp.GetSittingAvatarsCount() == 0` (6024),
    /// which counts `m_sittingAvatars` — every presence the group holds on
    /// either sit pipeline (`SceneObjectGroup.cs` 6777-6781) — so both of the
    /// frame's walks run and an occupied group waits for a later pass with its
    /// deadline. The deleted-group test is 6020's `!grp.IsDeleted`, which
    /// [`Scene::delete_without_trash`] answers false for itself, and the delete
    /// is 6025's `DeleteSceneObject(grp, false)`, which records the group's
    /// script ends (Q841) for the frame loop's drain.
    ///
    /// A region **restart** opens the clock with [`restored_temp_expiry`] and
    /// not with an empty map: the pin's sweep reads the expiry of **every**
    /// entity in the region, and a part loaded from storage carries
    /// `DateTime.MinValue` (`SceneObjectPart.cs` 562), nothing on the restore
    /// path stamping it — `ResetExpire` (2153) runs from `AddFlag`'s 0→1
    /// transition (2166) and from `FromXml` (2590), the OAR door, while
    /// `LoadPrimsFromStorage` reaches neither (`Scene.cs` 2466-2487) and the
    /// SQLite data layer persists `ObjectFlags` and no expiry column — so a
    /// restored temporary root is expired before the region has taken its
    /// first frame and leaves at the first sweep once nothing sits on it. A
    /// deadline already run on the frame's clock is that observable, and the
    /// seed stands at region open and not inside the sweep: a root that takes
    /// the bit **after** open has no transition for the sweep to see, and the
    /// pin gives such a root a 60-second clock from `AddFlag` rather than none.
    pub(super) fn clean_temp_objects(&mut self, now: Instant) {
        if self.temp_expiry.is_empty() {
            return;
        }
        // A root whose bit is gone leaves the clock with it: the pin's sweep
        // tests the live flag (`IsTemporaryOnRez`) and a group that is no
        // longer temporary — an attachment detach clears the bit — is not its
        // business. A root that has left the scene answers `None` here too.
        self.temp_expiry
            .retain(|root, _| self.objects.root_is_temporary(*root) == Some(true));
        let due: Vec<u32> = self
            .temp_expiry
            .iter()
            .filter(|(_, until)| **until <= now)
            .map(|(root, _)| *root)
            .collect();
        for root in due {
            if !self.sitters_of_group(root).is_empty()
                || !self.npc_sitters_of_group(root).is_empty()
            {
                continue;
            }
            if self.delete_without_trash(root) {
                self.temp_expiry.remove(&root);
            }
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
        // 21684-21688: the group, then the owner test on its live root owner.
        let Some(facts) = self.objects.describe(host_local) else {
            return zero();
        };
        let Some(host_owner) = self.live_root_owner(facts.root_local_id) else {
            return zero();
        };
        if host_owner != host_part.owner_id {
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
    /// COPY legs ride `enqueue_derez_copies` and park on its verdict: the
    /// pin's `CopyToInventory` (10642) is synchronous, so its body holds the
    /// items' answer before it decides anything, and only a copy that ran
    /// reaches the delete (10650). A refused module (10636-10640) and a failed
    /// copy (10645-10649) each shout their own distinct line and keep the
    /// object, and the lane's outcome carrying no shout slot makes both lines
    /// the frame's to post.
    ///
    /// The parked leg's delete records the group's script ends (Q841), and the
    /// answer waits for them: the parked call's session is gone by the time the
    /// value lands, which is the recording's take-section silence and
    /// `(no interpreter)` state, and matches the pin's kill-inside-delete order
    /// (Scene.cs 2938-2939). The post is the thread's non-blocking one, so a
    /// backlogged command queue leaves the ends for a later frame and
    /// [`Scene::publish_deferred_transfers`] holds the value until they are
    /// out — the load condition the pin's own ordering cannot show.
    pub(super) fn ll_transfer_ownership(
        &mut self,
        host: Uuid,
        agent: Vec<u8>,
        flags: i32,
        options_nonempty: bool,
        item: Uuid,
    ) -> TransferVerdict {
        // Every gate below answers the pin's code inside the call, as the
        // pin's body returns it; only the two copy legs park.
        let value = TransferVerdict::Value;
        // 10617-10619: the null host — a session whose part the scene no
        // longer resolves answers it — and the null group with it.
        let Some(host_local) = self.objects.local_id_of_uuid(host) else {
            return value(TRANSFER_NO_PERMS);
        };
        let Some(host_part) = self.objects.script_part(host_local) else {
            return value(TRANSFER_NO_PERMS);
        };
        let Some(facts) = self.objects.describe(host_local) else {
            return value(TRANSFER_NO_PERMS);
        };
        // 10620: the attachment.
        if facts.attachment {
            return value(TRANSFER_NO_ATTACHMENT);
        }
        // 10621: the options' length, derived into the integer the wire
        // carries.
        if options_nonempty {
            return value(TRANSFER_BAD_OPTS);
        }
        // 10622-10623: the reserved and combined flags.
        if flags & !(TRANSFER_FLAG_TAKE | TRANSFER_FLAG_COPY) != 0
            || (flags & TRANSFER_FLAG_TAKE != 0 && flags & TRANSFER_FLAG_COPY != 0)
        {
            return value(TRANSFER_BAD_OPTS);
        }
        // 10624: the agent's parse and the zero test, on the text the lane
        // carried whole.
        let agent_id = std::str::from_utf8(&agent)
            .ok()
            .and_then(crate::descendents::try_parse_uuid);
        let Some(agent_id) = agent_id else {
            return value(TRANSFER_NO_TARGET);
        };
        if agent_id.is_nil() {
            return value(TRANSFER_NO_TARGET);
        }
        // 10625-10626: the presence, and a child agent.
        let Some(avatar) = self.presences.get(&agent_id) else {
            return value(TRANSFER_NO_TARGET);
        };
        if avatar.body.is_child() {
            return value(TRANSFER_NO_TARGET);
        }
        // 10628-10629: the owner test — the group's live root owner against
        // the host part's own — then the transfer right on the effective owner
        // perms, the buy path's own reading Q478's row cites.
        let Some(host_owner) = self.live_root_owner(facts.root_local_id) else {
            return value(TRANSFER_NO_PERMS);
        };
        if host_owner != host_part.owner_id {
            return value(TRANSFER_NO_PERMS);
        }
        let Some((root_part, children)) = self.objects.buy_parts(facts.root_local_id) else {
            return value(TRANSFER_NO_PERMS);
        };
        let masks = LinksetPermissions::from_parts(&root_part, &children);
        if masks.effective_owner & ferroan_types::PERM_TRANSFER == 0 {
            return value(TRANSFER_NO_PERMS);
        }
        // 10630: the copy right, for the COPY flag.
        if flags & TRANSFER_FLAG_COPY != 0 && masks.effective_owner & ferroan_types::PERM_COPY == 0
        {
            return value(TRANSFER_NO_PERMS);
        }
        // 10632-10633: flags 0 — the temp wearer, the way the scene sells an
        // object "Original".
        if flags & (TRANSFER_FLAG_TAKE | TRANSFER_FLAG_COPY) == 0 {
            let propagated = self.objects.propagate_permissions();
            let bypass = self.objects.bypass_permissions();
            if !self.objects.give_to_temp_wearer(
                facts.root_local_id,
                agent_id,
                // 3981's `wearer.ControllingClient.ActiveGroupId`, carried
                // through rather than dropped: the recipient's own group, which
                // `SetOwner` writes to every part.
                self.recipient_active_group(agent_id),
                propagated,
                bypass,
            ) {
                // The pin's false is the transfer right the gate above read
                // (3979); the false that remains is Ferroan's structural one,
                // which the gates cannot reach. Nothing committed, so nothing
                // is offered.
                return value(TRANSFER_NO_PERMS);
            }
            // 3999's `Changed.OWNER` per part, then the root's properties
            // and full update (4007-4008) — the frame's counterparts of the
            // event and the schedules, as Q478's row's are.
            for part in std::iter::once(&root_part).chain(children.iter()) {
                self.post_part_changed(part.local_id, CHANGED_OWNER);
            }
            self.offer_properties(agent_id, facts.root_local_id);
            self.offer_edit(&[Offer::Full(facts.root_local_id)]);
            return value(TRANSFER_OK);
        }
        // 10635-10649: the TAKE and COPY legs. The pin's `CopyToInventory`
        // (10642) runs here and answers before the body decides anything, so
        // the leg cannot be answered before its copy ran: a refused module
        // keeps the object, a failed copy keeps it, and only a copy that ran
        // reaches 10650's delete. Ferroan's copy runs on the region's worker,
        // so the job asks for the verdict and the group stays in the region
        // until it arrives; [`Scene::take_verdict`] runs 10643-10651 then.
        let take = flags & TRANSFER_FLAG_TAKE != 0;
        let action = if take {
            crate::take::DerezAction::Take
        } else {
            crate::take::DerezAction::TakeCopy
        };
        // One identifier per parked call, taken before the job rides. The pin
        // checks each call's own returned items at 10642 and deletes only for
        // that call's successful TAKE at 10650, so two calls on one root — a
        // COPY and a TAKE from two scripts of one host, both held on the
        // queue — are two entries the frame answers separately and not one
        // that replaces the other's reply.
        let call = self.next_transfer_call;
        self.next_transfer_call += 1;
        match self.enqueue_derez_copies(
            agent_id,
            action,
            // 10642's destination: `UUID.Zero`, which a Take never reads.
            Uuid::nil(),
            vec![facts.root_local_id],
            // The verdict is the answer: the call is parked on the lane.
            Some(call),
            // No named item: only the attachment copy carries one.
            None,
        ) {
            Ok(()) => TransferVerdict::Pending {
                call,
                root: facts.root_local_id,
                item,
                take,
            },
            // 10636-10640: the region has no way to deliver an object to an
            // inventory at all — no copy worker holds the take channel, which
            // closes when the inventory or asset service URI is missing.
            Err(DerezRefusal::NoModule) => {
                self.shout_transfer_refusal(
                    item,
                    "llTransferOwnership: this region cannot deliver an object to an inventory",
                );
                value(TRANSFER_NO_PERMS)
            }
            // 10645-10649: the job could not ride — the `region.take-jobs`
            // bound, or a root that vanished between the check and the
            // snapshot, which leaves the pin's module with an empty answer.
            // The object stays, as a failed copy leaves it.
            Err(DerezRefusal::Refused) => {
                self.shout_transfer_refusal(
                    item,
                    "llTransferOwnership: the object could not be put in the agent's inventory",
                );
                value(TRANSFER_NO_PERMS)
            }
        }
    }

    /// 10638's and 10647's `ShoutError` (658-683 at Pin10 `7dbaf74dd6`): the
    /// pin's own text on `DEBUG_CHANNEL` through `HostSimChat`, which the
    /// script's listens hear as a chat from the host. Ferroan posts it to the
    /// calling script's session, because the lane's outcome carries no shout
    /// slot and the frame thread holds the item the call ran on. A script
    /// thread the frame does not hold, or one that refuses the post, loses the
    /// line and keeps the answer: the chat is the observable half of the
    /// refusal and the code is not.
    fn shout_transfer_refusal(&self, item: Uuid, text: &str) {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            return;
        };
        if let Err(error) = thread.post_shout(item, script_error_shout(text)) {
            log::warn!(
                "ferroan-scene: the transfer refusal shout did not reach the script thread: {error}"
            );
        }
    }

    /// The region's copy worker's verdict on one parked transfer (Q451): the
    /// pin's 10643-10651, run when the copy has actually happened.
    ///
    /// A failed copy keeps the group in the region and answers 10647's shout
    /// and `-6`, exactly as 10645-10649 does — the owner does not lose the
    /// object because a copy could not run. A successful TAKE runs 10650's
    /// delete and then answers `0`; a successful COPY answers `0` and leaves
    /// the group under its own owner, as 10650's `if (take)` does.
    ///
    /// The TAKE's delete records the group's script ends (Q841), and the
    /// answer waits for the post: while the store still holds the caller's own
    /// end the continuation is ineligible, so a refused command queue holds
    /// the value for a later frame instead of letting the script run the
    /// statement after its own deletion. [`Scene::publish_deferred_transfers`]
    /// runs that retry on the frame loop.
    ///
    /// A verdict for a call no entry waits for is dropped: the viewer's own
    /// derez door asks for none, and a transfer that was refused or answered
    /// inside the call leaves nothing here. The key is the call's own
    /// identifier and not its root, so one call's verdict never runs another's
    /// leg: the pin checks each call's own returned items at 10642 and deletes
    /// only for that call's successful TAKE at 10650.
    pub(super) fn take_verdict(&mut self, call: u64, copied: bool) {
        let Some(pending) = self.pending_transfers.remove(&call) else {
            return;
        };
        let PendingTransfer {
            root,
            item,
            take,
            // The delete has not run: only a verdict that reaches this point
            // can run it, and the entry it re-inserts below says so.
            deleted: _,
            reply,
        } = pending;
        if !copied {
            // 10647: the object stays and the call is refused.
            self.shout_transfer_refusal(
                item,
                "llTransferOwnership: the object could not be put in the agent's inventory",
            );
            let _ = reply.send(TRANSFER_NO_PERMS);
            return;
        }
        if !take {
            // 10650's `if (take)`: a copy leaves the group in the region.
            let _ = reply.send(TRANSFER_OK);
            return;
        }
        // 10650: the delete, with the group's script ends (Q841).
        self.delete_without_trash(root);
        super::script_ends::drain_script_ends(self);
        // The answer waits behind that teardown, and waits again while either
        // post is refused: the ends' own refusal puts them back on the store's
        // list for a later frame, and a full command queue leaves the answer's
        // own post refused beside them. The entry says the delete has run
        // either way, which is what the frame loop's retry reads.
        let refused = self.objects.script_end_held(item)
            || matches!(
                self.answer_after_teardown(&reply, TRANSFER_OK),
                TeardownAnswer::Backlog
            );
        if refused {
            self.pending_transfers.insert(
                call,
                PendingTransfer {
                    root,
                    item,
                    take,
                    deleted: true,
                    reply,
                },
            );
        }
    }

    /// The frame loop's retry for a TAKE whose teardown the script thread's
    /// command queue refused ([`Scene::take_verdict`]). Only an entry whose
    /// delete has run is the retry's: the loop's own drain runs ahead of this
    /// on every iteration, so such an entry is still here only while the store
    /// holds the caller's end, and once the post is accepted the value goes
    /// out **behind it** — and once the thread has stopped it goes out with it,
    /// the session ending with the region and nothing able to run after it. An
    /// entry the verdict has not reached is a call still parked on the region's
    /// copy worker, and answering it here would publish the result before its
    /// copy ran.
    pub(super) fn publish_deferred_transfers(&mut self) {
        if self.pending_transfers.is_empty() {
            return;
        }
        let ready: Vec<u64> = self
            .pending_transfers
            .iter()
            .filter(|(_, pending)| pending.deleted && !self.objects.script_end_held(pending.item))
            .map(|(call, _)| *call)
            .collect();
        for call in ready {
            let Some(pending) = self.pending_transfers.remove(&call) else {
                continue;
            };
            // The verdict's own door, so a retry answers behind the ends that
            // frame posted rather than beside them, and a refused post leaves
            // the entry for the next iteration's retry instead of going out.
            if matches!(
                self.answer_after_teardown(&pending.reply, TRANSFER_OK),
                TeardownAnswer::Backlog
            ) {
                self.pending_transfers.insert(call, pending);
            }
        }
    }

    /// Publish a parked call's answer **behind** the teardown its delete
    /// queued (Q451's review FIX D).
    ///
    /// The pin kills the session inside the delete (`Scene.cs` 2938-2939 at
    /// Pin10 `7dbaf74dd6`), so the statement after the call never runs, and the
    /// recording of that block carries no say at all after it. Ferroan's delete
    /// records the caller's script ends and
    /// [`super::script_ends::drain_script_ends`] posts them, but a post only
    /// queues: the thread retires the session when it **handles** the command,
    /// and an answer published from this thread reaches the lane's queue while
    /// the teardown still waits its turn. The thread's own pass order then
    /// applies the answer first — its lane step runs ahead of its command
    /// drain — so the return is guarded against a session the thread has not
    /// retired yet, and a deleted script resumes into the statement after its
    /// own call.
    ///
    /// The answer therefore rides the thread's one command channel behind the
    /// ends rather than going out from here
    /// ([`ferroan_scripting::ScriptThread::lane_answer`]), and the order is the
    /// channel's and not a timing: by the time that command runs the session is
    /// gone, so the lane's return is a late one and its guard drops it. The
    /// post takes one
    /// [`script.command-queue`](../../../../docs/limits/script.command-queue.md)
    /// slot beside the end's own, which the queue's bound already reports, and
    /// no bound of its own: the register the parked call sits in is bounded by
    /// [`region.take-jobs`](../../../../docs/limits/region.take-jobs.md) and
    /// [`script.region-held`](../../../../docs/limits/script.region-held.md),
    /// the argument for both standing on [`Scene::pending_transfers`]'s own doc.
    fn answer_after_teardown(&self, reply: &Sender<i32>, value: i32) -> TeardownAnswer {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            // No thread: no session was ever held on it, so nothing is left
            // able to run after the answer and it goes out as it always did.
            let _ = reply.send(value);
            return TeardownAnswer::Sent;
        };
        match thread.lane_answer(reply.clone(), value) {
            Ok(()) => TeardownAnswer::Queued,
            Err(StatsError::Backlog) => TeardownAnswer::Backlog,
            Err(StatsError::Closed) => {
                // The thread has stopped: the region is closing, the sessions
                // go with it and nothing can run after the answer either.
                let _ = reply.send(value);
                TeardownAnswer::Sent
            }
        }
    }
}

/// What publishing a parked call's answer behind its teardown did
/// (Q451's review FIX D).
pub(super) enum TeardownAnswer {
    /// The thread's command channel took it. The answer runs behind every
    /// command queued ahead of it — the object's script ends above all — so the
    /// session is retired before the lane can apply it, and the lane's own
    /// return for it is the late answer the guard drops.
    Queued,
    /// The queue was full. The caller keeps the entry for a later frame, as it
    /// does an end the same queue refused.
    Backlog,
    /// No thread, or it has stopped: the answer went straight out, the region
    /// closing and the sessions going with it.
    Sent,
}

// ── The expiry clock a region restart opens with (Q451) ────────────────────

/// The `temp_expiry` entries a region's restore leaves behind (Q451's FIX C):
/// one for every live root that already carries `PrimFlags.TemporaryOnRez` when
/// the scene is admitted, each holding an instant that has already run.
///
/// The pin's [`Scene::clean_temp_objects`] counterpart (`Scene.cs`
/// 6010-6030 at Pin10 `7dbaf74dd6`) walks `GetEntities()` and deletes a
/// temporary, unoccupied group whose `RootPart.Expires <= now` (6024), and
/// `SceneObjectPart.m_expires` is a plain `DateTime` field defaulting to
/// `DateTime.MinValue` (562). Only two doors stamp it: `ResetExpire` (2153-2156)
/// from `AddFlag` when the bit goes 0→1 (2158-2169), and `FromXml` (2590) on the
/// OAR path. The database restore reaches neither — `Scene.cs` 2466-2487 hands
/// every row to `AddRestoredSceneObject` and `SQLiteSimulationData` persists the
/// flags but no expiry — so a temporary object a restart restored is expired
/// before its first frame and leaves at the first sweep with nothing sitting on
/// it.
///
/// Ferroan keeps the instant on the frame rather than on the part, so the
/// equivalent of `DateTime.MinValue` is a deadline already past, and this is
/// where it is stood: at region open, over [`StoredScene::live_roots`] — the
/// enumeration the pin's walk over `Entities` answers — filtered by
/// [`StoredScene::root_is_temporary`]. Seeding here and not inside the sweep is
/// what keeps a root that takes the bit **after** open out of the sweep's reach:
/// the pin stamps that root 60 seconds from `AddFlag`'s transition (2166), and a
/// sweep reading "no entry means expired" would delete it at once instead. The
/// MAKE_TEMP leg's rule is untouched, so a repeated call still leaves a running
/// deadline alone.
pub(super) fn restored_temp_expiry(objects: &StoredScene) -> HashMap<u32, Instant> {
    let opened = Instant::now();
    objects
        .live_roots()
        .into_iter()
        .filter(|root| objects.root_is_temporary(*root) == Some(true))
        .map(|root| (root, opened))
        .collect()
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
