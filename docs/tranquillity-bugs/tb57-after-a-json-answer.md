# TB57

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB57 | 23 Nov 2026, Q18b1 | `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs` `QueryAccess` (410–418) (`1052cbae82`) | After a JSON answer, the feature list is inside the result map. The connector clears the caller's list and reads features from the wrapper, which does not have that key, so the list comes back empty | Nobody in the neighbour hop. The list is not sent back to the destination | Ferroan returns the feature ids from the answer body (D41) | Not filed yet |
