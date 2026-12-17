# Terrain Terragen oracle

Records what the pinned terrain Terragen loader answers at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, for P5.18p (Q732). It builds a real `Scene` through `SceneHelpers`, installs `TerrainModule`, and calls the pin's own `Terragen` class — `internal`, so reached by name through the assembly the pin's `JPEG` lives in — over eleven committed `.ter` bodies and over five known heightmaps, and calls `TerrainModule.LoadFromStream` and `SaveToStream` too, so the loader table's `.ter` dispatch (`TerrainModule.cs` 737), the `Merge` that installs the loaded channel and the `SupportedHeight > MaxHeight()` gate are measured rather than inferred.

```
cargo xtask terrain-terragen generate
cargo xtask terrain-terragen verify
```

What each measurement is for:

| Recorded | The pin's code | Why Ferroan is compared with it |
| --- | --- | --- |
| `load Terragen ter-body` | `Terragen.LoadStream` 156–212 over the hand-built body | The chunk walk in one channel: the unknown-chunk skip (204–206), the SCAL block consumed as two garbage-tag iterations that must land exactly on ALTW, SIZE's `+ 1`, and the `baseHeight + ReadInt16() * (ReadInt16() / 65536.0f)` fill at the largest positive scale and a negative base, whose extreme shorts need more than f32's 24 mantissa bits. Ferroan's loader answers the same digest and cells. |
| `load Terragen pin-save` | `LoadStream` over the bytes `SaveStream` wrote | One body, two implementations: the heightmap Ferroan's loader makes must be the channel the pin's made, cell for cell. This is the row's "the heightmap matches". |
| `load Terragen rounding` | `LoadStream`'s fill at 200 over `ter-rounding.bin` | The float chain's identity: six tiles where `base + short × scale` as float product then float add answers a different float than one exact double chain cast once, six controls where they agree. The recorded cells are the float chain's, so an f64 port cannot match them. |
| `load Terragen flat-save`, `load Terragen flat-fractional-save` | `LoadStream`'s scale read at 194 over the pin's own two flat saves | The round trip of the guard's awkward output: the scale short is 0 (0.01f truncates), the loader reads it as 0/65536, and both maps come back at their floored base — the integer one unchanged, the 100.5 one at 100. The two lines carry the one digest; TB392 records the loss. |
| `module load .ter`, `module channel after .ter load`, `module cells after .ter load` | `TerrainModule.LoadFromStream` 440–478, `TerrainChannel.Merge` 221–292 | The dispatch through the loader table and the channel the scene ends with. `Merge` at the zero displacement and rotation the module passes copies the loaded channel cell for cell at equal sizes, so this is what the viewer's `LayerData` will carry. |
| `load Terragen size-only`, `load Terragen altw-first` | `LoadStream` 177–189, 190–203 | The two dimension paths the size chunks do not cover: SIZE alone, where `w = 15 + 1 = 16` and `h = w`; and ALTW with no size chunk, where the channel keeps the loader's default 256 by 256. |
| `load Terragen bad-magic`, `load Terragen short-header` | `LoadStream` 162–168 | The magic gate answers, it does not refuse: a wrong-magic body over a chunk layout that would set `w = 4` still answers the dummy 256 by 256 zero channel, and a ten-byte body takes the same path because `BinaryReader.ReadBytes` answers the bytes it has (measured on net10.0). |
| `load Terragen truncated`, `load Terragen truncated-altw` | `LoadStream` 194–205 | `EndOfStreamException` in both shapes: a header with no ALTW, whose loop reads a zero-byte tag that falls to the default arm, and a legal 16 by 16 ALTW carrying 100 of its 256 shorts. |
| `load Terragen tiny`, `load Terragen negative`, `load Terragen zero-width` | `TerrainData` 482–497, the indexer 99–112 | The edges the chunks declare that the channel cannot carry: 15 by 15 throws `IndexOutOfRangeException` on the first cell (the taint array is zero words), −5 by 5 throws `OverflowException` in the array construction, and 0 by 5 is the one body the pin answers — an empty channel whose loops never run. Ferroan refuses all three at `terrain.terragen-edge`; the fixture README records the divergence. |
| `save Terragen ladder`, `save Terragen ties`, `save Terragen flat:100`, `save Terragen flat:100.5` | `Terragen.SaveStream` 223–304 | The exact bytes, written to `ter-save-*.bin` and compared byte for byte: unlike the image saves, whose bytes are Skia's, a `.ter` save is plain arithmetic, and Ferroan's matches the pin's. The ties map's six half-integer elevations settle `Convert.ToInt16`'s rounding (half to even, measured on net10.0) against a truncating or an away-from-zero port; the flat maps settle the 0.01 guard (247–249) and, for the fractional flat map, the clamp (290–294) taking every `0.5 * 6553600` elevation down to `Int16.MaxValue`. |
| `save Terragen nan`, `save Terragen nan-seed`, `save Terragen overflow-scale`, `save Terragen overflow-base` | `SaveStream` 228–241, 265, 279, 280, 296 | What the pin refuses to save: a NaN cell the scan's strict comparisons never see and `Convert.ToInt16(NaN)` throws on; a scale of 40000; a base of −55000. Where the NaN sits decides which conversion throws first — at `[7, 3]`, off the seed cell, the bounds stay finite and the throw is that cell's elevation (296); at `[0, 0]`, the seed, both bounds go NaN and the scale conversion at ALTW (265) throws first — so `nan-seed` is the map that tells a `[0, 0]`-seeded scan from a sentinel-seeded one, which skips the NaN and refuses at an elevation instead. All are `OverflowException`, and all are refusals in Ferroan, which writes nothing where the pin's buffered stream held partial bytes. |
| `save Terragen empty` | `SaveStream` 228–249, the channel indexer getter `TerrainChannel.cs` 146–149 | The empty map the pin still saves. The indexer's getter answers 0 for an out-of-bounds `[0, 0]`, so a 0-by-0 channel seeds both bounds from 0, the fill loops never run, the flat guard lifts the scale to 0.01 and `Convert.ToInt16` truncates it and the base to 0, and the pin writes its 68-byte header and EOF (`ef46694b…`) rather than throwing. Ferroan matches those 68 bytes byte for byte; the refusal the port once answered here claimed an `IndexOutOfRangeException` the getter never raises. |
| `save Terragen factor`, `map factor` | `SaveStream`'s `double factor = 65536.0 / horizontalScale` at 285 | The save's one double, measured: the factor map's (0,0) product at scale 255 and base 127 lands just under the half for the double factor (−32639) and just over it for a float factor (−32640), so `ter-save-factor.bin` is the body no float-factor port can write. |
| `module save .ter`, `module save .ter gate 5000/4094/4095` | `TerrainModule.SaveToStream` 562–580, `TerrainChannel.MaxHeight` 174–187 | The dispatch and the gate at its boundary: 4094 passes (`MaxHeight()` 4095 < 4096), 4095 and 5000 write nothing (4096 is not above itself), and the passing save is the same bytes the direct save wrote. |
| `loader Terragen` | `FileExtension` 306–309, `SupportedHeight` 44–47, `ToString` 321–324, the tile flags 327–335 | The identity facts the loader table at `TerrainModule.cs` 737 registers them under: `.ter`, 4096, `Terragen`, both tile saves false. |

