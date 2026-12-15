# Map refresh oracle

`cargo xtask map-refresh generate` writes [fixtures/map-refresh](../../fixtures/map-refresh/README.md). `cargo xtask map-refresh verify` repeats the observations and checks the digest and the pin. The runner builds the pinned `OpenSim.Framework`, `OpenSim.Services.Interfaces`, `OpenSim.Region.Framework`, `OpenSim.Region.CoreModules`, `OpenSim.Region.ClientStack.LindenUDP` and `OpenSim.Tests.Common` from a clean scratch checkout at the revision in [REFERENCES.md](../../docs/REFERENCES.md), against the `nini-core` 0.9.2.16 and `UtopiaSkye.OpenMetaverse` 1.2.9 packages Tranquillity ships. The reference checkout is not modified.

The observations run the pin's own code on the pin's own assemblies:

- Every row invokes the private static `LLClientView.HandleEstateOwnerMessage` (LLClientView.cs 11017) through reflection with a real `EstateOwnerMessagePacket` — the (260) message the estate commands arrive on — so the gate, the module check, the sentinel, the two-minute wait, the regeneration call and the alert all run as the packet job queue runs them.
- The scene is the pin's own `SceneHelpers.SetupScene` region with the estate owner and manager written into its estate settings, and the gate is the real `Scene.Permissions.CanIssueEstateCommand` behind the registered `DefaultPermissionsModule`: the owner and the manager pass, a stranger and the nil uuid are refused, and the refusal is the pin's silent return.
- The world map module and the grid service are recording stand-ins for the pin's own interfaces. `GenerateMaptile`'s entry count is the readout of "the regeneration ran"; its throw switch and the grid's `RegisterRegion` error string drive the two failure paths, where the pin leaves the `Double.MaxValue` sentinel up (Scene.cs 6493-6495, LLClientView.cs 11312-11315) and the packet job queue logs the throw and continues.
- The cooldown is the pin's own `m_lastMapRegenTime` static (LLClientView.cs 11015), set through reflection before every row. The `carried` rows leave whatever the previous row's run left: the success row's `now`, or the sentinel a throwing regeneration leaves. The second-client row runs a second view shell and agent against the same static, which is the row's "shared by every client and region in the process" (11016).
- The alerts are the pin's own `SendAlertMessage` (LLClientView.cs 3186-3193) out through a real `LLUDPClient` and `LLUDPServer` to a bound loopback socket, decoded back through the pin's own `Packet.BuildPacket` before the header and the `StringToBytes256` text are recorded.

Harness choices that keep the recording reproducible:

- The culture is pinned to en-US for the run.
- The working directory is set to the application's base directory before the scene is built: the test scene's service connectors load plugin dlls by bare name, which `LoadFrom` resolves from the working directory.
- The recording carries no clock reading. The age rows set the static a stated number of seconds behind `Util.GetTimeStamp()` and record the decision; the static's own class after each run is recorded as `min`, `max` or `finite`, never the timestamp.
- The scene's cached grid service is swapped for the recording stub before any row runs, so `RegenerateMaptileAndReregister`'s re-registration is counted and its error path driven; the world map module registers and unregisters per row, which is what the case's `RequestModuleInterface` lookup answers.
- A row whose handler throws records the innermost exception type and the state the pin leaves behind, which is the half-run the packet job queue continues from.

`Program.cs` is new Ferroan code; no C# source is copied.