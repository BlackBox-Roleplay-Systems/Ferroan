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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's door over one queued estate Experience request (Q720): the two
//! questions the pin's worker asks at **dequeue**, and the bound on how many
//! requests one region may have posted to the frame and not yet had consumed.
//!
//! Both halves answer the same fact, that the pin's second estate delta worker
//! (`EstateManagementModule.cs` 1312–1571 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) reads its request out of a queue
//! of its own and so asks its questions when the request is **taken**, not when
//! the packet arrived. `handleEstateExperienceDeltaRequest` (1281–1299) admits
//! to an unbounded `BlockingCollection` (1279) and `execExpDeltaRequests` works
//! it on the thread pool (1312, 1317 onward), so a request can wait behind other
//! viewers' edits for as long as the backlog takes. The pin asks two things of
//! the wait: `if (!remote_client.IsActive) continue;` (1359–1360), which throws
//! away a request whose client went, and the rights recheck whose alert it sends
//! before the same `continue` (1376–1382), which throws away a request whose
//! requester has lost the estate.
//!
//! Ferroan's frame has a queue of its own for exactly the reason the pin's
//! worker does — the frame loop runs on its own thread and not as an async task
//! (D6) and owns the scene while circuits do the I/O (D39) — and its request
//! channel (`crates/ferroan-scene/src/frame/scene_open.rs`, the unbounded
//! `mpsc::channel` every request rides) is unbounded in the same way. So the
//! circuit posts a delta, the channel accepts it, and the circuit is immediately
//! free to accept another packet from the same viewer: between the post and the
//! frame's arm there is a window in which neither of the pin's two questions has
//! been asked and nothing bounds how long the request waits or how many wait.
//! This door closes both, from the region's side of the post.
//!
//! # The ingress bound
//!
//! [`MAX_ESTATE_EXPERIENCE_INFLIGHT`] is how many of those requests one region
//! may have posted and not yet had consumed, reported under
//! [`estate.experience-inflight`](../../../docs/limits/estate.experience-inflight.md).
//! It is Ferroan's own figure: the pin's collection grows without limit and the
//! pin's own backlog is the thread pool's problem, not a refused packet. The
//! count is spent by [`ExperienceDoor::admit`] where the region posts — before
//! the frame call, so a refusal never reaches the channel — and given back by
//! the frame's arm through [`ferroan_scene::EstateExperienceDoor::request_settled`]
//! on **every** path out of it, the two discards included, because a place spent
//! by a request the pin throws away is a place the next viewer's edit waits for.
//! A post the frame refused — a stopped frame — gives its place back at the call
//! site, since nothing was queued and nothing will settle it.
//!
//! The counter is not a semaphore permit and cannot be one. A permit is released
//! when it drops, the thing that drops it is the code that took it, and the code
//! that knows a request has been consumed is the frame thread; the circuit drops
//! the `SceneAnswer` it is handed (`crates/ferroan-client/src/circuit.rs`'s
//! `post_scene`), so there is no await to hold a permit across and no task to
//! hold it in — and one task per packet is what D6 forbids. What the two shapes
//! share is the release point, and here it is a call into the door rather than a
//! drop.
//!
//! # The two questions
//!
//! [`ferroan_scene::EstateExperienceDoor::circuit_current`] is the pin's
//! `IsActive`, read off [`SimulationState::same_circuit`] — whether the agent
//! still holds a live circuit in this region **and** the circuit the request
//! arrived on is the one that region holds now, session and generation both —
//! and [`ferroan_scene::EstateExperienceDoor::lost_rights_alert`] is the recheck,
//! read off [`StaffGate::holds_estate_rights`], with the pin's sentence at 1380
//! carried as text because the sentence is this crate's constant and the frame
//! holds no copy of it.
//!
//! The second is asked **only** where the gate's payload carries no alert of its
//! own, and that condition is the region's and not the pin's.
//! `StaffGate::estate_experience_delta` already runs the same recheck at ingress
//! and already raises the same sentence there, so a request that arrived
//! carrying an alert has been refused once and asked again would be refused
//! twice — on the pin's feed the alert arrives once, at 1380, and Ferroan's
//! would arrive twice if the frame asked unconditionally. A request that
//! arrived clean and fails the recheck now is the case the pin's dequeue-time
//! read exists for: the rights moved while it waited.
//!
//! Neither question is asked of a frame with no door installed, which runs the
//! shape this row started from: every request read as active and entitled, and
//! no place bounded. The region installs one before it serves a login, through
//! [`TerrainFrame::set_experience_door`](ferroan_scene::TerrainFrame::set_experience_door).
//!
//! # What the door carries beside the agent
//!
//! The pin keys its queue by the client object that sent the request
//! (`EstateExperienceDeltaRequest.remote_client`, `EstateManagementModule.cs`
//! 1271–1277 at Pin10 `7dbaf74dd6`), so both of its dequeue-time answers are
//! about that connection and not about the agent: 1359 tests the object and
//! 1344–1345 replies to it. An agent-keyed answer disagrees in one case, an
//! agent who logs out and back in while one of its requests is still queued: it
//! meets a live session here and a dead client there, and the request would be
//! applied to the replacement and answered on the replacement's feed under the
//! old invoice.
//!
//! The circuit therefore rides the request — the session id **and** the
//! generation. Neither is part of the packet: `estateexperiencedelta`
//! (`LLClientView.cs` 11156–11164) carries the invoice, the access type and
//! the experience and nothing else — so the circuit stamps its own
//! `CircuitExpect`'s session and generation onto
//! `SceneCall::EstateExperienceDelta` beside the parsed message, and the region
//! passes them to the frame's request, which asks the door with them at
//! consumption and again before the flush sends. The generation is the half a
//! replayed admission moves: `accept` can keep the Presence session id and make
//! a fresh generation, so a session-only answer would let the retired
//! circuit's queued edit pass the dequeue and its queued invoice pass the flush
//! onto the replacement's feed. Nothing else changed shape: the login-scene
//! closure is still `(Uuid, SceneCall)` and no other arm carries a circuit.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use uuid::Uuid;

