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
//   Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs
//     (OnChatFromClient, DeliverChatToAvatars, TrySendChatMessage)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendChatMessage, SendAgentAlertMessage)
//   KanikaBreed/OpenSim-Tranquillity @ c70fee205f64ee8672a8d607cef6a733931da951
// Viewer chat channels and delivery to active clients follow ChatModule.cs and
// Source/OpenSim.Framework/ChatTypeEnum.cs at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// Chat message bytes follow LLClientView.SendChatMessage at the same Pin8 revision.
// The agent-side door Q630 adds (`publish_agent` and `deliver_npc_chat`) reads
// Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10, BSD-3-Clause, the
// OpenSimulator contributors): `OnChatFromClient` 160–187 with its channel gate
// 167 and its debug-type rewrite 212, `DeliverChatToAvatars` 197–330 with the
// 1100/1000 cut 260–261, the presence loop 294–329 and the parcel hide
// 267–279 that `publish_agent` does not run, and `TrySendChatMessage`
// 418–461 with its type switch 429–443 — the
// `default: maxDistSQ = -1f` that leaves a broadcast outside every range — and
// its range refusal 451. The four type bytes follow
// Source/OpenSim.Framework/ChatTypeEnum.cs 30–43 at the same revision. The C#
// source is not copied.
// The seat map and the outbound queue are new Rust. Parcel hide, the god
// prefix and instant messages are not ported. An object say on channel 0
// uses this same seat queue and the 20 m say range. Distances are the
// ChatModule defaults (whisper 10 m, say 20 m, shout 100 m), not INI keys.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Public and debug chat from avatars connected to one region.
//!
//! A whisper, say or shout is limited to 10 m, 20 m or 100 m. Typing and any
//! other channel-0 type have no distance cap, as `TrySendChatMessage` does
//! when `maxDistSQ` stays negative. DEBUG_CHANNEL reaches every connected
//! avatar with a scene pose as chat type 6. The caller provides positions from
//! the scene. The production freeze set stays empty.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ferroan_protocol::msgs::{AgentAlertMessage, ChatFromSimulator};
use ferroan_protocol::{field_str, str_field};
use glam::Vec3;
use tokio::sync::mpsc;
use uuid::Uuid;

const WHISPER: u8 = 0;
const SAY: u8 = 1;
const SHOUT: u8 = 2;
const START_TYPING: u8 = 4;
const STOP_TYPING: u8 = 5;
pub(crate) const DEBUG_CHANNEL: i32 = i32::MAX;
const DEBUG_CHAT_TYPE: u8 = 6;
const SOURCE_AGENT: u8 = 1;
const AUDIBLE_FULLY: u8 = 1;
const WHISPER_SQ: f32 = 10.0 * 10.0;
const SAY_SQ: f32 = 20.0 * 20.0;
const SHOUT_SQ: f32 = 100.0 * 100.0;
/// `ChatModule` cuts a message longer than this many UTF-16 code units.
const CUT_OVER: usize = 1100;
const CUT_TO: usize = 1000;
const OUTBOUND_QUEUE: usize = 64;
const FREEZE_ALERT: &str = "/You may not talk as you are frozen.";

#[derive(Debug, Clone)]
pub(crate) enum ViewerBound {
    Chat(ChatFromSimulator),
    Alert(AgentAlertMessage),
}

#[derive(Clone)]
struct Seat {
    generation: u64,
    name: String,
    frozen: bool,
    tx: mpsc::Sender<ViewerBound>,
}

impl Seat {
    fn send(&self, packet: ViewerBound) {
        if let Err(mpsc::error::TrySendError::Full(_)) = self.tx.try_send(packet) {
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_CHAT_QUEUE,
                ferroan_diag::Kind::Hard,
                OUTBOUND_QUEUE as u64,
                OUTBOUND_QUEUE as u64 + 1,
                "local chat",
            );
        }
    }
}

struct Hub {
    seats: Mutex<Arc<HashMap<Uuid, Seat>>>,
    next_generation: AtomicU64,
}

/// Avatars that can hear local chat. Cloning shares the seat map.
#[derive(Clone)]
pub(crate) struct RegionChat {
    hub: Arc<Hub>,
}

/// One seated avatar. Dropping it removes only this registration.
pub(crate) struct ChatSeat {
    pub(crate) hub: RegionChat,
    /// Removes this avatar when the serve ends. Drop is the only use.
    _guard: SeatGuard,
    pub(crate) rx: mpsc::Receiver<ViewerBound>,
}

struct SeatGuard {
    hub: RegionChat,
    id: Uuid,
    generation: u64,
}

impl Drop for SeatGuard {
    fn drop(&mut self) {
        let mut seats = self
            .hub
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if seats
            .get(&self.id)
            .is_some_and(|seat| seat.generation == self.generation)
        {
            Arc::make_mut(&mut seats).remove(&self.id);
        }
    }
}

impl RegionChat {
    pub(crate) fn new() -> Self {
        Self {
            hub: Arc::new(Hub {
                seats: Mutex::default(),
                next_generation: AtomicU64::new(1),
            }),
        }
    }

    pub(crate) fn seat(&self, id: Uuid, name: String) -> ChatSeat {
        let (tx, rx) = mpsc::channel(OUTBOUND_QUEUE);
        let generation = self.hub.next_generation.fetch_add(1, Ordering::Relaxed);
        let mut seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Arc::make_mut(&mut seats).insert(
            id,
            Seat {
                generation,
                name,
                frozen: false,
                tx,
            },
        );
        ChatSeat {
            hub: self.clone(),
            _guard: SeatGuard {
                hub: self.clone(),
                id,
                generation,
            },
            rx,
        }
    }

    /// Test hook. Production never freezes an avatar; parcel freeze is not ported.
    #[cfg(test)]
    pub(crate) fn freeze(&self, id: Uuid, frozen: bool) {
        let mut seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(seat) = Arc::make_mut(&mut seats).get_mut(&id) {
            seat.frozen = frozen;
        }
    }

    /// Keep the actual circuits present when the line was spoken. A replacement
    /// can have the same agent id while the frame is answering the pose query.
    ///
    /// This locks the seat map and copies it. The lock is module-private and
    /// no holder of it survives this call: a caller that held the map's lock
    /// across `audience()` would block forever, a `std` `Mutex` not being
    /// reentrant (F002). `publish` and `publish_object` work on the copy and
    /// take no lock.
    pub(crate) fn audience(&self) -> ChatAudience {
        ChatAudience(
            self.hub
                .seats
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
    }
}

/// Seats that can receive a chat datagram. The region builds one from the
/// live circuits and passes it to [`deliver_script_say`].
pub struct ChatAudience(Arc<HashMap<Uuid, Seat>>);

impl ChatAudience {
    /// An audience with no seats. A fresh region start delivers its says
    /// before any viewer circuit exists: the object-say path still builds
    /// the prim's packet, and the empty seat map means nobody receives it.
    /// The chat wiring that supplies the seats from live circuits is a
    /// later row.
    pub fn empty() -> Self {
        ChatAudience(Arc::new(HashMap::new()))
    }

    /// The agents seated in this audience, for the caller's pose lookup.
    pub fn seated_ids(&self) -> Vec<Uuid> {
        self.0.keys().copied().collect()
    }

    /// Deliver one viewer chat line. The caller has already checked the circuit identity.
    /// `places` are the scene poses. An agent with no pose is not in the scene.
    pub(crate) fn publish(
        &self,
        from: Uuid,
        chat_type: u8,
        channel: i32,
        message: &str,
        places: &HashMap<Uuid, [f32; 3]>,
    ) {
        if !matches!(channel, 0 | DEBUG_CHANNEL) {
            return;
        }
        let Some(speaker) = self.0.get(&from) else {
            return;
        };
        let Some(&from_pos) = places.get(&from) else {
            return;
        };
        if speaker.frozen {
            // A frozen sender is told only for real chat. Typing while frozen
            // is not delivered and is not alerted, as C# does since TB37 was
            // fixed (#488, Pin7 `1052cbae82`).
            if !is_typing(chat_type) {
                speaker.send(ViewerBound::Alert(freeze_alert(from)));
            }
            return;
        }
        let chat_type = if channel == DEBUG_CHANNEL {
            DEBUG_CHAT_TYPE
        } else {
            chat_type
        };
        let packet = chat_packet(
            from,
            &speaker.name,
            from_pos,
            chat_type,
            cut_message(message),
        );
        self.fan_out(&packet, from_pos, chat_type, places);
    }

