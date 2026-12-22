# TB95

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB95 | 25 Nov 2026, Q62 | `Scene.Permissions.cs` 192–211, `PermissionsModule.cs` `GenerateClientFlags` (`c401bceecd`) | Group members receive a flag word missing `ObjectGroupOwned` for a deeded prim. The module returns `0x60c10` in the fixture and the dispatcher masks it to `0x20c10` | Viewers receive the dispatcher's word in object updates | Reproduce the dispatcher's flag word in P2.7b. Q62 records both words for `group-owned-member` | Not filed yet |
