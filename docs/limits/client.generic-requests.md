# `client.generic-requests`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.generic-requests` | 8 admitted jobs per circuit on the one async engine — Q862's `GenericMessage` (261) method and Q914's three friendship packets | `crates/ferroan-client/src/{circuit,circuit_presence}.rs` | hard | no | C# registers 261 async (`LLClientView.cs` 8536) and runs each method on the client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs per client and dropped past that with a warning (`JobEngine.cs` 66, 182-216). Ferroan gives a circuit one worker task, started with its serve loop, that drains a queue of admitted jobs and runs each to completion before it takes the next — the pin's own shape, since `LLClientView.cs` 786 queues each method onto the client's `JobEngine` (555), which is built with the single-worker default (`JobEngine.cs` 71 and 75) and finishes one action (246) before the next — and caps the jobs admitted and not yet finished at 8 per circuit, because the one method this row answers today holds a presence-service `getagents` call with a 30-second timeout and a 1 MiB reply bound; a request past the cap is dropped with a readout and that message gets no reply, which is what the pin's 5000-job drop looks like from the viewer. An answer whose channel slot is gone, and a queue found full while the count still held, are dropped with the same readout. This counts a different queue from `client.group-requests` and from `client.group-updates`, and the three are never added together. **Q914 widened this cell and not the number.** The friendship offer a viewer raises as a 19 whose dialog is 38, `AcceptFriendship` (297) and `DeclineFriendship` (298) are registered async on the pin's *same* per-client engine (`LLClientView.cs` 8546-8548, each `new(handler, true)`, beside 261's at 8536), so they are jobs on the one queue under the one cap and not a second bound; `crates/ferroan-client/src/circuit_friends.rs` posts them through `request_generic_bridge`, the queue Q862's row built, and the three packets' rows are witnessed by `crates/ferroan-region/tests/friendships.rs`. A reader of this row before Q914 would have read "8 generic messages"; the engine is the pin's and it carries every async packet, so the count is of jobs and the entry now says so. [entries/friendships-q914.md](../../crates/ferroan-region/entries/friendships-q914.md) records the sharing from the region's side. |

The parameter list of one `GenericMessage` needs no bound of its own: it arrives
inside a datagram, and the inbound path already refuses a datagram past
`MAX_DATAGRAM` (4096) with `udp.datagram`. The recording fixes the geometry. A
message carrying no parameter is 102 raw bytes — 10 of header and message number,
48 of `AgentData`, the method's length byte and its 25 characters with their NUL,
16 of `Invoice` and 1 of block count — and each `ParamListBlock` carrying a
36-character text is 38 more, so 105 of them fit one message and each becomes one
term of a single `getagents` call. Message 261 is `Zerocoded` in the template, so
the wire form is usually the coded one, and coding can come out the longer of the
two, which is when `SendPacketData` clears the flag and sends the raw bytes.
Either way the datagram bound runs first, and no count is added here: the pin has
no parameter cap either, and one would drop a notification silently rather than
report it. The query the call builds is then far inside `http.built-bytes`
(2 MiB), and the list the presence service reads is bounded again on the far side
of the wire by `presence.agent-ids`.