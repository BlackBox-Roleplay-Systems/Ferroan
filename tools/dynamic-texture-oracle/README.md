# dynamic-texture-oracle

Records what the pinned `DynamicTextureModule` answers a dynamic-texture request with, and the improved-terse wire block the answer leaves behind, for `crates/ferroan-scene` and `crates/ferroan-region` (Q604, P5.60). It does not start a client stack, an HTTP server or the live harness. **It is not part of `cargo xtask check`; the Linux live workflow runs `verify` in the `scenarios_region` job's "Verify the region, land and physics oracles" step**, so the recording's binding to the pin is checked without a manual step.

## What it runs

`Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs` at the pin `docs/REFERENCES.md` names for `OpenSim-Tranquillity` (Pin10, `7dbaf74dd6`), compiled against `OpenSim.Region.CoreModules`, which brings the pinned `VectorRenderModule` with it as the one render plugin, over a `SceneHelpers.SetupScene` test scene — the scene form the pin's own tests build — with `OpenSim.Region.ClientStack.LindenUDP` linked for the wire block and `OpenSim.Tests.Common` for the scene. The manager's configuration names `[Textures] ReuseDynamicTextures=false` (the shipped region's defaults) and `[VectorRender] font_name` the way the vector-render oracle sets it; the recording carries the family the module holds after `Initialise`, so a module that never read the config fails `verify` rather than recording a default.

Five things come from the pin's own code and nothing is reproduced for them:

- the ten request cases' answers, through the module's public `AddDynamicTextureData` (224–307), `AddDynamicTextureURL` (178–208) and `ReturnData` (106–142) — `AsyncConvertData` (`VectorRenderModule.cs` 145–156) runs `ReturnData` inline, so a case's answer is the whole request;
- the empty-data arm's chat, through the module's public `DataReceived` (468–549) over a hand-built updater — the vector render always produces codestream bytes, and `ReturnData` is the arm's only caller (123), so the call the recording makes is the one the pin makes;
- the cached asset's fields, from the recording `IAssetCache` the oracle registers — the module only ever asks the cache the scene hands it (`iac.Cache`, 534), and the pin's `FlotsamAssetCache` would write files;
- the stored entry, the face list, the `PseudoCRC` delta, the group-changed flag and the update flag after each case, read off the part the module wrote (`SceneObjectPart.UpdateTextureEntry`, 5390–5413);
- the improved-terse wire block and texture section of the all-sides case, from the private static `CreatePartImprovedTerseBlock` (`LLClientView.cs` 7169–7226) by reflection — the byte-identical twin of the writer `SendEntityUpdate` calls (5635) — with a guard on the block's total length (51 + the entry length, the writer's own comment) so a pin that moved the writer fails the recording instead of writing a block the port cannot reproduce.

## What is masked, and why

Two facts in a recording are per-run, not per-pin:

- the asset id — `UUID.Random()` at 525 — becomes the token UUID `00000000-0000-4000-8000-000000000001` everywhere it appears, in the entry hex, the face ids and the texture section; the name's random suffix (525, `Next(1, 10000)`) becomes the constant `DynamicImage{SUFFIX}`, the C# asserting the observed suffix is inside the pin's range;
- the part's local id, which the pin assigns afresh on every run (two runs of this oracle measured two different ids), becomes the number 1 in `scene.part_local_id`, `wire.local_id` and the wire block's first four bytes; the guard at record time reads those four bytes little-endian and throws unless they equal the part's local id, so the offset the port reproduces stays pinned even though the value cannot.

Everything else is recorded as the pin answered it, including each codestream's byte count and SHA-256 — facts about the pin's CoreJ2K encoder, not compared against Ferroan's `pnj2k` output: section 5 item 1 of the phase 5 plan compares the two decoded at a 3-per-channel mean absolute error, and `the_pin_and_ferroan_codestreams_decode_within_the_metric` in `ferroan-modules` gates that (Q603). Every data case carries an empty draw list, so the recorded codestream is the cleared bitmap's and no font resolution enters it. The recording carries the part's `PseudoCRC` **delta** per case: the pin seeds `PseudoCRC` from `DateTime` ticks (`SceneObjectPart.cs` 463), so the value is host-local and the delta — one `ScheduleUpdate` per written entry — is not.

The culture is forced to the invariant one at the top of `Main`, for the reason the vector-render oracle names: the description format and the name are ASCII, and the forcing keeps a host locale out of the fixture.

## Regenerate

```sh
cargo xtask dynamic-texture generate
cargo xtask dynamic-texture verify
```

`cargo xtask dynamic-texture verify` rebuilds the oracle and requires the same bytes in `fixtures/dynamic-texture/record.json`.

The build uses `.scratch/oracle-sources` and `.scratch/dynamic-texture-oracle/artifacts`; the reference checkout is not modified. `FerroanRef` has to name a checkout whose history Nerdbank.GitVersioning can walk for the version height: the shared `~/Git/reference` is depth-1, so a task clone made from it fails the `OpenSim.Framework` build with "Shallow clone lacks the objects required to calculate version height". [The inventory oracle's README](../inventory-oracle/README.md) names the two steps that fix it, and this tool needed the same two.

The revision is bound to the sources rather than passed through: `Program.cs`'s `ReferenceMismatch` requires the `--revision` argument, the pin `docs/REFERENCES.md` records and the `HEAD` of the checkout the assembly was compiled against to be one and the same revision.