# Terrain formats oracle

Records what the pinned terrain module's loader table, load dispatch and save
gate answer, for P5.18i (Q733). It builds real `Scene`s through `SceneHelpers`,
installs `TerrainModule` — whose `AddRegion` registers the table
(`TerrainModule.cs` 735-745) and ends with the `LoadPlugins` self-scan (627-682)
that leaves the twelfth key — reads the table back through reflection, and
calls the pin's own `LoadFromStream` (440-448, 450-478) and `SaveToStream`
(562-580) over those scenes, so the heightmap the viewer receives, the
`TerrainChannel.Merge` (221-292) the dispatch runs and the
`SupportedHeight > MaxHeight()` gate at 568 are measured rather than inferred.

```
cargo xtask terrain-formats generate
cargo xtask terrain-formats verify
```

`cargo xtask` checks the pin out under `.scratch/oracle-sources`, builds
against it (`-p:FerroanRef`) and leaves the shared checkout at
`~/Git/reference` untouched; `verify` runs the oracle with `--no-build` after
building and diffs a fresh run with the committed fixture byte for byte.

Every scene gets its own x coordinate. Each scene registers with the
process-wide grid registry: `Scene.RegisterRegionWithGrid` asks
`GridService.RegisterRegion`, whose database overlap query answers "Region
overlaps another region" (`GridService.cs` 245) and which the scene throws at
`Scene.cs` 2425 — the llraw oracle's two scenes spread the same way (1000 and
1001); this one counts up from 1000.

What is recorded, and why:

* **The table** as `AddRegion` leaves it: `table rows`, then every key in the
  dictionary's own iteration order with `GetType().Name`, the interface-typed
  `FileExtension`, `SupportedHeight`, both tile-save flags and `ToString()`,
  then the three alias pairs' `ReferenceEquals` facts. The self-scan's effects
  are measured, not read off the registration: `.gsd` is in the table —
  `GenericSystemDrawing` itself, public and the one key the scan adds rather
  than replaces — and `.f32` and `.jpeg` hold **different** instances from
  `.r32` and `.jpg`, because the scan replaced those two keys. The first generate run
  guarded the alias pairs against `true`, the reading of 735-745 alone, and
  the recording refuted it; the guard became a measurement, and the guard's
  failure is what surfaced the twelfth key.
* **The derived bodies**: the pin's own `RAW32`, `Terragen`, `LLRAW` and `PNG`
  savers over the 256×256 ladder map, committed whole because the loads are
  compared against them; the BMP is the committed hand-built input instead,
  the pin's encoders not being able to write it (TB393). Each derived body's
  length and SHA-256 go into the recording beside the committed input's line.
* **The direct loads**: each body through the loader its extension's row
  holds, and the JPEG loader's `NotImplementedException` over a body it never
  reads — the decode evidence beside the dispatch evidence.
* **The module load sweep**: the thin overload over a fresh zeroed 256×256
  scene per registered key and per unknown name (`terrain.xyz`,
  `terrain.TER`, `terrain`), each with the scene's channel digest and twelve
  literal cells after.
* **The merge cases**: the five-argument overload over a scene filled to 21 m
  with the 16×16 BMP body — displacement (16,8), (250,250) at the clip,
  (−8,−8) negative, 3e9 whose saturated cast and wrapping adds skip every
  cell, a Z of 10, rotations π/2 and π/4 about (8,8) and about the origin,
  π/2 with the Z that exposes the final write's missing Z beside the rotation
  without it, π/2 about (0.1,0.1) — a centre not exactly representable in
  float, which makes the pin's single-precision offset terms (TerrainChannel.cs
  250-255) observable at the `(int)` cast; the exactly-representable (8,8) and
  (0,0) centres subtract integers and cannot tell the two orders apart — and
  π/2 about (8,8) carrying displacement (2.5, −1.25, 0), the one rotation case
  with a nonzero X and Y displacement, which pins the branch's truncating cast
  of the displacement (−1.25 → −1, not the floor) and its wrapping add of the
  rotated cell against a port that dropped the displacement or cast the sum.
* **The save gate**: four scenes — the low ladder (`MaxHeight()` 252), flat
  255 (256), flat 4095 (4096) and flat 3e9 (`int.MinValue`, the saturating
  cast wrapped through its plus one) — each swept over all twelve keys, with
  the scene's own `MaxHeight()` and channel digest recorded first.

[fixtures/terrain-formats](../../fixtures/terrain-formats/README.md) writes
out every layout and what each measurement is for. The cast the gate and the
merge carry — saturating at both ends, a NaN casting to 0 — is what the .NET
10.0.15 linux-x64 runtime answers; [docs/found/Q570.md](../../docs/found/Q570.md)
carries the measurement table and [docs/found/Q733.md](../../docs/found/Q733.md)
the re-measurement this oracle's `save scene 3e9 max-height` line corroborates.