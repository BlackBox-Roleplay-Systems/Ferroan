# TB155

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB155 | 26 Nov 2026, Q79c2b | `Util.cs` `EnvironmentTickCountSubtract` (3620–3623) and `ScenePresence.cs` (2577, 4389, 4400) at `c401bceecd` | Arrival sets `m_lastChildUpdatesTime` to `EnvironmentTickCount()+10000`. `SendInitialData` sets `m_reprioritizationLastTime` to `EnvironmentTickCount()+15000` (4389). The subtract adds `0x40000000` to a negative difference, so neither future stamp holds its delay. The child-view capture's first movement PUT is at 5171 ms. A stamp that held would block until about 10.5 s. | No Ferroan region or viewer depends on that quiet period. A neighbour observes when `AgentPosition` arrives. | Reproduce the wrap (D113). | Not filed yet |
