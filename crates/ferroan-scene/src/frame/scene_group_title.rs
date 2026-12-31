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
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (SendScenePresenceUpdate 1507-1527, reached from ActivateGroup
//       788-799 through SendAgentGroupDataUpdate 1529-1532 and its private
//       overload 1537-1556 and SendDataUpdate's tellOthers branch
//       1644-1645; the 386 path's false call at 316 does not reach it)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (Grouptitle 704-709, SendAvatarDataToAllAgents 4455-4472)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The activated group title's frame half (Q758, P5.24a). The region's
//! groups module posts one agent's active-group title through
//! `TerrainFrame::group_title` behind the pin's `ActivateGroup`
//! (`GroupsModule.cs` 788–799, the `SendAgentGroupDataUpdate(remoteClient,
//! true)` at 798); the frame stores the title on the presence's look and,
//! when it changed and the presence is root, sends the full avatar update to
//! the open viewers — `SendScenePresenceUpdate` (1507–1527).
//!
//! The pin's method walks `m_sceneList` (1513) and updates the presence in
//! every scene the module serves that holds the agent. A Ferroan frame is one
//! scene, so the loop collapses to the single `GetScenePresence` (1515) here:
//! a gone presence — the pin's null check (1516) — does nothing.
//! `Grouptitle` (`ScenePresence.cs` 704–709) is Ferroan's `AvatarLook::title`,
//! the field `full_of` reads into the block the broadcast sends; the store is
//! the copy-on-write `Arc` replacement the look's sharing asks for, as
//! `create_npc`'s title store and `set_appearance`'s rebuild do. A viewer
//! presence seated before any attach carries no look — the shape
//! `presence_name` calls a view child seated before an attach — so there is
//! no title to compare, no look to store on and no block the broadcast would
//! send, and the post does nothing.
//!
//! `presence.Grouptitle != Title` (1518) guards the store (1520) and the
//! broadcast (1522–1523) together: a title the presence already carries does
//! nothing at all. The broadcast is `SendAvatarDataToAllAgents` (1523) behind
//! the pin's `! presence.IsChildAgent` (1522);
//! `Scene::send_avatar_data_to_all_agents` already carries the guard the
//! pin's method carries itself (`ScenePresence.cs` 4459–4460), the
//! parcel-hide gate and the `AddAgentUpdates` count, so the call adds no
//! second broadcast. The frame does no I/O (D39): the store and the packet
//! sends are all of it.
//!
//! Two shapes the caller carries, not this method. The pin's
//! `SendAgentGroupDataUpdate` returns early for an NPC (1543–1544), so the
//! activate path never posts an NPC's title here; `SendScenePresenceUpdate`
//! itself has no NPC check (1507–1527) and none is added — an NPC presence
//! that reaches this entry point takes its title on its seat's look, the
//! other writer being `create_npc`'s. And the 386 path's
//! `OnAgentDataUpdateRequest` calls the chain with `tellOthers: false` (316),
//! so it never reaches this entry point; the pin's unconditional re-store at
//! 1647–1649 is the caller's, in `SendDataUpdate`, not this method's. The
//! pin's debug log (1509) rides the module's `m_debugEnabled` switch and is
//! not ported: the frame's behavior here is the store and the broadcast.

use super::*;

impl Scene {
    /// `SendScenePresenceUpdate` (`GroupsModule.cs` 1507–1527): the frame
    /// half of the group-title post. The pin's `m_sceneList` loop (1513)
    /// collapses to one lookup per frame — a Ferroan frame is one scene — and
    /// its `GetScenePresence` null check (1515–1516) is the `presences`
    /// lookup below: a gone presence does nothing, and so does a viewer
    /// presence seated before any attach, which carries no look to store on
    /// and no block the broadcast would send.
    ///
    /// `presence.Grouptitle != Title` (1518) guards both halves: a title the
    /// look already carries does nothing at all. The store (1520) replaces
    /// the look's `Arc` with a copy carrying the new title, the
    /// copy-on-write the sharing asks for. The broadcast (1522–1523) is
    /// `SendAvatarDataToAllAgents` for a root presence only; the helper
    /// carries the pin's own child guard (`ScenePresence.cs` 4459–4460), the
    /// parcel-hide gate and the `AddAgentUpdates` count, so no second
    /// broadcast is written.
    pub(super) fn group_title(&mut self, agent: Uuid, title: String) {
        // `GetScenePresence`'s null check (1515–1516).
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        let child = avatar.body.is_child();
        // The look the presence carries: an NPC's seat, an attached viewer's
        // link, the pair `full_of` reads. A viewer presence with neither has
        // no title to compare and no block to send.
        let carries = match &avatar.npc {
            Some(seat) => Arc::clone(&seat.look),
            None => match self.viewers.get(&agent) {
                Some(viewer) => Arc::clone(&viewer.link.look),
                None => return,
            },
        };
        // `presence.Grouptitle != Title` (1518): a test guards the store
        // and the broadcast.
        if carries.title == title {
            return;
        }
        // The store (1520), copy-on-write: the look is shared, so a new
        // `Arc` replaces it with the title set.
        let mut look = (*carries).clone();
        look.title = title;
        let look = Arc::new(look);
        if let Some(seat) = avatar.npc.as_mut() {
            seat.look = look;
        } else if let Some(viewer) = self.viewers.get_mut(&agent) {
            viewer.link.look = look;
        }
        // 1522–1523: a root presence tells the open viewers; a child is a
        // listening post and broadcasts nothing.
        if !child {
            self.send_avatar_data_to_all_agents(agent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose_at(position: [f32; 3]) -> Presence {
        Presence {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        }
    }

    /// One attached viewer whose circuit is open and whose look carries no
    /// title, as `look_of` builds it in the frame's own tests.
    fn attach_viewer(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: agent.as_u128().to_string(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1, 2, 3],
                texture: vec![4, 5],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: crate::GodController::default(),
        };
        frame.attach(agent, link).unwrap().blocking_wait().unwrap();
        feed
    }

    /// A frame with the two viewers the tests post between: both attached
    /// and arrived, their feeds drained of the arrivals' announces. The run
    /// loop answers a request only after it has drained every post made
    /// before the call, so the `frames` answer behind [`drained`] is the
    /// barrier the no-answer `group_title` post waits on.
    fn scene_with(subject: Uuid, other: Uuid) -> (TerrainFrame, Arc<ViewerFeed>, Arc<ViewerFeed>) {
        let frame = TerrainFrame::start_without_map().unwrap();
        let subject_feed = attach_viewer(&frame, subject);
        let other_feed = attach_viewer(&frame, other);
        frame
            .arrive(subject, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
            .unwrap()
            .blocking_wait()
            .unwrap();
        frame
            .arrive(other, pose_at([130.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
            .unwrap()
            .blocking_wait()
            .unwrap();
        // The arrivals' announces are not the tests' subject.
        let _ = subject_feed.take_avatar_packets(usize::MAX);
        let _ = other_feed.take_avatar_packets(usize::MAX);
        (frame, subject_feed, other_feed)
    }

    fn drained(frame: &TerrainFrame) {
        frame.frames().unwrap().blocking_wait().unwrap();
    }

    /// The one full update the broadcast sends: its subject and the title
    /// the stored look carries.
    fn single_full(packets: Vec<AvatarPacket>, expect: Uuid, title: &str) {
        assert_eq!(packets.len(), 1, "the one full update");
        let AvatarPacket::Full(full) = &packets[0] else {
            panic!("expected the full update, got {:?}", packets[0]);
        };
        assert_eq!(full.agent, expect);
        assert_eq!(full.look.title, title);
    }

    /// Q758: a title change on a seated root stores the title on the look
    /// the full update reads and tells every open viewer, the subject's own
    /// included (`SendScenePresenceUpdate` 1518–1523; the pin's "This avatar
    /// will receive its own update", `ScenePresence.cs` 4455).
    #[test]
    fn group_title_stores_the_title_and_tells_the_other_viewer() {
        let subject = Uuid::from_u128(7581);
        let other = Uuid::from_u128(7582);
        let (frame, subject_feed, other_feed) = scene_with(subject, other);

        frame.group_title(subject, "Member".to_owned()).unwrap();
        drained(&frame);

        single_full(
            other_feed.take_avatar_packets(usize::MAX),
            subject,
            "Member",
        );
        single_full(
            subject_feed.take_avatar_packets(usize::MAX),
            subject,
            "Member",
        );
    }

    /// Q758: `presence.Grouptitle != Title` (1518) guards the store and the
    /// broadcast together — a title the presence already carries does
    /// nothing at all, and a change still tells the viewers.
    #[test]
    fn group_title_a_presence_already_carries_does_nothing() {
        let subject = Uuid::from_u128(7583);
        let other = Uuid::from_u128(7584);
        let (frame, _subject_feed, other_feed) = scene_with(subject, other);

        // The look starts with no title: the empty one is already carried.
        frame.group_title(subject, String::new()).unwrap();
        drained(&frame);
        assert!(
            other_feed.take_avatar_packets(usize::MAX).is_empty(),
            "an equal title broadcasts nothing"
        );

        frame.group_title(subject, "Member".to_owned()).unwrap();
        drained(&frame);
        single_full(
            other_feed.take_avatar_packets(usize::MAX),
            subject,
            "Member",
        );

        // The same title again: the carried one broadcasts nothing, as the
        // pin's `!=` guard reads.
        frame.group_title(subject, "Member".to_owned()).unwrap();
        drained(&frame);
        assert!(
            other_feed.take_avatar_packets(usize::MAX).is_empty(),
            "the carried title broadcasts nothing"
        );
    }

    /// Q758: a child presence stores the title and broadcasts nothing — the
    /// pin's `! presence.IsChildAgent` (1522) and the guard
    /// `SendAvatarDataToAllAgents` carries itself (`ScenePresence.cs`
    /// 4459–4460). A re-arrival promotes the child to root
    /// (`arrive_at_rest`'s `set_child(false)`) and its announce carries the
    /// stored title, witnessing the store the child made.
    #[test]
    fn group_title_a_child_stores_without_broadcasting() {
        let subject = Uuid::from_u128(7585);
        let other = Uuid::from_u128(7586);
        let (frame, subject_feed, other_feed) = scene_with(subject, other);

        frame.make_child(subject).unwrap().blocking_wait().unwrap();

        frame.group_title(subject, "Member".to_owned()).unwrap();
        drained(&frame);
        assert!(
            other_feed.take_avatar_packets(usize::MAX).is_empty(),
            "a child broadcasts nothing to the other viewer"
        );
        assert!(
            subject_feed.take_avatar_packets(usize::MAX).is_empty(),
            "a child broadcasts nothing to itself"
        );

        // The re-arrival makes the presence root and announces it: the block
        // the other viewer receives carries the title the child stored. The
        // appearance loop's own packets follow the arrival, as they follow
        // every arrival, so the one full update is picked out of them.
        frame
            .arrive(subject, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
            .unwrap()
            .blocking_wait()
            .unwrap();
        let packets = other_feed.take_avatar_packets(usize::MAX);
        let fulls: Vec<&AvatarFull> = packets
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::Full(full) => Some(full),
                _ => None,
            })
            .collect();
        assert_eq!(fulls.len(), 1, "the one full update: {packets:?}");
        assert_eq!(fulls[0].agent, subject);
        assert_eq!(fulls[0].look.title, "Member", "the title the child stored");
    }

    /// Q758: an agent the scene holds no presence for — the pin's null
    /// `GetScenePresence` (1515–1516) — does nothing and is not an error:
    /// the post is accepted and the feeds carry nothing.
    #[test]
    fn group_title_an_unknown_agent_is_not_an_error() {
        let subject = Uuid::from_u128(7587);
        let other = Uuid::from_u128(7588);
        let (frame, subject_feed, other_feed) = scene_with(subject, other);
        let stranger = Uuid::from_u128(7589);

        assert!(frame.group_title(stranger, "Member".to_owned()).is_ok());
        drained(&frame);

        assert!(subject_feed.take_avatar_packets(usize::MAX).is_empty());
        assert!(other_feed.take_avatar_packets(usize::MAX).is_empty());
    }
}
