# TB90

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB90 | 25 Nov 2026, QR26 | `Source/OpenSim.Framework/WebUtil.cs` `ServiceOSDRequest` and `Source/OpenSim.Services.Connectors/Simulation/SimulationServiceConnector.cs` (`c401bceecd`) | When a neighbour connection fails, the viewer can see an internal host and port in its teleport refusal. A timeout exposes .NET's configured time budget and exception wording. The text depends on the runtime and operating system | Nobody identified. The viewer displays the reason | Ferroan returns a fixed transport failure reason (D74). The Pin8 simulation-transfer fixture records endpoint disclosure and the timeout message | Not filed yet |
