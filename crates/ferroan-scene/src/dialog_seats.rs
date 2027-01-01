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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The seat registry and the production dialog door (Q368, P4.F3.4a): the way
//! from the frame's four dialog-family handlers to one viewer's feed.
//!
//! The pin reaches the viewer two ways and [`crate::dialog`]'s trait carries
//! both: `llDialog` and `llMapDestination` go through the avatar's
//! `ControllingClient` (`sp.ControllingClient?.SendDialog`, `LSLSystemAPI.cs`
//! 1764-1773, and `avatar.ControllingClient.SendScriptTeleportRequest`,
//! 17519-17526 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and
//! `llTextBox` and `llLoadURL` through the region's dialog module
//! (`RequestModuleInterface<IDialogModule>()`, 1779-1780 and 17541-17545),
//! whose implementation writes to that same client. Ferroan holds no dialog
//! module and no second client, so one door serves all four and writes to the
//! seated viewer's own feed — the route every other packet addressed to one
//! viewer takes, and one the circuit takes first off the outbox
//! ([`ViewerFeed::send_avatar_packet`]).
//!
//! A seat is the feed itself, keyed by the avatar the handlers name. The frame
//! seats one as `Request::Attach` inserts the viewer and unseats it as
//! `Request::Remove` takes the viewer out, so the registry holds one entry per
//! attached agent and no more, bounded by the region's own avatar count. The
//! door looks the seat up under the lock and sends after the lock is gone: a
//! send wakes the circuit, and no send runs under a lock the frame thread also
//! takes.
//!
//! The text box is the one send that does not look its seat up at send time.
//! `DialogModule.SendTextBoxToUser` (166-178 at Pin10) reads `GetScenePresence`
//! at 169, resolves the owner's name at 172 and writes through **that**
//! `sp.ControllingClient` at 174-175, so the viewer is settled before the lookup
//! and the send reaches the client the lookup started with. Q368 runs the lookup
//! off the frame thread, which puts the deferral between 169 and 174; the frame
//! therefore takes the feed out of this registry at the call — where the pin
//! reads the presence — carries it to the answer, and the door writes to it
//! ([`ViewerDoor::deliver_to`]). A uuid resolved again on the answer names
//! whichever viewer holds the key then, which is how a target seated while the
//! lookup ran came to receive a box the pin sends to no one.
//!
//! An unseated avatar answers `Ok(())` and sends nothing, and no packet is
//! built for it. That is the pin's own case rather than a refusal: the null
//! `ControllingClient` throws inside the bodies' `NullReferenceException`
//! guard, the send simply does not happen, and the handler's sleep is still
//! due. [`DoorError::Bound`] is the frame's own bound reporting, and nothing
//! here reaches it — the pin's bodies bound nothing and the request's text is
//! already cut by the handlers and the walk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use uuid::Uuid;

use crate::avatars::AvatarPacket;
use crate::dialog::{
    DialogDoor, DialogRequest, DoorError, TeleportRequest, TextBoxRequest, UrlRequest,
};
use crate::dialog_wire::{load_url, script_dialog, script_teleport_request, text_box_dialog};
use crate::terse::ViewerFeed;

/// The feeds of the region's attached viewers, keyed by the avatar the dialog
/// family's handlers name. The frame writes it as viewers attach and leave;
/// the door reads it per send.
#[derive(Default)]
pub(crate) struct ViewerSeats {
    seats: Mutex<HashMap<Uuid, Arc<ViewerFeed>>>,
}

impl ViewerSeats {
    /// Seat one viewer's feed. `Request::Attach` runs this as it inserts the
    /// viewer, cloning the feed out of the link before the link moves in.
    pub(crate) fn seat(&self, agent: Uuid, feed: Arc<ViewerFeed>) {
        self.lock().insert(agent, feed);
    }

    /// Take one viewer's seat out. `Request::Remove` runs this as it removes
    /// the viewer, so a departed avatar is never reached again. Seating an
    /// avatar that already holds a seat replaces its feed, as a re-attach
    /// replaces the viewer.
    pub(crate) fn unseat(&self, agent: &Uuid) {
        self.lock().remove(agent);
    }

