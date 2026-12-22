# TB148

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB148 | 25 Nov 2026, Q79c1 | `EntityTransferModule.cs` `EnableChildAgents` (2411, 2437) and `InformClientOfNeighbourAsync` (2759–2811); `Scene.cs` `RemoveClient` (3969–3976) and `CloseAgent` (5090–5098) at `c401bceecd` | Logout sends `CloseAgent` to a pending destination because the seed is already in `KnownRegions`. The neighbour keeps that child only when the DELETE beats `CreateAgent` storing the circuit: `CloseAgent` returns false when no circuit is stored. A presence that is already gone still returns from the success path without a second close and without `EnableSimulator` or `EstablishAgentCommunication`. | No known viewer or server depends on the orphan. | Close the accepted child once, and close a timeout or transport failure after logout. Send no viewer events (D106). A refusal does not close. | Not filed yet |
