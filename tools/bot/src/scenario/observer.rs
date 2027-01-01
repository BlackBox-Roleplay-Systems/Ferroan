// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! One viewer circuit observing a known peer. Pin8 LLClientView sends a full
//! UUID and local ID in CreateAvatarUpdateBlock, only a local ID in a terse
//! update or kill, and the source UUID in SendAnimations.

use super::{STEP, Session, world};
use ferroan_protocol::msgs::{
    AvatarAnimation, AvatarAppearance, CoarseLocationUpdate, UUIDNameReply,
};
use ferroan_protocol::{IncomingPacket, Msg};
use glam::Vec3;
use std::future::Future;
use std::time::Instant;
use uuid::Uuid;

pub(super) struct ObserverSession {
    pub(super) session: Session,
    pub(super) seen: ObservedAvatar,
    peer: Uuid,
}

impl ObserverSession {
    pub(super) fn new(session: Session, peer: Uuid) -> Self {
        Self {
            session,
            peer,
            seen: ObservedAvatar::default(),
        }
    }

    /// The parcel-hide border walk: the walk-in show re-adds the killed
    /// peer with its same local id (`p.SendViewTo(this)` after
    /// `p.SendKillTo(this)`, `ScenePresence.cs` 7562 and 7581 — the viewer
    /// drops the avatar on the kill and re-creates it on the full update).
    /// This session's after-kill guards step aside for that; the capture
    /// comparison still pins the packet counts and bodies.
    pub(super) fn reshowing(session: Session, peer: Uuid) -> Self {
        Self {
            session,
            peer,
            seen: ObservedAvatar {
                allow_reappear: true,
                ..ObservedAvatar::default()
            },
        }
    }

    pub(super) async fn step(&mut self) -> Result<(), String> {
        self.session.drive(STEP).await.map_err(|e| e.to_string())?;
        self.seen.note(&mut self.session, self.peer)
    }

    /// Q830: keep a sample of the peer's pose for the comparator's file.
    ///
    /// Armed rather than always on, because the samples are bounded and a long
    /// scenario's terse updates would reach the bound and report a limit hit
    /// that means nothing. [`super::physics_course`] arms it; every other
    /// scenario leaves [`ObservedAvatar::pose_samples`] at `None` and pays no
    /// second decode for a packet.
    pub(super) fn sample_poses(&mut self) {
        self.seen.pose_samples = Some(PoseSamples::new());
    }

    /// Keep acknowledging traffic and recording the peer while it logs in or out.
    pub(super) async fn during<T>(
        &mut self,
        action: impl Future<Output = T>,
    ) -> (T, Result<(), String>) {
        tokio::pin!(action);
        loop {
            tokio::select! {
                result = &mut action => return (result, Ok(())),
                step = self.step() => if let Err(error) = step {
                    // The other circuit must finish its login or logout.
                    return (action.await, Err(error));
                },
            }
        }
    }
}

use crate::session::OBSERVER_HISTORY as HISTORY;

fn remember<T>(history: &mut Vec<T>, entry: T) -> Result<(), String> {
    if history.len() >= HISTORY {
        ferroan_diag::refuse(
            ferroan_diag::BOT_OBSERVER_HISTORY,
            ferroan_diag::Kind::Hard,
            HISTORY as u64,
            history.len() as u64 + 1,
            "bot",
        );
        return Err("observer history is full".into());
    }
    history.push(entry);
    Ok(())
}

