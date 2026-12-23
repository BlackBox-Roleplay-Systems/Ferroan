# Region health oracle

Records what the pinned `Scene.GetHealth` answers, so [Q805](../../docs/found/Q805.md)'s port of its arithmetic is compared against the pin's own and not against a reading of it. `cargo xtask` has no task for this tool: it is run by hand, the way [tools/region-start-oracle](../region-start-oracle/README.md) is, and it is not part of `cargo xtask check`.

```sh
git clone --shared --no-checkout ~/Git/reference/OpenSim-Tranquillity .scratch/oracle-sources/OpenSim-Tranquillity
git -C .scratch/oracle-sources/OpenSim-Tranquillity checkout --detach 7dbaf74dd6d4c520d31875b7e37a31fade29323a
dotnet build tools/region-health-oracle/RegionHealthOracle.csproj -c Release \
  -p:FerroanRef="$PWD/.scratch/oracle-sources" -p:GeneratePackageOnBuild=false
FERROAN_REF="$PWD/.scratch/oracle-sources" \
  dotnet run --project tools/region-health-oracle/RegionHealthOracle.csproj -c Release --no-build -- \
  fixtures/region-health
```

`FERROAN_REF` must name the **parent** of the clone, and the program refuses a root whose `OpenSim-Tranquillity` HEAD is not the revision [docs/REFERENCES.md](../../docs/REFERENCES.md) names for the main row (Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) or whose checkout is dirty, so one root's compiled assemblies cannot be recorded under another root's source. The fixture carries the revision and not the root's path, which is host-specific. It writes [fixtures/region-health/health.json](../../fixtures/region-health/health.json), and [crates/ferroan-scene/tests/region_health_fixture.rs](../../crates/ferroan-scene/tests/region_health_fixture.rs) replays it.

## What it runs

The tool references the pinned `OpenSim.Region.Framework` project, which owns `Scene`, and the `Library/xmlrpc.dll` that project compiles against. One project edge, carrying only `GeneratePackageOnBuild=false`, so every path to a project carries the same global properties and MSBuild builds each project once (Q794).

`Scene`'s constructor needs a region, a module graph and a host, so the object is allocated with `RuntimeHelpers.GetUninitializedObject` — the same allocation the remote-admin oracle uses for its plugin and the script oracle uses for `LLUDPServer` — and the five fields `GetHealth` reads are set by reflection: `m_firstHeartbeat` (`Scene.cs` 504), `m_lastFrameTick` (407), `m_lastIncoming` (447), `m_lastOutgoing` (448) and `m_LastLogin` (445). `GetHealth` (6038–6115) then reads nothing else from the object.

Each case sets the five stamps from one reading of `Util.EnvironmentTickCount()` (`Util.cs` 3620–3623) minus the case's age, calls the method, and **accepts the reading only from an attempt where the tick had not moved by the time the call returned**. The method reads the tick once per window — four times, plus once in `CheckHeartbeat` — so a tick that moved inside the call would give the four windows four different instants and an age recorded as 4000 would have been subtracted as 4001. Up to 500 attempts are made per case; the recorded `tick_ms` is the instant the ages are relative to.

## What the grid covers

Twenty-three cases: both faces of every branch and both sides of every window the method subtracts against — the frame's 4000 ms (6072), the two packet stamps' 6000 ms (6078, 6084) and the login's 240000 ms (6109) — plus the startup branch's two faces (6064–6070: `m_firstHeartbeat`, and both packet stamps unwritten), the `flags != 7` gate before the login bonus (6104–6105), the flag combinations 0, 1, 3, 5, 6 and 7, and a stamp in the future, which the pin's `EnvironmentTickCountSubtract` (3635–3639) turns into a large positive age and a port that kept the signed difference would read as inside every window. The message is recorded on every case because `message = String.Empty` at 6060 is its only assignment.

## What it does not cover, and why

- **No case has a frame age past 4500 ms.** `GetHealth` calls `CheckHeartbeat()` (6062) before its startup branch, and `CheckHeartbeat` calls `Start()` when the frame tick is more than 5000 ms old (6139–6140). On an uninitialised object `m_isRunning` is false, so `Start()` does not return at its guard (1651–1652) and reaches `m_sceneGraph.ProcessPhysicsPreSimulation()` (1683) on a null graph: a `NullReferenceException` that is an artifact of the allocation and not of the pin. On a real scene `m_isRunning` is true and `Start()` returns at once, which is why the watchdog restarts nothing — [docs/found/Q805.md](../../docs/found/Q805.md) records it, with the one write of `m_isRunning` at 1654.
- **No case is recorded while the tick is under 300000 ms.** An unwritten stamp is 0 (`Scene.cs` 877–878) and its age is therefore the whole tick, so an unwritten stamp reads stale only once the tick has passed the longest window. A host less than five minutes out of boot would answer the unwritten cases as fresh ones; the tool stops and says so rather than writing that fixture.
- **The stamping cadence is not recorded.** The pin re-stamps the two packet directions on every iteration of `LLUDPServer`'s loops (1848, 1894), so a server with no traffic keeps flags 2 and 4; Ferroan stamps per datagram and loses them after 6000 ms. This tool records what `GetHealth` answers for a given set of stamps, not how the stamps get there.
- **The pin's two clock scalings are not reproduced.** `m_lastFrameTick` is written from `Util.EnvironmentTickCount()` at 1727 and from `(int)(Util.GetTimeStampMS() + 0.5)` at 1971–1972, while the other three stamps use the tick; Ferroan puts all four on one monotonic clock. [docs/found/Q805.md](../../docs/found/Q805.md) records the divergence and why the port does not match it.