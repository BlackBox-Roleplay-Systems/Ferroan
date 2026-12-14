// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The scene-chat seam (Q364, the P4.F3.1 whisper/say/shout row): the chat
//! line the frame's `llWhisper` and `llShout` handlers compute, and the sink
//! the region installs to deliver it.
//!
//! The pin's `llWhisper`/`llSay`/`llShout` cut the text in the API
//! (`CapChatBytes`, `LSLSystemAPI.cs` 1572-1581 at Pin10) and speak it through
//! `HostSimChat` (670-683): `Scene.SimChat` with `fromAgent` false, which
//! raises `OnChatFromWorld` on the calling thread. The chat module then
//! reaches the viewers on channel 0 and `DEBUG_CHANNEL` only
//! (`ChatModule.cs` 189-195), and the script engine's listen manager hears
//! every channel (`PhloxListenManager.DeliverChat`). The frame owns the scene
//! state the chat is spoken from — the part's position, name and owner — so
//! the frame computes the cut line (D39) and hands it to the installed sink;
//! the sink, which the region installs over the viewer audience and the listen
//! manager, does the delivery. The crate direction puts both out of the
//! frame's reach — the region depends on the scene, not the other way round —
//! so the frame owns the trait, the way the remote-data row owns
//! [`RemoteDataDoor`](crate::remote_data::RemoteDataDoor).
//!
//! `llSay` is not here: its binding predates this row (Q232 bound the default
//! script's `ll.Say`, and the region-start session records its says through
//! the start outbox), so the say line reaches the same sink from the region's
//! say delivery rather than from a scene-call handler. The three functions
//! share the cut, the chat types and the ranges; only the entry differs.

use uuid::Uuid;

/// `SlConst.DEBUG_CHANNEL` (`SlConst.cs` 77 at Pin10): 2147483647. Object chat
/// on this channel reaches the speaking part's owner only, as
/// `ChatTypeEnum.DebugChannel` (Q364).
pub const DEBUG_CHANNEL: i32 = i32::MAX;

/// `ChatTypeEnum.DebugChannel` (`ChatTypeEnum.cs` 30-42 at Pin10): 6. The
/// chat module rewrites object chat on `DEBUG_CHANNEL` to this type before
/// the owner test (`ChatModule.cs` 212), and it carries no distance cap
/// (`TrySendChatMessage`'s `default` arm).
pub const DEBUG_CHAT_TYPE: u8 = 6;

/// One line of script chat as the frame computed it: the type, the channel,
/// the cut message, and the speaking part's identity and pose.
///
/// The fields are the ones the pin's delivery reads. `kind` is a
/// `ChatTypeEnum` value — [`CHAT_WHISPER`](ferroan_scripting::CHAT_WHISPER),
/// [`CHAT_SAY`](ferroan_scripting::CHAT_SAY) or
/// [`CHAT_SHOUT`](ferroan_scripting::CHAT_SHOUT) — and fixes both the viewer
/// packet's chat type and the listen range. `message` is the text after the
/// API cut (`CapChatBytes`, 1024 UTF-8 bytes), so a listener hears the same
/// cut the viewer's packet carries. `speaker` is the part's UUID (the pin's
/// `m_host.UUID`, the chat's `SenderUUID`), `name` the part's name and
/// `owner` the part's `OwnerID` — the debug-channel owner test and the
/// packet's owner field read it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptChat {
    /// The `ChatTypeEnum` value: whisper, say or shout.
    pub kind: u8,
    /// The channel the script spoke on.
    pub channel: i32,
    /// The message after the API cut.
    pub message: String,
    /// The speaking part's UUID.
    pub speaker: Uuid,
    /// The speaking part's name.
    pub name: String,
    /// The speaking part's world position.
    pub position: [f32; 3],
    /// The speaking part's owner id.
    pub owner: Uuid,
}

/// The scene-chat sink: where the frame's `llWhisper` and `llShout` handlers
/// hand the chat they computed.
///
/// The region installs one over the viewer audience and the listen manager;
/// `deliver` runs on the frame thread, inside the scene call that made the
/// chat, so an implementation that reaches a thread the frame must not block
/// on — the script thread, whose command loop runs between drives — queues
/// and returns rather than waits, the shape the remote-data pump's posts
/// follow. No sink installed is the pin's null-host case for delivery: the
/// cut line is computed and dropped, as `HostSimChat` drops a chat the scene
/// never raises.
pub trait ScriptChatSink: Send + Sync {
    /// Delivers one chat line. Runs on the frame thread; never blocks on a
    /// thread the frame owes an answer.
    fn deliver(&self, chat: ScriptChat);
}