/// What one bot has seen of the other avatar, of its own, and on its minimap.
#[derive(Debug, Default)]
pub(super) struct ObservedAvatar {
    /// The local id of the other avatar's full `ObjectUpdate`.
    pub(super) local_id: Option<u32>,
    appearance: bool,
    pub(super) prim_arrival: Option<super::prim_arrival::ObservedPrims>,
    /// Local ids in every `KillObject` this bot received.
    pub(super) killed: Vec<u32>,
    /// Every `UUIDNameReply` block: the id, then the first and last name.
    pub(super) names: Vec<(Uuid, String, String)>,
    /// The other avatar's position in its latest full or terse update.
    pub(super) position: Option<Vec3>,
    /// Latest peer position delivered in an avatar terse block for its known local ID.
    pub(super) peer_terse: Option<Vec3>,
    /// Last animation message for the peer, including animation UUIDs and sequences.
    pub(super) animations: Option<AvatarAnimation>,
    /// Every `AvatarAppearance` received for the peer, in order: the arrival
    /// look and any edit's rebroadcast alike, with the entry the region stored
    /// and sent. The bool above keeps the viewer's own gate on what counts as
    /// *seen*.
    pub(super) appearances: Vec<AvatarAppearance>,
    /// Every animation list received for the peer, in order: each block's
    /// animation and sequence number.
    pub(super) peer_animations: Vec<Vec<(Uuid, i32)>>,
    /// Own validated movement completion, with the landing look direction.
    pub(super) arrival: Option<(Vec3, Vec3)>,
    /// The region handle the arrival reported. The wall approach reads it and no
    /// other scenario does: a same-region request names the region the walker
    /// already stands in, and a mismatched handle is the region's refusal, not
    /// this bot's to guess at. `teleport_scenario` polls its own inbox directly
    /// and stays inert against these fields.
    pub(super) arrival_handle: Option<u64>,
    /// The landing the region answered a same-region request with. Read by the
    /// wall approach only; a `TeleportLocal` on any other session's wire is not
    /// this field's to judge.
    pub(super) landed: Option<Vec3>,
    /// The reason a region refused a same-region request. Read by the wall
    /// approach only.
    pub(super) teleport_failed: Option<String>,
    own_local_id: Option<u32>,
    /// This bot's own position in its latest full or terse update.
    pub(super) own_position: Option<Vec3>,
    /// The latest `CoarseLocationUpdate`.
    pub(super) coarse: Option<CoarseLocationUpdate>,
    /// The walk-in show re-adds the killed peer (see
    /// [`ObserverSession::reshowing`]): the after-kill guards are off.
    allow_reappear: bool,
    /// The other avatar's minimap cells, X and Y, each change in order.
    pub(super) other_cells: Vec<(u8, u8)>,
    /// This bot's own minimap cells, the same way.
    pub(super) own_cells: Vec<(u8, u8)>,
    /// The first malformed minimap update.
    coarse_error: Option<String>,
    /// Q830: the peer's pose, sampled while a scenario asks for samples. `None`
    /// on every scenario but `physics-course`; see
    /// [`ObserverSession::sample_poses`].
    pub(super) pose_samples: Option<PoseSamples>,
}

/// One sample of the peer's pose, as the region broadcast it (Q830).
///
/// Three fields and nothing else, because three are what the comparator reads:
/// the position with Z, the 16 collision-plane bytes exactly as the block
/// carried them, and when the sample was taken. The bytes are not normalised,
/// filtered or rounded on the way out - a region that has not computed a plane
/// sends `Vector4.UnitW` (`LLClientView.cs` 7283 at Pin10 `7dbaf74dd6`), and
/// that pattern of fourteen zero bytes and then `0x80 0x3f`, `w` = 1.0, *is*
/// part of what witnesses who owns the pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PoseSample {
    /// Milliseconds since [`ObserverSession::sample_poses`] armed the sampler,
    /// so a sample lines up with the input script that moved the peer rather
    /// than with a wall clock two runs cannot share.
    pub(super) at_ms: u64,
    /// The peer's position in that block, Z included.
    pub(super) position: Vec3,
    /// The block's collision-plane bytes as they came.
    pub(super) plane: [u8; 16],
}

/// The samples one observing circuit keeps, bounded by
/// [`ferroan_diag::BOT_POSE_SAMPLES`].
#[derive(Debug)]
pub(super) struct PoseSamples {
    /// When the sampler was armed. Every `at_ms` counts from here.
    armed: Instant,
    entries: Vec<PoseSample>,
    /// Samples refused after the bound was reached. Every refusal is counted
    /// through `ferroan_diag` and written into the file's trailer, so the
    /// counter and the file cannot disagree: the bound is soft, so a run that
    /// reaches it still writes what arrived, and the number it lost is the
    /// number the readout has to carry.
    dropped: u64,
}

/// The bound, in samples. Far above what the course's walk reaches and far
/// below what an unbounded list would, so the readout means something.
pub(super) const POSE_SAMPLE_LIMIT: u64 = 4096;

impl PoseSamples {
    fn new() -> Self {
        Self {
            armed: Instant::now(),
            entries: Vec::new(),
            dropped: 0,
        }
    }