    /// The seated viewer's feed, and nothing for an avatar the region holds no
    /// viewer for.
    ///
    /// Two readers in production. [`ViewerDoor::deliver`] takes it for the three
    /// family sends that run inside their call, where the pin resolves the
    /// presence and writes in one body. [`crate::frame::Scene::scene_text_box`]
    /// takes it as the gate at the call and carries the feed it found to the
    /// answer, because the pin's `SendTextBoxToUser` reads `GetScenePresence`
    /// (169 at Pin10) before the owner-name lookup (172) and writes through that
    /// same `sp.ControllingClient` (174-175): a uuid looked up again on the
    /// answer names whichever viewer holds the key then, and a target seated
    /// while the lookup ran would be sent a box the pin sends to no one.
    ///
    /// The tests read it the same way, so a seat's presence or absence is what
    /// every claim here is about and no count of them is owed.
    pub(crate) fn feed(&self, agent: &Uuid) -> Option<Arc<ViewerFeed>> {
        self.lock().get(agent).cloned()
    }

    /// The lock, tolerant of a poison. A map a frame thread dropped on a panic
    /// still holds feeds the door can write to, and the house idiom
    /// (`terse.rs`'s queue locks, `dynamic_texture.rs`, `health.rs`,
    /// `bot_persistence.rs`) takes the inner value rather than unwind a second
    /// time through a script call.
    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, Arc<ViewerFeed>>> {
        self.seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// The production [`DialogDoor`]: the family's four sends written to the
/// seated viewer's own feed, one packet each, built by
/// [`crate::dialog_wire`].
pub(crate) struct ViewerDoor {
    seats: Arc<ViewerSeats>,
}

impl ViewerDoor {
    pub(crate) fn new(seats: Arc<ViewerSeats>) -> Self {
        Self { seats }
    }

    /// One send to one viewer: the seat looked up first, the packet built only
    /// when the region holds a viewer for the avatar, and the send run after
    /// the registry's lock is gone. An unseated avatar answers `Ok(())` with
    /// nothing sent, the pin's null-client case.
    fn deliver(
        &self,
        avatar: &Uuid,
        build: impl FnOnce() -> AvatarPacket,
    ) -> Result<(), DoorError> {
        let Some(feed) = self.seats.feed(avatar) else {
            return Ok(());
        };
        self.deliver_to(&feed, build)
    }

    /// One send to one session the caller resolved before it deferred, which is
    /// the pin's `sp.ControllingClient.Send...` (174-175 at Pin10): the client
    /// the presence found at 169 carries, and not whichever one holds the key
    /// when the send runs. There is nothing to look up and nothing to refuse —
    /// the feed is the seat's own value, held by the caller for as long as the
    /// lookup takes.
    fn deliver_to(
        &self,
        session: &Arc<ViewerFeed>,
        build: impl FnOnce() -> AvatarPacket,
    ) -> Result<(), DoorError> {
        session.send_avatar_packet(build());
        Ok(())
    }
}

impl DialogDoor for ViewerDoor {
    /// `SendDialog` (3259-3289) for the avatar `llDialog` named.
    fn send_dialog(&self, request: &DialogRequest) -> Result<(), DoorError> {
        self.deliver(&request.avatar, || {
            AvatarPacket::ScriptDialog(Box::new(script_dialog(request)))
        })
    }

    /// `SendTextBoxRequest` (13455-13484) for the avatar `llTextBox` named,
    /// written to the session the gate at `DialogModule.cs` 169 resolved rather
    /// than to a seat looked up again.
    fn send_text_box_request(
        &self,
        request: &TextBoxRequest,
        session: &Arc<ViewerFeed>,
    ) -> Result<(), DoorError> {
        self.deliver_to(session, || {
            AvatarPacket::ScriptDialog(Box::new(text_box_dialog(request)))
        })
    }

    /// `SendLoadURL` (3246-3257) for the avatar `llLoadURL` named.
    fn send_url_to_user(&self, request: &UrlRequest) -> Result<(), DoorError> {
        self.deliver(&request.avatar, || {
            AvatarPacket::LoadURL(Box::new(load_url(request)))
        })
    }

    /// `SendScriptTeleportRequest` (3871-3882) for the target avatar
    /// `llMapDestination` named.
    fn send_script_teleport_request(&self, request: &TeleportRequest) -> Result<(), DoorError> {
        self.deliver(&request.avatar, || {
            AvatarPacket::ScriptTeleportRequest(Box::new(script_teleport_request(request)))
        })
    }
}

/// The production pair a scene opens with: the seat registry, and the door that
/// writes the family's four sends to the feeds seated in it.
/// `crate::frame::scene_open` builds one per scene, the way it builds a listen
/// manager and a grid, and the two are named together here so the registry the
/// door holds is the registry the frame seats into and cannot be a second one.
/// A test that builds a `Scene` by hand holds its own pair the same way, and a
/// test that wants the pin's null-module stance takes the door back out through
/// `TerrainFrame::set_dialog_door`, which is what the two replay sections'
/// moduleless runs do.
pub(crate) fn production() -> (Arc<ViewerSeats>, Arc<dyn DialogDoor>) {
    let seats = Arc::new(ViewerSeats::default());
    let door = Arc::new(ViewerDoor::new(Arc::clone(&seats))) as Arc<dyn DialogDoor>;
    (seats, door)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog_wire::TEXT_BOX_MARKER;
    use crate::terse::AvatarBoard;

    /// One seated viewer: the registry, the feed it holds and the avatar the
    /// handlers name it by.
    fn seated() -> (Arc<ViewerSeats>, Arc<ViewerFeed>, Uuid) {
        let avatar = Uuid::from_u128(368);
        let feed = Arc::new(ViewerFeed::new(AvatarBoard::default()));
        let seats = Arc::new(ViewerSeats::default());
        seats.seat(avatar, Arc::clone(&feed));
        (seats, feed, avatar)
    }

    fn dialog_request(avatar: Uuid) -> DialogRequest {
        DialogRequest {
            avatar,
            object_name: "Dialog Object".to_owned(),
            object_id: Uuid::from_u128(11),
            owner_id: Uuid::from_u128(12),
            owner_first: "Test".to_owned(),
            owner_last: "Avatar".to_owned(),
            message: "Choose a button".to_owned(),
            texture: Uuid::from_u128(13),
            channel: 7,
            buttons: vec!["One".to_owned(), "Two".to_owned(), "Three".to_owned()],
        }
    }

    fn text_box_request(avatar: Uuid) -> TextBoxRequest {
        TextBoxRequest {
            avatar,
            message: "Type your reply".to_owned(),
            channel: 3,
            object_name: "TextBox Object".to_owned(),
            object_id: Uuid::from_u128(11),
            owner_id: Uuid::from_u128(12),
            owner_first: "Test".to_owned(),
            owner_last: "Avatar".to_owned(),
        }
    }

    fn url_request(avatar: Uuid) -> UrlRequest {
        UrlRequest {
            avatar,
            object_name: "LoadURL Object".to_owned(),
            object_id: Uuid::from_u128(11),
            owner_id: Uuid::from_u128(12),
            group_owned: false,
            message: "Open this page".to_owned(),
            url: "https://example.test/page".to_owned(),
        }
    }

    fn teleport_request(avatar: Uuid) -> TeleportRequest {
        TeleportRequest {
            avatar,
            object_name: "Teleport Object".to_owned(),
            sim_name: "Test Sim".to_owned(),
            position: [128.5, 64.25, 30.0],
            options: 0,
        }
    }

    /// The registry holds the feed an avatar was seated with and nothing for an
    /// avatar it was not, replaces the feed an avatar's re-attach brings, and
    /// drops it on unseat, so a departed avatar is never reached again.
    /// Unseating an avatar that holds no seat changes nothing.
    #[test]
    fn the_seats_hold_one_feed_per_avatar_and_drop_it_on_unseat() {
        let seats = ViewerSeats::default();
        let stranger = Uuid::from_u128(3);
        assert!(
            seats.feed(&stranger).is_none(),
            "a scene opens with nobody seated"
        );
        let first = Arc::new(ViewerFeed::new(AvatarBoard::default()));
        let second = Arc::new(ViewerFeed::new(AvatarBoard::default()));
        let (one, two) = (Uuid::from_u128(1), Uuid::from_u128(2));
        seats.seat(one, Arc::clone(&first));
        seats.seat(two, Arc::clone(&second));
        let held = seats.feed(&two).expect("the second seat");
        assert!(Arc::ptr_eq(&held, &second), "the seat holds that feed");
        assert!(
            seats.feed(&stranger).is_none(),
            "seating one leaves the other"
        );

        let third = Arc::new(ViewerFeed::new(AvatarBoard::default()));
        seats.seat(one, Arc::clone(&third));
        let held = seats.feed(&one).expect("the first seat");
        assert!(
            Arc::ptr_eq(&held, &third),
            "the re-attach's feed replaced it"
        );

        seats.unseat(&one);
        assert!(seats.feed(&one).is_none(), "a departed avatar is unseated");
        seats.unseat(&one);
        assert!(
            seats.feed(&one).is_none(),
            "unseating twice changes nothing"
        );
        assert!(
            seats.feed(&two).is_some(),
            "the departure left the other seat alone"
        );
    }

    /// The four sends reach the seated viewer's own feed, one packet each, in
    /// the variant the circuit's arm encodes, carrying what the request asked
    /// for. The two `ScriptDialog` packets are told apart by the fields only
    /// one of the two senders assigns: the text box's zero image key and its
    /// one marker button.
    #[test]
    fn the_four_sends_reach_the_seated_viewer_s_feed() {
        let (seats, feed, avatar) = seated();
        let door = ViewerDoor::new(Arc::clone(&seats));
        assert!(
            feed.take_avatar_packets(8).is_empty(),
            "a fresh feed holds nothing"
        );
        assert!(door.send_dialog(&dialog_request(avatar)).is_ok());
        assert!(
            door.send_text_box_request(&text_box_request(avatar), &feed)
                .is_ok()
        );
        assert!(door.send_url_to_user(&url_request(avatar)).is_ok());
        assert!(
            door.send_script_teleport_request(&teleport_request(avatar))
                .is_ok()
        );

        let packets = feed.take_avatar_packets(8);
        assert_eq!(packets.len(), 4, "one packet per send");

        let AvatarPacket::ScriptDialog(dialog) = &packets[0] else {
            panic!("llDialog's send is not a ScriptDialog")
        };
        assert_eq!(dialog.data.object_id, Uuid::from_u128(11));
        assert_eq!(dialog.data.chat_channel, 7);
        assert_eq!(dialog.data.image_id, Uuid::from_u128(13));
        assert_eq!(
            ferroan_protocol::field_str(&dialog.data.message),
            "Choose a button",
            "the message rides the 512-rule with its terminator"
        );
        assert_eq!(
            dialog.buttons.len(),
            3,
            "one block per walked label, in the walk's order"
        );
        assert_eq!(dialog.owner_data.len(), 1, "3282-3286: exactly one");
        assert_eq!(dialog.owner_data[0].owner_id, Uuid::from_u128(12));

        let AvatarPacket::ScriptDialog(text_box) = &packets[1] else {
            panic!("llTextBox's send is not a ScriptDialog")
        };
        assert_eq!(
            text_box.data.image_id,
            Uuid::nil(),
            "13460: the body's own zero image key"
        );
        assert_eq!(text_box.buttons.len(), 1, "13467-13473: the one marker");
        assert_eq!(
            ferroan_protocol::field_str(&text_box.buttons[0].button_label),
            TEXT_BOX_MARKER
        );
        assert_eq!(
            ferroan_protocol::field_str(&text_box.data.first_name),
            "Test",
            "13463: the pair the module resolved, through the 255-rule"
        );
        assert_eq!(
            ferroan_protocol::field_str(&text_box.data.last_name),
            "Avatar",
            "13464: the pair the module resolved, through the 255-rule"
        );
        assert_eq!(text_box.data.chat_channel, 3);

        let AvatarPacket::LoadURL(url) = &packets[2] else {
            panic!("llLoadURL's send is not a LoadURL")
        };
        assert_eq!(
            ferroan_protocol::field_str(&url.data.url),
            "https://example.test/page"
        );
        assert_eq!(url.data.object_id, Uuid::from_u128(11));
        assert_eq!(url.data.owner_id, Uuid::from_u128(12));
        assert!(!url.data.owner_is_group, "the frame's handler passes false");

        let AvatarPacket::ScriptTeleportRequest(teleport) = &packets[3] else {
            panic!("llMapDestination's send is not a ScriptTeleportRequest")
        };
        assert_eq!(
            teleport.data.sim_position,
            glam::Vec3::new(128.5, 64.25, 30.0)
        );
        assert_eq!(teleport.data.look_at, glam::Vec3::ZERO, "3878");
        assert_eq!(teleport.options.len(), 1, "3879: options 0 sends one block");
        assert_eq!(teleport.options[0].flags, 0);
    }

    /// An avatar the region holds no viewer for answers `Ok(())` and sends
    /// nothing: the pin's null `ControllingClient` inside its
    /// `NullReferenceException` guard, which leaves the handler's sleep due and
    /// reports no refusal.
    ///
    /// The text box is not one of the three any more. Its send is bound to the
    /// session the caller resolved before it deferred, so there is no unseated
    /// case left for the door to answer here —
    /// [`the_text_box_writes_to_the_session_it_is_given`] carries the shape that
    /// replaced it, and `Scene::scene_text_box` gates on this registry at the
    /// call, so a target the region holds no viewer for never queues a job.
    #[test]
    fn an_unseated_avatar_answers_ok_and_sends_nothing() {
        let door = ViewerDoor::new(Arc::new(ViewerSeats::default()));
        let avatar = Uuid::from_u128(999);
        assert!(door.send_dialog(&dialog_request(avatar)).is_ok());
        assert!(door.send_url_to_user(&url_request(avatar)).is_ok());
        assert!(
            door.send_script_teleport_request(&teleport_request(avatar))
                .is_ok()
        );
    }

    /// The text box writes to the session it is handed and not to a seat looked
    /// up on the answer, which is `DialogModule.SendTextBoxToUser`'s own shape:
    /// `GetScenePresence` at 169 at Pin10 `7dbaf74dd6` settles the viewer, the
    /// owner-name lookup runs at 172, and 174-175 write through **that**
    /// `sp.ControllingClient`.
    ///
    /// The review's probe reached the same claim from the frame's end and
    /// measured a viewer receiving a box the pin sends to no one: a call issued
    /// with its target absent, the target seated, the lookup completed, and the
    /// new viewer chosen by uuid on the answer. A registry read again at that
    /// point names whichever viewer holds the key then, so this drives the door
    /// with the session the gate found and then turns the registry over — the
    /// target leaves and a different viewer takes its key, the re-attach half of
    /// the same probe.
    #[test]
    fn the_text_box_writes_to_the_session_it_is_given() {
        let (seats, feed, avatar) = seated();
        let door = ViewerDoor::new(Arc::clone(&seats));
        let session = seats.feed(&avatar).expect("the seat the call found");
        seats.unseat(&avatar);
        let late = Arc::new(ViewerFeed::new(AvatarBoard::default()));
        seats.seat(avatar, Arc::clone(&late));

        let boxes = |on: &ViewerFeed| {
            on.take_avatar_packets(4)
                .into_iter()
                .filter(|packet| matches!(packet, AvatarPacket::ScriptDialog(_)))
                .count()
        };
        assert_eq!(boxes(&feed), 0, "a fresh feed holds nothing");
        assert!(
            door.send_text_box_request(&text_box_request(avatar), &session)
                .is_ok()
        );
        assert_eq!(
            boxes(&feed),
            1,
            "the session the gate resolved at the call took no box"
        );
        assert_eq!(
            boxes(&late),
            0,
            "a viewer seated after the call took the box the pin sends to no one"
        );
    }

    /// A viewer that left takes its seat with it: the door answers `Ok(())` for
    /// the avatar it used to reach, and the feed it used to hold takes no
    /// packet. A send after a departure reaches nobody rather than a stale
    /// circuit.
    #[test]
    fn a_departed_viewer_is_never_reached() {
        let (seats, feed, avatar) = seated();
        let door = ViewerDoor::new(Arc::clone(&seats));
        seats.unseat(&avatar);
        assert!(door.send_dialog(&dialog_request(avatar)).is_ok());
        assert!(
            feed.take_avatar_packets(4).is_empty(),
            "the departed viewer's feed takes nothing"
        );
    }
}
