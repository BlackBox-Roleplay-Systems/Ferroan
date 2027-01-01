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
//   Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs,
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Scripting/XMLRPC/XMLRPCModule.cs
//   Source/OpenSim.Region.CoreModules/Scripting/HttpRequest/HttpRequestModule.cs
//   Source/Phlox.ScriptEngine/AsyncCommand/Plugins/XmlRequest.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The remote-data door (Q443, the P4.G5.1 row): the seam the frame's five
//! remote-data scene-call handlers and the frame's pump reach the region's
//! XML-RPC module through.
//!
//! The crate direction puts the module out of the frame's reach — the region
//! depends on the scene, not the other way round — so the frame owns the
//! trait and the region installs an implementation over
//! [`XmlRpcModule`](ferroan_region) the way the damage rows install a
//! [`DamageListener`](crate::health::DamageListener). Nothing installs one in
//! this row: the transport row mounts the module and its listener, and until
//! then the scene runs the pin's null-module case — `RequestModuleInterface`
//! answers null (`LSLSystemAPI.cs` 15489, 15515, 15540, 15555 at Pin10
//! 7dbaf74dd6) — on every path, which is the shipped region's behavior with
//! no `[XMLRPC]` port (`XMLRPCModule.cs` 142-153 registers nothing while
//! disabled, and the shipped ini carries no port).
//!
//! The trait carries the module calls the bodies make and the pump's drain;
//! it does not carry the module's own types, so the frame never names a
//! region type. The pin's bodies are the contract, cited per method.

use std::fmt;

use uuid::Uuid;

/// Why a door call did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorError {
    /// A key text the pin's UUID constructor does not accept: the module's
    /// `new UUID(...)` throws where the pin's throws (`XMLRPCModule.cs`
    /// 281-282), and the calling body's catch turns the throw into a logged
    /// warning (`LSLSystemAPI.cs` 15544-15547, 15559-15562). The handler
    /// answers the pin's catch: the warning, and the call runs on.
    BadKey,
    /// A bound the module refused and reported under its own limit id
    /// (`xmlrpc.value-bytes`, `xmlrpc.outbound`, `xmlrpc.channels`): a
    /// Ferroan bound the pin does not have, so the handler answers the
    /// refusal and the script stops, the frame's established shape for a
    /// bound (`docs/found/Q568.md` records the module's bounds).
    Bound,
}

impl fmt::Display for DoorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadKey => write!(f, "a key the module's constructor did not accept"),
            Self::Bound => write!(f, "the module refused the call on one of its bounds"),
        }
    }
}

/// What a reply match did, as the module answers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyOutcome {
    /// The entry was found and marked processed with the reply's values
    /// (`RemoteDataReply` 296-303).
    Matched,
    /// No entry carried the message id or the channel: the module's warning
    /// at 306, which the module itself logs, and the call runs on.
    NotFound,
}

/// The door the frame's remote-data handlers and pump run through (Q443).
///
/// Every method mirrors one call the pin's bodies make, cited per method.
/// The implementation runs on the frame thread: the scene-call handlers run
/// inside the frame's request loop while the calling script thread waits,
/// and the pump runs on the frame's tick. The implementation must not block
/// on the script thread.
pub trait RemoteDataDoor: Send + Sync {
    /// `IsEnabled` (189-192): the port is set. The pin's open body checks it
    /// after the null check (`LSLSystemAPI.cs` 15490); the other bodies check
    /// no port because the pin's world never registers a disabled module
    /// (`XMLRPCModule.cs` 142-153) — their null checks (15517, 15541, 15556)
    /// and the pump's (`XmlRequest.cs` 60-64) meet null for one and take the
    /// absent path. The frame keeps that invariant for a door it is given: a
    /// disabled door answers the absent path on every handler, and the pump
    /// never drains it.
    fn enabled(&self) -> bool;

