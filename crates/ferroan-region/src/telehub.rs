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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleEstateOwnerMessage's `telehub` case 11273-11288)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleOnEstateManageTelehub 1573-1616)
//   Source/OpenSim.Region.CoreModules/World/Estate/TelehubManager.cs
//     (Connect 48-54, Disconnect 57-65, AddSpawnPoint 68-81 and
//       RemoveSpawnPoint 84-91)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q743's telehub, region half: the gate and the queue send for the (260)
//! `telehub` packet.
//!
//! The pin asks `CanIssueEstateCommand(c.m_agentId, false)` at
//! `LLClientView.cs` 11274, before it converts either parameter and before it
//! raises `OnEstateManageTelehub` at 11286, and the `return` at 11288 runs
//! either way. A client that may not issue estate commands therefore gets
//! nothing — no conversion, no event, no packet, no alert and no error — and the
//! gate is asked here, where the staff state lives, exactly as Q716's
//! `estatechangeinfo` gate is ([`crate::estate_change_info::estate_change_write`]).
//! A visitor's request changes nothing, and the test proves it.
//!
//! What the pin raises is one handler call and one `RegionSettings.Save()` per
//! command, on the packet queue's own thread. Ferroan splits the two across the
//! region's write queue: [`RegionWriteJob::Telehub`] carries the converted
//! command to the one worker, which runs the frame's half
//! ([`ferroan_scene::TerrainFrame::telehub_command`]) and then stores the two
//! columns the answer carries. The split is the pin's own division —
//! `TelehubManager.Connect` (48-54) mutates the model and calls `Save()`, and
//! `Save()` is the inline `OnSave?.Invoke` the region's worker already serves —
//! and it keeps the read-modify-write of `RegionSettings` on one worker with the
//! six paths already there, so a telehub write cannot interleave one with an
//! estate-flag or a terrain write.
//!
//! The answer the circuit gets is `Applied` whatever the command did, because
//! the pin's `Invoke` is a void delegate the packet queue does not wait on
//! (`LLClientView.cs` 8641 registers `HandleEstateOwnerMessage` with `doAsync`)
//! and `post_scene` drops the answer (`crates/ferroan-client/src/circuit.rs`
//! 4852-4857, `let _ = scene(agent, call)`), so no viewer reads it. A full
//! queue drops the job and reports the bound under the id the region-info write
//! already reports (`region.info-writes`, [docs/limits/region.info-writes.md]).
//! The pin bounds a queue here too and a far larger one: this handler runs on
//! the viewer's own packet queue, a `BlockingCollection<Job>(5000)`
//! (`JobEngine.cs` 66), and past that `QueueJob` logs one warning gated by
//! `m_warnOverMaxQueue` and returns `false` (`JobEngine.cs` 187, 204-215), so
//! the command never runs at all and the viewer is never answered.
//!
//! A dropped job here loses the command whole and not the stored write alone.
//! The frame's leg runs inside the worker — `region_info_write.rs` 549 into
//! `write_telehub_job`, which calls `TerrainFrame::telehub_command` — and the
//! `TelehubInfo` packet is sent from there (`ferroan-scene`'s
//! `frame/scene_telehub.rs` 329), so a job that never arrives means no mutation
//! and no packet, which is what the pin loses. The two bounds differ in what
//! each queue counts and in whose slowness fills it: the pin's is per viewer,
//! holds every packet that client sends and fills only under that client's own
//! flood, while this one is per region, holds only the writes that mutate the
//! stored row and fills when the one worker falls behind, dropping every
//! viewer's command with it. Both report a drop — the pin one gated warning,
//! this one a limit id — and neither answers the viewer. [docs/found/Q743.md]
//! records it.

use ferroan_client::{SceneAnswer, SceneReply, TelehubMessage};
use ferroan_scene::telehub::{TelehubCommand, TelehubInput};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::region_info_write::RegionWriteJob;
use crate::staff::StaffGate;

