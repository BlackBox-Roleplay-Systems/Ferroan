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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/PresenceModule.cs
//   Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/BasePresenceServiceConnector.cs
//   Source/OpenSim.Framework.Monitoring/JobEngine.cs
//   Source/OpenSim.Region.CoreModules/Avatar/UserProfiles/UserProfileModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The circuit's `GenericMessage` (261) door (Q862, row P5.109): the method
//! table a viewer's packet is looked up in, the one method this row answers, the
//! bridge that takes it off the circuit's own loop, and the (322) and (323)
//! notifications the answer becomes. C# registers 261 async
//! (`LLClientView.cs` 8536) and runs each method on the client's
//! `m_asyncPacketProcess` job queue, so the loop keeps answering pings, resends,
//! ACKs and `AgentUpdate`s while the presence service is asked; this file is that
//! half of the shape, and [`super::circuit_groups`]'s [`State::request_group`] —
//! Q758's bridge — is the one it copies.
//!
//! Q862 follows the rule Q758 set when it moved the group requests out of
//! `circuit.rs` and edited no body: a method of this row lands here and not in
//! `circuit.rs`, which is busy, and the declaration, the packet arm in the decode
//! chain and the serve loop's select arm are the whole of its edit there. Every
//! item is `pub(super)`. The bound is `client.generic-requests`
//! ([`MAX_GENERIC_REQUESTS`],
//! [docs/limits/client.generic-requests.md](../../../docs/limits/client.generic-requests.md)).
//!
//! The parameter list of one message needs no bound of its own. It arrives inside
//! a datagram, and the inbound path refuses a datagram past `MAX_DATAGRAM` with
//! `udp.datagram`. The recording fixes the geometry: decoding its
//! three-parameter datagram leaves 92 bytes of fixed fields before the first
//! parameter and 38 bytes for each one after it, a length byte and a
//! 36-character text with its NUL. Its longest case, 86 parameters, is a
//! 3370-byte datagram whose coded form came out longer than the raw one, so the
//! send path cleared the flag and the body went out as it stands. Ten bytes of
//! header and message number make the fixed part 102, which leaves
//! `MAX_DATAGRAM` room for 105 of them. Each becomes one term of a single
//! `getagents` call rather than a call of its own.

use super::*;

/// The method `PresenceModule.OnNewClient` registers (`PresenceModule.cs` 113 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`). `AddGenericPacketHandler`
/// (`LLClientView.cs` 765-770) lower-cases and trims the name a module registers
/// and `HandleGenericMessage` (8990) does the same to the name the packet
/// carries, so this is the normalised form and the comparison is against it.
const REQUEST_ONLINE_NOTIFICATION: &str = "requestonlinenotification";

impl State {
    /// `HandleGenericMessage` (`LLClientView.cs` 8983-9014): the method name is
    /// read through `Util.FieldToString`, lower-cased and trimmed (8990), and
    /// looked up in the client's handler table, and on a hit every
    /// `ParamListBlock.Parameter` becomes one entry of the string list the
    /// handler is handed (8997-9001).
    ///
    /// The list is the text and nothing more. The handler asks the presence
    /// service for those very strings (124) and turns them into uuids only from
    /// the answer and only afterwards (131, 137), so a parameter that is not a
    /// uuid still reaches the service and the message still goes unanswered —
    /// two observable events, in that order, and a circuit that parsed here
    /// would lose the first. `ferroan_protocol::uuid_from_text` is the rule the
    /// constructor that does the parsing follows, and the region's bridge holds
    /// it.
    ///
    /// The pin builds a second list beside this one and hands it to an event with
    /// no subscriber: `msgBytes` (8995, appended at 9000) is one `byte[]` per
    /// parameter, copied at 9005 and invoked into `OnBinaryGenericMessage` (72),
    /// which nothing in `Source/` or `Tests/` at this pin subscribes to. So the
    /// parameters' raw bytes are on the pin's path and dropped there, and this
    /// port carries the text alone; a method that had to see a field the text
    /// rule mangles would have to read the packet again.
    /// [docs/tranquillity-bugs/tb464](../../../docs/tranquillity-bugs/tb464-onbinarygenericmessage-is-invoked-with-no-subscriber.md)
    /// files it.
    ///
    /// Two of the pin's three ways to do nothing are this match's `_` arm. An
    /// empty table is its `Count == 0` early return (8985-8986), and a name no
    /// module registered is its dictionary miss (8992); both build nothing and
    /// fire nothing, and so does a name Ferroan's own code does not answer. The
    /// third is the handler's own exception, which `HandleGenericMessage`'s catch
    /// (9008-9012) swallows after logging; this port's answer for it is the
    /// region's refused post, which is the same nothing from the viewer's side.
    ///
    /// The guard on the one method is the first of those two. A region whose
    /// `[Modules]` section says `Setup_PresenceModule = disabled` never loads
    /// `PresenceModule` (`RegionModulesControllerPlugin.cs` 104 and 259-266), so
    /// `OnNewClient` (111-114) never runs and the method is not in the table:
    /// the packet builds nothing, the presence service is not asked and nothing
    /// is sent. Ferroan holds one method and one module, so the guard is the
    /// whole of the table's membership and the `_` arm is both misses.
    pub(super) fn request_generic(
        &mut self,
        expect: &CircuitExpect,
        message: &GenericMessage,
    ) -> Result<(), CircuitError> {
        let method = field_to_string(&message.method_data.method);
        let method = method.to_lowercase();
        let method = method.trim();
        // Read beside the match and not in its guard, so the arm body's `&mut
        // self` is not behind a borrow of the same field.
        let loaded = self.presence_module;
        match method {
            REQUEST_ONLINE_NOTIFICATION if loaded => {
                // `Util.FieldToString` drops the terminator the viewer wrote and
                // hex-dumps a field with any byte outside printable ASCII, tab,
                // CR, LF or NUL (`Util.cs` 1680-1740), so a raw sixteen-byte uuid
                // arrives as a hex dump and is not a uuid the region can read.
                // The port holds the same text and reaches the same answer.
                let args = message
                    .param_list
                    .iter()
                    .map(|block| field_to_string(&block.parameter))
                    .collect();
                self.request_online_notification(expect, args)
            }
            _ => Ok(()),
        }
    }

