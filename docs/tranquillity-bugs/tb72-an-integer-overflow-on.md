# TB72

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB72 | 24 Nov 2026, Q42 | `Source/OpenSim.Region.Framework/Scenes/Prioritizer.cs` `ComputeDistancePriority` (123–192) and `Source/OpenSim.Region.Framework/Scenes/PriorityQueue.cs` `Enqueue` (126–159) (`c401bceecd`) | An integer overflow on the queue index drops the update. A distance that is not finite is enough. `Enqueue` reports success | Nobody. A viewer does not need the update to be missing | Ferroan sends that prim to queue 12 (D55) | Not filed yet |