use crate::simulation::SimulationState;
use crate::staff::PERMISSIONS_ALERT;
use crate::staff::StaffGate;

/// Estate Experience requests one region may have posted to the frame and not
/// yet had consumed (Q720).
///
/// Sixteen, the figure `estate.fanout-jobs` gives the queue this same delta's
/// verdict joins when it carries the `doOtherEstates` bits and the figure
/// `region.info-writes` gives the sibling settings row: one request is one
/// viewer packet, so sixteen outstanding means sixteen packets the frame has not
/// answered, or a frame thread that is not draining. The pin bounds nothing
/// here — its `BlockingCollection` (1279) grows without limit — so the figure is
/// Ferroan's own and exists because the frame's request channel is unbounded and
/// the circuit is free to accept the next packet the moment it posts.
pub const MAX_ESTATE_EXPERIENCE_INFLIGHT: usize = 16;

/// The region's door over one queued estate Experience request (Q720).
///
/// One per region, installed on the frame through
/// [`TerrainFrame::set_experience_door`](ferroan_scene::TerrainFrame::set_experience_door)
/// and cloned by nothing: the frame holds the `Arc` the region built, and the
/// region's own ingress path holds the same one, so the counter both sides read
/// is one counter and not two.
#[derive(Clone)]
pub struct ExperienceDoor {
    /// The estate staff gate, which answers the pin's rights recheck
    /// (1376–1382) for the agent the request names.
    staff: StaffGate,
    /// The region's sessions, which answer the pin's `remote_client.IsActive`
    /// (1359–1360) for the same agent.
    simulation: SimulationState,
    /// The places [`MAX_ESTATE_EXPERIENCE_INFLIGHT`] hands out. Shared with the
    /// frame's arm, which is the only thing that gives one back.
    in_flight: Arc<AtomicUsize>,
}

