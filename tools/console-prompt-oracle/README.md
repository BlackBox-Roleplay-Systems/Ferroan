# console-prompt-oracle

The console's confirm-prompt channel, recorded from the pinned C# console (Q804).

```sh
cargo xtask console-prompt generate
cargo xtask console-prompt verify
```

Both build [`ConsolePromptOracle.csproj`](ConsolePromptOracle.csproj) against a task-owned clone of the pin under `.scratch/oracle-sources` and run it with `--revision 7dbaf74dd6d4c520d31875b7e37a31fade29323a`, the revision [docs/REFERENCES.md](../../docs/REFERENCES.md) pins. `generate` writes [`fixtures/console-prompt/observations.json`](../../fixtures/console-prompt/README.md) and its `digest.txt`; `verify` rebuilds the same recording and fails when a byte differs. The Linux live workflow runs `verify` in the "Verify the parcel, sit and physics oracles" step of the `scenarios_parcel` job. The task does not start a region or the live harness, and `cargo xtask check` does not build it.

## What the pin does

The pin's remote console puts a question to the connected session and blocks until the next `POST /SessionCommand/` answers it. `RemoteConsole.cs` 141–142 overrides `CanPrompt => true` — "Questions are answered over the console's HTTP connection, whatever the process's own input is" — so `ConsoleBase.Unanswered` (123–133) has no path on it. `ConsoleBase.Prompt(p, def)` 142–151 formats `"{p} [{def}]: "`, calls `ReadLine(p, false, true)` and replaces an empty answer with `def`. `RemoteConsole.ReadLine` 260–334 sets `m_expectingInput`, outputs the line with `isPrompt` set and `isCommand` and `isInput` clear (276), blocks on `m_DataEvent.WaitOne()` (281), pops `m_InputData[0]` (297–298), echoes the answer as input (309) and returns it, because `isCommand` is false and the resolve at 312 is skipped. `HandleHttpSessionCommand` 552–557 sets the event and appends `post["COMMAND"]` to the one list. `LandManagementModule.HandleClearCommand` 2718–2735 is the caller that closes on it; the command itself is Q703's.

## What the oracle drives

One console per case, built the way the region server builds it: `new RemoteConsole(...)` (`OpenSim.cs` 168) with `DefaultPrompt` set to the expanded `ConsolePrompt` as `RefreshPrompt` (826–847) does, `SetServer` registering the four forms, and `MainConsole.Instance` assigned so the handler's `MainConsole.Instance.Prompt(...)` is the pin's own call. The command loop runs on its own thread exactly as `RegionConsoleRunnerService.cs` 74–88 runs it — `while (true) MainConsole.Instance.Prompt()` on a thread-pool thread — so a nested `Prompt` inside a handler blocks that thread and not the one serving HTTP.

The test caller registers `ask fixture` and `show fixture` through `Commands.AddCommand`, the way `LandManagementModule.RegisterCommands` 2698–2716 registers `land clear`. `ask fixture` prompts with `HandleClearCommand`'s own question and default (2723–2724), outputs the answer verbatim, and then decides on it with 2726's `Equals("y", StringComparison.InvariantCultureIgnoreCase)`. It clears no land.

The five cases are in [`Scenarios.cs`](Scenarios.cs): the question line and the `y` answer; the default on an empty answer; an ordinary command posted while a question is open, which becomes the answer and is not resolved; a second session answering the first session's question; and the asking session closing while its question is open. Each records every HTTP form it drove with the reply triple Robust's `BaseHttpServer` writes (`str_response_string`, `int_response_code`, `content_type`), and the scrollback lines the question channel produced, read back through the poll handler `GetEvents` (642–727) as `<Line Number Level Prompt Command Input>` elements.

`CaptureHttpServer.cs` holds the delegates and the poll arguments the console registered instead of binding a port: `RemoteConsole.SetServer` 179–191 adds four HTTP handlers and one poll handler per session, and Robust calls an HTTP handler with a `Hashtable` whose `body` is the raw request body (`BaseHttpServer.cs` 1777). `RecordingConsole.cs` adds accessors to the pin's protected fields and nothing else. Nothing in the oracle reimplements a decision the pin makes, and every recorded byte comes out of `RemoteConsole`, `ConsoleBase` or `CommandConsole`.

## What the oracle does not cover

What the pin leaves waiting is not what Ferroan does with it, and the two are recorded differently. `HandleHttpCloseSession` 464–509 and `DoExpire` 362–385 both remove the connection and touch no console state, so at the pin `ReadLine` 281 keeps waiting on a session that no longer exists; the recording holds that observation — the last case is the pin's own — and Ferroan's release of the wait beside it is the departure, told to the handler as `Answer::SessionGone`. Two more ends have no pin behaviour to record against at all: a wait nobody ends (281 has no deadline) and the server stopping (the process simply ends). `crates/ferroan-log/src/console.rs` releases all three and tells the handler which; its own tests carry them. An answer past `console.answer-bytes` is refused at 4096 bytes where the pin bounds nothing, and a second question while one is open is refused where the pin's single console thread admits one for free.

`Program.cs`, `Driver.cs`, `Scenarios.cs`, `RecordingConsole.cs` and `CaptureHttpServer.cs` are new Ferroan code; none of the pin's C# files is copied into this repository.
