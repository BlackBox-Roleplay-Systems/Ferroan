# Walking step fixture

`basicphysics-steps.json` is one `BasicScene.Simulate` trace at pin `c401bceecd`. The step is `FrameTime` 0.0909. The avatar box is 2.1.

`tools/walk-oracle` checks that file. It parses each number as `float` and compares `Simulate` bit for bit. It does not rewrite the file, and `cargo xtask check` does not build it.

```
dotnet run --project tools/walk-oracle -- verify fixtures/walk/basicphysics-steps.json
```

Set `FerroanRef` to the reference checkout when it is not `~/Git/reference`. The oracle compiles against `OpenSim.Region.PhysicsModules.SharedBase.dll` in that project's `bin/Debug/net10.0` directory. Building BasicPhysics writes it.

`flat_walk`, `fall`, `fly_hold` and `fly_snap` use a 256 m region and flat ground 21. `border` and `outside` use a 16 m region and the same ground. `slope` uses a 16 m region whose cell (2, 3) is 30 and whose other cells are 21. `no_map` has no heightmap: it starts at (4, 5, 26) with no velocity and lands at the single stored row. A `*_flying` key is 1 when that case is flying. The first row of each other case is the actor before `Simulate`. Column 7 of a later row is ground contact.

A kinematic sample may finish outside the region. The presence tick's no-neighbour stop is not part of this file.

# Live walk capture

`walk.cap` is the home region's UDP from one `cargo xtask live run walk grid --physics basicphysics` at pin `c401bceecd`, on a scratch build with the capture patch. The run printed `walk: pass (128.0,128.0,26.0 to 134.0,128.3,26.9)`. The raw file passed `ferroan-capture check` (94 records) and was then `ferroan-capture redact`ed: session, agent and circuit ids are the placeholders, and names are `Redacted` ([CAPTURES.md](../../docs/CAPTURES.md)). The raw file is not stored.

It holds the walker's full avatar `ObjectUpdate` (local id 850050570 at 128, 128, 25.96), the `LayerData` burst, 24 forward `AgentUpdate` packets 100 ms apart and the release, and three `ImprovedTerseObjectUpdate` blocks to the walker: the start (tick 4 after the first forward update), the first tick more than 5 m past it on X (tick 27), and the delayed stop (tick 31).

It also holds the walker's three `AvatarAnimation` packets: `STAND` sequence 1 from `CompleteMovement` before tick 0, `WALK` 10 ms after the first forward update (sequence 875949), and `STAND` on the next number on tick 29, the second heartbeat after the release. `the_csharp_walk_animates_walk_then_stand_on_the_heartbeat` (`walk_capture.rs`) replays the same inputs through the animator: `AddNewMovement` walks on the packet because the actor stepped onto the ground at tick 0, and the release, which takes the 250 ms path on the surface, stands only on `RegionHeartbeatEnd`'s every-second update (ticks 1, 3, ... 29). C# starts the sequence numbers from a clock, so only their step is compared.

`terrain.bin` is that region's stored heightmap: the `Heightfield` of its `terrain` row in `OpenSim.db` (revision 23, 64,634 bytes, the default `pinhead-island`). BasicPhysics reads the same cells.

The region generated that map at startup because the harness store has no `terrain` row (`Scene.LoadWorldMap`), so the walk and the `LayerData` burst used the unrounded island and the row holds it after `ToCompressedTerrainSerializationV2DGzip`'s three-decimal rounding. Ferroan builds the same island for a store with no `terrain` row: `the_island_is_the_csharp_row_bit_for_bit` (`crates/ferroan-scene/src/initial.rs`) rounds each generated cell and compares it with `terrain.bin` bit for bit, and `the_csharp_layer_burst_is_the_generated_island` (`walk_capture.rs`) splits each of the 12 captured `LayerData` bodies into the patches it carries and finds each of the 256 patches of Ferroan's layers for the generated island exactly once. C# packs several patches into a packet in view-distance order; Ferroan sends one patch per packet in the spiral.

`the_csharp_walk_matches_the_stand_in_and_the_terse_thresholds` (`crates/ferroan-scene/src/walk_capture.rs`) replays the inputs through the stand-in and the `ScenePresence.Update` thresholds. X, Y and Z match each block bit for bit, and velocity and rotation match after the avatar block's 16-bit packing. The send ticks match. The C# frame clock is not in the capture: tick `k` is placed at the first block's arrival plus `(k - 4) * 90.9` ms, every block falls on it within half a frame, the first forward update falls between ticks 0 and 1, and the release deadline falls between ticks 30 and 31. This heartbeat ran about 90.4 ms frames. The first frame that runs the thresholds is the one after `SendInitialData`, because `ScenePresence.Update` returns early until then. On a login `SendInitialData` sends no terrain (`ScenePresence.cs` line 4338 needs `TeleportFlags` 0): the `LayerData` burst is `CompleteMovement`'s push (line 2472), drained by the terrain module's every-fourth-frame check (`Scene.cs` 1768–1771). On this recording that check ran in the `SendInitialData` frame (region log 23:26:36,005, first `LayerData` 36,017), so the test uses the first `LayerData` as the marker for that frame. A new recording may not line up.