impl ExperienceDoor {
    /// Build the region's door. `staff` and `simulation` are the region's own
    /// handles, the same ones the dispatch context and the login-scene closure
    /// carry, so the two answers are read off the state the ingress gate itself
    /// reads and not off a copy that can drift from it.
    #[must_use]
    pub fn new(staff: StaffGate, simulation: SimulationState) -> Arc<Self> {
        Arc::new(Self {
            staff,
            simulation,
            in_flight: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// Take one place for a request the region is about to post (Q720). `false`
    /// is the bound spent: the caller reports the refusal under
    /// [`estate.experience-inflight`](../../../docs/limits/estate.experience-inflight.md)
    /// and posts nothing, which is the whole of the bound — nothing reaches the
    /// frame's channel, so nothing waits in it and no further request is pending.
    ///
    /// The increment and the test are the god marks' pair and not one atomic
    /// compare, for the same reason and with the same tolerance: a refused
    /// caller takes its place and gives it straight back, so the count never
    /// reads past the bound by more than the callers racing here, and the pin
    /// bounds nothing at all on this path.
    pub fn admit(&self) -> bool {
        let waiting = self.in_flight.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_ESTATE_EXPERIENCE_INFLIGHT {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            return false;
        }
        true
    }

    /// How many places are spent, for the bound's own witness.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::Acquire)
    }

    /// Give one spent place back. [`ferroan_scene::EstateExperienceDoor::request_settled`]
    /// is this same call and the frame's arm makes it through the trait; the
    /// region's own path — a post the frame refused, so nothing was queued and
    /// nothing will settle it — makes it directly, which is why the release is
    /// one method and not two.
    ///
    /// One release per acquisition and no floor, the shape the god marks' slot
    /// guard has: the frame settles a request exactly once, in its arm, and the
    /// region admits exactly one place per request it posts, so the two counts
    /// cannot come apart while one region holds one door.
    pub fn settle(&self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

impl ferroan_scene::EstateExperienceDoor for ExperienceDoor {
    /// The pin's `remote_client.IsActive` (1359–1360), read at consumption and
    /// read against the **circuit** the request arrived on (Q720).
    ///
    /// `SimulationState::same_circuit` is the pin's question: its row is keyed
    /// by agent and holds the session id and the generation the last admission
    /// seated, so a replacement overwrites both and the old circuit's request
    /// answers `false` here exactly as the pin's dead client answers `false` at
    /// 1359. `session_active` alone — the agent still holds a live row — would
    /// answer `true` for the replacement and apply the old request to it, and a
    /// session alone would answer `true` for a replayed admission that kept the
    /// session id and replaced the circuit, which is the case the generation
    /// exists for.
    fn circuit_current(
        &self,
        agent: Uuid,
        circuit: ferroan_scene::EstateExperienceCircuit,
    ) -> bool {
        self.simulation
            .same_circuit(agent, circuit.session, circuit.generation)
    }

    /// The pin's rights recheck (1376–1382), read at consumption, with the
    /// sentence 1380 sends. `Some(text)` is the requester who **lost** the
    /// rights — `!isadmin && !IsEstateManagerOrOwner`, the pin's own condition
    /// at 1376 — and `None` the one who still holds them and whose request runs.
    ///
    /// The negation is the whole of the answer and is the reason this method
    /// returns the sentence and not a flag: an inverted read here discards the
    /// owner's queued edit and lets a stranger's through, in that order and
    /// silently, so the polarity has its own witness below rather than resting
    /// on the name.
    fn lost_rights_alert(&self, agent: Uuid) -> Option<&'static str> {
        (!self.staff.holds_estate_rights(agent)).then_some(PERMISSIONS_ALERT)
    }

    /// `bool isadmin = Scene.Permissions.IsAdministrator(agentID);` (1376), read
    /// at consumption and not only at ingress (Q720).
    ///
    /// The gate computes this once, where the packet is answered, and freezes it
    /// into the fan-out facts; the frame copies those into its verdict and the
    /// region's worker filters every estate it walks with the copy
    /// (`estate_fanout.rs`'s `walk_eligible`, which is 1400's
    /// `if (!isadmin && !estateSettings.IsEstateManagerOrOwner(agentID)) continue;`).
    /// The pin does not do that: it reads the flag at dequeue and filters with
    /// the value it read there, so a request that waited long enough to meet a
    /// demotion stops walking as an administrator. This is the read that refreshes
    /// the copy, and it is the same predicate the ingress asked
    /// (`StaffGate::holds_administrator_rights`), so the two differ only in when
    /// they were asked.
    fn is_administrator(&self, agent: Uuid) -> bool {
        self.staff.holds_administrator_rights(agent)
    }

    /// One posted request has been consumed, whatever it became. The frame
    /// calls this on every path out of its arm, the two discards included.
    fn request_settled(&self) {
        self.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::config::RegionConfig;
    use crate::config::StaffPermissions;
    use ferroan_client::CapsRegistry;
    use ferroan_scene::EstateExperienceCircuit;

    /// The configured estate owner, who holds the rights at 1376.
    const OWNER: Uuid = Uuid::from_u128(1);
    /// A manager the stored row names, and so also holds them.
    const MANAGER: Uuid = Uuid::from_u128(2);
    /// Neither: the requester whose queued request the recheck discards.
    const STRANGER: Uuid = Uuid::from_u128(3);
    /// The generation and the session id [`SimulationState::seat_generation`]
    /// stores for the seated agent.
    const GENERATION: Uuid = Uuid::from_u128(4);
    const SESSION: Uuid = Uuid::from_u128(5);
    /// The generation and the session id of the login that **replaces** the one
    /// above, which is what makes the old session's queued request the one the
    /// pin discards at 1359–1360 (Q720).
    const REPLACEMENT_GENERATION: Uuid = Uuid::from_u128(6);
    const REPLACEMENT_SESSION: Uuid = Uuid::from_u128(7);
    /// The generation of the circuit a **replayed admission** seats: the case
    /// Q720's review names keeps the Presence session id and replaces the
    /// circuit, so the retired circuit's queued request carries a session the
    /// row still holds and a generation it no longer has.
    const REPLAY_GENERATION: Uuid = Uuid::from_u128(8);
    /// The seated circuit, the one a replacement session seats, and the one a
    /// replayed admission that kept the session seats — the three answers the
    /// two dequeue tests below read apart.
    const CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
        session: SESSION,
        generation: GENERATION,
    };
    const REPLACEMENT_CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
        session: REPLACEMENT_SESSION,
        generation: REPLACEMENT_GENERATION,
    };
    const REPLAY_CIRCUIT: EstateExperienceCircuit = EstateExperienceCircuit {
        session: SESSION,
        generation: REPLAY_GENERATION,
    };

    /// A region in the **enforced** permissions world, so the recheck has
    /// something to refuse: with no module loaded both events have no handler
    /// and the handler-less default answers true for everyone
    /// (`Scene.Permissions.cs` 911–924), which would leave
    /// [`ExperienceDoor::lost_rights_alert`] answering `None` for every agent
    /// and the test below unable to tell the two halves apart.
    fn enforced(owner: Uuid) -> RegionConfig {
        let base = "http://127.0.0.1:9";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Permissions]\npermissionmodules=DefaultPermissionsModule\n[Estates]\nDefaultEstateOwnerUUID={owner}\n"
        ))
        .expect("the fixture server config parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .expect("the fixture region config parses");
        RegionConfig::from_configs(&server, &regions).expect("the region config reads")
    }

