// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q368's dialog reply over the region's listens (P4.F3.4a): the inbound half
//! of `ScriptDialogReply`, from the circuit's post to the script's `listen`
//! handler.
//!
//! The pin reaches a script from a dialog button two hops. `HandlerScriptDialogReply`
//! (`LLClientView.cs` 9107-9124 at Pin10 `7dbaf74dd6`) types the reply as one
//! `OSChatMessage` of type `ChatTypeEnum.Region`, on the packet's channel, with
//! the button label as its message, sets `Sender` to the circuit client and
//! leaves `SenderUUID` at its `UUID.Zero` default; `ChatModule.OnChatFromClient`
//! (`ChatModule.cs` 160-187) raises `TriggerOnChatFromClient` at 164 *before*
//! its channel gate at 167, so a private dialog channel still reaches the
//! listens; and `PhloxEngine.DeliverSceneChat` (1057-1072) substitutes
//! `chat.Sender.AgentId` for the zero speaker key and `chat.Sender.Name` for an
//! empty name, then calls `ListenManager.DeliverChat`. `PhloxListenManager`
//! gives `Region` an unlimited range (506-507) and matches a non-zero
//! `FilterKey` against that speaker key (567-568), so a listen filtered to the
//! avatar's own key still matches.
//!
//! This module is the second hop and the third. The first — the circuit's read
//! of the packet and its post — is `ferroan-client`'s reply arm, and the
//! fan-out the pin's gate at 167 decides is `RegionChat::publish`, which the
//! arm still calls. What was missing is the delivery: no production scene call
//! carried the channel, the label or the speaker into the frame, so a reply on
//! the usual dialog channel reached no script.
//!
//! The manager is [`Scene::listens`], the one the four listen calls register
//! in (`frame/scene_listen.rs`), and the frame thread owns it for the reason it
//! owns the rest of the scene state (D39). The events it matches go to the
//! region's script thread, which is where each session's posted queue lives, and
//! they go without waiting: the frame posts while the script thread may sit
//! inside a scene call whose answer the frame owes, the shape
//! `ScriptThread::post_remote_data` states for the HTTP and XML pumps.
//!
//! What the pin keeps beside the delivery is not here. The region's own script
//! delivery thread holds a second [`ListenRouter`] that registers nothing
//! (`ferroan-region`'s `region_scripts.rs`, Q364), and handing one manager's
//! registrations to the other is the cross-thread move `docs/found/Q366.md`
//! records; Q368's reply is delivered by the manager that holds the
//! registrations, and that unification is not this row's.

use super::*;

// The four the delivery names. `src/frame.rs` gates its own copy of these
// behind `cfg(test)` for the test-only delivery, so this module takes its own:
// every one is used in every build here, and the workspace builds with
// `-D warnings`, which refuses an import that is not.
use ferroan_scripting::{CHAT_REGION, Chat, ListenEvent, ListenSink};

impl Scene {
    /// One `ScriptDialogReply` delivered to the region's listens (Q368).
    ///
    /// `agent` is the circuit the reply came from and `label` the button the
    /// viewer pressed. The delivery is the region-chat kind, whose unlimited
    /// range skips the distance test and the speaker's position lookup
    /// (`PhloxListenManager.cs` 506-507, 567-568 at Pin10), so no pose is
    /// asked for and the position is zero; and it is unaddressed, the
    /// destination `PhloxEngine.OnChatFromClient` (1048) leaves at `UUID.Zero`,
    /// which the chain's addressed test (540) then reads false.
    pub(super) fn deliver_dialog_reply(&mut self, agent: Uuid, channel: i32, label: &str) {
        // The speaker key is the pin's zero-`SenderUUID` fallback, the circuit's
        // own agent (1064-1066). The name has the same fallback at 1067-1069,
        // `chat.Sender.Name`, and Ferroan reads it off the seated presence: the
        // source `llDialog`'s owner block already reads (`scene_dialog`), and
        // the one the circuit's seat holds is gone by the time the reply arrives
        // (`circuit.rs`'s `pending_chat` is taken at the handshake). An agent
        // the region holds no presence for speaks an empty name, which is the
        // pin's own answer for a client with no name.
        let speaker_name = self
            .presences
            .get(&agent)
            .map(|avatar| self.presence_name(agent, avatar))
            .unwrap_or_default();
        let Some(thread) = self.script_clock.thread.clone() else {
            // No script thread, so no session holds a posted queue and no
            // registration can be answered. The pin's own null manager takes
            // the same branch: `ListenManager?.DeliverChat` (1070) is null
            // until `PhloxEngine.RegionLoaded` (434-435) builds it.
            return;
        };
        let mut sink = ScriptListenSink { thread: &thread };
        self.listens.deliver_chat(
            &Chat {
                kind: CHAT_REGION,
                channel,
                speaker_name: &speaker_name,
                speaker_key: agent,
                message: label,
                speaker_position: [0.0; 3],
                destination: Uuid::nil(),
            },
            &|_| None,
            &|_| None,
            &mut sink,
        );
    }
}

/// The production [`ListenSink`]: every registration a delivered chat matched
/// gets its event posted to the region's script thread, where the session's
/// posted queue holds it until its next drive.
struct ScriptListenSink<'a> {
    thread: &'a ScriptThread,
}

impl ListenSink for ScriptListenSink<'_> {
    fn post(&mut self, event: ListenEvent) {
        // The manager builds the event's key as the speaker's text key
        // (`listens.rs`'s `Uuid::to_string` at the post) and the LSL handler
        // reads its `key` argument as 16 bytes, which is what the post carries;
        // the text goes back to the bytes here. A key the manager's own output
        // does not parse cannot be produced by it, and the event is dropped
        // rather than posted under a key the handler cannot read.
        let Ok(key) = Uuid::parse_str(&event.key) else {
            log::warn!(
                "ferroan-scene: a delivered listen carried an unparseable speaker key; no script hears it"
            );
            return;
        };
        if let Err(error) = self.thread.post_listen_event(
            event.item,
            event.channel,
            event.name.as_bytes(),
            *key.as_bytes(),
            event.message.as_bytes(),
        ) {
            // A post the thread refuses is reported and the delivery goes on,
            // the shape the region's HTTP pump takes for the same reason
            // (`frame/run.rs`, `pump_http_response`).
            log::warn!(
                "ferroan-scene: a delivered listen event did not reach the script thread: {error}"
            );
        }
    }
}