    /// `PresenceModule.OnRequestOnlineNotification` (116-146): one post for the
    /// whole parameter list, because the handler asks the presence service for
    /// every id in one `getagents` call (124) and answers with both lists at
    /// once. An empty list posts too and stops in the region: the connector the
    /// scene registers as its `IPresenceService`
    /// (`BasePresenceServiceConnector.cs` 64) answers an empty request with an
    /// empty array at 124-125, before it delegates to the service that would
    /// have made the call, so nothing is asked and both lists stay empty and the
    /// two guards at 142-145 hold both packets back.
    pub(super) fn request_online_notification(
        &mut self,
        expect: &CircuitExpect,
        args: Vec<String>,
    ) -> Result<(), CircuitError> {
        self.request_generic_bridge(
            expect,
            SceneCall::RequestOnlineNotification(args),
            |result| match result {
                Ok(SceneReply::PresenceNotifications(notices)) => {
                    Some(GenericAnswer::PresenceNotifications(notices))
                }
                // A region with no presence service answers `Missing`, which is
                // the pin's null `IPresenceService` throwing into the catch: no
                // channel message, no packet.
                _ => None,
            },
        )
    }

    /// The serve loop's arm for one finished answer.
    /// `PresenceModule.OnRequestOnlineNotification` (142-145) sends the (322)
    /// first and the (323) after it, each only when its own list is not empty,
    /// and `SendAgentOnline` and `SendAgentOffline` (3446-3478) each queue one
    /// packet carrying every `AgentBlock`. It is a port of its own so the replay
    /// drives the two sends the arm makes and not a copy of them.
    pub(super) fn apply_generic_answer(
        &mut self,
        notices: ScenePresenceNotifications,
    ) -> Result<(), CircuitError> {
        self.send_agent_online(notices.online)?;
        self.send_agent_offline(notices.offline)?;
        Ok(())
    }