`Terragen.cs` and `TerrainModule.cs` are byte-identical at Pin9 `41f18f983b` and at Pin10 (diffed at the row's work), which is what lets the row's "match Pin9" closing clause and its Pin10 lines name one body of code; the fixtures are generated at Pin10 like every non-Jolt oracle.

## The inputs

Eleven files under `fixtures/terrain-terragen/` are **inputs**: committed, read in both modes, and checked against the digests in `cases.txt` before the run uses them, so a fixture cannot be regenerated against bytes the run invented. Their byte layouts are written out in [fixtures/terrain-terragen/README.md](../../fixtures/terrain-terragen/README.md) and audited from the tree by `the_hand_built_bodies_are_the_layouts_they_claim` in `crates/ferroan-scene/src/terrain_terragen.rs`, so a body that drifted from its description fails a test and not only the oracle. The bodies are hand-built: no tool on the build host produced them, and AGENTS.md section 2 keeps test helpers in Rust, so no generator is committed — the description checked is what the tree carries instead.

Every other file is a recording: `cases.txt` is the run's own output and `digest.txt` its SHA-256, and the five `ter-save-*.bin` files are the pin's `SaveStream` bytes, written in `generate` mode and compared byte for byte in `verify` mode.

## The working directory

The oracle moves the process working directory to its own output directory (`AppContext.BaseDirectory`) before it builds the scene. The pin loads its services by bare assembly name — `ServerUtils.LoadPlugin` and `ServiceBase.LoadPlugin` both call `Assembly.LoadFrom` with the file name alone — and on .NET 10 those resolve against the working directory, so a run started from the repository root, as `cargo xtask` starts it, aborts in `SceneHelpers` with the pin's ini-file error while the configuration is fine. Nothing the oracle measures reads a file by a relative path, so the move changes no measurement; `tools/terrain-image-oracle` makes the same move for its own palette-file dependency. The measurement is in [docs/found/Q732.md](../../docs/found/Q732.md).

## The clone has to carry history

The shared Pin10 checkout at `~/Git/reference/OpenSim-Tranquillity` carries a shallow boundary, and a clone made from it can fail the build in Nerdbank.GitVersioning, which walks history to the last version-height reset (`aaa519076af3`). At the row's work the shared checkout had that reset reachable — it is the pin's parent — and the task clone inherited it, so no deepening was needed; if a future pin move puts the reset out of reach, deepen the task clone before building, without touching the shared checkout:

```sh
git -C .scratch/oracle-sources/OpenSim-Tranquillity fetch --depth=2000 \
  https://github.com/OpenSim-NGC/OpenSim-Tranquillity.git develop
```

`HEAD` stays at the pin and the tree stays clean, which is what `pinned_and_checked` and `restore_clone` require. [tools/terrain-image-oracle/README.md](../terrain-image-oracle/README.md) records the same fix.

The task does not start the live harness, and `cargo xtask check` does not build it; the Linux live workflow runs `verify`.
