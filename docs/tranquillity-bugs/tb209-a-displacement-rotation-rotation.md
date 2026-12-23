# TB209

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB209 | 26 Nov 2026, Q216a | `ArchiverModule.cs` `HandleLoadOarConsoleCommand` (131–198) at `c401bceecd` | A `--displacement`, `--rotation`, `--rotation-center`, `--bounding-origin` or `--bounding-size` that fails to parse logs an error, and the `return` leaves only the option delegate. `load oar` then continues with that option at its default. `--default-user` returns from the command (241). Source inspection. | An operator who mistypes one of those options. No viewer protocol needs the load to continue. | Q378 owns the console parser. This merge consumes values that already parsed. | Not filed yet |
