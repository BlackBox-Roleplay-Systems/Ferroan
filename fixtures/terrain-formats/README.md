# Terrain formats fixture

The evidence channel for P5.18i (Q733): the terrain loader table as `AddRegion`
leaves it, `LoadFromStream`'s dispatch over it, and the `SaveToStream` gate, at
Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Recorded by
[tools/terrain-formats-oracle](../../tools/terrain-formats-oracle/README.md),
ported by
[crates/ferroan-scene/src/terrain_formats.rs](../../crates/ferroan-scene/src/terrain_formats.rs)
over `merge.rs`'s plain `merge` and `height.rs`'s `max_height`. `cargo xtask
terrain-formats generate` writes the recordings and `cargo xtask terrain-formats
verify` rebuilds the oracle against a task-owned clone of the pin and diffs a
fresh run with this directory. The Linux live workflow runs `verify`.

## The inputs

One file is an **input**, committed and read in both modes, so a fixture cannot
be regenerated against bytes the run invented:

* `bmp-body.bmp` — the hand-built 16×16 24-bit BI_RGB BMP, 822 bytes, which the
  pin's Skia decodes but the pin's encoders cannot write: `BMP.SaveStream`'s
  `SKBitmap.Encode` answers null and `data.SaveTo` throws
  `NullReferenceException` for every map (TB393), so no pin-written BMP body
  exists to commit. The layout `the_bodies_are_the_bytes_the_recording_names`
  in the port regenerates and holds the committed file to: a 14-byte file
  header (`BM`, size 822, reserved zero, offset 54) and a 40-byte
  `BITMAPINFOHEADER` (16×16, 1 plane, 24bpp, BI_RGB, `biSizeImage` 768, both
  resolutions 2835), then 16 rows of 48 bytes bottom-up — the file's row 0 is
  the image's top row — the pixel at image row `fy` and column `x` gray
  `(x + 15·fy) mod 256` in BGR order, a bijection over the 256 pixels and
  asymmetric in x and in fy, so a transposed or vertically flipped reading
  changes the channel digest instead of passing. The module's `.bmp` row and
  all ten merge cases load it; the pin's channel for it is the
  `load bmp channel 16x16` line.

## The derived bodies

Four files are derived from the pin's own savers in both modes — written in
generate mode, compared byte for byte in verify mode — each one's length and
SHA-256 recorded beside the committed input's line:

* `body.r32` — 262,144 bytes, `RAW32.SaveStream` over the ladder map: one
  little-endian float per cell, y outer and x inner, the same bytes the
  channel digest is taken over.
* `body.ter` — 131,140 bytes, `Terragen.SaveStream` over the ladder.
* `body.raw` — 851,968 bytes, `LLRAW.SaveStream` over the ladder.
* `body.png` — 1,663 bytes, the pin's PNG save over the ladder
  (`GenericSystemDrawing.SaveStream` 156-165, grayscale at quality 100); the
  `.jpg`, `.jpeg`, `.png`, `.gif`, `.tif`, `.tiff` and `.gsd` rows of the load
  sweep all feed it.

The ladder is the LLRAW fixture's twenty values tiled at `(x + 2y) mod 20`
(`ladder-values`), carrying the clamps (−1, −100), the table's ties (0, 1), the
gaps (0.3, 300.5, 508) and the heights above the table's maximum (511, 1000).
The low save scene's map is a second twenty-value ladder (`low-ladder-values`)
whose maximum 251 puts `MaxHeight()` at 252, below both `SupportedHeight`
gates. Both maps' channel digests are recorded (`map ladder`, `map low`) and
the port reconstructs them from the values.

## The recordings

`cases.txt` — the run's own output, one measurement per line, 176 lines — and
`digest.txt` its SHA-256. What each family is for:

| Recorded | The pin's code | Why Ferroan is compared with it |
| --- | --- | --- |
| `table rows`, the twelve `table` lines, the three `table alias` lines | `m_loaders` read back through reflection after `AddRegion` ran | The table the three dispatch loops walk: 735-745's eleven keys in the dictionary's own iteration order plus the `.gsd` the `LoadPlugins` self-scan (627-682) registers — `GenericSystemDrawing` itself — each row's `GetType().Name`, interface-typed `FileExtension`, `SupportedHeight`, both tile-save flags and `ToString()`; and the instance facts the self-scan leaves: `.f32`/`.r32` and `.jpeg`/`.jpg` are **different** instances (the scan replaced `.r32` and `.jpg`), `.tiff`/`.tif` still one. |
| `body` ×5 | the savers over the ladder map and the committed BMP | Each body's length and SHA-256, so a body swapped after the commit reddens in the port's test and not only in `verify`. |
| `load` ×6 | each loader's `LoadStream` over its body, directly | The channels the module's loads merge — size, digest and twelve literal cells — the decode evidence beside the dispatch evidence, and the JPEG loader's `NotImplementedException` over a body it never reads. |
| `module load/channel/cells after` ×12 | `LoadFromStream` 450-478 through the thin overload 440-443 over a fresh zeroed 256×256 scene per registered key | The heightmap the viewer receives for every extension: the merged channel's digest and cells, and the JPEG rows' `TerrainException` wrap of the loader's throw (465-468), with the channel untouched. |
| `module load/channel/cells after` ×3 unknown names | the same over `terrain.xyz`, `terrain.TER` and `terrain` | The refusal: the `TerrainException` at 477 for a name no key matches — an unknown extension, the same extension in upper case (the match is case-sensitive) and a name with no extension — and the channel left still. |
| `merge scene`, `merge case` ×10 and their `module` lines | the five-argument overload over a scene filled to 21 m with the BMP body | `TerrainChannel.Merge` 221-292 through the dispatch: the copy at a displacement, the clip at (250,250), the negative displacement, the 3e9 displacement whose saturated cast and wrapping adds skip every cell, the Z the cell carries, the rotation about (8,8) and about the origin, `rot90-z` beside `rot90` — the final write without the Z the smoothing carried — `rot90-tenth`, π/2 about (0.1,0.1), the centre the pin's single-precision offset terms (250-255) round, which the representable (8,8) and (0,0) centres hide, and `rot90-disp`, π/2 about (8,8) carrying displacement (2.5, -1.25, 0) — the one rotation case with a nonzero X and Y displacement, pinning the branch's truncating cast of the displacement (-1.25 → -1, not the floor) and its wrapping add of the rotated cell. |
| `save scene` ×4 (`max-height`, `channel`) | `MaxHeight()` (TerrainChannel.cs 174-186) over the low ladder and the flat 255, 4095 and 3e9 maps | The gate's other input: 22, 252, 256, 4096 and — the runtime's cast saturating, `int.MaxValue` plus one wrapping — `-2147483648`. |
| `module save` ×48 | `SaveToStream` 562-580 over the four scenes, every key | The gate at 568, strictly: `low` (252) opens both gates and every saver runs; `255` closes the 256 gate and opens the 4096 one; `4095` closes both; `3e9` opens every gate again. The savers that run record their bytes — the four formats with no encoder in the picture (`.r32`, `.f32`, `.ter`, `.raw`) are compared byte for byte; the five image rows' identical shas are the one body `GenericSystemDrawing.SaveStream` writes for all of them; the two savers the pin's Skia cannot run — JPEG's, at `.jpg` and `.jpeg` (TB391), and BMP's, at `.bmp` (TB393) — record the `NullReferenceException` that reaches the caller; and Terragen over 3e9 records its `OverflowException`, the message naming Int32 because the conversion's internal int32 step throws first. |

## The runtime

The cast the gate and the merge carry — saturating at both ends, a NaN casting
to 0 — is what the .NET 10.0.15 linux-x64 runtime answers;
[docs/found/Q570.md](../../docs/found/Q570.md) carries the measurement table
and this fixture's `save scene 3e9 max-height -2147483648` corroborates it
from the other side (`int.MaxValue + 1` wrapping to `int.MinValue`).
[docs/found/Q733.md](../../docs/found/Q733.md) records the table's twelve keys,
the self-scan that puts them there, the cast re-measurement and the two
records' claims the measurement falsified.