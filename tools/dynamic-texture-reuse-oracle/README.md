# dynamic-texture-reuse-oracle

Records what the pinned `DynamicTextureModule` and `VectorRenderModule` answer about reuse, expiry and string size, for `crates/ferroan-modules` (Q607, P5.62). It builds the pin's own test scene — `SceneHelpers`, `TestsAssetCache` and a real part, the way the pin's `OsslDrawTests` do — but it starts no region server, no HTTP listener and no live harness. **It is not part of `cargo xtask check`.**

## What it runs

`Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs` and its neighbours at the pin `docs/REFERENCES.md` names for `OpenSim-Tranquillity` (Pin10, `7dbaf74dd6`), compiled against `Tests/OpenSim.Tests.Common/OpenSim.Tests.Common.csproj`, which brings `OpenSim.Region.CoreModules` — and with it SkiaSharp and its Linux native asset — into the build, plus `nini-core` 0.9.2.16, the INI reader whose `GetBoolean` the module's `Initialise` (334–335) runs.

Six things come from the pin's own code and nothing is reproduced for them:

- the twelve reuse cases, through the real `AddDynamicTextureData` (224–304): the manager, the registered `vector` renderer, the part's face and the asset cache the scene holds. Each case records what the call answered — or, on the blend path, the exception it threw (TB390: `BlendTextures` decodes the JPEG 2000 codestream `Draw` just produced with `SKBitmap.Decode`, and this SkiaSharp carries no JPEG2000 decoder) — whether the face took the returned or the cached id, the reuse cache's count and sorted keys after the call, and the assets the cache holds for the ids returned so far;
- the render inputs the store gate reads, through the public `ConvertData` (135–138) beside each case — `IsReuseable`, the clamped canvas size, the encoded length — and the normalised parameters `Draw` stores (303–304, 478–479);
- the private `IsDataSizeReuseable` (153–163) and `GenerateReusableTextureKey` (309–312), by reflection, for the same inputs;
- `GetDrawStringSize`, both through the manager's delegation (314–323) and through the render module directly (158–175), over twenty-two text and size cases;
- the `SKFont` metrics and `MeasureText` probes behind those sizes — hinted and unhinted, whole strings at the recorded sizes, every glyph the recorded texts name at all ten sizes, the unhinted letter-pair kerning scan, and the per-glyph hinted/unhinted pair at 256, 257, 300 and 512 that measures the advance rule's flip past the hinted threshold — over the committed file's typeface;
- the cache facts the row's expiry sentence rests on: the strategy and medium 87 names, the 24-hour `DefaultTTL`, the nominal `Size` the Conservative strategy never enforces (1025 keys past it all survive), the store-without-update rule, and the expiry a stored item carries.

## The two things that decide the recording

**The font is measured twice per case.** The pin resolves `GetDrawStringSize`'s family through fontconfig, which is a fact about the host and not about the pin. Every string-size case is therefore measured twice: through the pin's own method, and through a transcription of 158–175 over `SKTypeface.FromFile` of the committed `fixtures/vector-render/fonts/DejaVuSans.ttf` — the file `draw.json`'s `font` section already names and hashes. The two must answer the same `x` and `y` exactly, or the run throws and records nothing: a host whose fontconfig resolved the family to another file cannot produce a recording that names the file both sides use. The same committed file backs `crates/ferroan-modules`' replay, which opens and hashes it rather than trusting a path.