    /// The estate staff gate the door reads its recheck off, with `managers`
    /// stored as a row would carry them.
    fn gate(owner: Uuid, managers: &[Uuid]) -> StaffGate {
        gate_with(owner, managers, false)
    }

    /// The same gate, with `region_owner_is_god` set or not. The flag is the
    /// administrator rung `is_administrator_snapshot` reads (`PermissionsModule.cs`
    /// 636–638's owner rule), and a fixture that can turn it is the only way to
    /// hold an administrator who is also the estate owner beside a manager who is
    /// not one: [`ExperienceDoor::is_administrator`] and
    /// [`ExperienceDoor::lost_rights_alert`] have to differ somewhere or the test
    /// that tells them apart proves nothing.
    fn gate_with(owner: Uuid, managers: &[Uuid], owner_is_god: bool) -> StaffGate {
        let mut config = enforced(owner);
        config.region_owner_is_god = owner_is_god;
        assert_eq!(
            config.staff_permissions,
            StaffPermissions::Enforce,
            "the fixture reads as enforced, so a stranger is neither an administrator nor a manager"
        );
        let mut gate = StaffGate::from_config(&config);
        gate.apply_store(ferroan_scene::EstateAccess {
            owner: Some(owner),
            managers: managers.to_vec(),
            tax_free: false,
            allow_environment_override: false,
            allow_landmark: true,
            allow_set_home: true,
            allow_voice: true,
            block_dwell: false,
            reset_home_on_teleport: false,
            deny_minors: false,
            deny_anonymous: false,
        });
        gate
    }

