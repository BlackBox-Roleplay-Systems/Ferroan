# Environment-caps oracle

`cargo`-free companion to Q569f (P5.80f), the `EnvironmentSettings` and
`ExtEnvironment` capabilities. It records the reply bodies the pinned C#
answers and the request bodies the two cap setters read, so the handlers are
compared against the pinned libraries and not a Ferroan round trip. The Rust it
witnesses is `crates/ferroan-region/src/environment_caps.rs`, which answers the
three reply bodies, and `crates/ferroan-scene/src/viewer_environment.rs`, whose
Q569f test cases replay this fixture.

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

The seven kinds below are what the two setters read and leave stored, which
`SetExtEnvironmentSettings` (508-674) and `SetEnvironmentSettings` (721-807)
reach. None of the seven is a prefix of another or of a kind the fixture already
carried, so the reader's `starts_with` on a kind and its trailing space — the
rule `crates/ferroan-region/src/environment_caps.rs` gives for `cap` against
`capcache` — tells each of them apart.

- **`setmap`, `setnov` and `setwl`.** The three request bodies the setters read,
  each keyed on `cell`. `setmap` is what 581-589 takes: one key, `environment`,
  holding that cell's own `ToOSD`. `setnov` is the same with `env_version` out of
  the inner map, the input that reaches `FromOSD`'s `++version` (353-354) instead
  of the assignment at 352. `setwl` is the array form 634 and 767 take whole —
  the cell's own `ToWLOSD(nil, region)`, the same bytes the `wlosd` record above
  holds, emitted under its own kind so a test keys on one name per handler rather
  than on one record serving two.
- **`assetdoc`.** One day-asset document per `type` `FromAssetOSD` (407-440)
  branches on — `water` (416), `daycycle` (423) and `sky` (429) — plus
  `unknown`, the water document with `type` replaced by a value none of the three
  names, so the `false` 415 initialises and 439 returns, having changed nothing,
  has bytes behind it. Keyed on `name`. Each is built from the pin's own type and
  serialized with that type's `ToOSD` — `WaterData.ToOSD` ViewerWater.cs 124-143,
  `DayCycle.ToOSD` ViewerDaycycle.cs 306-375, `SkyData.ToOSD` ViewerSky.cs
  262-324 — and not written as an LLSD literal, with its fields moved off the
  type's defaults so a document that is read differs from one that is not. The
  rig takes the null `day_name` path 602-606 leaves, so the frame each replace
  method names is its own fallback at ViewerDaycycle.cs 142-143 and 167-168: the
  recorded `input=sky` body carries one sky frame keyed `Sky`, while the recorded
  `input=water` body carries its water element at `array[3]`, which
  `DayCycle.ToWLOSD` (117-137) writes without a name and so leaves the frame's
  `Water` key out of the record.
- **`storeosd` and `storewl`.** What each input leaves stored, keyed on `input`
  and `cell`, `input` being one of the three setter kinds and the four `assetdoc`
  names above: the cell's `ToOSD` and its `ToWLOSD(nil, region)` after the
  mutation ran. Without them a port that
  parses a body and then stores the *original* cell would pass. Every witness is
  taken off the recorded bytes re-deserialized rather than off the tree the rig
  built, because 581 and 756 deserialize a request; the walk is 581, 582, 584 and
  589 in order for the map form and the shape test 634 and 767 make for the array
  form, and each mutation runs on a cell loaded again, which is what 559 and 576
  hand 615 when the region already holds one. `ToWLOSD` alone cannot witness
  `setnov`, 123-129 carrying only the cycle and not the version, which is why
  `storeosd` sits beside it.
- **`cloneosd`.** `Clone()` (542-549), keyed on `cell`. It is `ToOSD` into a
  fresh `ViewerEnvironment` and back through `FromOSD` and not a bitwise copy, so
  the clone's version comes from 352's assignment and its cycle from a second
  `DayCycle.FromOSD`; it is recorded so the port's `clone_via_osd` has a tree to
  compare against.

Two classes of the new records carry a divergence the pin has, recorded as the
pin answers and not as it should. `cloneosd` and the four `storeosd` records for
`setmap` and `setnov` are not the `osd` tree: `SkyData.FromOSD` reads
`absorption_config`'s second element into `abscoefA` again at ViewerSky.cs 335
and never into `abscoefB`, so a sky that has been through one `FromOSD` answers
`absorption_config[0]` with the document's second coefficient and
`absorption_config[1]` with the type's own default. `storewl input=setwl` is not
`setwl` either: a cell whose water track is empty answers `DayCycle.ToWLOSD`
129-136's else branch with an empty map, which `DayCycle.FromWLOSD` 100-109 then
hands to `WaterData.FromWLOSD` (ViewerWater.cs 51-69), and that indexes twelve
absent keys and assigns each the OSD default, `normalMap` among them, in place of
`WaterData`'s own. Whether the port reproduces either is a decision AGENTS.md
section 1 owes its own file under `docs/tranquillity-bugs/`, and this rig takes no
position on it.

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
omission. The two setters are no longer deferred, and `FromAssetOSD` (407-440)
with the day-asset documents the setter fetches for it is recorded above, but
the reply bodies they answer with are not: `EnvironmentModule` builds those with
`LLSDxmlEncode2` at 646-651 and 797-805, and each needs a scene, a presence, a
permission check and a request. Four paths of the two have no record either.
The `day_name` arm at 602-604, which names the frame from the request instead of
taking the null path. `m_DefaultEnv.Clone()` at 587, reached only when neither
the region nor the parcel holds a cell. The two 404s at 596 and 610, which the
null-asset arm answers and 608's catch answers for a body that will not parse,
a fetch that throws, or the daycycle read throwing out of 426. And the refusal
767 makes of a body that is not an LLSD array, the rig recording only the array
form 767 accepts.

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

`dotnet build` and `dotnet run` write `bin/` and `obj/` into every project they
build, and this one project-references `OpenSim.Framework.csproj`, so the
read-only reference checkout takes them too; Q569f found that once. `cargo xtask`
writes nothing there, and the build disk takes every Rust target.
