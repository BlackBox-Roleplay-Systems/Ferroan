# Outfit fixture

The wide copy and the stored appearance row, at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`: what the pin's `AvatarAppearance`
carries beside a viewer packet's four fields (`AvatarAppearance.cs` 256-294 —
`m_wearables` under `copyWearables` at 259-275, `m_attachments` unconditionally
at 291-294), and the LLSD `Pack` turns it into under the default
`EntityTransferContext`, which is the document `BotPersistenceManager.cs`
294-310 writes into `persistent_bots.appearance_data` and 1074-1091 reads back
through `Unpack` (939-1068).
[tools/outfit-oracle](../../tools/outfit-oracle/README.md) records it and
`cargo xtask outfit verify` holds it against the pin, so a pin move fails until
someone re-runs `generate` and confirms the copy still carries both halves.

`outfits.txt` is five `case` blocks over four outfits. Two of them differ in
exactly one wearable layer and exactly one attachment record and run through
save, change and change back; the third reaches its points out of ascending
order and lifts two of them, and its case is the one that carries a sequence a
sorted walk cannot answer; the fourth wears `UNIVERSAL`, layer 16, the one slot
past `MAXWEARABLE_PV7`, and its case is the only one whose row carries `wrbls8`.
Every id in it is drawn, so the fixture carries no account's.

Three header figures come off the bare constructor and decide whether `Pack`
takes its early return at 789-790:

```
default_layers 15
default_bakes 64
default_serial 0
```

`default_bakes` is `Texture.GetBakesBytes().Length`, and 64 is not zero, so the
pin's usual path writes `wearables` and `te8` and the early return is a branch
this fixture never takes. `crate::appearance_data::pack` stands in for it with an
empty `AvatarLook::texture`, and no row here witnesses that branch.

Then per case:

```
case <name>
serial <int>
height <float>
aphz <float>
visual_params <int>
layers <int>
layer <i> [<item>:<asset> ...]        (one per layer, empty where the layer is empty)
attach <int>
attachpoint <point> <item>:<asset>
xml <llsd>...</llsd>                  (one line, the serialized row)
unpack_layers <int>
unpack_layer <i> [<item>:<asset> ...]
unpack_attach <int>
unpack_attachpoint <point> <item>:<asset>
unpack_height <float>
```

and one trailing flag:

```
change_back_matches_save true
```

- **`case` names the copy.** Each is `new AvatarAppearance(source)` — the
  constructor at 229 that passes `copyWearables: true, copyBaked: true` — over
  outfit A (`save`, `change-back`), outfit B (`change`), outfit C (`order`) or
  outfit D (`universal`). `change-back` exists to be compared with `save`: the
  program compares the two serialized rows itself and throws rather than
  recording a copy that lost an id, so the trailing flag is the C# run's verdict
  and not a figure the reader computes. `order` is recorded ahead of `universal`
  and the two are the last of the five, so the three cases above them keep the
  indices the consuming test's vacuity guard names them by. Outfit D is outfit A
  plus one wear, so `universal` and `save` differ in the two layers the resize
  adds and in nothing else.
- **`serial`, `height`, `aphz`, `visual_params`** are the four fields a viewer
  packet reads and the wide copy carries beside them. `height` is the `R` format
  of an `f32`, so it reads `1.9` where the row's own `<real>` reads
  `1.899999976158142`; the two are the same value at two precisions and the
  consuming test compares at `f32`. `visual_params` is a byte count, not the
  bytes.
- **`layer <i> ...`** is `Wearables[i]` in `AvatarWearable`'s own slot order:
  BODY 0, SKIN 1, HAIR 2, EYES 3, SHIRT 4, PANTS 5, PHYSICS 15 and UNIVERSAL 16.
  Layers 0-5 are filled in the four cases that carry fifteen layers and 6-14 are
  empty. Layer 0 is the BODY the two outfits wear identically, so SHIRT at index
  4 is the only layer that differs; layers 1, 2, 3 and 5 are the pin's
  `SetDefaultWearables` (327-330) defaults, which is why they carry ids this
  repository never wrote. The `universal` case carries seventeen: `SetWearable`
  (516-531) resizes to `wearableId + 1` and fills the slot it added, so layer 15
  is empty and layer 16 — UNIVERSAL, `AvatarWearable.cs` 74, the one slot past
  `MAXWEARABLE_PV7` 16 (`AvatarAppearance.cs` 60) and the last of the pin's
  `MAX_WEARABLES` 17 (`AvatarWearable.cs` 75) — carries the drawn pair. An empty
  layer is written as `layer <i>` with nothing after the index, so a case's
  `layers` count and the `layer` lines beneath it always agree
  and the consuming test's count assertion is not vacuous.
- **`attachpoint <point> ...`** is `GetAttachments()` (568-580) read point by
  point. Four of the five cases carry two records: point 4, which the two outfits
  differ in, and point 6, which all of them carry identically **with its item and
  asset in the other order** — `cccc…:bbbb…` is the asset first. That inversion
  is deliberate and is the fixture's guard against a pack or a read that swaps
  the two columns, which a pair of correctly ordered records would not notice.
  The `order` case carries three and they answer **8, 4, 6**, which is the figure
  the whole recording turns on: outfit C wears points 6, 4 and 8 in that order,
  lifts 6 and 8 and wears them again, and the pin's
  `Dictionary<int, List<AvatarAttachment>>` enumerates by its own entry array and
  not by its buckets. A `Remove` (645-646) hands the freed slot back on a free
  list the next key the dictionary creates takes from the head, most recently
  freed first, so 8 takes the slot 6 left and 6 takes the slot 8 left. Two lifts
  before either wear comes back is what the rule needs — with one slot free a
  re-added key returns to its own slot under every candidate rule — and
  [docs/found/Q899.md](../../docs/found/Q899.md) carries the measurement, made on
  .NET 10.0.15. A walk in numeric order answers 4, 6, 8 here, and the other four
  cases carry nothing that tells those two readers apart. The `universal` case
  carries outfit A's two records unchanged, which is what makes it a layer case
  and not a second outfit.
- **`xml`** is `OSDParser.SerializeLLSDXmlString(copy.Pack(new EntityTransferContext()))`,
  one line because a serialized row carries no newline and a fixture line that
  did would not survive the compare. Its key order is the evidence: `serial`,
  `height`, `aphz`, `wearables`, `te8`, `visualparams`, `attachments` in the four
  cases that carry fifteen layers, and the same with `wrbls8` inserted after
  `aphz` in the wide one — the `sendPV8` branch (781-845), which the default
  context takes because `VersionInfo.SimulationServiceVersionSupportedMax` is 0.8
  (`EntityTransferContext.cs` 34-40, `VersionInfo.cs` 79). So `te8` and not the
  PV7 `textures` face list; no `wrbls8` in the four because fifteen layers is not
  past `MAXWEARABLE_PV7`, and one in the wide because seventeen is, 811-819
  writing the tail as sixteen layers under `wearables` — `MAXWEARABLE_PV7` is the
  count 818 sets `count` back to — and the one past it under `wrbls8`; and no
  `bakedcache` or `bc8` because `m_cacheitems` is null (845-853). `OSDMap` carries
  no key enumerator the program can reach, so the order is not listed as a line;
  the consuming test reads it out of the document. The `<binary>` values are
  base64.
- **`unpack_*`** is the row read back the way `SpawnBot` reads it:
  `OSDParser.DeserializeLLSDXml` into a fresh `AvatarAppearance` whose `Unpack`
  fills it, with the ids and the height it answers. Every line here mirrors its
  pre-pack counterpart exactly, which is the fixture's second half — and
  `unpack_layers` is 15 in the four cases and 17 in the wide one, because `Unpack`
  resizes to `wears.Count + wears8Count` (978) and not to the constructor's
  fifteen, and puts the tail at `i + wears.Count` (984-985). That count is where a
  short answer would show, and the wide case is where it shows: a read that took
  only `wearables` answers sixteen. What the one-entry tail does not witness is
  the tail's own order — a concatenation and a placement at 16 answer the same
  list with one entry, and two entries would take eighteen layers, past the pin's
  `MAX_WEARABLES` 17 (`AvatarWearable.cs` 75).

The consuming test is
[outfit_recording.rs](../../crates/ferroan-scene/tests/outfit_recording.rs). Its
first test feeds each `xml` line to `crate::appearance_data::unpack` and holds
the answer against both the `layer` and `attachpoint` lines and the `unpack_*`
lines, so one document is read by two readers and compared three ways. Its
second builds the equivalent `AvatarLook` from the same recorded ids and the
pin's own two binaries, packs it, and holds the key order and the ids against the
pin's document, and its two layer arrays against the pin's one key at a time and
beside their join, so the split's own boundary is compared and not only the list
it answers. The third is the vacuity guard for both: the change differs from
the save in exactly layer 4 and exactly the point-4 record, and not in anything
else. The fourth holds `change-back`'s row byte for byte against `save`'s. The
fifth is the order case: it holds the recorded sequence 8, 4, 6 against both the
row and the pin's own read of that row, and then sorts the same three records to
show that 8, 4, 6 is not what a walk in numeric order answers, which no other
case in the fixture can show. The sixth is the wide case: it holds seventeen
layers on both sides of the row, the sixteen-under-`wearables` and one-under-
`wrbls8` split, `wrbls8`'s place ahead of `wearables`, layer 15 empty and layer 16
filled, and that the case is the save case plus those two layers and nothing else.
The two counts are the pin's own document's, read at the two array lengths the
test holds; the writer's side of the same split is the second test's, one key at a
time.

What no row here witnesses. The two binaries and the layer count are witnessed:
`crate::appearance_data`'s `default_texture` and `default_wearables`, beside
`ferroan_types::DEFAULT_VISUAL_PARAMS`, are compared against `default_bakes`,
`default_layers` and every recorded row's own `te8` and `visualparams` in
`the_defaults_a_short_row_restores_are_the_bytes_the_pin_recorded`, and a row read
without those keys now restores the constructor appearance they name rather than
an empty outfit (Q899 FIX 6). What no row witnesses is the reverse leg. Nothing
here packs a *short* row, so no recorded document shows the pin's own `Unpack`
reading one back and answering the defaults, and `fixtures/avatar/appearance.json`'s
`constructor` read is the avatar service's view of the same appearance and not a
`Unpack` of a column. A short row is owed to `generate` as a sixth case.

No row here witnesses an imported serial or a baked cache either. Every case's
`serial` line is `default_serial`' zero and its document carries neither
`bakedcache` nor `bc8`, because the appearance the oracle packed never set a
serial and its `m_cacheitems` is the null the field declaration leaves (70). So
the consuming test hands `pack` `Imported::default`, and the two fields Q899 FIX 5
put beside the look — `Stored::imported.serial` and
`Stored::imported.baked_cache` — are witnessed only in the module's own tests,
where a row carrying a non-zero serial and both cache arrays is read, saved and
read again. A case that set either is owed to `generate` with the short row.

And nothing in production calls `crate::appearance_data` yet; the module's own doc
says so, and the row this fixture witnesses is the shape the column will hold when
something does.