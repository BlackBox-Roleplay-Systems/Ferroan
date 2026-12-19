# load-image-url-oracle

Writes [fixtures/load-image-url/record.json](../../fixtures/load-image-url/README.md): what the pinned
`LoadImageURLModule`'s URL-image path answers for each committed input image — the size Skia decoded,
the rung of the resize ladder the image lands on, the pre-encode bitmap's layout with the SHA-256 of
its raw rows, and the stored JPEG's length and SHA-256 — for [Q605 (P5.60a)](../../TASKS.md). It does
not start a region, an HTTP server or the live harness.

## What it runs

The recorded path is `LoadImageURLModule.HttpRequestReturn` (194–302 at the pin
[docs/REFERENCES.md](../../docs/REFERENCES.md) names for `OpenSim-Tranquillity`, Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and within it everything between the decoded stream and
the bytes the texture manager is handed:

- `SKImage.FromEncodedData(content)` at 214, the **stream** overload, because 209 hands it
  `response.Content.ReadAsStreamAsync().Result`. The committed input is read through a `FileStream`
  for the same reason, and the stream stays open for the whole case as the pin's does, since the
  decoded image comes back lazily generated.
- the six-rung ladder at 218–247, clause for clause. Every rung tests both dimensions with `&&`, so an
  image is on a rung only when *both* of its dimensions are under that rung's bound: a 2000 × 10 image
  falls through all five rungs to the last rather than matching the first whose height is under its
  bound. The recording carries those fall-throughs (`wide2000`, `tall10x2000`, `mixed255x256`,
  `mixed63x64`, `mixed127x128`) and the near-boundary cases on either side of every bound.
- 249–267 when the ladder size differs from the image size: `SKSurface.Create` over a
  `new SKImageInfo(newSize.width, newSize.height)`, `DrawImage` with source and destination rectangles
  both anchored at the origin, `SKSamplingOptions.Default`, `Flush`, `Snapshot`, then
  `Encode(SKEncodedImageFormat.Jpeg, 100)`.
- 268–272 when the two sizes are equal: `image.Encode(SKEncodedImageFormat.Jpeg, 100)` directly, with
  **no surface**. The pre-encode bitmap recorded for those cases is the decode itself.

The HTTP request itself (171–191) and the module's two collaborators — the outbound URL filter and
`IDynamicTextureManager` — are not reachable from a fixture directory without a scene, a region and a
configuration source, and neither touches a pixel. So the recording is of the SkiaSharp path alone, at
the SkiaSharp version the pin builds against (`OpenSim.Region.CoreModules.csproj` 42 names SkiaSharp
4.157.0), which is why the `csproj` names the `SkiaSharp` and `SkiaSharp.NativeAssets.Linux` packages
directly instead of `ProjectReference`-ing `OpenSim.Region.CoreModules` the way
[tools/vector-render-oracle](../vector-render-oracle/README.md) does — the same reasoning
[tools/vector-codestream-oracle](../vector-codestream-oracle/README.md) gives. Nothing in the pin's
project is compiled, so the reference checkout's depth does not matter and Nerdbank.GitVersioning never
runs. The `RequireFerroanRef` target still requires `FerroanRef` to be an absolute path naming a root
that holds the pin's `LoadImageURLModule.cs`, and `Program.cs` binds three things — that root, the pin
`docs/REFERENCES.md` records, and that checkout's own `HEAD` — so a manual `dotnet run` cannot write a
fixture under a pin it was not built at.

SkiaSharp 4.157.0's `net10.0` dependency group names only the macOS and Win32 native assets, so
`SkiaSharp.NativeAssets.Linux` is named here as the pin's own projects name it
(`OpenSim.Server.RegionServer.csproj` 93): the managed package copies no `libSkiaSharp.so` beside the
build and every native call would throw `DllNotFoundException`. The oracle runs on Linux only.

## How the pixels are read

`SKImage.PeekPixels()` is the obvious route and it answers `null` for a decoded image, which
`SKImage.FromEncodedData` hands back lazily generated, so the rows come from `SKImage.ReadPixels` into
a buffer of the image's own row bytes. Two further routes read the same pixels — `SKBitmap.FromImage`,
and `PeekPixels()` where it answers at all, which it does for a surface snapshot — and the program
refuses to record unless all of them agree byte for byte, so a digest is never an artefact of one
native call.

The rows are recorded **as Skia laid them out**: `row_bytes * height`, top row first, in the colour
type beside them, premultiplied wherever the alpha type says `Premul`. No un-premultiply is applied, so
nothing in the recording depends on a rounding rule this program would have invented, and the Rust side
compares Skia's own layout. A case whose *input* decoded with real alpha also carries those rows in
full as base64 under `snapshot.rows_base64`, so the layout can be checked byte for byte and not by
digest alone; the opaque cases leave the key out, which is what keeps the fixture small. The rule reads
the input's alpha type and not the snapshot's, because a surface created from `new SKImageInfo(w, h)`
is premultiplied whatever it draws — every resized case answers `Premul` even from an opaque source.

`skia.sampling_default` records what `SKSamplingOptions.Default` at 258 *is* — `Filter = Nearest`,
`Mipmap = None`, `UseCubic = false`, `IsAniso = false` — read off the loaded assembly rather than
transcribed. It is a fact about the constant, not a claim about what the resampler then does to a
pixel; the pixels themselves are recorded per case, and those are the evidence.

## The committed JPEGs are evidence

`fixtures/load-image-url/pin/` holds twelve JPEGs the pin produced for the smaller cases, and they are
never written. Every one is recomputed in both modes and compared; a byte difference stops the run
before anything is written, naming both digests and both lengths. Both modes also re-hash every file
under `inputs/` and `pin/` against the SHA-256 the recording on disk holds for it, so `generate` cannot
bless moved evidence by overwriting it — to re-record over inputs that moved, delete `record.json` and
`digest.txt` first. A file under `pin/` that names no input stops the run too.

## Running it

```sh
cargo xtask load-image-url generate
cargo xtask load-image-url verify
```

`generate` writes `record.json` and `digest.txt`; `verify` rebuilds the same recording in memory and
compares it byte for byte against the committed file and its digest, exiting non-zero on any
difference. The runner prepares the pins under `.scratch/oracle-sources` and passes that root as
`-p:FerroanRef`, so neither command needs an environment variable of its own.

By hand, with `FERROAN_REF` naming the root of clean checkouts:

```sh
dotnet build tools/load-image-url-oracle/LoadImageUrlOracle.csproj -c Release \
  -p:FerroanRef="$FERROAN_REF" -p:ArtifactsPath=.scratch/load-image-url-oracle/artifacts
dotnet run --project tools/load-image-url-oracle/LoadImageUrlOracle.csproj -c Release --no-build \
  -p:FerroanRef="$FERROAN_REF" -p:ArtifactsPath=.scratch/load-image-url-oracle/artifacts -- \
  verify fixtures/load-image-url --revision 7dbaf74dd6d4c520d31875b7e37a31fade29323a
```

The revision argument is checked against the pin and the checkout's `HEAD`; a wrong one exits 2.

## What it does not settle

- **The JPEG bytes against Ferroan's encoder.** The stored length and SHA-256 are pin facts. Section 5
  item 1 of [docs/plans/PHASE5-REGION-FEATURES.md](../../docs/plans/PHASE5-REGION-FEATURES.md) settles
  that the two encoders' output need not match, so the Rust side compares the decoded pixels within a
  mean absolute error per channel, against the committed `pin/*.jpg` for the twelve cases that have one.
- **The resize filter's behaviour.** The recording carries the constant and the resulting pixels, not a
  measurement of how Skia sampled. Whether `SKSamplingOptions.Default` is exact nearest-neighbour on
  this path, at every scale factor in the set, is a question for the Rust side's own comparison.
- **The HTTP half.** The outbound URL filter, the redirect handler and the proxy at 175–190 are not
  exercised; `record.json` says nothing about them.
- **The texture manager handoff.** What `ReturnData` does with the bytes and the `(newSize.width,
  newSize.height)` pair at 298–301 belongs to the dynamic-texture recording, not this one.
- **CI.** The Linux live workflow does not yet run `cargo xtask load-image-url verify`; until it does,
  the recording is only checked when someone runs the command.