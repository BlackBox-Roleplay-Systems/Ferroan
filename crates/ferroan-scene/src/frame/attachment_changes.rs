// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The explicit attachment changes a presence makes while its stored rows are
//! unknown (Q887, P2.13g1): new Ferroan code, and the shape
//! [`crate::set_appearance::AppearanceSave`] carries beside the look.
//!
//! The pin has nothing to port here. At Pin10 `7dbaf74dd6` a wear writes the
//! appearance the presence holds (`AttachmentsModule.cs` 1414,
//! `sp.Appearance.SetAttachment`) and the save persists that same object
//! (`AvatarFactoryModule.cs` 923, `m_scene.AvatarService.SetAppearance(id,
//! sp.Appearance)`), so a change made after a failed login read is in the
//! object the write sends and nothing has to remember it. Ferroan's worker
//! re-reads the stored row instead of holding one per agent, and Q571g made a
//! presence whose login `getavatar` failed send `None` so the worker keeps the
//! rows it read; the same flag then carried no attachment update at all, and a
//! wear made after the failed read was lost when the worker wrote the rows it
//! read back.
//!
//! This module is the missing half of that divergence: one record per wear and
//! per take-off the wearer made, in the order they were made, which the worker
//! merges into the rows it read before it writes them
//! (`crates/ferroan-region/src/appearance_save.rs`). The rules the merge runs
//! are `AvatarAppearance`'s own and are cited there, at the write, because that
//! is where they are applied; this module holds the record, its bound and the
//! refusal the bound reports.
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

/// The changes one presence may carry before the delta is given up on.
///
/// The count is decided from outside: every wear and every take-off a viewer
/// asks for appends one, and nothing in a session bounds them. The pin's own
/// appearance holds at most `Constants.MaxAgentAttachments` (38,
/// `Source/OpenSim.Framework/Constants.cs` 33) at once, and this list holds
/// wear and take-off cycles rather than only what is worn now, so 128 is the
/// headroom three full cycles over that set need.
///
/// This bound reports as `region.attachment-changes`
/// (docs/limits/region.attachment-changes.md). A change past it is refused and
/// the delta is given up on for the rest of the presence's life, so the next
/// save carries no change and the worker preserves the stored rows it read
/// instead of writing a delta this frame no longer holds in full — the Q571g
/// answer, which never deletes a row the frame did not read.
pub(crate) const ATTACHMENT_CHANGES: usize = 128;

/// The changes one presence has made **while its rows were unknown** (Q887):
/// from the arrival whose `getavatar` failed until the arrival that reads them,
/// which ends the stretch with [`Self::clear`]. Nothing drains it after a save
/// succeeds — the worker is another task and the job carries no reply — so one
/// unread stretch can reach [`ATTACHMENT_CHANGES`] and fall back to preservation,
/// which [`docs/found/Q887.md`](../../../../docs/found/Q887.md) records as open.
/// A merge is idempotent, so the repeats a stretched list holds write the same
/// rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AttachmentChanges {
    changes: Vec<AttachmentChange>,
    lost: bool,
}

impl AttachmentChanges {
    /// Record one change and answer whether it rode.
    ///
    /// `false` is the bound: the list is at [`ATTACHMENT_CHANGES`], the change
    /// did not ride, and the whole delta is given up on — the list empties and
    /// `lost` holds for the rest of the presence's life, so a later wear cannot
    /// re-arm a delta that is missing the changes before it. The report names
    /// the agent whose delta was lost.
    pub(crate) fn record(&mut self, agent: Uuid, change: AttachmentChange) -> bool {
        if self.lost {
            return false;
        }
        if self.changes.len() >= ATTACHMENT_CHANGES {
            self.changes.clear();
            self.lost = true;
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
            return false;
        }
        self.changes.push(change);
        true
    }

    /// A copy for the save job. The job outlives the frame's borrow of the
    /// presence, and the list is bounded, so the copy is bounded with it.
    ///
    /// An empty answer is the whole of the worker's branch: it merges nothing and
    /// the stored rows stand, whether the delta is empty because nothing changed
    /// or because [`Self::record`] gave it up on. `lost` is therefore not read
    /// outside this module — a save cannot tell the two apart and needs not to.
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
    /// [`Self::record`]'s refusal is not undone here. `lost` is a fact about the
    /// presence and not about one stretch, so a presence that reached the bound
    /// keeps answering `false` and keeps the Q571g answer, which never writes a
    /// delta missing the changes before it.
    pub(crate) fn clear(&mut self) {
        self.changes.clear();
    }
}

impl Scene {
    /// Record one explicit attachment change on a presence (Q887).
    ///
    /// A presence whose stored rows were read records nothing: its model already
    /// carries the change and its save writes the model. The delta exists for
    /// the presence the login `getavatar` failed, whose model holds only what
    /// the wearer has done since and whose save therefore has to carry what it
    /// knows.
    ///
    /// The call sits beside the `changed` answer the pin's own save queue sits
    /// beside (`AttachmentsModule.cs` 1415–1421 for the wear, 858–861 for the
    /// ground detach and 970–972 for the inventory form), so a change that
    /// lifted nothing records nothing and the two lists cannot disagree about
    /// what the wearer did. The inventory form's temp-attachment arm at
    /// 936–943 holds no call and cannot hold one: its item id is nil, which
    /// matches no record, so the lift answers none there and the arm records
    /// nothing for the reason it lifts nothing.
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
    /// 129th is refused, and once refused the delta stays given up on so a
    /// later wear cannot re-arm one that is missing what came before it.
    #[test]
    fn the_bound_refuses_and_the_delta_stays_lost() {
        let mut changes = AttachmentChanges::default();
        let agent = Uuid::nil();
        for index in 0..ATTACHMENT_CHANGES {
            assert!(
                changes.record(agent, AttachmentChange::worn(index as i32 + 1, Uuid::nil())),
                "change {index} rode"
            );
        }
        assert_eq!(changes.snapshot().len(), ATTACHMENT_CHANGES);

        assert!(
            !changes.record(agent, AttachmentChange::taken_off(3, Uuid::nil())),
            "the change past the bound is refused"
        );
        assert!(
            changes.snapshot().is_empty(),
            "a delta missing its changes carries none of them"
        );
        assert!(
            !changes.record(agent, AttachmentChange::worn(4, Uuid::nil())),
            "and a later wear does not re-arm it"
        );
        assert!(
            changes.snapshot().is_empty(),
            "so the refused wear left nothing behind either"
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

    /// The drain the arrival that reads the rows makes, and the half of the
    /// refusal it does not undo: the stretch's changes leave with the stretch and
    /// a fresh one records again, but `lost` is a fact about the presence and not
    /// about one stretch, so a presence that reached the bound keeps answering
    /// `false` and keeps the Q571g answer.
    #[test]
    fn a_clear_ends_the_stretch_and_keeps_the_refusal() {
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
            !changes.record(agent, AttachmentChange::worn(10, Uuid::nil())),
            "and it does not re-arm a delta the bound refused"
        );
    }
}
