# Environment-caps oracle

`cargo`-free companion to Q569f (P5.80f), the `EnvironmentSettings` and
`ExtEnvironment` capabilities. It records the reply bodies the pinned C#
answers, so the three handlers this row delivers are compared against the
pinned libraries and not a Ferroan round trip. The Rust it witnesses is
`crates/ferroan-region/src/environment_caps.rs`, which answers the three
bodies, and `crates/ferroan-scene/src/viewer_environment.rs`, whose six test
cases replay this fixture.

Unlike the other oracles under `tools/`, it reaches the pin's own source
through a project reference, so `ViewerEnvironment`, `DayCycle`, `SkyData` and
`WaterData` are the pinned classes and not transcriptions of them.

What it records, and where each piece comes from:

- **The two cells.** `single` and `blend`, the same two literals the
  environment-module oracle uses, each loaded through the pin's
  `ViewerEnvironment.FromOSDString` (513-526). The cell text is recorded as a
  `cell` line so a Rust test reads its input from the fixture and not from a
  copy of the literal; the rig records no `len=` beside one, because a cell is
  an input and not a reply.
- **The two trees.** `osd` is `ToOSD` (442-453), the map all three bodies
  carry, recorded on its own so a port that builds the outer map correctly and
  the inner one wrongly still differs. `wlosd` is `DayCycle.ToWLOSD` through
  `ViewerEnvironment.ToWLOSD`, the tree `ToCapWLBytes` serializes at 505-506,
  with the zero message id the handler passes at 703.
- **`cap`.** `ToCapBytes(regionID, parcelID)` (468-492), the `ExtEnvironment`
  get's body, over the four parcel ids `-1`, `0`, `1` and `7`. `-1` is the
  region arm's, `0` separates `DefaultToOSD`'s `parcel >= 0` (559, 567) from a
  `> 0` test, `1` is the local id the region's own parcel fixture holds, and
  `7` is an ordinary one. Each recording loads a **fresh** environment, because
  `ToCapBytes` memoizes its bytes in `m_cachedbytes` (476-487) and only
  `InvalidateCaches` (459-466) clears them: one instance asked for two parcels
  answers the first parcel's bytes both times.
- **`capcache`.** The memoisation itself, recorded rather than asserted — one
  instance asked for `-1` and then `7`, with the two lengths and whether the
  two bodies are equal. The port models no cache, so this line is the record of
  a divergence and not a target: `the_pins_cap_memoisation_is_recorded_and_the_port_models_none`
  reads it and the port's own `-1` and `7` bodies differing.
- **`capwl`.** `ToCapWLBytes(UUID.Zero, regionID)` (494-511), the
  `EnvironmentSettings` get's body, which answers the viewer's own position
  rather than a parcel's.
- **`default`.** `ViewerEnvironment.DefaultToOSD(regionID, parcel)` (551-570),
  serialized at 484 by the `ExtEnvironment` get's arm for a parcel holding no
  cell, over the same four ids. The region arm never reaches it.
- **`delete` and `nullbody`.** The two bodies `EnvironmentModule` builds with
  `LLSDxmlEncode2` rather than the OSD parser: the delete's success body
  (439-446), and the array form at 493-500 and 706-713 that each get answers
  when its serializing method answers null. Each is recorded over the rig's
  region id and the zero id, because `AddElem(string, UUID)` (656-670) answers
  a self-closing `<uuid />` for the zero and a full element otherwise.

`LLSDxmlEncode2`'s `Start`, `AddMap`, `AddArray`, `AddElem`, `AddEndMap`,
`AddEndArray` and `EndToBytes` live in the binary-only `UtopiaSkye.OpenMetaverse.StructuredData`
1.2.9 assembly, which carries no line numbers to cite; the pin's own
`Source/OpenSim.Framework/LLSDxmlEncode.cs` states the same rules and is the
citation `crates/ferroan-region/src/parcel_id.rs` and `estate_access.rs`
already give. Recording the package's bytes is what turns that rule from a
citation into a witness.

**What it does not record.** It does not drive a C# region over HTTP and never
reaches `SimpleStreamHandler`, so none of the handler statuses is witnessed
here: the 405 both dispatchers answer on a method their switch does not route
(382-386, 404-408), the 500 `Handle` 98-101 gives a throw, the 503 the two
presence tests answer and the 501 an unwired region answers are cited from
source and witnessed by Ferroan tests only. `docs/found/Q569f.md` records the
omission. Nor does it record the two deferred setters, so `FromAssetOSD`
(407-440) and the day-asset fetch are absent.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

## Regenerating

The oracle is not wired into `cargo xtask`, as the other C# oracles under
`tools/` are not; run it with the .NET SDK directly. Unlike
`tools/parcel-id-oracle` it needs the reference checkout, because it project-
references `OpenSim.Framework.csproj` rather than only the NuGet packages, and
`EnvironmentCapsOracle.csproj`'s `RequireFerroanRef` target fails the build
when `ViewerEnvironment.cs` is not where `FerroanRef` points. `FERROAN_REF`
overrides that property.

```
FERROAN_REF=/path/to/reference \
  dotnet run --project tools/environment-caps-oracle -- generate fixtures/environment-caps
FERROAN_REF=/path/to/reference \
  dotnet run --project tools/environment-caps-oracle -- verify   fixtures/environment-caps
```

`generate` writes `fixtures/environment-caps/cases.txt` and its `digest.txt`,
a SHA-256 over the document; `verify` rebuilds it and requires the same bytes,
printing `environment-caps fixture differs: <digest>` when they are not. The
committed fixture is what the Rust tests' expected values come from.