    /// Deliver one agent-source chat line from a speaker that holds no seat: an
    /// NPC (Q630).
    ///
    /// This is `ChatModule.DeliverChatToAvatars`'s agent branch
    /// (`ChatModule.cs` 221–330) with the seat map standing in for the scene's
    /// presences. Two of its reads differ, and both are recorded:
    ///
    /// - The pin takes `fromName` off `ScenePresence.Name` (228) and
    ///   `fromPos` off `avatar.AbsolutePosition` (227), after refusing the line
    ///   when the presence is missing (224–226). The caller holds an NPC's name
    ///   and pose from the frame's door, which read the same two facts
    ///   (`NPCAvatar.Name`, `NPCAvatar.Position`), and the frame's record check
    ///   is the presence check.
    /// - The pin's freeze test (176–182) reads `ScenePresence.AllowMovement` and
    ///   alerts the speaker. Ferroan's seats carry no freeze state in production
    ///   (parcel freeze is not ported, [`RegionChat::freeze`]), and an NPC has
    ///   no seat to carry it on, so no alert is sent. The pin's
    ///   `IsViewerUIGod` admin prefix (230–234) is false for an NPC and Ferroan
    ///   holds no god flag on a seat either.
    ///
    /// The parcel-hide test the pin runs for an agent source (267–279,
    /// 314–328) is not ported on either agent path: Ferroan's chat holds no
    /// `SeeAVs` read, as the viewer's own say does not either.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish_agent(
        &self,
        from: Uuid,
        name: &str,
        from_pos: [f32; 3],
        chat_type: u8,
        channel: i32,
        message: &str,
        places: &HashMap<Uuid, [f32; 3]>,
    ) {
        // 167: a channel other than 0 or the debug channel reaches no viewer.
        // The script side hears every channel; that filter is the listen
        // manager's, not this one's.
        if !matches!(channel, 0 | DEBUG_CHANNEL) {
            return;
        }
        // 212: the debug channel is delivered as type 6 whatever was spoken.
        let chat_type = if channel == DEBUG_CHANNEL {
            DEBUG_CHAT_TYPE
        } else {
            chat_type
        };
        // 260–261 and 346–347: the same cut both agent paths run.
        let packet = chat_packet(from, name, from_pos, chat_type, cut_message(message));
        self.fan_out(&packet, from_pos, chat_type, places);
    }

    /// The fan-out both agent-source paths end in: one packet to every seat
    /// whose pose is inside the type's range.
    ///
    /// `ChatModule.TrySendChatMessage` (418–461) picks `maxDistSQ` by type and
    /// refuses when `maxDistSQ < DistanceSquared` (451), so a viewer exactly at
    /// the range is served; `default: maxDistSQ = -1f` (440–442) leaves
    /// `Broadcast` and every other unlisted type with no test at all, and
    /// `range_limit` answers `None` for them. The pin also skips a presence that
    /// is deleted, in transit or inactive (423–424); Ferroan's seats are live
    /// circuits, and an NPC holds none, so `NPCAvatar.SendChatMessage`'s
    /// self-delivery (718–723) — whose `OnChatToNPC` nothing subscribes — has no
    /// counterpart here either.
    fn fan_out(
        &self,
        packet: &ChatFromSimulator,
        from_pos: [f32; 3],
        chat_type: u8,
        places: &HashMap<Uuid, [f32; 3]>,
    ) {
        let limit = range_limit(chat_type);
        for (id, seat) in self.0.iter() {
            if let Some(&to) = places.get(id)
                && !limit.is_some_and(|max_sq| distance_squared(from_pos, to) > max_sq)
            {
                seat.send(ViewerBound::Chat(packet.clone()));
            }
        }
    }

    /// Deliver one object say. The packet is already the prim's channel-0
    /// record. A viewer farther than the say range is left out, as
    /// `TrySendChatMessage` leaves out a squared distance above the say cap.
    /// The seat queue is the same `client.chat-queue` an avatar say uses.
    pub(crate) fn publish_object(
        &self,
        packet: &ChatFromSimulator,
        places: &HashMap<Uuid, [f32; 3]>,
    ) {
        let from = [
            packet.chat_data.position.x,
            packet.chat_data.position.y,
            packet.chat_data.position.z,
        ];
        for (id, seat) in self.0.iter() {
            if let Some(&to) = places.get(id)
                && !matches!(
                    SAY_SQ.partial_cmp(&distance_squared(from, to)),
                    Some(std::cmp::Ordering::Less)
                )
            {
                seat.send(ViewerBound::Chat(packet.clone()));
            }
        }
    }
}

/// Where a caller outside the circuit serves reads the region's chat
/// audience when it delivers: the seats of the live circuits at that moment,
/// not a snapshot taken earlier. A say made later than the region start
/// (a script resumed after a sleep) reaches a viewer who arrived in between,
/// as the pin's `ChatModule` checks each present avatar when the say is
/// made (`ChatModule.cs` 451-456).
pub type AudienceSource = Arc<dyn Fn() -> ChatAudience + Send + Sync>;

/// One listener seated on its own seat map, outside any circuit serve. A
/// region's seats come from its live circuits; this is for a caller that
/// checks what an object say delivered without a viewer circuit (tests in
/// the crates that deliver object says).
#[doc(hidden)]
pub struct ChatListener {
    seat: ChatSeat,
}

#[doc(hidden)]
impl ChatListener {
    /// Seat `agent` under `name` on a new seat map.
    pub fn seat(agent: Uuid, name: &str) -> Self {
        ChatListener {
            seat: RegionChat::new().seat(agent, name.to_owned()),
        }
    }

    /// The seat map's audience now: this listener alone.
    pub fn audience(&self) -> ChatAudience {
        self.seat.hub.audience()
    }

    /// The chat packets that reached this listener so far, in order.
    pub fn take(&mut self) -> Vec<ChatFromSimulator> {
        let mut packets = Vec::new();
        while let Ok(bound) = self.seat.rx.try_recv() {
            if let ViewerBound::Chat(packet) = bound {
                packets.push(packet);
            }
        }
        packets
    }
}

/// Take one object say from the scene and queue it for viewers in say range.
///
/// Channel 0 returns the prim packet, queues that same packet, and delivers
/// the say to the region's listens through `router`: an in-range listener
/// hears the same name and API-cut text the packet carries, and the match
/// waits on the listening script's queue (`ListenRouter` in
/// `ferroan-scripting`; the listener does not hear its own prim, and a
/// speaker exactly at the say range is not heard, as the P4.19c recording
/// carries). Any other channel, and a missing prim, return `Ok(None)`,
/// queue nothing and reach no listener: the other channels' listener
/// wiring is the chat builtins' row (P4.F3.1, Q364).
pub fn deliver_script_say(
    frame: &ferroan_scene::TerrainFrame,
    audience: &ChatAudience,
    places: &HashMap<Uuid, [f32; 3]>,
    router: &mut ferroan_scripting::ListenRouter,
    source: Uuid,
    channel: i32,
    message: &str,
) -> Result<Option<ChatFromSimulator>, ferroan_scene::TerrainError> {
    let packet = frame.object_say(source, channel, message)?;
    if let Some(packet) = &packet {
        audience.publish_object(packet, places);
        // The listener hears what the viewer's packet carries: the name and
        // message fields are the scene's text after the API cut, and the
        // position is the prim's pose the frame answered. The resolver
        // answers the listening prims and the speaker from the poses the
        // caller holds.
        let name = field_str(&packet.chat_data.from_name);
        let text = field_str(&packet.chat_data.message);
        let position = [
            packet.chat_data.position.x,
            packet.chat_data.position.y,
            packet.chat_data.position.z,
        ];
        router.deliver_object_say(source, channel, &name, &text, position, &|key| {
            places.get(&key).copied()
        });
    }
    Ok(packet)
}