    /// `OpenXMLRPCChannel(m_localID, m_itemID, UUID.Zero)` (212-245): open
    /// the item's channel, the pin's dedup and all — a second open for the
    /// same item returns the first channel. The answer is the channel's key.
    fn open(&self, local: u32, item: Uuid, proposed: Uuid) -> Result<Uuid, DoorError>;

    /// `OutboundAllowed(World.RequestModuleInterface<IHttpRequestModule>(),
    /// "llSendRemoteData", dest)` (`LSLSystemAPI.cs` 15521-15522, the method
    /// at 15193-15202): the body's outbound pre-check, which runs before
    /// the module and on every region the pin ships —
    /// `HttpRequestModule.AddRegion` registers `IHttpRequestModule`
    /// unconditionally (`HttpRequestModule.cs` 224-226). The answer is false
    /// only for an absolute http or https destination the world's HTTP
    /// filter refuses: the absolute and scheme gates are the body's
    /// (15196-15197), and the `CheckAllowed` it calls at 15198 is the HTTP
    /// module's (`HttpRequestModule.cs` 452-455). A world with no HTTP module
    /// answers yes, as 15195 does — the state every Ferroan region is in
    /// until a row mounts one. The refusal's whole shape is the handler's:
    /// the empty text answer (the pin's `return string.Empty`, 15522), the
    /// trampoline's one-second sleep (15200) and the host's YEngine-form
    /// shout (15199, `YEngineError` 15212-15219) — the module never runs.
    fn outbound_allowed(&self, dest: &str) -> bool;

    /// `SendRemoteData(m_localID, m_itemID, channel, dest, idata, sdata)`
    /// (383-399): the outbound send, the module's own filter refusal
    /// (385-389) answering the all-zeros key. The send runs inline, as the
    /// module's contract states (`docs/found/Q568.md`); the transport the
    /// implementation holds is what puts the call on the wire.
    fn send(
        &self,
        local: u32,
        item: Uuid,
        channel: &str,
        dest: &str,
        idata: i32,
        sdata: &str,
    ) -> Result<Uuid, DoorError>;

    /// `RemoteDataReply(channel, message_id, sdata, idata)` (279-308): the
    /// inbound answer, the module's parse and the not-found warning included.
    fn reply(
        &self,
        channel: &str,
        message_id: &str,
        sdata: &str,
        idata: i32,
    ) -> Result<ReplyOutcome, DoorError>;

    /// `CloseXMLRPCChannel(UUID.Parse(channel))` (317-321) with the body's
    /// parse inside its try (`LSLSystemAPI.cs` 15557): the implementation
    /// parses the key the way the module's constructor does and answers
    /// [`DoorError::BadKey`] for text the constructor does not accept, as
    /// the pin's throw reaches the body's catch. An unknown channel removes
    /// nothing and answers nothing.
    fn close(&self, channel: &str) -> Result<(), DoorError>;

    /// The pump's drain (`XmlRequest.CheckXMLRPCRequests`,
    /// `Source/Phlox.ScriptEngine/AsyncCommand/Plugins/XmlRequest.cs`
    /// 55-112 at Pin10): every completed inbound request first, as
    /// `(item, kind-2 post)`, then every completed outbound answer, as
    /// `(item, kind-3 post)` — the pin's two loops in their own order. Each
    /// entry carries the item the pin posts it to
    /// (`rInfo.GetItemID()`, `srdInfo.ItemID`) and the six-argument event
    /// the pin builds: the type, the channel's text, the message id's text,
    /// the empty sender the delivery pushes, the integer and the text.
    /// Taking an entry out is the drain's own: the implementation runs the
    /// module's removal the pump runs after each get
    /// (`RemoveCompletedRequest` 365-380, `RemoveCompletedSRDRequest`), so
    /// the frame posts and nothing else.
    fn drain(&self) -> Vec<(Uuid, ferroan_scripting::RemoteDataPost)>;
}