    fn take(&mut self, position: Vec3, plane: [u8; 16]) {
        if self.entries.len() >= POSE_SAMPLE_LIMIT as usize {
            self.dropped = self.dropped.saturating_add(1);
            // Every refusal is reported, not only the first one. The file's
            // trailer carries the whole count, so a counter that saw only the
            // first would under-report the bound by exactly the number of
            // samples the run lost - two drops in the file, one in the
            // readout. The helper applies its own suppression to the log line
            // and counts every call, so reporting each one costs a counter
            // increment and not a line per refused sample.
            ferroan_diag::drop_bound(
                ferroan_diag::BOT_POSE_SAMPLES,
                ferroan_diag::Kind::Soft,
                POSE_SAMPLE_LIMIT,
                POSE_SAMPLE_LIMIT + self.dropped,
                "bot",
            );
            return;
        }
        self.entries.push(PoseSample {
            at_ms: u64::try_from(self.armed.elapsed().as_millis()).unwrap_or(u64::MAX),
            position,
            plane,
        });
        // A soft limit's 80 percent line is its own readout: a run approaching
        // the bound says so before it starts refusing, and `observe` warns once
        // per climb and not once per sample.
        ferroan_diag::observe(
            ferroan_diag::BOT_POSE_SAMPLES,
            POSE_SAMPLE_LIMIT,
            self.entries.len() as u64,
            "bot",
        );
    }
}

impl ObservedAvatar {
    pub(super) fn note(&mut self, session: &mut Session, other: Uuid) -> Result<(), String> {
        let me = session.agent().agent_id;
        while let Some(packet) = session.poll_inbox() {
            self.record(&packet, me, other)?;
        }
        for coarse in session.take_coarse() {
            self.note_coarse(me, other, coarse)?;
        }
        Ok(())
    }

    /// Q830: sample the peer's pose out of every avatar block this packet
    /// carries.
    ///
    /// Separate from the two loops in [`Self::record`] rather than folded into
    /// them, because those loops report *failures* - a full update after a
    /// kill, a local id that changed - and a sample is not a failure. A block
    /// belonging to nobody this circuit knows, or carrying no plane, is skipped
    /// in silence. The peer is matched the way `record` matches it: a full
    /// block by its `FullID`, a terse one by the local id a full update
    /// established, because a terse block carries no `FullID` at all.
    fn note_poses(&mut self, packet: &IncomingPacket, other: Uuid) {
        let Some(samples) = self.pose_samples.as_mut() else {
            return;
        };
        for block in world::avatar_planes(packet) {
            let peer = if block.full {
                block.full_id == other
            } else {
                Some(block.local_id) == self.local_id
            };
            if peer {
                samples.take(block.position, block.plane);
            }
        }
    }

    fn record(&mut self, packet: &IncomingPacket, me: Uuid, other: Uuid) -> Result<(), String> {
        if self.pose_samples.is_some() {
            self.note_poses(packet, other);
        }
        if let Some(trace) = &mut self.prim_arrival {
            trace.note(packet)?;
        }
        if world::chat_heard(packet).is_some() {
            return Err("the region sent ChatFromSimulator".to_string());
        }
        // Pin8 LLClientView.SendKillObject removes pending updates for killed IDs.
        let killed_peer = if self.allow_reappear {
            None
        } else {
            self.local_id.filter(|id| self.killed.contains(id))
        };
        for object in world::objects_in(packet) {
            if killed_peer == Some(object.local_id) {
                return Err(format!(
                    "full update after KillObject for peer {}",
                    object.local_id
                ));
            }
            if object.pcode != world::PCODE_AVATAR {
                continue;
            }
            if object.full_id == other {
                match self.local_id {
                    Some(first) if first != object.local_id => {
                        return Err(format!(
                            "peer local id changed from {first} to {}",
                            object.local_id
                        ));
                    }
                    None => self.local_id = Some(object.local_id),
                    _ => {}
                }
                self.position = Some(Vec3::from(object.position));
            } else if object.full_id == me {
                self.own_local_id = Some(object.local_id);
                self.own_position = Some(Vec3::from(object.position));
            }
        }
        for (local_id, avatar, position) in world::terse_in(packet) {
            if killed_peer == Some(local_id) {
                return Err(format!("terse update after KillObject for peer {local_id}"));
            }
            if !avatar {
                continue;
            }
            if Some(local_id) == self.local_id {
                self.peer_terse = Some(position);
                self.position = Some(position);
            } else if Some(local_id) == self.own_local_id {
                self.own_position = Some(position);
            }
        }
        if packet.id == AvatarAppearance::ID
            && let Ok(message) = packet.decode::<AvatarAppearance>()
            && message.sender.id == other
        {
            // A viewer drops an appearance for an avatar it does not know
            // yet: only one after the full update counts toward `seen`.
            // Every appearance for the peer is kept either way — the
            // `set-appearance` scenario reads the entry the region sent.
            let counts = !message.visual_param.is_empty() && self.local_id.is_some();
            remember(&mut self.appearances, message)?;
            if counts {
                self.appearance = true;
            }
        }
        if packet.id == AvatarAnimation::ID {
            let message = packet
                .decode::<AvatarAnimation>()
                .map_err(|e| e.to_string())?;
            if message.sender.id == other {
                let list = message
                    .animation_list
                    .iter()
                    .map(|block| (block.anim_id, block.anim_sequence_id))
                    .collect();
                remember(&mut self.peer_animations, list)?;
                self.animations = Some(message);
            }
        }
        if let Some(pos) = world::movement_position(packet)
            && let Some((look, handle)) = world::movement_look(packet)
        {
            self.arrival = Some((pos, look));
            self.arrival_handle = Some(handle);
        }
        if let Some(position) = world::teleport_landed(packet) {
            self.landed = Some(position);
        }
        if let Some(reason) = world::teleport_failure(packet) {
            self.teleport_failed = Some(reason);
        }
        for id in world::killed(packet) {
            remember(&mut self.killed, id)?;
        }
        if packet.id == UUIDNameReply::ID {
            let reply = packet
                .decode::<UUIDNameReply>()
                .map_err(|_| "a UUIDNameReply did not decode".to_string())?;
            for block in reply.uuid_name_block {
                remember(
                    &mut self.names,
                    (
                        block.id,
                        ferroan_protocol::field_str(&block.first_name),
                        ferroan_protocol::field_str(&block.last_name),
                    ),
                )?;
            }
        }
        Ok(())
    }