/// Deliver one NPC chat line to the viewers and to the listens (Q630).
///
/// The two halves are the pin's two subscribers of
/// `EventManager.OnChatFromClient`, which `ChatModule.OnChatFromClient` raises
/// for every line an NPC speaks (`ChatModule.cs` 160–164):
///
/// - the viewer half, `ChatAudience::publish_agent` — channel 0 or the debug
///   channel only (167), and the say, shout or whisper range by type (429–451);
/// - the listen half, [`ListenRouter::deliver_chat`] (`ferroan_scripting`) —
///   every channel, the NPC's name as the speaker name and its agent id as the
///   speaker key, with the range the type carries. `ChatTypeEnum.Broadcast`
///   reaches no listen, as `PhloxListenManager.DeliverChat`'s `default: return`
///   (508) does.
///
/// `places` answers where a key speaks and listens from. It need not hold the
/// NPC: the line carries its own position, and the manager re-reads the
/// speaker's only when the resolver answers one
/// (`PhloxListenManager.cs` 511–521).
///
/// The pin's `WorldCommModule.DeliverClientMessage` (`WorldCommModule.cs`
/// 513–546) is the other listener, YEngine's beside Phlox's; it takes
/// `e.Sender.Name` and `e.Sender.AgentId` for a non-null sender (545), the same
/// two facts this passes, and its `default: return` (538–539) refuses
/// `Broadcast` too. Ferroan holds one listen manager, so one call covers both.
pub fn deliver_npc_chat(
    audience: &ChatAudience,
    places: &HashMap<Uuid, [f32; 3]>,
    router: &mut ferroan_scripting::ListenRouter,
    chat: &ferroan_scene::npc::NpcChat,
) {
    let kind = chat.kind.chat_type();
    audience.publish_agent(
        chat.agent,
        &chat.name,
        chat.position,
        kind,
        chat.channel,
        &chat.message,
        places,
    );
    router.deliver_chat(
        kind,
        chat.channel,
        &chat.name,
        chat.agent,
        &chat.message,
        chat.position,
        &|key| places.get(&key).copied(),
    );
}

fn is_typing(chat_type: u8) -> bool {
    chat_type == START_TYPING || chat_type == STOP_TYPING
}

fn range_limit(chat_type: u8) -> Option<f32> {
    match chat_type {
        WHISPER => Some(WHISPER_SQ),
        SAY => Some(SAY_SQ),
        SHOUT => Some(SHOUT_SQ),
        _ => None,
    }
}

fn distance_squared(from: [f32; 3], to: [f32; 3]) -> f32 {
    let dx = from[0] - to[0];
    let dy = from[1] - to[1];
    let dz = from[2] - to[2];
    dx * dx + dy * dy + dz * dz
}

/// Keep a message of 1100 UTF-16 code units. A longer one is cut to 1000.
/// A code unit that would cross the cut is left out, so the result stays valid UTF-8.
fn cut_message(message: &str) -> &str {
    if message.encode_utf16().count() <= CUT_OVER {
        return message;
    }
    let mut units = 0usize;
    for (index, ch) in message.char_indices() {
        let width = ch.len_utf16();
        if units + width > CUT_TO {
            return &message[..index];
        }
        units += width;
    }
    message
}

fn chat_packet(
    from: Uuid,
    name: &str,
    position: [f32; 3],
    chat_type: u8,
    message: &str,
) -> ChatFromSimulator {
    let mut packet = ChatFromSimulator::default();
    packet.chat_data.from_name = str_field(name);
    packet.chat_data.source_id = from;
    packet.chat_data.owner_id = from;
    packet.chat_data.source_type = SOURCE_AGENT;
    packet.chat_data.chat_type = chat_type;
    packet.chat_data.audible = AUDIBLE_FULLY;
    packet.chat_data.position = Vec3::from_array(position);
    if !message.is_empty() {
        // StringToBytes1024 reserves the last byte for the terminator.
        packet.chat_data.message = str_field(&message[..message.floor_char_boundary(1023)]);
    }
    packet
}