/// The (260) `telehub` request (Q743): the pin's gate, then one job on the
/// region's write queue.
///
/// The command word is parsed here rather than at the circuit, because the
/// pin's `switch` (`EstateManagementModule.cs` 1577-1612) runs after the gate
/// and after the `param1` conversion, and an unrecognised word is the pin's
/// `default:` — no mutation and the reply at 1614 — rather than an error. The
/// circuit has already done what the pin does before the gate: read the word
/// outside the `try` (11277) and convert `param1` inside it (11280-11284),
/// leaving zero for `info ui` and for a word that will not convert.
pub fn estate_telehub(
    jobs: mpsc::Sender<RegionWriteJob>,
    staff: &StaffGate,
    agent: Uuid,
    message: TelehubMessage,
) -> SceneAnswer {
    // 11274: the gate, before either parameter is read and before the event.
    if !staff.can_issue_estate_command(agent) {
        return SceneAnswer::Ready(Ok(SceneReply::Applied));
    }
    let input = TelehubInput {
        agent,
        command: TelehubCommand::parse(&message.command),
        param1: message.param1,
    };
    match jobs.try_send(RegionWriteJob::Telehub(input)) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            ferroan_diag::refuse(
                ferroan_diag::REGION_INFO_WRITES,
                ferroan_diag::Kind::Hard,
                crate::region_info_write::WRITE_QUEUE as u64,
                crate::region_info_write::WRITE_QUEUE as u64 + 1,
                "telehub",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the region write worker is gone; a telehub write was dropped"
            );
        }
    }
    SceneAnswer::Ready(Ok(SceneReply::Applied))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region_info_write::WRITE_QUEUE;

    /// The estate owner, one of its managers and a stranger. `0x743` is this
    /// item's own number, so an id here cannot be another row's agent.
    const OWNER: Uuid = Uuid::from_u128(0x743_0001);
    const MANAGER: Uuid = Uuid::from_u128(0x743_0002);
    const STRANGER: Uuid = Uuid::from_u128(0x743_0003);

    /// The five words the handler's `switch` (`EstateManagementModule.cs`
    /// 1577-1612) matches exactly, and a sixth its `default` at 1610-1611 takes.
    const WORDS: [&str; 6] = [
        "info ui",
        "connect",
        "delete",
        "spawnpoint add",
        "spawnpoint remove",
        "not a word",
    ];

    /// A gate in the mode a region with no `[Permissions]` section runs. The
    /// default `permissionmodules` is `DefaultPermissionsModule`
    /// (`config.rs` 2188-2199), so `StaffPermissions::Enforce` is that mode,
    /// and in it [`StaffGate::can_issue_estate_command`] admits the owner and
    /// the managers and refuses everyone else, the nil UUID included
    /// (`staff.rs` 403-411). The estate leg is [`StaffGate::apply_store`], the
    /// same call the estate cap's write uses.
    fn gate() -> StaffGate {
        let base = "http://127.0.0.1:9000";
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={base}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n[Estates]\nDefaultEstateOwnerUUID={OWNER}\n"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\nLocation=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        let config = crate::config::RegionConfig::from_configs(&server, &regions).unwrap();
        let mut gate = StaffGate::from_config(&config);
        gate.apply_store(ferroan_scene::EstateAccess {
            owner: Some(OWNER),
            managers: vec![MANAGER],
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

    fn message(word: &str, param1: u32) -> TelehubMessage {
        TelehubMessage {
            command: word.to_owned(),
            param1,
        }
    }

    /// The refusals one limit id has reported, read the way `give_drive.rs`'s
    /// and `region_restart.rs`'s tests read them: `ferroan_diag::metrics`
    /// renders one counter per `(limit, action)` pair
    /// and the action label for a refusal is `refuse`.
    fn refusals(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// **A visitor's request changes nothing**, and this is that proof. The pin
    /// asks `CanIssueEstateCommand(c.m_agentId, false)` at `LLClientView.cs`
    /// 11274 and the `return` at 11288 runs whether or not the gate passed, so a
    /// refused agent gets no conversion, no event, no packet, no alert and no
    /// error. Every word the handler knows is sent here, as well as one its
    /// `default` takes for a word it does not know and the empty one a packet
    /// whose first block carries no word arrives with, so the witness is not one
    /// command's good luck: seven requests from a stranger and the queue holds
    /// nothing after any of them.
    ///
    /// The test cannot witness the whole of the order the pin keeps, and says so
    /// rather than claiming more. The gate at 11274 does precede the word read
    /// at 11277 and the `param1` conversion at 11280-11284, and
    /// [`estate_telehub`] keeps that order — but [`TelehubCommand::parse`] is
    /// total, answering [`TelehubCommand::Unknown`] for every word it does not
    /// know, so moving the parse above the gate would change no observable
    /// answer for any agent. What the queue *can* show is the half that matters:
    /// the gate is asked before the job is queued, and a refused agent's word
    /// never reaches the queue at all.
    ///
    /// The gate's own standing is checked **before** the loop, so a gate that
    /// admits everyone fails here with a message about the gate and not three
    /// lines later with a message about a queued job: the refusal has to be the
    /// estate check and not a mode the fixture happened to build. The owner and
    /// a manager are both admitted by the same call the stranger and the nil
    /// UUID are refused by.
    ///
    /// [`estate_telehub`] takes its sender **by value** and drops it, so the
    /// channel a test hands it closes when the call returns and `try_recv`
    /// then answers `Closed` and not `Empty`. Each iteration therefore holds a
    /// clone of its own sender until after the read, and the assertion names
    /// `Empty`: a closed channel is not an empty one, and reading it as empty
    /// would witness the opposite of what this test is for.
    #[tokio::test]
    async fn a_refused_agent_queues_nothing_whatever_the_word() {
        let gate = gate();
        assert!(gate.can_issue_estate_command(OWNER), "the estate owner");
        assert!(gate.can_issue_estate_command(MANAGER), "an estate manager");
        assert!(
            !gate.can_issue_estate_command(STRANGER),
            "a stranger is neither, so the gate is enforcing and this is not a mode that admits all"
        );
        assert!(
            !gate.can_issue_estate_command(Uuid::nil()),
            "IsAdministrator and IsEstateManager each reject nil first"
        );
        // The six words `WORDS` holds — the five the handler's `switch` matches
        // exactly and the one its `default` takes for a word it does not know —
        // and the empty one: a packet whose first block carries no word still
        // answers `Some` from the recognizer, so the region leg can be handed
        // `""` (`crates/ferroan-client/src/estate_owner_message.rs` 1384-1385),
        // and the pin's `switch` sends it to the same `default:` at 1610-1611.
        // The gate at 11274 is asked before any of the seven is read, which is
        // the half this test carries.
        for word in WORDS.into_iter().chain([""]) {
            let (jobs, mut inbox) = mpsc::channel(WRITE_QUEUE);
            let hold = jobs.clone();
            let answer = estate_telehub(jobs, &gate, STRANGER, message(word, 7));
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "{word}: the pin's silent return at 11288 is not a refusal the circuit sees"
            );
            assert!(
                matches!(inbox.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
                "{word}: a stranger's request queued a job"
            );
            drop(hold);
        }
    }

    /// A staff agent's command arrives as **one job** carrying the word's own
    /// meaning and the `param1` the packet case converted, and the three cases
    /// the handler reads `param1` for are the three this test sends: `connect`
    /// and `spawnpoint add` take it as a local prim id
    /// (`Scene.GetSceneObjectPart((uint)param1)`, 1584 and 1599) and
    /// `spawnpoint remove` as a list index (`RemoveSpawnPoint((int)param1)`,
    /// 1607). `u32::MAX` on the remove is the fixture's own recorded row, which
    /// arrives as `-1` once the handler casts it, and the frame's answer to that
    /// index is what `fixtures/telehub/observations.json` measures.
    ///
    /// `info ui` is here for the other half: the circuit converts nothing for it
    /// (11276-11285 leaves the declared `0u`) and the handler's `break` at
    /// 1579-1580 reads none, so the job carries the zero the declaration leaves
    /// there. The recording's `info ui` rows are the witness for that; this test
    /// carries only the queue side of it.
    ///
    /// `delete` and the unknown word are here because they mutate nothing and
    /// still queue: the pin raises the handler whatever the word, and the
    /// handler's own guards are the frame's to apply.
    #[tokio::test]
    async fn a_staff_agents_command_is_one_job_with_the_param1_the_case_read() {
        let gate = gate();
        for (word, param1, expected) in [
            ("connect", 42u32, TelehubCommand::Connect),
            ("spawnpoint add", 43u32, TelehubCommand::SpawnPointAdd),
            (
                "spawnpoint remove",
                u32::MAX,
                TelehubCommand::SpawnPointRemove,
            ),
            ("delete", 0u32, TelehubCommand::Delete),
            ("info ui", 0u32, TelehubCommand::InfoUi),
            ("not a word", 0u32, TelehubCommand::Unknown),
        ] {
            let (jobs, mut inbox) = mpsc::channel(WRITE_QUEUE);
            // Held past the call for the reason the test above gives: the
            // sender goes into `estate_telehub` by value and the channel would
            // close, and a closed channel reads as neither empty nor full.
            let hold = jobs.clone();
            let answer = estate_telehub(jobs, &gate, MANAGER, message(word, param1));
            assert!(
                matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
                "{word}: the circuit's answer is Applied whatever the command did"
            );
            let job = match inbox.try_recv() {
                Ok(job) => job,
                Err(error) => panic!("{word}: the queue took no job: {error:?}"),
            };
            let RegionWriteJob::Telehub(input) = job else {
                panic!("{word}: the queue took a job that is not the telehub's");
            };
            assert_eq!(input.agent, MANAGER, "{word}: the viewer to answer");
            assert_eq!(input.command, expected, "{word}");
            assert_eq!(
                input.param1, param1,
                "{word}: param1 rides as the circuit converted it"
            );
            assert!(
                matches!(inbox.try_recv(), Err(mpsc::error::TryRecvError::Empty)),
                "{word}: one command is one job and not two"
            );
            drop(hold);
        }
    }

    /// **A full queue drops the job, reports the bound, and answers the circuit
    /// `Applied` — and the viewer is not answered.** The pin's viewer packet
    /// queue is bounded at 5000 and past that `QueueJob` returns `false` without
    /// running the handler (`JobEngine.cs` 66, 187, 204-215), so 1614-1615 never
    /// runs and the viewer gets nothing. The same is true here and for the same
    /// reason: the `TelehubInfo` packet is sent from the frame leg inside the
    /// worker, and a job that never arrives sends nothing. What this test
    /// carries is the half that is Ferroan's own — the bound is reported under
    /// `region.info-writes`, and `estate_telehub` answers the circuit `Applied`
    /// whether or not the job arrived — and that answer is not a packet:
    /// `post_scene` drops it (`crates/ferroan-client/src/circuit.rs`
    /// 4852-4857), so it reaches no viewer and witnesses nothing about one. The
    /// two bounds count different things — 5000 packets per viewer against 16
    /// stored-row writes per region — and [docs/found/Q743.md](../../../docs/found/Q743.md)
    /// records the divergence.
    ///
    /// The counter is process-global and keyed by `(limit, action)` and not by
    /// route, so the witness is that the refusal was reported **at least once**
    /// under `region.info-writes` and not that it was reported exactly once: the
    /// other six paths on this queue report under the same id and their tests run
    /// in this same binary. The route label `telehub` is in the log line
    /// `ferroan_diag::hit` renders and not in the counter, and no test here reads
    /// that line, which is recorded in `docs/found/Q743.md` too.
    #[tokio::test]
    async fn a_full_queue_drops_the_job_reports_the_bound_and_answers_the_circuit() {
        let gate = gate();
        let (jobs, mut inbox) = mpsc::channel(WRITE_QUEUE);
        // Held past the call so the channel stays open, and nothing is read off
        // the inbox until after it: draining would free the very slots the
        // refusal needs, and a queue that empties first proves nothing about the
        // bound.
        let hold = jobs.clone();
        for _ in 0..WRITE_QUEUE {
            jobs.try_send(RegionWriteJob::Telehub(TelehubInput {
                agent: OWNER,
                command: TelehubCommand::InfoUi,
                param1: 0,
            }))
            .expect("a channel of WRITE_QUEUE slots takes WRITE_QUEUE sends");
        }

        let before = refusals(&ferroan_diag::metrics(), ferroan_diag::REGION_INFO_WRITES);
        let answer = estate_telehub(jobs, &gate, MANAGER, message("connect", 7));
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "a dropped job still answers the circuit Applied, which post_scene drops"
        );
        let after = refusals(&ferroan_diag::metrics(), ferroan_diag::REGION_INFO_WRITES);
        assert!(
            after > before,
            "the refusal reports region.info-writes: {before} before and {after} after"
        );

        // The bound read off the queue itself: exactly [`WRITE_QUEUE`] jobs,
        // every one of them a telehub's, and the seventeenth never arrived.
        let mut held = 0;
        while let Ok(job) = inbox.try_recv() {
            assert!(matches!(job, RegionWriteJob::Telehub(_)));
            held += 1;
        }
        assert_eq!(
            held, WRITE_QUEUE,
            "the queue held its bound and not one job more"
        );
        drop(hold);
    }
}