    /// `SendCoarseLocationUpdate`: one location per listed agent, this bot's
    /// own index in `You` when it is listed, and `Prey` -1.
    fn note_coarse(
        &mut self,
        me: Uuid,
        other: Uuid,
        coarse: CoarseLocationUpdate,
    ) -> Result<(), String> {
        let agents: Vec<Uuid> = coarse.agent_data.iter().map(|data| data.agent_id).collect();
        let you = agents
            .iter()
            .position(|agent| *agent == me)
            .map_or(-1, |index| index as i16);
        if self.coarse_error.is_none() {
            if coarse.location.len() != agents.len() {
                self.coarse_error = Some(format!(
                    "a minimap update lists {} locations for {} agents",
                    coarse.location.len(),
                    agents.len()
                ));
            } else if coarse.index.you != you || coarse.index.prey != -1 {
                self.coarse_error = Some(format!(
                    "a minimap update has You {} and Prey {} for index {you}",
                    coarse.index.you, coarse.index.prey
                ));
            }
        }
        for (agent, cells) in [(other, &mut self.other_cells), (me, &mut self.own_cells)] {
            if let Some(index) = agents.iter().position(|listed| *listed == agent)
                && let Some(location) = coarse.location.get(index)
            {
                let cell = (location.x, location.y);
                if cells.last() != Some(&cell) {
                    remember(cells, cell)?;
                }
            }
        }
        self.coarse = Some(coarse);
        Ok(())
    }

    /// The latest minimap update lists exactly `expected`, each at the cell of
    /// the position this bot last saw for it.
    pub(super) fn dots_match(
        &self,
        me: Uuid,
        other: Uuid,
        expected: &[Uuid],
    ) -> Result<(), String> {
        if let Some(error) = &self.coarse_error {
            return Err(error.clone());
        }
        let coarse = self.coarse.as_ref().ok_or("no minimap update")?;
        let agents: Vec<Uuid> = coarse.agent_data.iter().map(|data| data.agent_id).collect();
        if agents.len() != expected.len() || expected.iter().any(|agent| !agents.contains(agent)) {
            return Err(format!("the minimap lists {} agent(s)", agents.len()));
        }
        for (index, agent) in agents.iter().enumerate() {
            let seen = if *agent == me {
                self.own_position
            } else if *agent == other {
                self.position
            } else {
                None
            };
            let seen = seen.ok_or("no position for a listed agent")?;
            let location = &coarse.location[index];
            let got = [location.x, location.y, location.z];
            if !coarse_cell_near(got, seen) {
                return Err(format!(
                    "a minimap dot is at {},{},{} for an avatar seen at {:.2},{:.2},{:.2}",
                    got[0], got[1], got[2], seen.x, seen.y, seen.z
                ));
            }
        }
        Ok(())
    }

    pub(super) fn named(&self, id: Uuid) -> Vec<(String, String)> {
        self.names
            .iter()
            .filter(|(named, _, _)| *named == id)
            .map(|(_, first, last)| (first.clone(), last.clone()))
            .collect()
    }

    pub(super) fn seen(&self) -> bool {
        self.local_id.is_some() && self.appearance
    }

    pub(super) fn saw_appearance(&self) -> bool {
        self.appearance
    }

