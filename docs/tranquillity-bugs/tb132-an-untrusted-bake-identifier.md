# TB132

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB132 | 25 Nov 2026, Q27c private security review | `Source/OpenSim.Server.Handlers/BakedTextures/XBakes.cs` (Pin8 `c401bceecd`) | An untrusted bake identifier can direct reads and writes outside the configured cache. The private review observed a write and readback. | No known viewer or server requires access outside the cache. | Validate every filename component before file access (D98). | Security issue. Report privately to the maintainers. |
