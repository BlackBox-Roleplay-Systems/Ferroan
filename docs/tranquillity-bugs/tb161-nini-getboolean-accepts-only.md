# TB161

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB161 | 26 Nov 2026, Q107 | `JoltScene.cs` `TestCommandsEnabled` (75–76), called from `Initialise` (362), uncaught until `RegionRuntime.cs` (99–113) at `c401bceecd` | Nini `GetBoolean` accepts only `true` or `false`, trimmed, any case. Any other `[Jolt] TestCommands` value throws. `RegionRuntime` logs `[STARTUP]: [OPENSIM MAIN]: Fatal error while starting the region runtime.` and the region server does not start. That throw is against `JoltConfig.cs` 14–15, which says a typo must never take a region down. The config oracle records the throw (`bad-tokens`, token `threw`). | Nothing outside startup depends on the abort. | Warn and keep false (D121). | Not filed yet |