    pub(super) fn peer_kills(&self) -> usize {
        self.killed
            .iter()
            .filter(|&&id| Some(id) == self.local_id)
            .count()
    }

    pub(super) fn check_departure(&self, leaving_kills: usize) -> Result<(), String> {
        let staying = self.peer_kills();
        if staying != 1 || leaving_kills != 0 {
            return Err(format!(
                "walker kills: observer {staying}, leaving viewer {leaving_kills}"
            ));
        }
        Ok(())
    }

    /// Q830: the samples this circuit kept, and how many it refused past the
    /// bound. Takes them, so the scenario writes the file once and the sampler
    /// is not left filling a list the run has finished with.
    pub(super) fn take_pose_samples(&mut self) -> Option<(Vec<PoseSample>, u64)> {
        self.pose_samples
            .take()
            .map(|samples| (samples.entries, samples.dropped))
    }

    /// The samples kept so far, without taking them.
    ///
    /// The wall approach's settle gate reads the stream while the run is still going
    /// - it judges every block the watcher receives against the wall's face and
    /// looks for a still pair or a silence at the tail - and
    /// [`ObserverSession::take_pose_samples`] still drains the whole list once the
    /// run is finished with it, so the two cannot be one method: one borrows and
    /// one moves. `None` while the sampler is unarmed, which is every scenario but
    /// `physics-course`.
    pub(super) fn peek_pose_samples(&self) -> Option<&[PoseSample]> {
        self.pose_samples
            .as_ref()
            .map(|samples| samples.entries.as_slice())
    }
}