    /// The region's sessions, with nothing seated unless the test seats it.
    fn simulation() -> SimulationState {
        let caps = CapsRegistry::new("http://127.0.0.1:9").expect("the registry builds");
        let (sender, _receiver) = tokio::sync::mpsc::channel(1);
        SimulationState::new(&enforced(OWNER), caps, sender)
    }

    /// The door the region builds and installs, as `circuit_dispatch.rs` does.
    fn door(owner: Uuid, managers: &[Uuid]) -> Arc<ExperienceDoor> {
        ExperienceDoor::new(gate(owner, managers), simulation())
    }

    /// The bound the region spends at ingress and the frame gives back at
    /// consumption (Q720): [`MAX_ESTATE_EXPERIENCE_INFLIGHT`] requests are
    /// admitted in a row, the next is refused, the refusal costs the bound
    /// nothing, and one settled request reopens exactly one place — through the
    /// trait the frame calls and through the method the region's own path calls,
    /// which are one counter and not two.
    #[test]
    fn the_bound_holds_sixteen_and_one_settled_request_reopens_a_place() {
        let door = door(OWNER, &[]);
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert_eq!(door.in_flight(), 0, "a fresh door holds no place");
        for place in 1..=MAX_ESTATE_EXPERIENCE_INFLIGHT {
            assert!(
                door.admit(),
                "place {place} of {MAX_ESTATE_EXPERIENCE_INFLIGHT} is inside the bound"
            );
            assert_eq!(door.in_flight(), place, "one admission spends one place");
        }
        assert!(
            !door.admit(),
            "the {}th request is past the bound and is refused before it reaches the frame",
            MAX_ESTATE_EXPERIENCE_INFLIGHT + 1
        );
        assert_eq!(
            door.in_flight(),
            MAX_ESTATE_EXPERIENCE_INFLIGHT,
            "the refusal gives its own place straight back, so the count never reads past the bound"
        );
        // The frame's arm settles through the trait; a post the frame refused
        // settles through the method. Both are the one release.
        installed.request_settled();
        assert_eq!(
            door.in_flight(),
            MAX_ESTATE_EXPERIENCE_INFLIGHT - 1,
            "the trait's settle is the region's settle"
        );
        assert!(door.admit(), "the settled request's place is free again");
        assert_eq!(door.in_flight(), MAX_ESTATE_EXPERIENCE_INFLIGHT);
        door.settle();
        assert_eq!(door.in_flight(), MAX_ESTATE_EXPERIENCE_INFLIGHT - 1);
    }

