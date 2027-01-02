// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The explicit attachment changes a presence makes while its stored rows are
//! unknown (Q887, P2.13g1): new Ferroan code, and the shape
//! [`crate::set_appearance::AppearanceSave`] carries beside the look.
//!
//! The pin has nothing to port here, and no such wear to remember. At Pin10
//! `7dbaf74dd6` a wear writes the appearance the presence holds
//! (`AttachmentsModule.cs` 1414, `sp.Appearance.SetAttachment`) and the save
//! persists that same object (`AvatarFactoryModule.cs` 923,
//! `m_scene.AvatarService.SetAppearance(id, sp.Appearance)`), so a change is
//! already in the object the write sends and nothing has to remember it. A wear
//! *after a failed read* is not a case the pin reaches at all: the login reads
//! the row (`LLLoginService.cs` 632–635) and a failed call throws, whose `catch`
//! at 691–696 logs the agent out and answers `InternalError`, so no presence
//! exists and nothing is worn after one. The subsequent wear is possible on
//! Ferroan alone, which marks the presence unread and lets it in.
//!
//! This module is the missing half of that divergence. Ferroan's worker re-reads
//! the stored row instead of holding one per agent, and Q571g made a presence
//! whose login `getavatar` failed send `None` so the worker keeps the rows it
//! read; the same flag then carried no attachment update at all, and a wear made
//! after the failed read was lost when the worker wrote the rows it read back.
//! What this module holds is one record per wear and per take-off the wearer
//! made, in the order they were made, which the worker merges into the rows it
//! read before it writes them
//! (`crates/ferroan-region/src/appearance_save.rs`), which an arrival that reads
//! them replays onto the model before that model is treated as authoritative
//! ([`AttachmentChanges::reconcile`]), the bound on how many one stretch may
//! hold, and the refusal the bound reports in front of every write it guards.
//! The rules the merge runs are `AvatarAppearance`'s own and are cited there, at
//! the write, because that is where they are applied.
//!
//! A presence whose rows **were** read records nothing. Its own model already
//! carries every change and the save writes the model (Q571g), so a delta would
//! be dead weight on the job and a bound hit would put a read presence back to
//! the preserving branch it does not belong to.

use super::*;

/// One explicit change to what a presence wears, as the wearer made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachmentChange {
    /// The attachment point as the write was given: the stripped point on a
    /// replace and `0x80 | point` on an append, which is the form
    /// `AvatarAppearance.SetAttachment` (634–688) takes and the form the merge
    /// strips. On a take-off it is the point the lifted record sat at, and the
    /// merge does not read it there: `AvatarAppearance.DetachAttachment`
    /// (724–745) finds the record by item and not by point, one record shape
    /// carries both directions, and the lift answers nothing, so no readout
    /// reports the point back either. It rides so the record says what the
    /// wearer did.
    pub point: i32,
    /// The inventory item id the change names.
    pub item: Uuid,
    /// `true` when the item went on and `false` when it came off.
    pub worn: bool,
}

impl AttachmentChange {
    /// A wear, at the point and in the form `set_attachment` was called with.
    pub const fn worn(point: i32, item: Uuid) -> Self {
        Self {
            point,
            item,
            worn: true,
        }
    }

    /// A take-off of an item that sat at `point`.
    pub const fn taken_off(point: i32, item: Uuid) -> Self {
        Self {
            point,
            item,
            worn: false,
        }
    }
}

/// The changes one presence may carry before its outfit stops changing.
///
/// The count is decided from outside: every wear and every take-off a viewer
/// asks for appends one, and nothing in a session bounds them. The pin's own
/// appearance holds at most `Constants.MaxAgentAttachments` (38,
/// `Source/OpenSim.Framework/Constants.cs` 33) at once, and this list holds
/// wear and take-off cycles rather than only what is worn now, so 128 is the
/// headroom three full cycles over that set need.
///
/// This bound reports as `region.attachment-changes`
/// (docs/limits/region.attachment-changes.md). A change past it is refused
/// **before** the wearer's outfit changes: the list keeps every change it does
/// hold, the three doors that write an unread presence's model ask
/// [`AttachmentChanges::admits`] first and answer without touching anything, and
/// the report names the agent whose outfit stopped changing. The changes that did
/// ride still go out on the next save, so what the service stores stays what the
/// wearer asked for rather than the rows the worker read back; a presence that
/// reaches the bound stops accepting attachment changes until an arrival reads
/// its rows and [`AttachmentChanges::clear`] ends the stretch.
pub(crate) const ATTACHMENT_CHANGES: usize = 128;