/// `SendCoarseLocationUpdate`'s cell for `position`: X and Y as bytes, Z
/// divided by four. Up to 0.1 m either way is allowed, because an update
/// below the terse thresholds is not sent.
fn coarse_cell_near(cell: [u8; 3], position: Vec3) -> bool {
    let byte = |value: f32| (value as i32) as u8;
    let near = |got: u8, value: f32| got == byte(value - 0.1) || got == byte(value + 0.1);
    near(cell[0], position.x) && near(cell[1], position.y) && near(cell[2], position.z * 0.25)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_capture::{Kind, read_capture};
    use ferroan_protocol::msgs::{ImprovedTerseObjectUpdate, ObjectUpdate};
    use ferroan_protocol::{build_packet, parse_packet};

    const CAPTURE: &[u8] = include_bytes!("../../../../fixtures/avatars/avatars.cap");
    const OWNER: Uuid = Uuid::from_u128(0x4f0c8d2e_7a51_4b8e_9c3d_2e6f1a0b7c55);
    const WALKER: Uuid = Uuid::from_u128(0x8c4e1a70_2b59_4d6f_9e13_5a7c0d8b2f44);
    const WALKER_LOCAL: u32 = 1008931090;

    fn captured_packets() -> impl Iterator<Item = IncomingPacket> {
        read_capture(CAPTURE)
            .unwrap()
            .into_iter()
            .filter(|record| record.kind == Kind::UdpOut)
            .map(|record| parse_packet(&record.bytes).unwrap())
    }

    #[test]
    fn pin8_walker_is_identified_before_its_terse_updates_and_kill() {
        let mut watcher = ObservedAvatar::default();
        let full = captured_packets()
            .find(|p| {
                p.id == ObjectUpdate::ID && world::objects_in(p).iter().any(|b| b.full_id == WALKER)
            })
            .unwrap();
        let terse = captured_packets()
            .find(|p| {
                world::terse_in(p)
                    .iter()
                    .any(|(id, _, _)| *id == WALKER_LOCAL)
            })
            .unwrap();
        watcher.record(&terse, OWNER, WALKER).unwrap();
        assert!(watcher.peer_terse.is_none());
        watcher.record(&full, OWNER, WALKER).unwrap();
        assert_eq!(watcher.local_id, Some(WALKER_LOCAL));
        assert!(watcher.peer_terse.is_none());

        let mut wrong_type = terse.decode::<ImprovedTerseObjectUpdate>().unwrap();
        for block in &mut wrong_type.object_data {
            block.data[5] = 0;
        }
        let mut bytes = Vec::new();
        build_packet(&wrong_type, 1, false, false, &[], &mut bytes).unwrap();
        watcher
            .record(&parse_packet(&bytes).unwrap(), OWNER, WALKER)
            .unwrap();
        assert!(watcher.peer_terse.is_none());

        // The redacted server capture interleaves both circuits. Only the live
        // observer can establish which viewer received a particular datagram.
        let mut unknown = ObservedAvatar::default();
        for packet in captured_packets() {
            watcher.record(&packet, OWNER, WALKER).unwrap();
            unknown.record(&packet, OWNER, Uuid::nil()).unwrap();
        }
        assert!(watcher.seen());
        assert!(watcher.peer_terse.unwrap().x > 130.0);
        assert_eq!(watcher.peer_kills(), 1);
        assert!(unknown.local_id.is_none());
        assert!(unknown.peer_terse.is_none());
        assert_eq!(unknown.peer_kills(), 0);
    }

    #[test]
    fn departure_requires_one_kill_only_on_the_staying_circuit() {
        let full = captured_packets()
            .find(|p| world::objects_in(p).iter().any(|b| b.full_id == WALKER))
            .unwrap();
        let kill = captured_packets()
            .find(|p| world::killed(p).contains(&WALKER_LOCAL))
            .unwrap();
        let mut observer = ObservedAvatar::default();
        observer.record(&full, OWNER, WALKER).unwrap();
        assert!(observer.check_departure(0).is_err());
        observer.record(&kill, OWNER, WALKER).unwrap();
        observer.check_departure(0).unwrap();
        assert!(observer.check_departure(1).is_err());
        observer.record(&kill, OWNER, WALKER).unwrap();
        assert!(observer.check_departure(0).is_err());
    }

    #[test]
    fn killed_peer_cannot_reappear_in_full_or_terse_updates() {
        let full = captured_packets()
            .find(|p| world::objects_in(p).iter().any(|b| b.full_id == WALKER))
            .unwrap();
        let terse = captured_packets()
            .find(|p| {
                world::terse_in(p)
                    .iter()
                    .any(|(id, _, _)| *id == WALKER_LOCAL)
            })
            .unwrap();
        let kill = captured_packets()
            .find(|p| world::killed(p).contains(&WALKER_LOCAL))
            .unwrap();
        let mut observer = ObservedAvatar::default();
        observer.record(&full, OWNER, WALKER).unwrap();
        observer.record(&terse, OWNER, WALKER).unwrap();
        observer.record(&kill, OWNER, WALKER).unwrap();
        for (kind, packet) in [("full", full), ("terse", terse)] {
            assert_eq!(
                observer.record(&packet, OWNER, WALKER).unwrap_err(),
                format!("{kind} update after KillObject for peer {WALKER_LOCAL}")
            );
        }
    }

    #[test]
    fn another_full_update_cannot_replace_a_killed_peers_local_id() {
        let mut observer = ObservedAvatar::default();
        let full = captured_packets()
            .find(|p| world::objects_in(p).iter().any(|b| b.full_id == WALKER))
            .unwrap();
        let kill = captured_packets()
            .find(|p| world::killed(p).contains(&WALKER_LOCAL))
            .unwrap();
        observer.record(&full, OWNER, WALKER).unwrap();
        observer.record(&kill, OWNER, WALKER).unwrap();
        let mut update = full.decode::<ObjectUpdate>().unwrap();
        update
            .object_data
            .iter_mut()
            .find(|b| b.full_id == WALKER)
            .unwrap()
            .id += 1;
        let mut bytes = Vec::new();
        build_packet(&update, 3, true, false, &[], &mut bytes).unwrap();
        assert!(
            observer
                .record(&parse_packet(&bytes).unwrap(), OWNER, WALKER)
                .is_err()
        );
        assert_eq!(observer.local_id, Some(WALKER_LOCAL));
        assert_eq!(observer.peer_kills(), 1);
    }

    #[test]
    fn pin8_animation_list_is_recorded_only_for_its_sender() {
        let packet = captured_packets()
            .find(|p| {
                p.id == AvatarAnimation::ID
                    && !p
                        .decode::<AvatarAnimation>()
                        .unwrap()
                        .animation_list
                        .is_empty()
            })
            .unwrap();
        let expected = packet.decode::<AvatarAnimation>().unwrap();
        let peer = expected.sender.id;
        let mut watcher = ObservedAvatar::default();
        watcher.record(&packet, peer, Uuid::from_u128(1)).unwrap();
        assert!(watcher.animations.is_none());
        assert!(watcher.peer_animations.is_empty());
        watcher.record(&packet, Uuid::from_u128(1), peer).unwrap();
        assert_eq!(watcher.peer_animations.len(), 1);
        assert_eq!(
            watcher.peer_animations[0],
            expected
                .animation_list
                .iter()
                .map(|block| (block.anim_id, block.anim_sequence_id))
                .collect::<Vec<_>>()
        );
        let seen = watcher.animations.unwrap();
        assert_eq!(seen.sender.id, peer);
        assert_eq!(seen.animation_list.len(), expected.animation_list.len());
        for (actual, expected) in seen.animation_list.iter().zip(expected.animation_list) {
            assert_eq!(actual.anim_id, expected.anim_id);
            assert_eq!(actual.anim_sequence_id, expected.anim_sequence_id);
        }
    }

    /// The parcel-hide border walk: the walk-in show re-adds the killed
    /// peer with its same local id, and the later kills still count. The
    /// default observer stays strict about the same packets.
    #[test]
    fn the_reshowing_observer_takes_the_walk_in_show_and_counts_its_kills() {
        let full = captured_packets()
            .find(|p| {
                p.id == ObjectUpdate::ID && world::objects_in(p).iter().any(|b| b.full_id == WALKER)
            })
            .unwrap();
        let kill = captured_packets()
            .find(|p| world::killed(p).contains(&WALKER_LOCAL))
            .unwrap();
        let mut strict = ObservedAvatar::default();
        strict.record(&full, OWNER, WALKER).unwrap();
        strict.record(&kill, OWNER, WALKER).unwrap();
        assert!(strict.record(&full, OWNER, WALKER).is_err());
        let mut reshowing = ObservedAvatar {
            allow_reappear: true,
            ..ObservedAvatar::default()
        };
        reshowing.record(&full, OWNER, WALKER).unwrap();
        reshowing.record(&kill, OWNER, WALKER).unwrap();
        // The walk-in show: the same local id re-appears in a full update.
        reshowing.record(&full, OWNER, WALKER).unwrap();
        assert_eq!(reshowing.peer_kills(), 1);
        assert!(reshowing.position.is_some());
        // The walk-out and the logout kill it again.
        reshowing.record(&kill, OWNER, WALKER).unwrap();
        reshowing.record(&kill, OWNER, WALKER).unwrap();
        assert_eq!(reshowing.peer_kills(), 3);
    }

    #[test]
    fn full_observer_history_fails_without_discarding_the_evidence() {
        let mut entries: Vec<usize> = (0..HISTORY).collect();
        assert!(remember(&mut entries, HISTORY).is_err());
        assert_eq!(entries.len(), HISTORY);
        assert_eq!(entries[0], 0);
    }

    /// Q830: only the armed circuit samples, it samples the peer and not the
    /// observer, and it hands the samples over once. The capture is the C#
    /// region's own wire, so the bytes under test are the ones a viewer really
    /// received.
    #[test]
    fn the_armed_observer_samples_the_peer_and_the_unarmed_one_samples_nothing() {
        let full = captured_packets()
            .find(|p| {
                p.id == ObjectUpdate::ID && world::objects_in(p).iter().any(|b| b.full_id == WALKER)
            })
            .unwrap();
        let terse = captured_packets()
            .find(|p| {
                world::avatar_planes(p)
                    .iter()
                    .any(|b| !b.full && b.local_id == WALKER_LOCAL)
            })
            .unwrap();

        let mut unarmed = ObservedAvatar::default();
        unarmed.record(&full, OWNER, WALKER).unwrap();
        unarmed.record(&terse, OWNER, WALKER).unwrap();
        assert!(
            unarmed.take_pose_samples().is_none(),
            "a circuit that never armed the sampler keeps no samples, so no \
             other scenario reaches the bound by accident"
        );

        let mut armed = ObservedAvatar {
            pose_samples: Some(PoseSamples::new()),
            ..Default::default()
        };
        armed.record(&full, OWNER, WALKER).unwrap();
        armed.record(&terse, OWNER, WALKER).unwrap();
        let (samples, dropped) = armed
            .take_pose_samples()
            .expect("the armed circuit sampled");
        assert_eq!(dropped, 0);
        assert!(
            !samples.is_empty(),
            "the C# region's avatar blocks carried no plane to sample"
        );
        assert!(
            armed.take_pose_samples().is_none(),
            "the samples are taken once, so the file is written from one list"
        );

        // The same terse block, renamed. The capture interleaves both circuits,
        // so a block for an avatar this circuit does not know as its peer is a
        // real case and not a hypothetical one. Three circuits are armed and
        // shown the same full update: one is shown nothing else and is the
        // baseline, one is shown the peer's own terse block, and one is shown
        // the same block renamed. The only difference between the last two is
        // the four bytes of the local id, so a circuit that never learned an id
        // would refuse every terse block, and both comparisons below would then
        // hold on an implementation that sampled them all.
        const STRANGER: u32 = 4242;
        let mut stranger = terse.decode::<ImprovedTerseObjectUpdate>().unwrap();
        for block in &mut stranger.object_data {
            block.data[0..4].copy_from_slice(&STRANGER.to_le_bytes());
        }
        let mut bytes = Vec::new();
        build_packet(&stranger, 1, false, false, &[], &mut bytes).unwrap();
        let renamed = parse_packet(&bytes).unwrap();

        let mut alone = ObservedAvatar {
            pose_samples: Some(PoseSamples::new()),
            ..Default::default()
        };
        alone.record(&full, OWNER, WALKER).unwrap();
        let from_full = alone
            .take_pose_samples()
            .expect("the full update armed the circuit")
            .0
            .len();

        let mut known = ObservedAvatar {
            pose_samples: Some(PoseSamples::new()),
            ..Default::default()
        };
        known.record(&full, OWNER, WALKER).unwrap();
        known.record(&terse, OWNER, WALKER).unwrap();
        let with_peer = known
            .take_pose_samples()
            .expect("the peer's own blocks armed the circuit")
            .0
            .len();

        let mut nobody = ObservedAvatar {
            pose_samples: Some(PoseSamples::new()),
            ..Default::default()
        };
        nobody.record(&full, OWNER, WALKER).unwrap();
        nobody.record(&renamed, OWNER, WALKER).unwrap();
        let with_stranger = nobody
            .take_pose_samples()
            .expect("the same two records arm the same circuit")
            .0
            .len();

        assert_eq!(
            with_stranger, from_full,
            "the captured terse block renamed to local id {STRANGER} cost the \
             circuit a sample, so the matcher kept a block whose local id is \
             not the peer's ({with_stranger} against {from_full} from the full \
             update alone)"
        );
        assert!(
            with_peer > with_stranger,
            "the peer's own terse block cost the circuit no sample beyond the \
             full update's, so the capture carried none to match ({with_peer} \
             against {with_stranger})"
        );
    }

    /// Q830: the sampler stops at its bound, and every refusal it makes is a
    /// count the readout carries. A list that grew without limit would be a leak
    /// in a test tool, and one that grew silently would hide the fact from the
    /// file the comparator reads; a helper called only on the first refusal would
    /// leave the counter behind the number of samples the run lost.
    ///
    /// One test and not two, and a cumulative count and not a per-phase one. The
    /// counter is process-global and libtest runs a crate's tests on several
    /// threads, so two tests reading deltas of the same id would each measure the
    /// other's refusals inside their own bracket - which is not a flaky test so
    /// much as a test that measures the wrong thing half the time. Phasing the
    /// claims over one sampler keeps both and makes the measurement single-writer.
    #[test]
    fn the_pose_sampler_counts_every_refusal_and_the_readout_agrees() {
        let before = drop_counter();

        // One sample offered past the bound: the bound keeps its samples in order,
        // refuses the one that arrived late, and the readout saw that one.
        let mut one = PoseSamples::new();
        for index in 0..=POSE_SAMPLE_LIMIT {
            one.take(Vec3::ZERO, [(index % 251) as u8; 16]);
        }
        assert_eq!(
            one.entries.len(),
            POSE_SAMPLE_LIMIT as usize,
            "the bound kept more samples than it allows"
        );
        assert_eq!(
            one.dropped, 1,
            "exactly one sample was offered past the bound"
        );
        assert_eq!(one.entries[0].plane[0], 0);
        assert_eq!(
            one.entries[POSE_SAMPLE_LIMIT as usize - 1].plane[0],
            ((POSE_SAMPLE_LIMIT - 1) % 251) as u8,
            "the samples kept are the ones offered, in order, and not a later set"
        );
        assert_eq!(
            drop_counter() - before,
            1,
            "the diagnostics counter saw the one refusal the file reports"
        );

        // Two refused on a second sampler: the counter is now at three, so a
        // helper that saw only the first refusal would leave it at one behind the
        // two the file's trailer reports.
        let mut two = PoseSamples::new();
        for index in 0..POSE_SAMPLE_LIMIT + 2 {
            two.take(Vec3::ZERO, [(index % 251) as u8; 16]);
        }
        assert_eq!(two.entries.len(), POSE_SAMPLE_LIMIT as usize);
        assert_eq!(two.dropped, 2, "two samples were refused");
        assert_eq!(
            drop_counter() - before,
            3,
            "the diagnostics counter counted both refusals, so it agrees with \
             the trailer the sample file writes"
        );
    }

    /// The pose-sample bound's drop counter, read through the shared helper so a
    /// delta and not an absolute is what gets asserted.
    fn drop_counter() -> u64 {
        crate::scenario::limit_hits(ferroan_diag::BOT_POSE_SAMPLES, "drop")
    }
}
