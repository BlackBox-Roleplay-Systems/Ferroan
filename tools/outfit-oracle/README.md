# Outfit oracle

A `cargo`-free companion to Q899 (P5.47c1) that records the pin's wide copy of
an `AvatarAppearance` and the `appearance_data` row it writes, so
`crate::outfit` and `crate::appearance_data` have a consumer checked against
figures the port never computed.

Both halves are transcriptions on the Ferroan side. `AvatarLook.outfit` is a copy
of `m_wearables` and `m_attachments` (`AvatarAppearance.cs` 256-294 at Pin10
`7dbaf74dd6`), and `crate::appearance_data::pack`/`unpack` are a Rust pair
mirroring `Pack` (781-869) and `Unpack` (939-1068) over the same LLSD map. A
misread of either passes every Rust test written from the same reading, and the
three existing oracles cannot catch it: `npc-oracle` and `bot-persistence-oracle`
each stub `AvatarAppearance`, and `appearance-oracle` captures the texture HTTP
route rather than the copy. This probe compiles the pin's own
`AvatarAppearance` and runs it.

What it records, and where each piece comes from:

- **Two outfits that differ in one wearable and one attachment.** Outfit A and
  outfit B wear the same BODY layer and differ in the SHIRT layer and at attach
  point 4; point 6 carries the same record in both, with its item and asset in
  the other order, so a pack or a read that swapped the two columns reddens where
  a pair of correctly ordered records would not. Every id is drawn, so the
  fixture carries no account's.
- **A third that reaches its points out of order.** Outfit C wears attach points
  6, 4 and 8 in that order, lifts 6 and 8 and wears them again, so the sequence
  `GetAttachments` (568-580) answers, `Pack` writes (863) and `Unpack` reads back
  (1049-1062) is 8, 4, 6. The pin's `m_attachments` is a
  `Dictionary<int, List<AvatarAttachment>>` (566) and its enumerator answers the
  keys in the order of the dictionary's own entry array, which is neither bucket
  order nor numeric order, so a `BTreeMap`'s key order answers 4, 6, 8 on the same
  document. A `Remove` (645-646) hands the freed slot back on a free list the next
  key the dictionary creates takes from the head, most recently freed first, and
  two lifts before either wear comes back is what the rule needs: with one slot
  free a re-added key returns to its own slot under every candidate rule. The
  list and its counter are both private, so the rule is measured on .NET 10.0.15
  and recorded in [docs/found/Q899.md](../../docs/found/Q899.md) rather than
  reasoned from the source.
- **A fourth that wears past `MAXWEARABLE_PV7`.** Outfit D is outfit A plus one
  wear at `AvatarWearable.UNIVERSAL` (16), so `SetWearable` (516-531) resizes
  `m_wearables` to seventeen and the copy is the first length here past
  `MAXWEARABLE_PV7` (60) — which is what `Pack` branches on (804, 811-819) and
  what makes `universal` the one case whose document carries `wrbls8`. Layer 15
  (PHYSICS) is left empty by the resize and layer 16 carries the drawn pair, so
  the case and `save` differ in exactly one layer and in nothing else. It is
  recorded last of the five, so the four above it keep the indices the consuming
  test's vacuity guard names them by.
- **Save, change, change back.** Each case is the pin's own wide copy —
  `new AvatarAppearance(source)`, the constructor at 229 that passes
  `copyWearables: true, copyBaked: true` — and the change-back case is compared
  against the save case by the program itself, which throws rather than recording
  a copy that lost an id, and again by the consuming test.
- **The row.** `Pack(new EntityTransferContext())` and
  `OSDParser.SerializeLLSDXmlString`, the pair `BotPersistenceManager.cs`
  294-310 writes into the column and 710-731 writes on the dirty row's UPDATE.
  The default context takes `OutboundVersion = 0.8` (`EntityTransferContext.cs`
  34-40, `VersionInfo.cs` 79), so `Pack` takes its `sendPV8` branch: `te8` rather
  than the `textures` face list, and `wrbls8` past `MAXWEARABLE_PV7`. The
  serialized XML is recorded for **every** case, so the Rust side can parse the
  pin's own document and compare its key order and its ids against the document
  `pack` produces; `OSDMap` carries no key enumerator this program can reach, so
  the order is read out of the document and not enumerated as a line.
- **The read back.** `OSDParser.DeserializeLLSDXml` into a fresh
  `AvatarAppearance` whose `Unpack` fills it, the way `SpawnBot` reads the column
  (1074-1091), with the ids it answers recorded beside the ids that went in.
  `Unpack` concatenates `wrbls8` after `wearables` rather than placing it at
  index 16 (983-990), which is the order the pin's own `Pack` wrote them out. The
  `universal` case is the oracle's half of that: its document carries `wrbls8`
  ahead of `wearables`, its `unpack_layers` is 17 and not the constructor's
  fifteen, and layer 16 comes back filled, so a read that took only `wearables`
  answers sixteen here and reddens. What one entry does not witness is the tail's
  own order — a concatenation and a placement at 16 answer the same list — and two
  entries would take eighteen layers, past the pin's `MAX_WEARABLES` 17
  (`AvatarWearable.cs` 75). The split is also witnessed by
  `a_packed_look_splits_the_layers_the_way_the_pins_pv8_branch_does`
  in `crates/ferroan-scene/src/appearance_data.rs`, which is a Rust round trip and
  not a compare against the pin.

`default_bakes` records what the default constructor's texture bakes to, which
decides whether `Pack` takes its early return at 788-789 and writes no
`wearables` at all — the branch `crate::appearance_data::pack` stands in for with
an empty `AvatarLook::texture`.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

## Running

```
cargo xtask outfit generate   # records fixtures/outfit/outfits.txt
cargo xtask outfit verify     # the CI oracle gate; re-derives and compares
```

The gate resolves the pin checkout, builds the pin's `OpenSim.Framework` from the
task-owned scratch clone — no file is copied into this repository, `Program.cs`
is new Ferroan code — and compares the recorded text with a fresh run, ordinal
string for string. A pin move fails `verify` until someone re-runs `generate` and
confirms the copy still carries both halves; the fixture header names the
revision the figures ran at.

One environment note, and it is the one `tools/sit-height-oracle/README.md`
records: the pin's projects carry Nerdbank.GitVersioning, which computes the
version height from the clone's commit history and refuses shallow clones. A
REFERENCES.md reference checkout may be clean and still depth-1, and the
mechanism's scratch clone inherits that shallowness — the build then fails with
"Shallow clone lacks the objects required to calculate version height". The
remedy is CI's own (`live-setup`'s `clone_at`): replace
`.scratch/oracle-sources/OpenSim-Tranquillity` with a blobless clone of the pin's
GitHub repository (`git clone --filter=blob:none`), detach at the revision, and
fetch the history's `version.json` blobs.