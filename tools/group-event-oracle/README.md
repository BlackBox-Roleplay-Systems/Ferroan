# Group event oracle

Runs the `LLSDxmlEncode2` Add* family from the `UtopiaSkye.OpenMetaverse.StructuredData` 1.2.9 package (assembly version 1.2.0.0) — the assembly the pin's `Directory.Build.props` 32 references — over the row shapes `EventQueueGetHandlers.GroupMembershipData` (`EventQueueGetHandlers.cs` 307-349 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes for one agent's group membership rows, and records every case's exact bytes in `fixtures/group-events/events.txt`. It does not run Ferroan, builds no Tranquillity source and needs no pin checkout: the package version is the whole stack. Ordinary `cargo xtask check` does not run it.

```sh
dotnet run --project tools/group-event-oracle -c Release -- fixtures/group-events
```

The version check refuses any assembly other than 1.2.0.0. The recording is runtime-independent — the encoder is the package's own code, not a runtime table — so the fixture carries no runtime line and regenerates identically on any machine; the output is plain ASCII hex with no timestamps or paths.

What the oracle transcribes is the handler's call sequence, read off the source above: `StartEvent` (48-56) and `EndEventToBytes` (68-73) around the `AgentData` array (311-313), the zero-row branch (315-318), the `GroupData` row loop (322-336) and the `NewGroupData` flag loop (338-345). What only the assembly knows is the byte rule each `AddElem` overload writes, and that is the part the recording exists for: a `ulong` becomes `<binary>` over eight **big-endian** bytes rather than an integer, `UUID.Zero` becomes `<uuid />`, an empty or null string becomes `<string />`, a zero `int` becomes `<integer />` and an `AddEmptyArray` becomes `<array />`. Every one of those differs from what the packet branch and the plain serializers write, which is why the element has to be measured and not reasoned about.

What consumes the fixture:

- `crates/ferroan-client/src/circuit_groups.rs` — `the_membership_event_is_the_recorded_event` compares `agent_group_data_update_event`'s bytes against all five cases, and `the_membership_rows_leave_as_the_event_when_the_viewers_queue_is_open` compares the element the circuit actually queues for a viewer whose caps event queue is open against `seeded-rows`. Each comparison first checks the case's recorded `in=` is the exact rows the test feeds, so no case can answer for a different one.
- `tools/bot/src/scenario/group_activate.rs` — `the_rows_are_read_from_the_recorded_event` reads every case's `body` back through the live scenario's own reader, so the two-bot check's witness is the element the pin writes and not one Ferroan happens to produce: it compares each case's `message` against the name the window waits for, and each case's agent, row count and per-group name against what the recording says.

## Regenerating the fixture

1. Move nothing: the package version is pinned above and in `GroupEventOracle.csproj`, and the oracle refuses any other assembly.
2. Run the command above; it overwrites `fixtures/group-events/events.txt`.
3. Run `cargo test -p ferroan-client`. A changed verdict fails a test where the port and the assembly now disagree; investigate before touching any expectation. The case list lives in `Program.cs`; adding a case is an edit there, in `recorded_cases()` in `crates/ferroan-client/src/circuit_groups.rs`, in the case list in [fixtures/group-events/README.md](../../fixtures/group-events/README.md), and in the case-name assertion the same test pins, which is what notices when a regenerated fixture changes shape.