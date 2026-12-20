# dynamic-texture-blend-oracle

Records what the pinned `DynamicTextureModule` answers when a request blends onto the texture a face already carries, for `crates/ferroan-scene` and `crates/ferroan-modules` (Q606, P5.60b). It builds the pin's own test scene — `SceneHelpers`, `TestsAssetCache` and a real part, the way the pin's `OsslDrawTests` do — but it starts no region server, no HTTP listener and no live harness. **It is not part of `cargo xtask check`.**

## What it runs

`Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs` at the pin `docs/REFERENCES.md` names for `OpenSim-Tranquillity` (Pin10, `7dbaf74dd6`), compiled against `Tests/OpenSim.Tests.Common/OpenSim.Tests.Common.csproj`, which brings `OpenSim.Region.CoreModules` — and with it SkiaSharp and its Linux native asset — into the build. The manager is wired the way the region's loader wires it, with the recording's own `test-image` render plugin registered through the module's public `RegisterRender` (93–99) — the registration `VectorRenderModule` makes at `RegionLoaded` (258–267) — over `[Textures] ReuseDynamicTextures = false`, so every case reaches `DataReceived`'s own arms and none of the reuse cache's.

Five things come from the pin's own code and nothing is reproduced for them:

- the twenty-one cases, each over its own scene a region apart on the grid, through the real `AddDynamicTextureData` (224–307) and the synchronous `ReturnData` the render plugin calls: the blend arms of `DataReceived` (489–521) — the mix at alpha 128, 255 and 0 over the old asset a generate call stored, the blend-off null-back arm (513–514), the raw copy (517–521), the no-old-asset guard (509–510) — the face resolutions the recording pins (`GetFace` reading through to the default for a face the wire never carried, a face past `MAX_FACES` landing in the catch at 500–503), the eight throw cases across the four refused families, the size-mismatch joint, and the expiry arm (538–545) with its temporary and permanent halves;
- the blend's own arithmetic through the real calls: `BlendTextures` (551–612), `MergeBitMaps` (614–644) and `SetAlpha` (646–667) run for every case whose front and back both decode, and the encoded JPEG bytes are recorded whole under their digest — they are the pixel comparison's input, not a pin fact to match (the two sides' encoders differ in chroma subsampling, docs/found/Q606.md);
- the hand-cached old assets, placed directly into the scene's `TestsAssetCache` under fixed ids for the face states a generate call cannot build — a face equal to the default vanishes on the wire, and the JPEG 2000 back has no generate call that stores it — answered by the `LocalAssetServicesConnector`'s cache-first, service-second lookup (507, 540) the real region wires;
- the probes taken last for every id in play: the cache's and the service's answer and the service's data digest, which separate "the blend found nothing to blend over" from "the expiry retired it";
- the abort's shape for every refused body: the exception out of `DataReceived` (`System.ArgumentNullException`, the codec-null shape TB390 carries), and that nothing was stored, no face written and no asset expired.

## What decides the recording

**The inputs are committed files both sides read.** The four PNGs sit beside the fixture and the four refused bodies are Q602's and Q603's committed measurements; the recording names each file's fixture-relative path, SHA-256 and size, every replay re-reads the files and checks the digest before comparing a byte, and the run refuses when the codestream does not open at the raw JPEG 2000 markers — a fixture swap that changed a family would change a case's meaning silently, so the run fails first.

**State is captured where it is born.** Two fields read at the wrong moment lie: `initial_entry_hex` captured at record-construction time carries the random asset ids the seeds wrote into the fixed-ids starting-state field, and a cache seed's `present` read after the case folds the expiry the case's call ran back into the field that describes the case's starting state. Both are captured at their own moments — the entry right after the part is built and added, the seed's presence right after `cache.Cache` — and `verify` comparing the whole file byte for byte is what caught both when they were read at construction time. The culture is forced to the invariant one at the top of `Main`, as in the reuse oracle, so the recording is the same on every host.

## The fixture

The recording is `fixtures/dynamic-texture-blend/record.json`, and its README names every field. The sections in brief: `pin`, `sources`, `culture`, `content_type`; `part`; `inputs`; `mask` (the three tokens and the birth-order note); and the twenty-one `cases` — each with its initial entry, hand cache seeds and their placement-time presence, generate seeds with their assets and the entry after each, the call, the answer's kind and the exception when one threw, the stored asset's fields with the JPEG bytes when there are any, the part after, and the last probes.

## Regenerate

```sh
cargo xtask dynamic-texture-blend generate
cargo xtask dynamic-texture-blend verify
```

`cargo xtask dynamic-texture-blend verify` rebuilds the oracle and requires the same bytes in `fixtures/dynamic-texture-blend/record.json`. The same assembly runs by hand, as the csproj's revision binding contemplates: `dotnet <the built DynamicTextureBlendOracle.dll> verify <directory> --revision <40 hex>`, where `<directory>` is the fixture directory (absolute or relative). `Main` resolves that argument before `Build` moves the working directory to the assembly's own folder, so the committed inputs are found either way.

The build uses `.scratch/dynamic-texture-blend-oracle/artifacts`; the reference checkout is not modified. `FERROAN_REF` has to name a checkout root whose task clone carries the history Nerdbank.GitVersioning walks for the version height: the shared `~/Git/reference` is depth-1, so a task clone made from it fails the build with "Shallow clone lacks the objects required to calculate version height" — the repair is the recorded one, a hardlink clone from the full cache at `~/.cache/ferroan-oracle-src` (or `git fetch --unshallow` inside the task clone), as [the Q672 found note](../../docs/found/Q672.md) and the reuse oracle's README carry it for this tree.

The revision is bound to the sources rather than passed through: `Program.cs`'s `ReferenceMismatch` requires the `--revision` argument, the pin `docs/REFERENCES.md` records and the `HEAD` of the checkout `FERROAN_REF` names — the root baked into the assembly at build time — to be one and the same revision, and the root to be absolute.