fn freeze_alert(agent: Uuid) -> AgentAlertMessage {
    let mut alert = AgentAlertMessage::default();
    alert.agent_data.agent_id = agent;
    alert.alert_data.modal = false;
    alert.alert_data.message = str_field(FREEZE_ALERT);
    alert
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::{Msg, field_str, str_field};
    use std::sync::TryLockError;

    fn take(rx: &mut mpsc::Receiver<ViewerBound>) -> Vec<ViewerBound> {
        let mut out = Vec::new();
        while let Ok(item) = rx.try_recv() {
            out.push(item);
        }
        out
    }

    fn chat_of(items: &[ViewerBound]) -> Vec<&ChatFromSimulator> {
        items
            .iter()
            .filter_map(|item| match item {
                ViewerBound::Chat(packet) => Some(packet),
                ViewerBound::Alert(_) => None,
            })
            .collect()
    }

    fn alerts_of(items: &[ViewerBound]) -> Vec<&AgentAlertMessage> {
        items
            .iter()
            .filter_map(|item| match item {
                ViewerBound::Alert(packet) => Some(packet),
                ViewerBound::Chat(_) => None,
            })
            .collect()
    }

    fn seat_pair() -> (RegionChat, ChatSeat, ChatSeat, Uuid, Uuid) {
        let hub = RegionChat::new();
        let speaker = Uuid::from_u128(1);
        let listener = Uuid::from_u128(2);
        let left = hub.seat(speaker, "Test User".to_string());
        let right = hub.seat(listener, "Chat Bot".to_string());
        (hub, left, right, speaker, listener)
    }

    fn places(at: &[(Uuid, [f32; 3])]) -> HashMap<Uuid, [f32; 3]> {
        at.iter().copied().collect()
    }

    #[test]
    fn a_say_in_range_reaches_both_avatars_with_the_speaker_fields() {
        let (hub, mut speaker, mut listener, speaker_id, listener_id) = seat_pair();
        let here = places(&[
            (speaker_id, [0.0, 0.0, 0.0]),
            (listener_id, [0.0, 0.0, 0.0]),
        ]);
        hub.audience()
            .publish(speaker_id, SAY, 0, "ferroan harness chat", &here);
        for items in [take(&mut speaker.rx), take(&mut listener.rx)] {
            let heard = chat_of(&items);
            assert_eq!(heard.len(), 1);
            assert!(alerts_of(&items).is_empty());
            let packet = heard[0];
            assert_eq!(field_str(&packet.chat_data.from_name), "Test User");
            assert_eq!(packet.chat_data.source_id, speaker_id);
            assert_eq!(packet.chat_data.owner_id, speaker_id);
            assert_eq!(packet.chat_data.source_type, SOURCE_AGENT);
            assert_eq!(packet.chat_data.chat_type, SAY);
            assert_eq!(packet.chat_data.audible, AUDIBLE_FULLY);
            assert_eq!(packet.chat_data.position, Vec3::ZERO);
            assert_eq!(packet.chat_data.message, b"ferroan harness chat\0".to_vec());
        }
        const {
            assert!(!ChatFromSimulator::ZEROCODED);
            assert!(!AgentAlertMessage::ZEROCODED);
        }
    }

    #[test]
    fn whisper_say_and_shout_stop_at_their_squared_distances() {
        let (hub, mut speaker, mut listener, speaker_id, listener_id) = seat_pair();
        let cases = [
            (WHISPER, [10.0, 0.0, 0.0], [10.0, 1.0, 0.0]),
            (SAY, [20.0, 0.0, 0.0], [20.0, 1.0, 0.0]),
            (SHOUT, [100.0, 0.0, 0.0], [100.0, 1.0, 0.0]),
        ];
        for (chat_type, inside, outside) in cases {
            let near = places(&[(speaker_id, [0.0, 0.0, 0.0]), (listener_id, inside)]);
            hub.audience()
                .publish(speaker_id, chat_type, 0, "near", &near);
            assert_eq!(chat_of(&take(&mut listener.rx)).len(), 1, "{chat_type}");
            assert_eq!(chat_of(&take(&mut speaker.rx)).len(), 1, "{chat_type}");
            let far = places(&[(speaker_id, [0.0, 0.0, 0.0]), (listener_id, outside)]);
            hub.audience()
                .publish(speaker_id, chat_type, 0, "far", &far);
            assert!(chat_of(&take(&mut listener.rx)).is_empty(), "{chat_type}");
            let own_items = take(&mut speaker.rx);
            let own = chat_of(&own_items);
            assert_eq!(own.len(), 1, "{chat_type}");
            assert_eq!(field_str(&own[0].chat_data.message), "far");
        }
    }

    #[test]
    fn typing_has_no_distance_cap_and_other_channels_are_dropped() {
        let (hub, mut speaker, mut listener, speaker_id, listener_id) = seat_pair();
        let far = places(&[
            (speaker_id, [0.0, 0.0, 0.0]),
            (listener_id, [500.0, 0.0, 0.0]),
        ]);
        hub.audience()
            .publish(speaker_id, START_TYPING, 0, "", &far);
        hub.audience().publish(speaker_id, STOP_TYPING, 0, "", &far);
        assert_eq!(chat_of(&take(&mut listener.rx)).len(), 2);
        assert_eq!(chat_of(&take(&mut speaker.rx)).len(), 2);
        hub.audience().publish(speaker_id, SAY, 1, "private", &far);
        assert!(take(&mut listener.rx).is_empty());
        assert!(take(&mut speaker.rx).is_empty());
        hub.audience()
            .publish(Uuid::from_u128(9), SAY, 0, "missing", &far);
        assert!(take(&mut listener.rx).is_empty());
    }

    /// One line an NPC spoke, as [`TerrainFrame::npc_chat`] raises it (Q630).
    fn npc_chat(
        kind: ferroan_scene::npc::NpcChatKind,
        channel: i32,
        name: &str,
        agent: Uuid,
        position: [f32; 3],
        message: &str,
    ) -> ferroan_scene::npc::NpcChat {
        ferroan_scene::npc::NpcChat {
            channel,
            message: message.to_owned(),
            kind,
            name: name.to_owned(),
            agent,
            position,
        }
    }

    /// A listening prim on one channel, with no name, key or message filter.
    fn listening_router(channel: i32) -> (ferroan_scripting::ListenRouter, Uuid, Uuid) {
        let item = Uuid::from_u128(63102);
        let host = Uuid::from_u128(63103);
        let mut router =
            ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits::default());
        assert_ne!(
            router.add(item, host, channel, "", Uuid::nil(), ""),
            -1,
            "the listen is registered"
        );
        (router, item, host)
    }

    /// Q630: an NPC's say on channel 0 reaches a viewer inside the say range and
    /// a listen on the same channel, and the two carry the same trimmed text.
    /// The viewer's packet names the NPC and carries its agent id as both the
    /// source and the owner with the agent source type, as
    /// `ChatModule.DeliverChatToAvatars`'s agent branch does (221–243); the
    /// listen's four arguments are the channel, the NPC's name, its agent id and
    /// the message (`PhloxListenManager.PostListenEvent`, 581).
    #[test]
    fn an_npc_say_reaches_a_viewer_in_range_and_a_listen_on_its_channel() {
        let hub = RegionChat::new();
        let npc = Uuid::from_u128(63100);
        let viewer = Uuid::from_u128(63101);
        let mut seat = hub.seat(viewer, "Test User".to_string());
        let (mut router, item, host) = listening_router(0);

        // Fifteen metres: inside the say range, outside the whisper one.
        let at = [15.0, 0.0, 0.0];
        let here = places(&[(npc, [0.0, 0.0, 0.0]), (viewer, at), (host, at)]);
        // The line the frame's door raises is already trimmed
        // (`NPCAvatar.cs` 260, pinned in `ferroan-scene`), so what this
        // test carries is the trimmed text and what it asserts is that both
        // halves deliver it unchanged.
        let chat = npc_chat(
            ferroan_scene::npc::NpcChatKind::Say,
            0,
            "Speaker Npc",
            npc,
            [0.0; 3],
            "hello",
        );
        deliver_npc_chat(&hub.audience(), &here, &mut router, &chat);

        let bound = seat.rx.try_recv().expect("the viewer heard it");
        let ViewerBound::Chat(packet) = bound else {
            panic!("expected chat, got {bound:?}")
        };
        assert_eq!(field_str(&packet.chat_data.from_name), "Speaker Npc");
        assert_eq!(packet.chat_data.source_id, npc, "the source is the NPC");
        assert_eq!(packet.chat_data.owner_id, npc, "the owner is the NPC");
        assert_eq!(packet.chat_data.source_type, SOURCE_AGENT);
        assert_eq!(packet.chat_data.chat_type, SAY);
        assert_eq!(packet.chat_data.audible, AUDIBLE_FULLY);
        assert_eq!(
            field_str(&packet.chat_data.message),
            "hello",
            "the packet carries the line's text"
        );

        let event = router.take(item).expect("the listen heard it");
        assert_eq!(event.channel, 0);
        assert_eq!(event.name, "Speaker Npc", "the listen's speaker name");
        assert_eq!(event.key, npc.to_string(), "the listen's speaker key");
        assert_eq!(event.message, "hello", "the listen's message");
        assert!(router.take(item).is_none(), "one line, one event");
    }

    /// The count [`ferroan_diag`] carries for one limit and action, read off
    /// `metrics()`. The counter is process-global and libtest runs sibling
    /// tests in one process together, so a test that needs its own hit samples
    /// it before and after and asserts the rise: an exact value races a sibling,
    /// and an `any(starts_with)` cannot fail at all when the hit is the one the
    /// test is about to cause.
    fn limit_hits(limit: &str, action: &str) -> u64 {
        let needle = format!(r#"ferroan_limit_hits_total{{limit="{limit}",action="{action}"}} "#);
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&needle)
                && let Ok(count) = rest.trim().parse::<u64>()
            {
                return count;
            }
        }
        0
    }

    /// Q630: an NPC's line is cut on the viewer's side exactly as a viewer's own
    /// is — `ChatModule.DeliverChatToAvatars` keeps the first 1000 UTF-16 code
    /// units past 1100 (260–261), and `publish_agent` reaches the same
    /// `cut_message` — and no listen can ever see such a line. A message past
    /// 1100 UTF-16 code units is necessarily past 1024 UTF-8 bytes, one byte per
    /// code unit at most, and `ListenManager::deliver_chat` drops a longer line
    /// at `script.listen-text-bytes` before its filters (`PhloxListenManager`
    /// itself cuts nothing, 485–583, so the drop is Ferroan's bound and not the
    /// pin's). The two bounds interlock and this is the seam: a port that
    /// dropped the cut from `publish_agent`, or that let a long line through to
    /// the listens, fails here.
    #[test]
    fn an_npc_line_past_1100_utf16_units_is_cut_for_the_viewer_and_reaches_no_listen() {
        // The interlock is arithmetic, not luck, and the compile-time tie keeps
        // it so: were the listen bound ever to reach the cut's trigger, a line
        // could be cut for a viewer and still delivered to a listen.
        const _: () = assert!(ferroan_scripting::LISTEN_TEXT_BYTES < 1100);
        let hub = RegionChat::new();
        let npc = Uuid::from_u128(63113);
        let viewer = Uuid::from_u128(63114);
        let mut seat = hub.seat(viewer, "Test User".to_string());
        let (mut router, item, host) = listening_router(0);

        let here = places(&[
            (npc, [0.0, 0.0, 0.0]),
            (viewer, [0.0, 0.0, 0.0]),
            (host, [0.0, 0.0, 0.0]),
        ]);
        // 1101 one-byte characters are 1101 UTF-16 code units, one past the
        // cut's trigger, so the pin keeps the first 1000 of them — and 1101
        // bytes, past the listen's 1024.
        let long = "c".repeat(1101);
        let chat = npc_chat(
            ferroan_scene::npc::NpcChatKind::Shout,
            0,
            "Speaker Npc",
            npc,
            [0.0; 3],
            &long,
        );
        let before = limit_hits("script.listen-text-bytes", "drop");
        deliver_npc_chat(&hub.audience(), &here, &mut router, &chat);

        let bound = seat.rx.try_recv().expect("the viewer heard it");
        let ViewerBound::Chat(packet) = bound else {
            panic!("expected chat, got {bound:?}")
        };
        assert_eq!(
            packet.chat_data.message,
            str_field(&"c".repeat(1000)),
            "the viewer's packet carries the cut line"
        );

        assert!(
            router.take(item).is_none(),
            "the line is past the listen's text bound and reaches no listen"
        );
        let after = limit_hits("script.listen-text-bytes", "drop");
        assert!(
            after > before,
            "the drop left no readout: {before} -> {after}"
        );
    }

    /// Q630: the NPC's whisper, say and shout each stop at their own squared
    /// range for a viewer, and a speaker exactly at the range is served —
    /// `ChatModule.TrySendChatMessage` refuses on `maxDistSQ < DistanceSquared`
    /// (451), so equality delivers.
    #[test]
    fn an_npc_whisper_say_and_shout_stop_at_their_squared_distances() {
        let cases = [
            (
                ferroan_scene::npc::NpcChatKind::Whisper,
                WHISPER,
                10.0f32,
                10.5f32,
            ),
            (ferroan_scene::npc::NpcChatKind::Say, SAY, 20.0, 20.5),
            (ferroan_scene::npc::NpcChatKind::Shout, SHOUT, 100.0, 100.5),
        ];
        for (kind, chat_type, inside, outside) in cases {
            let hub = RegionChat::new();
            let npc = Uuid::from_u128(63104);
            let viewer = Uuid::from_u128(63105);
            let mut seat = hub.seat(viewer, "Test User".to_string());
            let (mut router, item, host) = listening_router(0);
            // The listening prim sits at the speaker, so it is inside every
            // range and the distances walked here are the viewer's.
            let near = places(&[
                (npc, [0.0; 3]),
                (viewer, [inside, 0.0, 0.0]),
                (host, [0.0; 3]),
            ]);
            deliver_npc_chat(
                &hub.audience(),
                &near,
                &mut router,
                &npc_chat(kind, 0, "Speaker Npc", npc, [0.0; 3], "near"),
            );
            assert_eq!(
                chat_of(&take(&mut seat.rx)).len(),
                1,
                "{chat_type}: a viewer at {inside} m is inside the range"
            );
            assert!(
                router.take(item).is_some(),
                "{chat_type}: a listen at the speaker is inside the range"
            );

            let far = places(&[
                (npc, [0.0; 3]),
                (viewer, [outside, 0.0, 0.0]),
                (host, [0.0; 3]),
            ]);
            deliver_npc_chat(
                &hub.audience(),
                &far,
                &mut router,
                &npc_chat(kind, 0, "Speaker Npc", npc, [0.0; 3], "far"),
            );
            assert!(
                take(&mut seat.rx).is_empty(),
                "{chat_type}: a viewer at {outside} m is outside the range"
            );
            assert!(
                router.take(item).is_some(),
                "{chat_type}: the listen at the speaker is inside every range"
            );
        }
    }

    /// Q630: a channel other than 0 or the debug channel reaches no viewer
    /// (`ChatModule.cs` 167) and does reach a listen on that channel, which is
    /// the row's "every channel reaches a script listen".
    #[test]
    fn an_npc_line_on_a_nonzero_channel_reaches_a_listen_and_no_viewer() {
        let hub = RegionChat::new();
        let npc = Uuid::from_u128(63106);
        let viewer = Uuid::from_u128(63107);
        let mut seat = hub.seat(viewer, "Test User".to_string());
        let (mut router, item, host) = listening_router(3);
        let here = places(&[
            (npc, [0.0; 3]),
            (viewer, [1.0, 0.0, 0.0]),
            (host, [1.0, 0.0, 0.0]),
        ]);

        for kind in [
            ferroan_scene::npc::NpcChatKind::Whisper,
            ferroan_scene::npc::NpcChatKind::Say,
            ferroan_scene::npc::NpcChatKind::Shout,
        ] {
            deliver_npc_chat(
                &hub.audience(),
                &here,
                &mut router,
                &npc_chat(kind, 3, "Speaker Npc", npc, [0.0; 3], "private"),
            );
            assert!(
                take(&mut seat.rx).is_empty(),
                "{kind:?}: channel 3 reaches no viewer"
            );
            let event = router
                .take(item)
                .unwrap_or_else(|| panic!("{kind:?}: the listen on channel 3 heard it"));
            assert_eq!(event.channel, 3);
            assert_eq!(event.message, "private");
            assert_eq!(event.name, "Speaker Npc");
            assert_eq!(event.key, npc.to_string());
        }

        // A listen on another channel hears nothing, so the channel is the
        // filter and not the type.
        let (mut other, other_item, other_host) = listening_router(4);
        let here = places(&[(npc, [0.0; 3]), (other_host, [0.0; 3])]);
        deliver_npc_chat(
            &hub.audience(),
            &here,
            &mut other,
            &npc_chat(
                ferroan_scene::npc::NpcChatKind::Say,
                3,
                "Speaker Npc",
                npc,
                [0.0; 3],
                "x",
            ),
        );
        assert!(other.take(other_item).is_none(), "channel 4 hears nothing");
    }

    /// Q630: a broadcast is `ChatTypeEnum.Broadcast` (0xFF) on channel 0.
    /// `ChatModule`'s distance switch has no case for it, so `maxDistSQ` stays
    /// `-1f` (440–443) and every viewer hears it whatever the distance;
    /// `PhloxListenManager`'s `default: return` (508) means no listen does.
    #[test]
    fn an_npc_broadcast_reaches_every_viewer_and_no_listen() {
        let hub = RegionChat::new();
        let npc = Uuid::from_u128(63108);
        let near = Uuid::from_u128(63109);
        let far = Uuid::from_u128(63110);
        let mut near_seat = hub.seat(near, "Near User".to_string());
        let mut far_seat = hub.seat(far, "Far User".to_string());
        let (mut router, item, host) = listening_router(0);
        let here = places(&[
            (npc, [0.0; 3]),
            (near, [1.0, 0.0, 0.0]),
            (far, [500.0, 500.0, 0.0]),
            (host, [0.0; 3]),
        ]);

        deliver_npc_chat(
            &hub.audience(),
            &here,
            &mut router,
            &npc_chat(
                ferroan_scene::npc::NpcChatKind::Broadcast,
                0,
                "Speaker Npc",
                npc,
                [0.0; 3],
                "region",
            ),
        );

        for (name, seat) in [("near", &mut near_seat), ("far", &mut far_seat)] {
            let bound = seat
                .rx
                .try_recv()
                .unwrap_or_else(|_| panic!("{name} heard it"));
            let ViewerBound::Chat(packet) = bound else {
                panic!("{name}: expected chat")
            };
            assert_eq!(
                packet.chat_data.chat_type, 0xFF,
                "{name}: the type is Broadcast"
            );
            assert_eq!(field_str(&packet.chat_data.message), "region", "{name}");
            assert_eq!(packet.chat_data.source_id, npc, "{name}: the source");
        }
        assert!(
            router.take(item).is_none(),
            "no listen hears a broadcast, as Phlox's default does"
        );
    }

    /// Q630: the debug channel. `ChatModule` triggers the script engines first
    /// (164) and rewrites the type to `DebugChannel` only inside
    /// `DeliverChatToAvatars` (212), so a viewer's packet carries 6 with no
    /// distance test while the listen still hears the type that was spoken.
    #[test]
    fn a_debug_channel_npc_line_rewrites_the_viewers_type_and_keeps_the_listens() {
        let hub = RegionChat::new();
        let npc = Uuid::from_u128(63111);
        let far = Uuid::from_u128(63112);
        let mut far_seat = hub.seat(far, "Far User".to_string());
        let (mut router, item, host) = listening_router(i32::MAX);
        // The viewer is far, outside every range; the listening prim sits
        // at the speaker, inside the whisper one.
        let here = places(&[(npc, [0.0; 3]), (far, [500.0, 0.0, 0.0]), (host, [0.0; 3])]);

        deliver_npc_chat(
            &hub.audience(),
            &here,
            &mut router,
            &npc_chat(
                ferroan_scene::npc::NpcChatKind::Whisper,
                DEBUG_CHANNEL,
                "Speaker Npc",
                npc,
                [0.0; 3],
                "debug",
            ),
        );

        let bound = far_seat.rx.try_recv().expect("the far viewer heard it");
        let ViewerBound::Chat(packet) = bound else {
            panic!("expected chat")
        };
        assert_eq!(
            packet.chat_data.chat_type, DEBUG_CHAT_TYPE,
            "the packet carries the rewritten type"
        );
        assert_eq!(field_str(&packet.chat_data.message), "debug");

        // The listen is on the debug channel too, and hears a whisper: the
        // spoken type, not the rewritten one, because the engines ran first.
        let event = router.take(item).expect("the listen heard it");
        assert_eq!(event.channel, i32::MAX);
        assert_eq!(event.message, "debug");
    }

    #[test]
    fn debug_channel_converts_a_whisper_to_type_six_across_the_region() {
        let (hub, mut speaker, mut listener, from, to) = seat_pair();
        let far = places(&[(from, [0.0; 3]), (to, [250.0, 250.0, 0.0])]);
        hub.audience()
            .publish(from, WHISPER, i32::MAX, "debug", &far);
        for seat in [&mut speaker, &mut listener] {
            let ViewerBound::Chat(chat) = seat.rx.try_recv().unwrap() else {
                panic!("expected chat")
            };
            assert_eq!(chat.chat_data.chat_type, 6);
            assert_eq!(chat.chat_data.source_type, SOURCE_AGENT);
            assert_eq!(chat.chat_data.source_id, from);
            assert_eq!(chat.chat_data.owner_id, from);
            assert_eq!(field_str(&chat.chat_data.message), "debug");
        }
    }

    #[test]
    fn a_reconnected_listener_does_not_inherit_a_line_waiting_for_positions() {
        let (hub, _speaker, listener, from, to) = seat_pair();
        let audience = hub.audience();
        let here = places(&[(from, [0.0; 3]), (to, [0.0; 3])]);
        drop(listener);
        let mut replacement = hub.seat(to, "Chat Bot".into());
        audience.publish(from, SAY, 0, "before reconnect", &here);
        hub.audience()
            .publish(from, SAY, 0, "after reconnect", &here);
        let items = take(&mut replacement.rx);
        let heard = chat_of(&items);
        assert_eq!(heard.len(), 1);
        assert_eq!(field_str(&heard[0].chat_data.message), "after reconnect");
    }

    #[test]
    fn a_message_longer_than_1100_utf16_units_is_cut_to_1000() {
        let (hub, mut speaker, mut listener, speaker_id, listener_id) = seat_pair();
        let here = places(&[
            (speaker_id, [0.0, 0.0, 0.0]),
            (listener_id, [0.0, 0.0, 0.0]),
        ]);
        let kept = "a".repeat(1100);
        hub.audience().publish(speaker_id, SAY, 0, &kept, &here);
        let kept_items = take(&mut listener.rx);
        let heard = chat_of(&kept_items);
        assert_eq!(heard[0].chat_data.message, str_field(&"a".repeat(1023)));
        let _ = take(&mut speaker.rx);
        let long = "b".repeat(1101);
        hub.audience().publish(speaker_id, SAY, 0, &long, &here);
        let cut_items = take(&mut listener.rx);
        let heard = chat_of(&cut_items);
        assert_eq!(heard[0].chat_data.message, str_field(&"b".repeat(1000)));
    }

    #[test]
    fn multibyte_chat_ends_at_a_utf8_boundary_before_the_nul() {
        let prefix = format!("{}a", "界".repeat(340));
        let message = format!("{prefix}界");
        let packet = chat_packet(Uuid::nil(), "Test User", [0.0; 3], SAY, &message);
        assert_eq!(packet.chat_data.message, str_field(&prefix));
    }

    #[test]
    fn empty_typing_messages_have_zero_wire_length() {
        for kind in [START_TYPING, STOP_TYPING] {
            let packet = chat_packet(Uuid::nil(), "Test User", [0.0; 3], kind, "");
            assert!(packet.chat_data.message.is_empty());
        }
    }

    #[test]
    fn a_full_chat_queue_reports_the_drop_only_for_that_viewer() {
        let (hub, mut speaker, mut listener, from, to) = seat_pair();
        let here = places(&[(from, [0.0; 3]), (to, [0.0; 3])]);
        let audience = hub.audience();
        for _ in 0..OUTBOUND_QUEUE {
            audience.publish(from, SAY, 0, "queued", &here);
            speaker.rx.try_recv().unwrap();
        }
        audience.publish(from, SAY, 0, "overflow", &here);
        let delivered = take(&mut speaker.rx);
        assert_eq!(chat_of(&delivered)[0].chat_data.message, b"overflow\0");
        let queued = take(&mut listener.rx);
        assert_eq!(queued.len(), OUTBOUND_QUEUE);
        assert!(
            chat_of(&queued)
                .iter()
                .all(|p| p.chat_data.message == b"queued\0")
        );
        assert!(
            ferroan_diag::metrics().lines().any(|line| line
                == r#"ferroan_limit_hits_total{limit="client.chat-queue",action="drop"} 1"#)
        );
    }

    /// F002: the generated test held the seat map's lock across
    /// `hub.audience()`, which locks the same mutex. A `std` `Mutex` is not
    /// reentrant, so that closure blocked forever before it reached
    /// `publish`; the input bytes never ran. `publish` completes on the
    /// finding's input through the normal seat API.
    ///
    /// The outbound assertion follows the viewer path: `field_str` stops at
    /// the first NUL, so the finding's message field decodes to the empty
    /// text, and the empty text publishes a zero-byte message field. Pin9
    /// writes the same zero bytes from the other direction: its inbound
    /// `BytesToString` (LLClientView.cs:9077) yields a string whose first
    /// character is the NUL, and `StringToBytes1024` in `SendChatMessage`
    /// (LLClientView.cs:1137) breaks at that first NUL character, so the
    /// length is 0 and the field carries no message bytes (probe: the f002
    /// chain, BytesToString -> StringToBytes1024, length 0). The lossy
    /// decode of the saved bytes is not what the viewer path publishes.
    #[test]
    fn f002_chat_publish() {
        let input = [0x00u8, 0x00, 0xb7, 0xb7];
        // The viewer path decodes the packet's message field with field_str.
        let text = field_str(&input);
        assert!(
            text.is_empty(),
            "the leading NUL decodes to empty: {text:?}"
        );
        let (hub, mut speaker, mut listener, from, to) = seat_pair();
        let here = places(&[(from, [0.0; 3]), (to, [0.0; 3])]);
        hub.audience().publish(from, SAY, 0, &text, &here);
        for rx in [&mut speaker.rx, &mut listener.rx] {
            let items = take(rx);
            let heard = chat_of(&items);
            assert_eq!(heard.len(), 1);
            assert!(heard[0].chat_data.message.is_empty());
        }
        // The seat map's lock is module-private and no caller holds it across
        // `audience()`. This shows why holding it there would block.
        let _seats = hub.hub.seats.lock().unwrap();
        assert!(matches!(
            hub.hub.seats.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
    }

    #[test]
    fn a_frozen_sender_is_alerted_only_for_real_chat() {
        let (hub, mut speaker, mut listener, speaker_id, listener_id) = seat_pair();
        let here = places(&[
            (speaker_id, [0.0, 0.0, 0.0]),
            (listener_id, [0.0, 0.0, 0.0]),
        ]);
        hub.freeze(speaker_id, true);
        hub.audience().publish(speaker_id, SAY, 0, "hello", &here);
        let own = take(&mut speaker.rx);
        assert!(chat_of(&own).is_empty());
        let alerts = alerts_of(&own);
        assert_eq!(alerts.len(), 1);
        assert!(!alerts[0].alert_data.modal);
        assert_eq!(alerts[0].agent_data.agent_id, speaker_id);
        assert_eq!(
            field_str(&alerts[0].alert_data.message),
            "/You may not talk as you are frozen."
        );
        assert!(take(&mut listener.rx).is_empty());
        hub.audience()
            .publish(speaker_id, START_TYPING, 0, "", &here);
        hub.audience()
            .publish(speaker_id, STOP_TYPING, 0, "", &here);
        assert!(take(&mut speaker.rx).is_empty());
        assert!(take(&mut listener.rx).is_empty());
        hub.freeze(speaker_id, false);
        hub.audience().publish(speaker_id, SAY, 0, "after", &here);
        assert_eq!(chat_of(&take(&mut listener.rx)).len(), 1);
        assert!(alerts_of(&take(&mut speaker.rx)).is_empty());
    }

    #[tokio::test]
    async fn an_object_say_reaches_the_near_viewer_as_the_pin_packet() {
        let lsl = include_bytes!("../../../fixtures/script-default/lsl.txt");
        let source = Uuid::from_u128(0x1111);
        let owner = Uuid::from_u128(0x2222);
        let prim_at = [12.5_f32, 40.0, 23.0];
        let mut root = ferroan_scene::blank_part();
        root.uuid = source;
        root.name = "Prim".to_owned();
        root.owner_id = owner;
        root.group_position = prim_at;
        root.offset = [3.0, 0.0, 0.0];
        let frame = ferroan_scene::TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
        )
        .unwrap();
        let near_id = Uuid::from_u128(0x3333);
        let far_id = Uuid::from_u128(0x4444);
        let near_at = [12.5, 50.0, 23.0];
        let far_at = [1.0, 2.0, 3.0];
        let hub = RegionChat::new();
        let mut far = hub.seat(far_id, "Far".to_owned());
        let seated = crate::circuit::SeatedSend::prepare(&hub, near_id, "Near");
        let places = HashMap::from([(near_id, near_at), (far_id, far_at)]);
        let audience = hub.audience();
        let mut router =
            ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits::default());
        let worker = ferroan_scripting::ScriptThread::start().unwrap();
        let script_thread = worker.id();
        let (delivered_tx, delivered_rx) = std::sync::mpsc::channel();
        let (said, ran_on) = worker
            .run_script_with(lsl, true, move |said| {
                let here = std::thread::current().id();
                let message = std::str::from_utf8(&said.message).unwrap_or("");
                let packet = deliver_script_say(
                    &frame,
                    &audience,
                    &places,
                    &mut router,
                    source,
                    said.channel,
                    message,
                );
                let skipped = deliver_script_say(
                    &frame,
                    &audience,
                    &places,
                    &mut router,
                    source,
                    said.channel.saturating_add(1),
                    message,
                );
                let _ = delivered_tx.send((here, packet, skipped));
            })
            .unwrap();
        assert_eq!(ran_on, script_thread);
        assert_ne!(ran_on, std::thread::current().id());
        assert_eq!(said.channel, 0);
        assert_eq!(said.message, b"Script running");
        let (delivered_on, packet, skipped) = delivered_rx.recv().unwrap();
        assert_eq!(delivered_on, script_thread);
        let packet = packet.unwrap().unwrap();
        assert_eq!(packet.chat_data.position, Vec3::from_array(prim_at));
        assert_ne!(packet.chat_data.position, Vec3::from_array(near_at));
        assert_eq!(packet.chat_data.source_id, source);
        assert_eq!(packet.chat_data.owner_id, owner);
        assert_eq!(packet.chat_data.source_type, 2);
        assert!(skipped.unwrap().is_none());
        assert!(take(&mut far.rx).is_empty());
        let sent = seated.datagrams().await;
        let expected = include_bytes!("../../../fixtures/object-say/packet.bin");
        assert_eq!(sent, [expected.to_vec()]);
        let raw = &sent[0];
        const {
            assert!(!ChatFromSimulator::ZEROCODED);
        };
        assert_eq!(raw[0] & ferroan_protocol::PacketFlags::ZEROCODED, 0);
        assert!((raw[0] & 0x40) != 0);
        assert!(take(&mut far.rx).is_empty());
    }

    /// P4.7's channel-0 delivery into the listener: the default script's say
    /// reaches an in-range listener's queue and the viewer's circuit alike,
    /// the listener hears the same name and API-cut text the packet carries,
    /// and a listener exactly at the 20 m say range hears nothing. The
    /// event carries the four arguments the P4.19c recording's listen lines
    /// carry: channel, speaker name, speaker key and message. The say runs
    /// and the delivery crosses on the script thread (D6).
    #[tokio::test]
    async fn the_channel_zero_say_reaches_the_listener_and_the_viewer() {
        let lsl = include_bytes!("../../../fixtures/script-default/lsl.txt");
        let source = Uuid::from_u128(0x1111);
        let owner = Uuid::from_u128(0x2222);
        let prim_at = [12.5_f32, 40.0, 23.0];
        let mut root = ferroan_scene::blank_part();
        root.uuid = source;
        root.name = "Prim".to_owned();
        root.owner_id = owner;
        root.group_position = prim_at;
        let frame = ferroan_scene::TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
        )
        .unwrap();
        // The viewer 5 m away, a listener prim 10 m away and a listener prim
        // exactly at the 20 m say range.
        let near_id = Uuid::from_u128(0x3333);
        let near_at = [12.5, 45.0, 23.0];
        let inside_prim = Uuid::from_u128(0x7771);
        let inside_at = [12.5, 50.0, 23.0];
        let edge_prim = Uuid::from_u128(0x7772);
        let edge_at = [12.5, 60.0, 23.0];
        let hub = RegionChat::new();
        let mut near = hub.seat(near_id, "Near".to_owned());
        let places = HashMap::from([
            (near_id, near_at),
            (inside_prim, inside_at),
            (edge_prim, edge_at),
            (source, prim_at),
        ]);
        let audience = hub.audience();
        // The shipped settings: 64 per script and 1000 per region
        // (RegionServerDefaults.ini 2180 and 2184), the rate default and
        // the 10, 20, 100 ranges.
        let mut router = ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits {
            max_listens_per_script: 64,
            ..Default::default()
        });
        let inside_item = Uuid::from_u128(0x8801);
        let edge_item = Uuid::from_u128(0x8802);
        assert!(router.add(inside_item, inside_prim, 0, "", Uuid::nil(), "") > 0);
        assert!(router.add(edge_item, edge_prim, 0, "", Uuid::nil(), "") > 0);
        let worker = ferroan_scripting::ScriptThread::start().unwrap();
        let script_thread = worker.id();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let (_, ran_on) = worker
            .run_script_with(lsl, true, move |said| {
                let message = std::str::from_utf8(&said.message).unwrap_or("");
                let packet = deliver_script_say(
                    &frame,
                    &audience,
                    &places,
                    &mut router,
                    source,
                    said.channel,
                    message,
                );
                let _ = done_tx.send((std::thread::current().id(), packet, router));
            })
            .unwrap();
        assert_eq!(ran_on, script_thread);
        let (delivered_on, packet, mut router) = done_rx.recv().unwrap();
        assert_eq!(
            delivered_on, script_thread,
            "the say did not cross on the script thread"
        );
        let packet = packet.unwrap().unwrap();
        // The viewer heard it: the same packet the circuit queues.
        let near_items = take(&mut near.rx);
        let heard = chat_of(&near_items);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0], &packet);
        // The in-range listener's queue holds the say as a listen event.
        assert_eq!(router.queue_len(inside_item), 1);
        let event = router
            .take(inside_item)
            .expect("the listener queued nothing");
        assert_eq!(event.item, inside_item);
        assert_eq!(event.channel, 0);
        assert_eq!(event.name, "Prim");
        assert_eq!(event.key, source.to_string());
        assert_eq!(event.message, "Script running");
        assert!(router.take(inside_item).is_none());
        // The listener exactly at the say range heard nothing.
        assert_eq!(router.queue_len(edge_item), 0);
        assert!(router.take(edge_item).is_none());
    }

    /// The shipped settings refuse the 65th registration: 64 listens per
    /// script as `RegionServerDefaults.ini` 2184 sets, and the 65th returns
    /// -1 with the readout, as the recording's fill scripts met it.
    #[test]
    fn the_shipped_settings_refuse_the_65th_registration() {
        let mut router = ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits {
            max_listens_per_script: 64,
            ..Default::default()
        });
        let item = Uuid::from_u128(0x8803);
        let host = Uuid::from_u128(0x8804);
        for channel in 1..=64 {
            assert!(
                router.add(item, host, channel, "", Uuid::nil(), "") > 0,
                "channel {channel} was refused"
            );
        }
        assert_eq!(router.add(item, host, 65, "", Uuid::nil(), ""), -1);
        assert!(
            ferroan_diag::metrics().lines().any(|line| line
                .starts_with(r#"ferroan_limit_hits_total{limit="script.listen-per-script""#)),
            "the refusal left no readout"
        );
    }

    /// One `chat` line of `fixtures/script-oracle/default.txt`: what the
    /// pin's `ChatModule` passed to a viewer's `SendChatMessage`.
    #[derive(Debug, PartialEq)]
    struct RecordedChat {
        chat_type: u8,
        source_type: u8,
        audible: u8,
        from: Uuid,
        owner: Uuid,
        at: [f32; 3],
        name: Vec<u8>,
        message: Vec<u8>,
    }

    #[derive(Default)]
    struct DefaultRecording {
        script: String,
        prim: Option<(String, Uuid, Uuid, [f32; 3])>,
        viewers: Vec<(String, Uuid, [f32; 3])>,
        events: Vec<String>,
        said: Vec<(i32, Vec<u8>)>,
        chat: Vec<(String, RecordedChat)>,
        packets: Vec<(String, Vec<u8>)>,
        queue: Option<usize>,
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert_eq!(text.len() % 2, 0, "odd hex {text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        hex(&Sha256::digest(bytes))
    }

    fn vec3(words: &[&str]) -> [f32; 3] {
        [
            words[0].parse().unwrap(),
            words[1].parse().unwrap(),
            words[2].parse().unwrap(),
        ]
    }

    fn parse_default_recording(text: &str) -> DefaultRecording {
        let mut out = DefaultRecording::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin" | "engine", _] => {}
                ["script", digest] => out.script = (*digest).to_owned(),
                ["prim", name, id, "owner", owner, "at", at @ ..] => {
                    out.prim = Some((
                        (*name).to_owned(),
                        id.parse().unwrap(),
                        owner.parse().unwrap(),
                        vec3(at),
                    ));
                }
                ["viewer", which, id, "at", at @ ..] => {
                    out.viewers
                        .push(((*which).to_owned(), id.parse().unwrap(), vec3(at)));
                }
                ["event", kind, outcome] => out.events.push(format!("{kind} {outcome}")),
                ["said", channel, message] => {
                    out.said.push((channel.parse().unwrap(), unhex(message)));
                }
                [
                    "chat",
                    which,
                    "type",
                    chat_type,
                    "source",
                    source_type,
                    "audible",
                    audible,
                    "from",
                    from,
                    "owner",
                    owner,
                    "at",
                    x,
                    y,
                    z,
                    "name",
                    name,
                    "message",
                    message,
                ] => out.chat.push((
                    (*which).to_owned(),
                    RecordedChat {
                        chat_type: chat_type.parse().unwrap(),
                        source_type: source_type.parse().unwrap(),
                        audible: audible.parse().unwrap(),
                        from: from.parse().unwrap(),
                        owner: owner.parse().unwrap(),
                        at: vec3(&[x, y, z]),
                        name: unhex(name),
                        message: unhex(message),
                    },
                )),
                ["packet", which, datagram] => {
                    out.packets.push(((*which).to_owned(), unhex(datagram)));
                }
                ["queue", count] => out.queue = Some(count.parse().unwrap()),
                _ => panic!("unknown line in default.txt: {line}"),
            }
        }
        out
    }

    /// P4.1d against the Phlox recording (P4.19, `tools/script-oracle`): the
    /// default script runs on a real Phlox engine, the pin's `ChatModule`
    /// hands each viewer its `SendChatMessage` call, and the pin's
    /// `LLClientView.SendChatMessage` turns that call into a datagram. The
    /// prim, its owner and the viewers come from that file. The Rust path runs
    /// the same source and delivers the say. The viewer that heard it must get
    /// the pin's whole delivery, the same number of datagrams in the same
    /// order and each byte for byte, and every other viewer nothing.
    #[tokio::test]
    async fn the_default_script_matches_the_phlox_recording() {
        let text = include_str!("../../../fixtures/script-oracle/default.txt");
        // The digest is this set's own (`default.sha256`, written by the oracle
        // beside the recording), so no other set's files are joined here.
        let digest = include_str!("../../../fixtures/script-oracle/default.sha256");
        assert_eq!(sha256_hex(text.as_bytes()), digest.trim());
        let lsl = include_bytes!("../../../fixtures/script-default/lsl.txt");
        let recording = parse_default_recording(text);
        assert_eq!(recording.script, sha256_hex(lsl));
        // `run_script_with` runs state_entry and nothing else; the pin ran the same one event.
        assert_eq!(recording.events, ["STATE_ENTRY ran"]);
        assert_eq!(recording.queue, Some(0));

        let (name, source, owner, prim_at) = recording.prim.clone().unwrap();
        // Every SendChatMessage call the pin made has its datagram beside it,
        // and the recording has one viewer hearing the say once.
        for (which, _, _) in &recording.viewers {
            let calls = recording.chat.iter().filter(|(to, _)| to == which).count();
            let sent = recording
                .packets
                .iter()
                .filter(|(to, _)| to == which)
                .count();
            assert_eq!(calls, sent, "viewer {which}");
        }
        assert_eq!(recording.chat.len(), 1);
        assert_eq!(recording.packets.len(), 1);
        let (heard_by, call) = &recording.chat[0];
        assert_eq!(&recording.packets[0].0, heard_by);
        assert_eq!(
            (call.chat_type, call.source_type, call.audible),
            (SAY, 2, AUDIBLE_FULLY)
        );
        assert_eq!((call.from, call.owner, call.at), (source, owner, prim_at));
        assert_eq!(call.name, name.as_bytes());

        let mut root = ferroan_scene::blank_part();
        root.uuid = source;
        root.name = name;
        root.owner_id = owner;
        root.group_position = prim_at;
        let frame = ferroan_scene::TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
        )
        .unwrap();
        let hub = RegionChat::new();
        let mut seated = None;
        let mut quiet: Vec<(String, ChatSeat)> = Vec::new();
        for (which, id, _) in &recording.viewers {
            if which == heard_by {
                seated = Some(crate::circuit::SeatedSend::prepare(&hub, *id, which));
            } else {
                quiet.push((which.clone(), hub.seat(*id, which.clone())));
            }
        }
        let seated = seated.unwrap();
        assert_eq!(quiet.len(), 1);
        let places: HashMap<Uuid, [f32; 3]> = recording
            .viewers
            .iter()
            .map(|(_, id, at)| (*id, *at))
            .collect();
        let audience = hub.audience();
        let mut router =
            ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits::default());
        let worker = ferroan_scripting::ScriptThread::start().unwrap();
        let (said, _) = worker
            .run_script_with(lsl, true, move |said| {
                let message = std::str::from_utf8(&said.message).unwrap_or("");
                let packet = deliver_script_say(
                    &frame,
                    &audience,
                    &places,
                    &mut router,
                    source,
                    said.channel,
                    message,
                );
                assert!(packet.unwrap().is_some());
            })
            .unwrap();
        assert_eq!(recording.said, [(said.channel, said.message.clone())]);
        assert_eq!(call.message, said.message);

        // The whole near-viewer delivery: as many datagrams as the pin sent
        // that viewer, each byte for byte, in order.
        let got: Vec<String> = seated
            .datagrams()
            .await
            .iter()
            .map(|raw| hex(raw))
            .collect();
        let want: Vec<String> = recording
            .packets
            .iter()
            .filter(|(to, _)| to == heard_by)
            .map(|(_, raw)| hex(raw))
            .collect();
        assert_eq!(got, want, "viewer {heard_by}");
        for (which, seat) in &mut quiet {
            assert!(take(&mut seat.rx).is_empty(), "viewer {which}");
        }
    }

    /// The fresh region start delivers its says before any viewer circuit
    /// exists: the empty audience still builds the prim's packet through
    /// the object-say path, carrying the source prim, and queues it
    /// nowhere. A channel other than 0 is not a viewer packet.
    #[tokio::test]
    async fn an_empty_audience_builds_the_start_packet_and_queues_nothing() {
        let source = Uuid::from_u128(0x5555);
        let owner = Uuid::from_u128(0x6666);
        let prim_at = [1.0_f32, 2.0, 3.0];
        let mut root = ferroan_scene::blank_part();
        root.uuid = source;
        root.name = "StartPrim".to_owned();
        root.owner_id = owner;
        root.group_position = prim_at;
        let frame = ferroan_scene::TerrainFrame::with_objects(
            None,
            Arc::new(vec![ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
        )
        .unwrap();
        // The listen router holds no registrations, so the channel-0 say
        // reaches no listener and the viewer assertions below are unchanged.
        let mut router =
            ferroan_scripting::ListenRouter::new(ferroan_scripting::ListenLimits::default());
        let packet = deliver_script_say(
            &frame,
            &ChatAudience::empty(),
            &HashMap::new(),
            &mut router,
            source,
            0,
            "entered",
        )
        .unwrap()
        .unwrap();
        assert_eq!(packet.chat_data.source_id, source);
        assert_eq!(packet.chat_data.owner_id, owner);
        assert_eq!(packet.chat_data.source_type, 2);
        assert_eq!(packet.chat_data.chat_type, 1);
        assert_eq!(packet.chat_data.position, Vec3::from_array(prim_at));
        // The wire form is NUL-terminated, as `message_field` writes it.
        assert_eq!(packet.chat_data.message, b"entered\0");
        assert!(
            deliver_script_say(
                &frame,
                &ChatAudience::empty(),
                &HashMap::new(),
                &mut router,
                source,
                1,
                "entered",
            )
            .unwrap()
            .is_none()
        );
    }
}
