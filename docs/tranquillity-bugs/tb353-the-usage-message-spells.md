# TB353

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB353 | 14 Dec 2026, Q29e | Pin10 `7dbaf74dd6`, `Source/OpenSim.Services.GridService/GridService.cs` `HandleDeregisterRegion`'s usage line (906) | The usage message spells the command `degregister` — a transposition of `deregister`. An operator who runs the real command with too few words (`cmd.Length < 4`) is told to run a command that does not exist. Seen by reading the pinned source; the oracle records the string (fixtures/grid/service.json's "deregister with no region id" step answers `Usage: degregister region id <region-id>+`). | Console operators reading the usage text; no programmatic consumer. | Matches it byte for byte: `crates/ferroan-services/src/grid/console.rs` prints the same string, and the replay compares the recorded line. | Not filed. |
