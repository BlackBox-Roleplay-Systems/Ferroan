# `console.prompt-open`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `console.prompt-open` | 1 open question | `crates/ferroan-log/src/console.rs` | hard | no | No matching cap, because the pin admits one question at a time for free: `RegionConsoleRunnerService.cs` 74–88 runs `while (true) MainConsole.Instance.Prompt()` on one thread-pool thread, so a handler's nested `ConsoleBase.Prompt` 142–151 is the only question in flight and `RemoteConsole.cs` 281's `m_DataEvent.WaitOne()` has one waiter. Ferroan dispatches every `/SessionCommand/` on its own `spawn_blocking` thread, so two sessions can reach two handlers at once and the admission has to be a bound. The second `ask` is refused without a question line, reports the configured 1 and the observed 2, and the open question keeps its own session. Q804. |