/// The changes one presence has made **while its rows were unknown** (Q887):
/// from the arrival whose `getavatar` failed until the arrival that reads them,
/// which ends the stretch with [`Self::clear`]. Nothing drains it after a save
/// succeeds — the worker is another task and the job carries no reply — so one
/// unread stretch can reach [`ATTACHMENT_CHANGES`], at which point
/// [`Self::admits`] answers false and the doors refuse before they write the
/// model. A merge is idempotent, so the repeats a stretched list holds write the
/// same rows, and [`Self::reconcile`] replays the same list onto the model a
/// successful read loads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AttachmentChanges {
    changes: Vec<AttachmentChange>,
}

impl AttachmentChanges {
    /// Whether one more change still fits inside [`ATTACHMENT_CHANGES`].
    ///
    /// The three doors that write an unread presence's model ask this *before*
    /// they write it, because a refusal that landed after the write would leave
    /// the outfit the wearer sees and the rows the service holds disagreeing, and
    /// every later save would then write the old rows back
    /// (`crates/ferroan-region/src/appearance_save.rs`'s preserve branch).
    pub(crate) fn admits(&self) -> bool {
        self.changes.len() < ATTACHMENT_CHANGES
    }

    /// Record one change and answer whether it rode.
    ///
    /// `false` is the bound, and it is the backstop and not the gate: a door that
    /// asked [`Self::admits`] first cannot reach it. The list keeps every change
    /// it holds either way — a delta missing the changes before it is not one the
    /// worker can merge, and emptying it would throw away the 128 the wearer did
    /// make — and the report names the agent whose outfit stopped changing.
    pub(crate) fn record(&mut self, agent: Uuid, change: AttachmentChange) -> bool {
        if !self.admits() {
            report_refusal(agent);
            return false;
        }
        self.changes.push(change);
        true
    }

    /// Replay the stretch onto the model a successful read has just loaded,
    /// before that model is treated as authoritative (Q887's review FIX 1).
    ///
    /// The read brings back the rows the service still holds, and a save that has
    /// not fired yet has not written them: a wearer who replaced the stored item
    /// at a point would otherwise have the stored item put back over their own,
    /// and the record of the replace dropped with it at [`Self::clear`]. Each
    /// change goes back in through the same two writes the wearer's own doors
    /// made — `set_attachment` at the point the wear was given, append bit and
    /// all, and `detach_attachment` for a take-off, which finds the record by
    /// item and not by point — so the replay lands the model the wearer's session
    /// left and nothing else. It is idempotent, which is what makes the repeats a
    /// stretched list holds safe: a wear whose save already wrote it finds the
    /// record already there and answers false, and a take-off whose item is gone
    /// answers `None`.
    pub(super) fn reconcile(&self, model: &mut super::scene_detach::AppearanceAttachments) {
        for change in &self.changes {
            if change.worn {
                let _ = model.set_attachment(change.point, change.item, Uuid::nil());
            } else {
                let _ = model.detach_attachment(change.item);
            }
        }
    }

    /// A copy for the save job. The job outlives the frame's borrow of the
    /// presence, and the list is bounded, so the copy is bounded with it.
    ///
    /// An empty answer is the whole of the worker's branch: it merges nothing and
    /// the stored rows stand, whether the delta is empty because nothing changed
    /// or because [`Self::record`] refused the next one. A save cannot tell the
    /// two apart and needs not to, because the refusal left the model alone and
    /// the list still holds what the wearer did.
    pub(crate) fn snapshot(&self) -> Vec<AttachmentChange> {
        self.changes.clone()
    }