    /// [`State::request_group`] in `circuit_groups.rs` on the same bound, the
    /// same count and — since Q759's first FIX moved that one off its task per
    /// request — the same shape: both hand their work to one worker per circuit
    /// instead of starting a task per request. `JobEngine.QueueJob`
    /// (`JobEngine.cs` 182-216) puts the work on the client's own queue and its
    /// single worker (71 and 75) runs
    /// one action to completion (246) before it takes the next, so two requests
    /// for the same agent finish in the order the viewer posted them and a slow
    /// first lookup cannot land after a newer one and overwrite it.
    ///
    /// The circuit's own task does not wait, which is the half of the shape that
    /// keeps pings, resends, ACKs and `AgentUpdate`s moving while the presence
    /// service is asked: it raises the count, queues the job and returns. The
    /// count is what [`MAX_GENERIC_REQUESTS`] reads and what the replay's wait
    /// settles on, so the worker lowers it as its last instruction and a job that
    /// was never admitted never raised it.
    /// `pub(super)` and not private from Q862 onward: Q914's three friendship
    /// doors (`circuit_friends.rs`) post onto the same one queue and worker, and
    /// the pin registers all of those packets async on the same engine
    /// (`LLClientView.cs` 8546-8548), so the count, the queue and the worker are
    /// one bound and not two.
    pub(super) fn request_generic_bridge(
        &mut self,
        expect: &CircuitExpect,
        call: SceneCall,
        answer: impl FnOnce(SceneResult) -> Option<GenericAnswer> + Send + 'static,
    ) -> Result<(), CircuitError> {
        // The engine and its queue are created together with the login scene, so
        // a circuit without one has no bridges and no count, and this is the
        // whole of the test for both.
        let Some(engine) = self.async_engine.clone() else {
            return Ok(());
        };
        let waiting = engine.presence.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_GENERIC_REQUESTS {
            engine.presence.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_GENERIC_REQUESTS,
                Kind::Hard,
                MAX_GENERIC_REQUESTS as u64,
                waiting as u64 + 1,
                "presence",
            );
            return Ok(());
        }
        let job = AsyncJob::Presence(Box::new(GenericJob {
            agent: expect.agent_id,
            call,
            answer: Box::new(answer),
        }));
        match engine.jobs.try_send(job) {
            Ok(()) => Ok(()),
            // The worker is gone, which is the circuit's: its serve loop has
            // dropped the answer channel and nothing is answered for.
            Err(mpsc::error::TrySendError::Closed(_)) => {
                engine.presence.fetch_sub(1, Ordering::AcqRel);
                Ok(())
            }
            // Unreachable while the count holds: every admitted job occupies a
            // slot of the same depth until the worker finishes it. Reported
            // rather than swallowed, as the answer channel's own full arm is.
            Err(mpsc::error::TrySendError::Full(_)) => {
                engine.presence.fetch_sub(1, Ordering::AcqRel);
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_GENERIC_REQUESTS,
                    Kind::Hard,
                    MAX_GENERIC_REQUESTS as u64,
                    MAX_GENERIC_REQUESTS as u64 + 1,
                    "presence",
                );
                Ok(())
            }
        }
    }

    /// `LLClientView.SendAgentOnline` (3446-3462): one (322) carrying every id
    /// as an `AgentBlock` that holds nothing but the id, reliable, on the task
    /// outbox — `OutPacket(onp, ThrottleOutPacketType.Task)` (3461). Packet 322
    /// carries no `AgentData`, so the circuit's own ids are not read and the
    /// packet's own header coding comes from the template's `Unencoded`.
    pub(super) fn send_agent_online(&mut self, online: Vec<Uuid>) -> Result<(), CircuitError> {
        // `PresenceModule.OnRequestOnlineNotification` (142) guards the send on
        // `online.Count > 0`, and an empty packet is not what either send writes.
        if online.is_empty() {
            return Ok(());
        }
        let message = OnlineNotification {
            agent_block: online
                .into_iter()
                .map(|agent_id| online_notification::AgentBlock { agent_id })
                .collect(),
            ..Default::default()
        };
        self.enqueue_agent_notification(&message)
    }

    /// `LLClientView.SendAgentOffline` (3464-3478): the same shape for the (323),
    /// at 3477 on the same outbox.
    pub(super) fn send_agent_offline(&mut self, offline: Vec<Uuid>) -> Result<(), CircuitError> {
        if offline.is_empty() {
            return Ok(());
        }
        let message = OfflineNotification {
            agent_block: offline
                .into_iter()
                .map(|agent_id| offline_notification::AgentBlock { agent_id })
                .collect(),
            ..Default::default()
        };
        self.enqueue_agent_notification(&message)
    }

    /// The outbox both notifications go through. A packet past `MAX_DATAGRAM` is
    /// refused by `enqueue_task` with `udp.datagram`'s own readout and swallowed
    /// here, as the group replies' sends are: the readout has already gone out,
    /// and the serve loop must not stop for a packet the viewer cannot receive.
    ///
    /// The pin does not refuse there. `LLUDPServer.SendPacket` (687-709) splits a
    /// packet that `HasVariableBlocks` and whose `Length + 20` is past the MTU,
    /// and both notifications qualify: the recording's 86-id list is a 1387-byte
    /// (322) and `1387 + 20` is past `LLUDPServer.MTU`'s 1400, while 85 ids make
    /// 1371 and stay under it. A list of 86 or more is reachable — the datagram
    /// bound above allows 105 parameters, which make a 1691-byte (322) — so this
    /// divergence is one a viewer can meet, and it is framing and not an answer:
    /// both sides stay under `MAX_DATAGRAM`, nothing is refused, and the ids
    /// arrive the same. `docs/found/Q862.md` records it, and records that the
    /// split itself cannot be witnessed through the recording, because
    /// `TestLLUDPServer.SendPacket`'s override (62-67) records the packet and
    /// never calls the base that would split it. The split itself is not built
    /// here: Q884 puts one shared splitter on the circuit's send path for every
    /// message and adds its own row, and `docs/found/Q862.md` records that a
    /// list too long for one datagram waits for it.
    fn enqueue_agent_notification<M: Msg>(&mut self, message: &M) -> Result<(), CircuitError> {
        if let Err(error) = self.enqueue_task(message)
            && !matches!(error, CircuitError::TooLarge)
        {
            return Err(error);
        }
        Ok(())
    }
}

// The worker this row's queue needed is no longer this row's. Q860's fix put the
// two halves of the pin's one generic-message dictionary on one queue and one
// worker, because that is what `m_asyncPacketProcess` is (`LLClientView.cs` 555
// and 8536, `JobEngine.cs` 71 and 75): a presence worker beside a profile worker
// let a later `requestonlinenotification` start while an earlier classifieds call
// was still pending at `UserProfileModule.cs` 563, and reach the viewer before
// the reply that was asked for first. The engine is `super::spawn_async_engine`,
// its queue is `super::AsyncEngine`, and this row's jobs arrive on it as
// [`super::AsyncJob::Presence`]; what stays here is the method's own half — the
// table lookup, the service call and the (322) and (323).