    /// The pin's `remote_client.IsActive` (1359–1360), read off the region's
    /// sessions and read against the **circuit** the request arrived on (Q720):
    /// an agent with a live row under that circuit is active and its queued
    /// request runs, an agent with no row has gone, and an agent whose session
    /// was replaced holds a live row and a dead client — the case the pin's
    /// object-keyed queue answers and an agent-keyed one would not.
    ///
    /// The last two clauses are the witness for carrying the circuit at all: a
    /// door that read only the agent would answer `true` for the replaced
    /// session, and the frame would then apply the old request to the
    /// replacement and answer it under the old invoice.
    #[test]
    fn the_door_reads_the_circuit_the_pin_reads_at_dequeue() {
        let simulation = simulation();
        simulation.seat_generation(OWNER, GENERATION, SESSION);
        // The clone shares the session map (`sessions` is an `Arc`), so the
        // replacement seated below lands where the door reads.
        let door = ExperienceDoor::new(gate(OWNER, &[]), simulation.clone());
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert!(
            installed.circuit_current(OWNER, CIRCUIT),
            "the seated agent holds a live circuit in this region under this session and generation"
        );
        assert!(
            !installed.circuit_current(STRANGER, CIRCUIT),
            "an agent with no row has gone, which is the request the pin discards at 1359-1360"
        );
        assert!(
            !installed.circuit_current(OWNER, REPLACEMENT_CIRCUIT),
            "the agent holds a circuit, but not the one this request arrived on"
        );
        // The replacement, seated exactly as the login path seats it:
        // `seat_generation` overwrites the row, so the old circuit's request now
        // answers `false` where the pin's dead client answers `false` at 1359,
        // and the new circuit's own request runs.
        simulation.seat_generation(OWNER, REPLACEMENT_GENERATION, REPLACEMENT_SESSION);
        assert!(
            !installed.circuit_current(OWNER, CIRCUIT),
            "the request the replaced circuit posted is discarded, not applied to its replacement"
        );
        assert!(
            installed.circuit_current(OWNER, REPLACEMENT_CIRCUIT),
            "and the replacement's own request runs"
        );
    }

    /// **The replayed admission that kept the session** (Q720's review): a
    /// replacement circuit can preserve the Presence session id while replacing
    /// the circuit, so the row holds the same session under a generation the
    /// retired circuit never had. The pin cannot suffer this — its queue is
    /// keyed by the client **object** (`EstateExperienceDeltaRequest.remote_client`,
    /// `EstateManagementModule.cs` 1271–1277 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and 1359 tests the object
    /// itself — and a session-only answer here answers `true` for the retired
    /// circuit, so the frame would apply its queued edit to the replacement and
    /// answer it under the old invoice. The generation is the half that always
    /// moves: `accept` makes one fresh per admission.
    #[test]
    fn a_replayed_admission_that_kept_the_session_retires_the_circuits_request() {
        let simulation = simulation();
        // The first circuit, admitted under the session.
        simulation.seat_generation(OWNER, GENERATION, SESSION);
        let door = ExperienceDoor::new(gate(OWNER, &[]), simulation.clone());
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert!(
            installed.circuit_current(OWNER, CIRCUIT),
            "the admitted circuit's own request runs"
        );
        // The replayed admission: the same session, a fresh generation, seated
        // exactly as `accept` seats a replacement that keeps the Presence
        // session id. The old circuit has received its stop by now.
        simulation.seat_generation(OWNER, REPLAY_GENERATION, SESSION);
        assert!(
            simulation.same_session(OWNER, SESSION),
            "the session alone is still the live one, which is exactly what a \
             session-only door answers `true` for"
        );
        assert!(
            !installed.circuit_current(OWNER, CIRCUIT),
            "but the retired circuit's request — the session the row still holds \
             and a generation it no longer has — is discarded at 1359-1360"
        );
        assert!(
            installed.circuit_current(OWNER, REPLAY_CIRCUIT),
            "and the replacement circuit's own request, carrying the generation \
             the row holds, runs"
        );
    }