    /// End the stretch the record exists for, on the arrival that reads the rows
    /// (Q887).
    ///
    /// From there the presence's own model carries every change and its save
    /// writes the model, so [`Self::record`] records nothing more and what the
    /// list holds is a history of a stretch that is over. Leaving it would replay
    /// that history onto the rows a *later* failed read brings back: a wear the
    /// resident took off during a stretch this record never saw — take-offs made
    /// while the rows were read record nothing — would come back at the next
    /// save.
    ///
    /// The arrival calls [`Self::reconcile`] first, so the stretch is replayed
    /// onto the model it reads and not simply dropped: the wear whose save had
    /// not fired yet survives the read that brought the stored row back over it.
    pub(crate) fn clear(&mut self) {
        self.changes.clear();
    }
}

/// One report for every refusal the bound makes, named after the agent whose
/// outfit stopped changing. The log line is throttled per limit id and the
/// counter is not, so a presence that keeps asking rides one id and does not
/// write one line per wear.
fn report_refusal(agent: Uuid) {
    let who = agent.to_string();
    hit(&Hit {
        id: ferroan_diag::REGION_ATTACHMENT_CHANGES,
        kind: Kind::Hard,
        configured: ATTACHMENT_CHANGES as u64,
        observed: (ATTACHMENT_CHANGES + 1) as u64,
        action: Action::Refuse,
        route: "attachment-changes",
        agent_id: Some(&who),
    });
}