To reproduce this single-viewer trace, use the Q46a harness at `4b48710` in a worktree under the live lock with a free port base. The current walk opens a second viewer circuit and records both viewers in the same capture.

```
FERROAN_LIVE_PORT_BASE=23584 cargo xtask live run walk grid --physics basicphysics
cargo run -p ferroan-capture -- check .scratch/live/runs/<base>-<pid>/grid/capture-udp.cap
cargo run -p ferroan-capture -- redact --in .scratch/live/runs/<base>-<pid>/grid/capture-udp.cap --out fixtures/walk/walk.cap
sqlite3 .scratch/live/runs/<base>-<pid>/grid/home/OpenSim.db "select writefile('fixtures/walk/terrain.bin', Heightfield) from terrain"
```

A new recording moves the arrival times and may move the start tick. Update the tick and count assertions in the test with it.

# The POS avatar collision the stand-in does not have

`pos-cbcd-drop.json` is the measurement behind the one compatibility exception [D-Q924](../../docs/decisions/D-Q924-avatar-physics-on-by-default.md) records. It is two `POSScene.Simulate` traces at pin `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and the drop is the one the independent review of that row made: an avatar added at (40, 40, 13) over flat terrain - every heightmap cell 0 - for 25 steps of 0.05 s, once with a 4 m cube centred at (40, 40, 10) and once without. The `box` trace stops at Z 11.8975 with zero vertical velocity from step 10 on; the `control` trace falls past it to Z 5.0375 at -12.25 m/s. `POSScene` registers the scene (`POSScene.cs` 89), stores the prims it is given (148), tests the avatar's overlap against them inside `Simulate` (170) and restores the avatar's Z with the result (225), while Ferroan's walking stand-in ignores prims (`crates/ferroan-scene/src/walk.rs` 28). So `physics = POS` is a value the pin answers to whose avatars stop at a prim and whose Ferroan stand-in walks through one; the stand-in stays because the row's brief keeps D38's writer, and the difference is recorded rather than smoothed over.

Each trace's first row is the actor before any `Simulate`, then one row per step, each `[Position.Z, Velocity.Z]`. `POSScene.AddAvatar` (`POSScene.cs` 113-122) drops the size and velocity arguments, so the actor keeps `Vector3.Zero` for both and that Zero is the avatar half of the overlap test's per-axis threshold; the size the oracle passes is the stand-in's box and witnesses nothing.

`tools/pos-oracle` checks the file. It parses each number as `float` and compares `Simulate` bit for bit. It does not rewrite the file, and `cargo xtask check` does not build it.

```
dotnet run --project tools/pos-oracle -- verify fixtures/walk/pos-cbcd-drop.json
```

Set `FerroanRef` to the reference checkout when it is not `~/Git/reference`. The oracle compiles against `OpenSim.Region.PhysicsModules.SharedBase.dll` in that project's `bin/Debug/net10.0` directory and against the pin's own `OpenSim.Region.PhysicsModules.POS` project beside it; building either writes it. `print` regenerates the file from the module as built, and the file carries the pin it was measured at so a pin move shows in the diff and not only in this recipe.

The project reference carries no `AdditionalProperties`, and none may be put on it unless the build command passes the same property to every path. A property only that edge carries makes every project the pin's own bare edges also reach exist as two MSBuild instances writing one `bin/Debug/net10.0`, and the two then collide on the same file: `MSB3026 ... The process cannot access the file ... because it is being used by another process`, which retries here and is fatal on a loaded CI node. The rule is [Q794](../../docs/found/Q794.md), written for [remote-admin-oracle](../../tools/remote-admin-oracle/README.md) and restated at [region-health-oracle](../../tools/region-health-oracle/README.md) 19. Measured at a fresh clone of Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` with SDK 10.0.114: with the property on the edge, `dotnet build tools/pos-oracle/PosOracle.csproj -v:n` prints 24 project lines for 13 distinct projects and 11 of them twice, and 3 of 6 clean builds of the command above print that retry, on `OpenSim.Services.Interfaces`, `OpenSim.Region.Framework` or `OpenSim.Region.PhysicsModules.SharedBase`; with it off the same build prints 13 lines for 13 distinct projects, none twice, and 8 of 8 clean builds answer `pos oracle: match` with no retry line. Taking the property off costs nothing because `GeneratePackageOnBuild` is a no-op for this graph: the one project in the pin that sets it `true` is `OpenSim.Data.Model.csproj` 11, no project references it, only the solution does, and it is not among the 13 the build prints.

The bare command at line 8 has the same shape and is **not** fixed here: `tools/walk-oracle/WalkOracle.csproj` 32 still carries `GeneratePackageOnBuild=false` on its one edge, and measured the same way that graph prints 24 project lines for 13 distinct projects with 11 twice and a retry line in one build. It is another row's tool and another row's decision. Three further oracles document a bare command while carrying the property on their edges — `environment-caps-oracle`, `region-health-oracle` and `shard-oracle` — and were not measured; the discriminator is a documented command that passes no `-p:` while the csproj carries the property, and the two above are the only ones measured to split.