**The culture is forced to the invariant one at the top of `Main`.** The store-side normalisation (304's `ToLower`) runs under `CultureInfo.CurrentCulture`, and the recording's `culture` field carries the answer so the replay can check the mirror it reproduces (`draw::dotnet::to_lower`) is the one the pin ran.

## The fixture

The recording is `fixtures/vector-render/reuse.json`, beside `draw.json` and the committed font — the same directory, because both sides name the same font file and the reuse recording reuses Q602's font record. Its sections:

- `pin`, `sources`, `culture`, `font` — the header the replay checks before believing any of it: the revision, the six C# files the behaviour was read from, the culture, and the font family, path, SHA-256 and size;
- `nini_getboolean` — `GetBoolean` over the sixteen spellings an operator might write (`true`/`True`/`TRUE`/`tRue`/`false`/`False`/`FALSE`/padded/tab-prefixed, and the seven that throw: `yes`, `1`, `0`, the empty string, `garbage`, `truefalse`, `TrU e`), each as its answer or its exception, plus the absent-key defaults and the absent section;
- `cache_facts` — the cache's own state after a `Initialise` over a `[Textures]` section: strategy, medium, TTL, nominal size, the stored item's expiry, the first-wins store, and the 1025-key no-count-eviction fact;
- `string_sizes` — the twenty-two cases: `hello-14`, `three-lines-24`, the three line-split edges 182–185, the empty text, a wide run at 32, a narrow run at 48, the three sizes .NET and Skia make pathological (2000000000, −5 and 0), the seven repeated-glyph runs at the sizes where this font's hinted advance is not the single rounding of the scaled one (`cccc-10`, `uuu-28`, `question-16`, `hyphen-18`, `quote-20`, `lettered-hyphens-18` and `eeee-72`), and the four widths either side of the hinted threshold (`wide-256`, `wide-257`, `www-300` and `www-512`), each with its recorded `x` and `y`; the metrics at the eleven sizes those cases use; the hinted/unhinted `MeasureText` probes over whole strings at the recorded sizes; the per-glyph hinted/unhinted probes for every glyph the recorded texts name at all ten sizes (`per_glyph`); the kerning scan (`kerning`: every ordered letter pair unhinted at 14, the differing pairs listed — none for this font); and the beyond-threshold probes (`beyond`: the per-glyph hinted and unhinted widths at 256, 257, 300 and 512 over `W`, `i` and `w`, the two equal from 257 up where Skia stops grid-fitting and the two-step rounding still holding at 256);
- `manager_get_draw_string_size` — the delegation over `vector`, and the unregistered-content-type control that answers 0, 0;
- `reuse_cases` — the twelve cases, one scene each: reuse off twice; the expire-old-asset case with reuse off; a hit; mixed-case parameters; blending — which throws on this SkiaSharp and is recorded as such (TB390); an `Image` command; a low-data refusal at 1024×1024; an entry aged past its TTL with the sweep forced (three calls); the cached asset removed from under the entry; two keys; the expire-old-asset case with reuse on; and the low-data case with `ReuseDynamicLowDataTextures` on.

## Regenerate

```sh
cargo xtask dynamic-texture-reuse generate
cargo xtask dynamic-texture-reuse verify
```

`cargo xtask dynamic-texture-reuse verify` rebuilds the oracle and requires the same bytes in `fixtures/vector-render/reuse.json`. The same assembly runs by hand, as the csproj's revision binding contemplates: `dotnet <the built DynamicTextureReuseOracle.dll> verify <directory> --revision <40 hex>`, where `<directory>` is the fixture directory (`fixtures/vector-render`, absolute or relative) and the working directory is wherever the caller stands. `Main` resolves that argument before `Build` moves the working directory to the assembly's own folder, so the committed font is found either way.

The build uses `.scratch/oracle-sources` and `.scratch/dynamic-texture-reuse-oracle/artifacts`; the reference checkout is not modified. `FerroanRef` has to name a checkout root whose task clone carries the history Nerdbank.GitVersioning walks for the version height: the shared `~/Git/reference` is depth-1, so a task clone made from it fails the build with "Shallow clone lacks the objects required to calculate version height" on the missing reset commit `aaa519076af32f7de77e8ca2b61df0802e4ab24a`. The repair is to deepen the task clone — `git fetch --unshallow ~/.cache/ferroan-oracle-src/OpenSim-Tranquillity` inside it, or a whole-directory hardlink clone from the same cache followed by `git checkout --detach` of the pin — and then re-run; [the Q672 found note](../../docs/found/Q672.md) records the same trap and fix for this tree. One mechanism makes the trap recur on its own: when the task clone is missing, the run's prepare re-cloned it from `FerroanRef` — which is depth-1 — and the build dies on the version height again, so after a sweep deletes the clone, repairing it before the next run is part of the repair, not optional ([the Q607 found note](../../docs/found/Q607.md) records the three deletions).

The revision is bound to the sources rather than passed through: `Program.cs`'s `ReferenceMismatch` requires the `--revision` argument, the pin `docs/REFERENCES.md` records and the `HEAD` of the checkout the assembly was compiled against to be one and the same revision, and the root to be absolute.