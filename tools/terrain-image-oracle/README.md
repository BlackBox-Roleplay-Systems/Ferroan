# Terrain image oracle

Records what the pinned terrain JPEG and TIFF loaders answer, for P5.18n (Q730). It builds a real `Scene` through `SceneHelpers`, installs `TerrainModule`, and calls the pin's own loaders — `JPEG`, the `internal` `TIFF` reached by name through the assembly `JPEG` lives in, and `GenericSystemDrawing` behind both — over a known heightmap and over committed bodies. It also calls `TerrainModule.LoadFromStream` and `SaveToStream`, so the loader table's dispatch and its `SupportedHeight > MaxHeight()` gate are measured rather than inferred.

```
cargo xtask terrain-image generate
cargo xtask terrain-image verify
```

What each measurement is for:

| Recorded | The pin's code | Why Ferroan is compared with it |
| --- | --- | --- |
| `load TIFF tiff-body`, `decode TIFF tiff-body` | `GenericSystemDrawing.LoadStream` 102–110 | A conformant baseline TIFF answers null and the load throws `IOException("Failed to decode image from stream")`, because the Skia the pin builds against carries no `SkTiffCodec` ([D187](../../docs/DECISIONS.md)). A `.tif` load is not a TIFF load. |
| `save TIFF ladder`, `save TIFF ladder decoded` | `TIFF.SaveStream` 59–68 | The save encodes `CreateGrayscaleBitmapFromMap` as **PNG** at quality 100, SkiaSharp carrying no TIFF encoder. The bytes are Skia's; the pixels are the comparison. |
| `load TIFF pin-save`, `module channel after .tif load` | `GenericSystemDrawing.LoadStream` over the bytes the pin's own saver wrote | One body, two implementations: the heightmap Ferroan's loader makes must be the channel the pin's made, cell for cell. This is the row's "the heightmap matches". |
| `decode alpha-body`, `load TIFF alpha-body`, `alpha-pixels.txt` | `SKBitmap.Decode` and `GetPixel` over a body whose alpha sweeps 0 to 255, then `GenericSystemDrawing.LoadBitmap` 112–130 | The pin stores a decoded bitmap premultiplied (`alphatype 2`) and `GetPixel` answers unpremultiplied, so a translucent colour reaches `LoadBitmap` through a lossy round trip. All 256 pixels are recorded because eight cells cannot settle its rounding, and the channel is recorded because the round trip is what the heightmap is built from. |
| `palette bitmap` | `JPEG.CreateBitmapFromMap` 187–216, reached by reflection because it is `private static` | The bitmap before the lossy encoder, so the palette's index, clamp and row flip are compared exactly and not within a tolerance. |
| `save JPEG with stripe`, `save JPEG with stripe quant tables` | `JPEG.SaveStream` 73–82 at quality 90 | The quantisation tables are what quality costs: a save at the `image` crate's default 75 writes different ones, so this tells the two apart where the bytes themselves could not. |
| `load JPEG pin-save`, `module load .jpg`, `module load .jpeg` | `JPEG.LoadStream` 52–55 with `TerrainModule.LoadFromStream` 465–468 | The JPEG loader is save-only: the throw is the first statement, so the body cannot change the answer, and `.jpeg` is the same instance as `.jpg`. |
| `loader JPEG`, `loader TIFF` | the two classes' `FileExtension`, `SupportedHeight`, `ToString` and tile-save flags | The identity facts the loader table at `TerrainModule.cs` 739–740 and 744–745 registers them under. `TIFF` does not override `FileExtension`, so it answers `.gsd`. |
| `stripe in cwd`, `stripe beside assembly` | `JPEG.cs` 193's working-directory decode | Where the palette asset resolves and what it found. The working directory's absolute path is deliberately **not** recorded: `cargo xtask` runs the oracle with the repository root as its working directory, and a committed fixture holding one machine's root would not verify on another. |

## The inputs

Four files under `fixtures/terrain-image/` are **inputs**, committed and read in both modes, so a fixture cannot be regenerated against bytes the run invented:

