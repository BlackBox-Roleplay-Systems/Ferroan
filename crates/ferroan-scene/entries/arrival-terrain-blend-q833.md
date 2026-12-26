## The arrival reads the terrain the way the pin blends it (Q833)

`JoltScene.CreateAvatar` takes an avatar's `terrainZ` from `TerrainHeightAt`
(`JoltScene.cs` 269-282 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`),
which clamps the position to `m - 1.001` and blends the four samples around it
over the field `SetTerrain` cooked. Q829's arrival centre ran the same lift
arithmetic but asked `walk::terrain_height` for the height under a position, one
cell of the region's own map, so the two agreed only where the ground is flat.
On the generated island's 25.0 m cell they differ by two ULP — which is how a
login a hair off a cell corner reported the same Z twice — and on a slope they
differ by up to a decimetre, so the wire carried a number the pin does not
produce. This was Ferroan's fault and not the check's; the dispatcher ruled it
on the measured number.

The frame now reads the blend. The arithmetic lives once in
`crates/ferroan-physics/src/terrain.rs`: a clamp and split that give the cell
and the fraction, and a sum of the four products left to right in f32, in the
pin's order. `arrival_centre_for` runs it over the region's row-major map
without cooking it first — the cooked field duplicates the last sample along its
far row and column, so a reader over the source clamps each of the four indices
to the last real one and gets the same number without the allocation — and the
physics thread's read of the retained field goes through the same two helpers.
That is what makes the arrival centre, the vehicle hover and the terrain-edit
re-ground one arithmetic and not three that happen to agree on flat ground. A
map with no samples reads 0, the pin's null arm, and a region with no map
answers NaN, which leaves `terrainZ` at NaN and `ArrivalCentreZ` answering the
asked Z. A coordinate that is not finite stays one through this read, as C#'s
clamp and cast leave it; the cooked-field read keeps Ferroan's older guard and
answers 0, because a hover step has no `ArrivalCentreZ` behind it to refuse one.

**The stand-in keeps its cell.** `walk::terrain_height` is the surface
[D38](../../../docs/decisions/D38-walking-before-jolt-and.md)'s stand-in steps
against, and a region the stand-in owns is answered the pose it
asked about, as [D-Q829](../../../docs/decisions/D-Q829-the-arrival-lift-follows-the-pose-owner.md)
ruled and `arrival_centre_lifted` gates. The blend changes what the centre is
over a Jolt region and changes nothing on any other backend.

**The pin's other three `TerrainHeightAt` callers, read one by one.**
`ReloadCheck` (983) is a console diagnostic over physical prims: Ferroan lists
the command and its usage and has no handler behind either, and nothing in a
diagnostic is an arrival. `TryUnburyPhysicalLoad` (3818) lifts a physical prim
at load time through `TryComputeUnburyPrim`, which this port does not have at
all; it belongs to a prim and not to an avatar. `ReGroundAvatarsOnTerrainChange`
(3839) is the one that does belong to an avatar with Jolt, and Ferroan has it:
the terrain swap's re-ground pass asks the same question and, after this row,
through the same helpers. What differs is its trigger. Ferroan pushes the height
map once at frame start, before any character exists, where the pin runs the
pass after every live terrain edit, and a live terraform edit mutates the
scene's map cells without reaching the worker. That is the terrain-edit path and
not the arrival, so it is named here and left to the row that wires one.

The tests read the pin's own method rather than a formula. `terrain.rs`
transcribes it over a hill field and proves the cooked and uncooked reads are
one number on a slope, at an edge, on a square map and on a non-square one;
`frame/tests/character.rs` asks the frame over a sloped map and asserts the
centre is the blend and not the cell the position falls in, which is the
assertion a revert to the cell read reddens, and a position off a corner is not
the cell it falls in. The two-login live evidence and the fixture it reads are
[docs/found/Q833.md](../../../docs/found/Q833.md) and
[fixtures/root-arrival/](../../../fixtures/root-arrival/README.md).
