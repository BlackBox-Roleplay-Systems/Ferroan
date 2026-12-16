# TB17

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB17 | 20 Nov 2026, Q13 | `CommandConsole.FromXml` | `OpenSim.ConsoleClient` threw because `quit` was not in the help tree | `#465`, on `develop` `e28703a307` | `1d7abb8337` (Pin6) | `cargo xtask console-client` already requires `Ferroan 0.1.0`. P0.13b stays |