    /// The pin's rights recheck (1376–1382) read at consumption, in **both**
    /// directions, because an inverted answer here discards the owner's queued
    /// edit and lets a stranger's through — silently, and in that order. The
    /// estate owner and a stored manager still hold the rights and get `None`;
    /// a stranger holds neither and gets the sentence 1380 sends.
    #[test]
    fn the_door_answers_the_pins_sentence_only_where_the_rights_are_gone() {
        let door = door(OWNER, &[MANAGER]);
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert_eq!(
            installed.lost_rights_alert(OWNER),
            None,
            "the estate owner is IsEstateManagerOrOwner and its request runs"
        );
        assert_eq!(
            installed.lost_rights_alert(MANAGER),
            None,
            "a manager the stored row names holds the rights too"
        );
        assert_eq!(
            installed.lost_rights_alert(STRANGER),
            Some(PERMISSIONS_ALERT),
            "a stranger is neither, and 1380 sends this sentence before the continue"
        );
    }

    /// The administrator flag read at consumption, and the reason it is a third
    /// question and not a second look at the recheck (Q720). The pin reads
    /// `isadmin` at 1376 and filters every estate its owner-wide walk reaches with
    /// that one value at 1400, while the recheck at 1376–1382 folds the two rights
    /// into one Boolean. A door that answered `holds_estate_rights` here would let
    /// a manager who is not an administrator walk every estate the owner holds and
    /// edit ones it does not manage; a door that answered `false` always would
    /// take the administrator's owner-wide edit away. Both directions are
    /// witnessed below, the owner as the administrator the fixture's
    /// `region_owner_is_god` makes him and the stored manager as the one who is
    /// not, so the two reads have to differ somewhere for the test to prove
    /// anything.
    #[test]
    fn the_door_answers_the_administrator_half_and_not_the_folded_recheck() {
        let door = ExperienceDoor::new(gate_with(OWNER, &[MANAGER], true), simulation());
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert!(
            installed.is_administrator(OWNER),
            "the estate owner is a grid god under the fixture's flag, so 1376 answers yes and 1400 walks every estate the owner holds"
        );
        assert!(
            !installed.is_administrator(MANAGER),
            "a stored manager is not an administrator, which is the demotion the re-read exists for"
        );
        assert_eq!(
            installed.lost_rights_alert(MANAGER),
            None,
            "and the recheck at 1376-1382 still passes him, so the two answers differ for the same agent"
        );
        assert!(
            !installed.is_administrator(STRANGER),
            "a stranger holds neither"
        );
        assert_eq!(
            installed.lost_rights_alert(STRANGER),
            Some(PERMISSIONS_ALERT),
            "and the recheck refuses him"
        );
    }

    /// The same read with the flag off: the owner is then a manager-or-owner and
    /// nothing more, which is the shape the recheck alone answers and the one a
    /// fan-out filter must not read as an administrator.
    #[test]
    fn an_owner_who_is_not_a_god_is_not_an_administrator() {
        let door = door(OWNER, &[MANAGER]);
        let installed: Arc<dyn ferroan_scene::EstateExperienceDoor> =
            Arc::clone(&door) as Arc<dyn ferroan_scene::EstateExperienceDoor>;
        assert_eq!(
            installed.lost_rights_alert(OWNER),
            None,
            "the recheck passes on `IsEstateManagerOrOwner`"
        );
        assert!(
            !installed.is_administrator(OWNER),
            "and 1376 still answers no, so the walk is not owner-wide"
        );
    }
}
