# `console.prompt-wait`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `console.prompt-wait` | 300000 ms | `crates/ferroan-log/src/console.rs` | hard | no | No matching cap. `RemoteConsole.cs` 281 waits on `m_DataEvent.WaitOne()` with no deadline and no cancellation, so a question nobody answers holds its console thread — the one `RegionConsoleRunnerService.cs` 74–88 puts the whole prompt loop on — for as long as the process lives. Ferroan's bound is 300 s, under the 500 s idle expiry at `console.sessions`, so a session that stops polling releases its own question first and the bound is the arm a still-polled session meets. Crossing it ends the wait with the handler told which end released it, and reports the configured and the observed value, both the bound: the wait is the rule and not a capacity. Q804. |
