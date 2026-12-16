# vector-codestream-oracle

Writes the pinned JPEG 2000 codestream for one fixed, detailed bitmap, for the
encoding metric of [section 5 item 1](../../docs/plans/PHASE5-REGION-FEATURES.md)
that [Q603 (P5.61a)](../../TASKS.md) lands. It does not start a region, an HTTP
server or the live harness. **It is not part of `cargo xtask check`.**

## What it runs

`VectorRenderModule.Draw` finishes with
`J2kImage.ToBytes(bitmap, BuildEncoderConfig(bitmap.Width, bitmap.Height))`
(`VectorRenderModule.cs` 469 at the pin `docs/REFERENCES.md` names for
`OpenSim-Tranquillity`, Pin10 `7dbaf74dd6`), and `BuildEncoderConfig` (87–94)
only assembles a CoreJ2K `J2KEncoderConfiguration`:

- one tile the size of the image, `WithTiles(t => t.SetSize(width, height))`;
- the irreversible 9/7 wavelet at five decomposition levels,
  `WithWavelet(w => w.UseIrreversible97().WithDecompositionLevels(5))`;
- LRCP progression with quality layers 0.1, 0.5 and 1.0,
  `WithProgression(p => p.WithOrder(ProgressionOrder.LRCP).WithQualityLayers(0.1f, 0.5f, 1.0f))`;
- a raw codestream with no JP2 wrapper, `WithFileFormat(false)`.

Those bytes are therefore CoreJ2K.Skia's output for the bitmap and the
configuration, and **no `VectorRenderModule` code runs during the encode**. This
program reproduces `BuildEncoderConfig` clause for clause and calls the same
`J2kImage.ToBytes`, at the encoder version the pin builds against —
`OpenSim.Region.CoreModules.csproj` 41–42 names CoreJ2K.Skia 2.4.2.112 and
SkiaSharp 4.157.0 — which is why the `csproj` names those two packages directly
instead of `ProjectReference`-ing `OpenSim.Region.CoreModules` the way
[tools/vector-render-oracle](../vector-render-oracle/README.md) does. That oracle
calls the module's `ConvertData` and the private `GDIDraw`, which need the whole
project compiled; this one calls CoreJ2K, which needs only the package. The
`SkiaSharp.NativeAssets.Linux` asset is added for the same reason the pin's own
projects add it: the managed SkiaSharp copies no `libSkiaSharp.so` beside the
build.

## The input

The bitmap is a deterministic pattern, not a solid fill. A solid input decodes to
the same colour under any codestream, so it cannot tell a correct encoder from a
wrong one; the pattern's per-pixel RGB gradients, 8-pixel checkerboard inversion
and solid yellow corner block exercise the 9/7 wavelet, the five decomposition
levels and the LRCP progression. The Rust test
`crates/ferroan-modules/src/draw/codestream.rs` rebuilds the same pattern (its
`pattern`) and asserts the input digest this program prints, so the pin's asset
and the Ferroan asset start from one bitmap and only the encoder differs.

## Running it

```sh
dotnet run -c Release -- <output-codestream> [width] [height]
```

The width and height default to 256, the pin's default draw size and the size the
committed fixture is cut at. The program prints the input's SHA-256, the
codestream's length and SHA-256, and its first two bytes (`ff 4f`, the SOC marker
a raw codestream opens with). Regenerating the committed fixture:

```sh
dotnet run -c Release -- ../../fixtures/vector-render/codestream/pin-256.j2k
```

which must reproduce SHA-256
`ee0e614ae784e5ba861d6fb3de272f4c93fa4664cfa640fb98c87f1895673239` over 142,455
bytes, the digest
`the_pin_and_ferroan_codestreams_decode_within_the_metric` checks the fixture
against.

## What it does not settle

The layer count. `BuildEncoderConfig` asks for three quality layers, but
CoreJ2K's layer count is a function of the image size: probed over the same
pattern, the encoder writes one layer at 64×64, three at 128×128 and 256×256, and
four at 512×512. "Three layers" is the configuration and holds at the pin's
default 256, which is why the comparison is cut there;
[docs/found/Q603.md](../../docs/found/Q603.md) carries the measurement and the
Ferroan side, whose `pnj2k` encoder writes exactly one layer per target at every
size.