* `tiff-body.bin` — a conformant baseline grayscale TIFF, 16×16, one uncompressed strip. It is what decides whether the pin refuses a TIFF because Skia carries no codec or because the body is bad, and the repository's own 2×2 D187 control is not it: `image` 0.25.10's TIFF decoder refuses that one for its photometric interpretation.
* `translucent-body.png` — a 4×1 RGBA PNG with known alpha: opaque red, half green, quarter blue and transparent white. Its short edge is the case `terrain.image-edge` refuses, because the pin's own taint array is `SizeX / 16 * SizeY / 16` bits and answers zero words for it, so `load TIFF translucent` throws `IndexOutOfRangeException`. It does **not** settle whether the pin reads premultiplied or straight, which is what `alpha-body.png` is for: all four of its pixels happen to round-trip exactly, 255 over an alpha of 128 storing 128 and reading back 255, so a straight reading and a premultiplied one agree on every one of them.
* `alpha-body.png` — a 16×16 RGBA PNG, inside the floor so the pin answers a channel where the 4×1 body cannot. Red runs across the columns (`x * 16`), green down the rows (`y * 16`), blue is `x * y` and alpha is `x + y * 16`, so alpha and red are independent and the body visits every alpha from 0 to 255 exactly once. That last property is the point: it makes the 256 pixels a complete sweep of the alpha axis rather than a sample of it, and it is what let a rounding rule fitted on eight cells be shown to be wrong.
* `defaultstripe.png` — the palette `JPEG.CreateBitmapFromMap` decodes from the process working directory. **Neither pin's tree carries it** (TB391), so the pin's JPEG save throws for every input; the oracle places this file in a temporary working directory of its own and runs the pinned path, which is the only way to measure what that path writes. It is the historical `bin/defaultstripe.png`, recovered byte-identical from this repository's own object store as git blob `9db19c84bee5371f6027b81cfcb3db6519ef7a8f`, 887 bytes, SHA-256 `bcf0812aba3d923dd27cbda3fe0379790e33a29c93902eaccae606fd260b3fbf`. `crates/ferroan-scene/src/terrain_image.rs` embeds this same file, so the oracle and the library read one copy.

Every other file is a recording: `cases.txt` is the run's own output and `digest.txt` its SHA-256, `tiff-save.png` is the pin's `TIFF.SaveStream` bytes, and `alpha-pixels.txt` is all 256 pixels `SKBitmap.GetPixel` answered for `alpha-body.png`, one `R,G,B,A;` each, row major from the top left. The last three are written in `generate` mode and compared byte for byte in `verify` mode.

`alpha-pixels.txt` is whole rather than summarised because `DecodeSummary`'s eight cells cannot settle a rounding rule. `cases.txt`'s `decode alpha-body` line carries the digest of the same string and eight cells; the rule fitted on those eight missed the line's own digest, and the full dump is what showed why — the pin rounds six of this body's ties the other way, and answers 127 for 28 over an alpha of 56 against 128 for 36 over an alpha of 72 where both products are exactly 127.5. The digest stays in `cases.txt` as the check that the dump has not drifted; the dump is what a reader can fit a rule against.

## The clone has to carry history

The shared Pin10 checkout at `~/Git/reference/OpenSim-Tranquillity` is a depth-1 clone, and a clone made from it fails the build in Nerdbank.GitVersioning, which walks history to the last version-height reset (`aaa519076af3`) and cannot: `Shallow clone lacks the objects required to calculate version height`. Deepen the task clone before building, without touching the shared checkout:

```sh
git -C .scratch/oracle-sources/OpenSim-Tranquillity fetch --depth=2000 \
  https://github.com/OpenSim-NGC/OpenSim-Tranquillity.git develop
```

`HEAD` stays at the pin and the tree stays clean, which is what `pinned_and_checked` and `restore_clone` require. [tools/maptile-oracle/README.md](../maptile-oracle/README.md) records the same fix, and [docs/found/Q264.md](../../docs/found/Q264.md) and [Q225.md](../../docs/found/Q225.md) the same for other rows.

The task does not start the live harness, and `cargo xtask check` does not build it; the Linux live workflow runs `verify`.
