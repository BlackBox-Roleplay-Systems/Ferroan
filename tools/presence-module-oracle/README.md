# Presence module oracle

Runs the pinned `PresenceModule` on the pin's own client stack and records what the viewer's `GenericMessage` (261) door answers with, in [fixtures/presence-module/observations.json](../../fixtures/presence-module/README.md). Every observation is the pin's own code: the packet enters through `LLClientView.ProcessInPacket` (12990 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), dispatches through `ProcessPacketMethod` (777-810) onto the client's own `JobEngine`, runs `HandleGenericMessage` (8983-9014), which calls the handler `PresenceModule.OnNewClient` registered (113), which is `PresenceModule.OnRequestOnlineNotification` (116-146), which asks the presence service and answers with `SendAgentOnline` (3446-3462) and `SendAgentOffline` (3464-3478). Ordinary `cargo xtask check` does not run it; the recording it leaves behind is read by three Rust tests that do.

```sh
cargo xtask presence-module generate   # writes the fixture
cargo xtask presence-module verify     # rebuilds and compares, exit 0 or not
```

Both need the .NET SDK and the pin. The task prepares a task-owned clone of it, checks the revision against `docs/REFERENCES.md`, builds the tool against `OpenSim.Framework`, `OpenSim.Services.Interfaces`, `OpenSim.Region.CoreModules`, `OpenSim.Region.ClientStack.LindenUDP` and `OpenSim.Tests.Common`, and passes the fixture directory and the 40-hex revision. `verify` recomputes every case and compares; it is the leg that says the recording still says what the port claims.

## What the world is

`SceneHelpers`' scene, a `TestLLUDPServer` that is never started, a real `LLUDPClient` and a real `LLClientView` — the xfer oracle's pattern. The difference is where the answer is read from. `SendAgentOnline` and `SendAgentOffline` go through `OutPacket` (12895-12971) to `LLUDPServer.SendPacket`, which `TestLLUDPServer` overrides (62-67) to record the packet and its throttle category and never call the base, so no datagram is split and nothing is enqueued. Each case therefore records `TestLLUDPServer.PacketsSent` and serialises it itself.

Three consequences are recorded rather than hidden.

**The recorded bytes are the datagram, and not what `Packet.ToBytes()` returns.** `ToBytes` sets the zerocoded flag and leaves the body alone; `SendPacketData` (763-835) then reads that flag (767), calls the pin's own `LLUDPServer.ZeroEncode` (711-750), keeps the coded form only while `testlen <= dataLength` (777-782) and clears the flag when the coded form came out longer (783-784). `Wire()` below does those two steps, so an outgoing notification takes the server's rule and a request takes the viewer's. A recording of `ToBytes` alone is a datagram no decoder can read, because the flag says the body is coded and the body is not — and Ferroan's own inbound path would refuse it, so the case would prove nothing about the door.

**The MTU split is not observable.** `LLUDPServer.SendPacket` (687-709) splits a packet that `HasVariableBlocks` and whose `Length + 20` is past `MTU` 1400 (238), and both notifications qualify: the `long-list` case's 86-id list is 1387 bytes. The split is inside the base the override never calls, so no recording can witness it. [docs/found/Q862.md](../../docs/found/Q862.md) records the divergence and why it is framing and not an answer, and the manager's ruling that the split leaves Q862 for the shared splitter Q884 builds on the circuit's send path.

**The recorded datagram carries no sequence number and no appended acks**, which `SendPacketData` and the outgoing-packet queue write after this point. The replay compares flags and length and leaves those four bytes to the circuit's own counter.

## The presence service

A stub of the pin's own `IPresenceService` interface (six members, `IPresenceService.cs` 59-105), reached through the module's own protected field rather than through the scene. `SceneHelpers` registers a `LocalPresenceServicesConnector` as the scene's `IPresenceService` (`SceneHelpers.cs` 74, 91, 311-325), `SceneBase.RegisterModuleInterface` appends without replacing (`SceneBase.cs` 407-419) and `RequestModuleInterface<T>` answers the first entry (493-499), so a stub registered on the scene would sit behind the connector and never be asked. Setting `PresenceModule.m_PresenceService` (51) before `PresenceService` (53-65) first reads it is the estate-delta oracle's workaround for the same shape (`tools/estate-delta-oracle/Program.cs` 413-446).

The stub answers in one of four shapes, and the recording keeps them apart because the pin's caller does not: rows, JSON `null`, the word `throws`, and rows whose `UserID` text the uuid constructor will not read.

## The job engine

The client's own `JobEngine`, started, because `QueueJob` returns without queueing when the engine is not running (`JobEngine.cs` 184-185) and `ProcessPacketMethod` discards that return value (786). A queue that silently dropped the packet would record an empty answer and look like a pass. Each case therefore queues a sentinel job after the packet: one worker, a FIFO queue, so the sentinel firing proves the packet's job ran.

## What only the assembly knows

`OpenMetaverse.UUID`'s string constructor. Both of the handler's walks build a uuid from text — `new UUID(pi.UserID)` at 131 from the service's answer and `new UUID(s)` at 137 from the parameter the viewer sent — and no source reading settles which texts it reads. The `uuid-ctor` case puts thirty texts through it and records the sixteen bytes each produced or the word `throws`; the `uuid-ladder` case puts fourteen through the whole handler and records the packet each became. `ferroan_protocol::uuid_from_text` is measured against the thirty directly, and the fourteen are measured through the handler's own two walks in `crates/ferroan-region/src/presence_bridge.rs` and then through the circuit's inbound path, which posts the parameter text whatever the constructor makes of it. `Uuid::parse_str` is neither: it refuses the space-padded and tail-carrying forms the constructor reads, and accepts the urn and brace forms it throws on.

The same case set carries the `Util.FieldToString` rule the door depends on. `raw16` sends sixteen raw bytes as one parameter and records what the handler was handed — the hex dump at `Util.cs` 1680-1740, not a uuid — and `env.terminator` records what `FieldToString` does with a field it cannot find the end of: `read-back` is the text with its NUL dropped, and `read-back-unterminated` loses the last character, which is what makes a fixture written without terminators vacuous rather than wrong.

## Regenerating

1. `cargo xtask presence-module generate`. It refuses any pin whose revision is not the one `docs/REFERENCES.md` names.
2. Run `cargo test -p ferroan-region --bins`, `cargo test -p ferroan-client --lib` and `cargo test -p ferroan-protocol --test presence_module_uuid`. A changed verdict fails where the port and the pin now disagree; investigate before touching any expectation.
3. The case list lives in `Program.cs`. Adding a case is an edit there, in the case-count assertion each replay makes, and in [fixtures/presence-module/README.md](../../fixtures/presence-module/README.md).