impl Scene {
    /// The gate in front of the three doors that change an unread presence's
    /// outfit (Q887's review FIX 2, repositioned by FIX 1): the wear's
    /// wear-replaced lift in `Scene::attach_object_internal` — in front of the
    /// groups the wear replaces leaving, not behind them — the ground detach's
    /// lift and the inventory form's lift, the last two in front of their
    /// script-permission and camera clears.
    ///
    /// It answers before any of them touches the outfit, so a refusal leaves the
    /// wearer's attachment list, the group marks, the model and the rows the
    /// service holds all saying the same thing, the group a wear was refused for
    /// keeps the ground it arrived on, and an item a take-off was refused for
    /// keeps its control and camera permissions. A presence whose rows were read
    /// admits every change: it records none, so its list stays empty and the gate
    /// is never its refusal.
    pub(super) fn admits_attachment_change(&self, agent: Uuid) -> bool {
        if self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.attachments_unread && !avatar.attachment_changes.admits())
        {
            report_refusal(agent);
            return false;
        }
        true
    }

    /// Record one explicit attachment change on a presence (Q887).
    ///
    /// A presence whose stored rows were read records nothing: its model already
    /// carries the change and its save writes the model. The delta exists for the
    /// presence no read answered — a login `getavatar` that failed (Q571g), or a
    /// grid that configures no avatar service (Q899 FIX 1) — whose model holds
    /// the admitted records beside what the wearer has done since, and whose save
    /// carries `None` rows and so has to carry what it knows.
    ///
    /// The call sits beside the `changed` answer the pin's own save queue sits
    /// beside (`AttachmentsModule.cs` 1415–1421 for the wear, 858–861 for the
    /// ground detach and 970–972 for the inventory form), so a change that
    /// lifted nothing records nothing and the two lists cannot disagree about
    /// what the wearer did. Every one of those three doors asks
    /// [`Self::admits_attachment_change`] before it changes the model, so the
    /// `false` this answers is the backstop and not the gate. The inventory
    /// form's temp-attachment arm at 936–943 holds no call and cannot hold one:
    /// its item id is nil, which matches no record, so the lift answers none
    /// there and the arm records nothing for the reason it lifts nothing.
    pub(super) fn note_attachment_change(&mut self, agent: Uuid, change: AttachmentChange) {
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        if !avatar.attachments_unread {
            return;
        }
        avatar.attachment_changes.record(agent, change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bound is the whole of this module's own logic: a change rides, the
    /// 129th is refused, and the 128 that rode are still there afterwards — a
    /// delta missing the changes before it is not one the worker can merge, and
    /// emptying the list would throw away what the wearer did make.
    #[test]
    fn the_bound_keeps_every_change_and_refuses_one_more() {
        let mut changes = AttachmentChanges::default();
        let agent = Uuid::nil();
        for index in 0..ATTACHMENT_CHANGES {
            assert!(
                changes.record(agent, AttachmentChange::worn(index as i32 + 1, Uuid::nil())),
                "change {index} rode"
            );
        }
        assert!(!changes.admits(), "the list is at the bound");
        assert_eq!(changes.snapshot().len(), ATTACHMENT_CHANGES);

        assert!(
            !changes.record(agent, AttachmentChange::taken_off(3, Uuid::nil())),
            "the change past the bound is refused"
        );
        assert_eq!(
            changes.snapshot().len(),
            ATTACHMENT_CHANGES,
            "and the 128 that rode are still on the job"
        );
        assert!(
            !changes.record(agent, AttachmentChange::worn(4, Uuid::nil())),
            "so a later wear is refused too and re-arms nothing"
        );
    }

    /// A wear and a take-off keep their order and their point, which is what
    /// lets the worker replay a wear-then-take-off as "gone" and a
    /// take-off-then-wear as "worn".
    #[test]
    fn a_change_keeps_its_order_its_point_and_its_direction() {
        let mut changes = AttachmentChanges::default();
        let item = Uuid::from_u128(7);
        assert!(changes.record(Uuid::nil(), AttachmentChange::worn(0x80 | 5, item)));
        assert!(changes.record(Uuid::nil(), AttachmentChange::taken_off(6, item)));

        assert_eq!(
            changes.snapshot(),
            vec![
                AttachmentChange {
                    point: 0x80 | 5,
                    item,
                    worn: true
                },
                AttachmentChange {
                    point: 6,
                    item,
                    worn: false
                },
            ]
        );
    }

    /// The drain the arrival that reads the rows makes: the stretch's changes
    /// leave with the stretch and a fresh one records again, because what a
    /// finished stretch holds is a history and not a claim.
    #[test]
    fn a_clear_ends_the_stretch_and_a_fresh_one_records_again() {
        let mut changes = AttachmentChanges::default();
        let agent = Uuid::nil();
        assert!(changes.record(agent, AttachmentChange::worn(0x80 | 5, Uuid::from_u128(7))));
        changes.clear();
        assert!(
            changes.snapshot().is_empty(),
            "the stretch's changes leave with the stretch"
        );
        assert!(
            changes.record(agent, AttachmentChange::worn(6, Uuid::from_u128(8))),
            "and a fresh stretch records again"
        );

        for index in 1..ATTACHMENT_CHANGES {
            assert!(
                changes.record(
                    agent,
                    AttachmentChange::taken_off(index as i32, Uuid::nil())
                ),
                "change {index} rode"
            );
        }
        assert!(
            !changes.record(agent, AttachmentChange::worn(9, Uuid::nil())),
            "the fresh stretch reaches the bound and is refused"
        );
        changes.clear();
        assert!(
            changes.snapshot().is_empty(),
            "the drain empties the refused list too"
        );
        assert!(
            changes.record(agent, AttachmentChange::worn(10, Uuid::nil())),
            "and a stretch after it records again, because the bound is a count \
             and not a flag"
        );
    }

    /// The replay a successful read makes, and the idempotence that makes a
    /// stretched list safe to keep: the model the read loaded carries the stored
    /// item, the wearer's wear replaces it, and a second replay changes nothing.
    #[test]
    fn a_replay_lands_the_wearer_s_session_and_a_second_one_changes_nothing() {
        use crate::frame::scene_detach::AppearanceAttachments;

        let stored = Uuid::from_u128(0x571e_0000_0000_4000_8000_0000_0000_00a1);
        let worn = Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_00a1);
        let mut model = AppearanceAttachments::default();
        // The reader's own pair for one stored item: the point's clear, then the
        // item (`crates/ferroan-region/src/avatar.rs` 389–400).
        model.load(&[
            crate::attachments::StoredAttachment {
                point: 5,
                item: None,
            },
            crate::attachments::StoredAttachment {
                point: 5,
                item: Some(stored),
            },
        ]);

        let changes = AttachmentChanges {
            changes: vec![AttachmentChange::worn(5, worn)],
        };
        changes.reconcile(&mut model);
        assert_eq!(
            model
                .get_attachments()
                .iter()
                .map(|record| (record.point, record.item))
                .collect::<Vec<_>>(),
            vec![(5, worn)],
            "the wearer's item is what the model holds after the replay"
        );

        changes.reconcile(&mut model);
        assert_eq!(
            model.get_attachments().len(),
            1,
            "a second replay adds nothing, which is what makes the repeats a \
             stretched list holds safe"
        );
    }
}
