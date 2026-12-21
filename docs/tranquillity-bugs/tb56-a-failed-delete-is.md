# TB56

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB56 | 23 Nov 2026, Q18b1 | `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs` `CloseAgent` (458) (`1052cbae82`) | A failed DELETE is logged and the method still returns true | Nobody. The destination sees the DELETE or it does not; the boolean is local | Ferroan returns the delivery error (D40). The request itself is unchanged | Not filed yet |
