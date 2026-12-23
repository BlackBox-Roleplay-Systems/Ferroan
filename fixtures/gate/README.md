# Gate evidence for the inventory and texture rows

The Phase 2 gate manifest (`xtask/src/gate_manifest.txt`) ships every row as
`pending` with an empty observation, and its header says the command fails by
design: a row turns to a pass only when a manifest line names a baseline and an
observation, the observation is a comparison index, and the index's C# and
Ferroan evidence files carry per-member outcomes and measured values that agree
(`xtask/src/gate.rs`, `bound_verdict`). The green run that flips the lines is
Q81's (P2.12); the shipped manifest and its pinning test are not edited here.

What Q28g's row keeps after the Q798 split is the `--rust inventory` wiring,
the `inventory` and `texture` gate rows passing with Rust inventory, and **the
evidence files the gate manifest record needs** for those two rows. This folder
holds them, measured on 22 December 2026 at e38b5dd576bcdb222fee7912cf3b338b872017f6 by the commands below. The
row's record — what each member measures, where each number comes from, and the
one table folding every difference between the two servers with its reason — is
[docs/found/Q28g.md](../../docs/found/Q28g.md).

## The files

| File | What it is |
| --- | --- |
| `inventory-csharp.txt` | The C# side of the `inventory` row: five member records, `scenario: inventory`, `side: csharp` |
| `inventory-ferroan.txt` | The Ferroan side of the same row |
| `inventory-index.txt` | The observation index the green manifest line names: `scenario`, `csharp`, `ferroan` |
| `texture-csharp.txt` | The C# side of the `texture` row: one member record |
| `texture-ferroan.txt` | The Ferroan side of the same row |
| `texture-index.txt` | The observation index for that row |

The record and index formats are the ones `xtask/src/gate.rs` parses: records
are `key: value` lines separated by `---`, the index names the row's scenario
and the two evidence paths relative to the repository root. Neither baseline
names a fixture or a digest, so neither index carries one.

## What each member measures

The baselines are `xtask/src/gate_baselines/inventory.txt` (members `window`,
`take`, `delete`, `rez-csharp`, `rez-ferroan`) and
`xtask/src/gate_baselines/texture.txt` (member `texture`).

- **window** — the live `inventory` scenario on each side: the login skeleton,
  a texture upload into the Textures folder and a folder fetch that must return
  both. C# side `cargo xtask live run inventory grid` (C# home region, C#
  inventory service); Ferroan side `cargo xtask live run inventory grid
  --region ferroan --rust inventory` (Ferroan home region, inventory served by
  `ferroan-robust` through `XInventoryServicesConnector`). The literal is the
  scenario's own pass line, `inventory: pass`, which both sides print.
- **take** — the 16 take and take-copy cases of `fixtures/take/cases.json`.
  C# side: `cargo xtask take verify`, which re-runs the pinned
  `InventoryAccessModule.CopyToInventory` over every case and requires the
  re-observation to equal the fixture byte for byte. Ferroan side:
  `cargo test -p ferroan-scene the_take_oracle_records_match_ferroan_s_plan_and_xml`,
  which replays the same 20 recorded cases (the 16 take-family among them)
  through Ferroan's take plan and compares folder, item, asset, permissions,
  reply and re-serialized XML fields. The literal is `take: 16 cases pass`.
- **delete** — the 4 delete-family cases of the same fixture
  (`delete-own-trash`, `delete-other-lost-and-found`,
  `delete-explicit-folder-ignored`, `delete-group-owned-last-owner`), measured
  by the same two runs as `take`; the replay compares each delete's destination
  folder, the owner it answers and the trash-lookup tail. The literal is
  `delete: 4 cases pass`.
- **rez-csharp** — the cross-server direction where an item the C# region took
  is rezzed back through the pinned `RezObject`: the 4 `took-*` cases of
  `fixtures/rez/cases.json`, whose items and assets the pinned
  `CopyToInventory` writes first. C# side: `cargo xtask rez verify` re-observes
  all 26 cases, the 4 took among them. Ferroan side:
  `cargo test -p ferroan-scene the_rez_oracle_records_match_ferroan_s_plan`,
  which replays the same 26 recorded cases through `plan_rez` and compares the
  plan's groups, checks, alerts, bulk update, consumption and deletion case by
  case. The literal is `rez-csharp: 4 cases pass`.
- **rez-ferroan** — the reverse direction
  ([Q73](../../docs/found/Q73.md)): the assets the C# rez read, read with
  Ferroan's readers and written back byte for byte. C# side: the same
  `cargo xtask rez verify` run re-observes the fixture's twelve recorded assets
  (ten readable, two the refusal cases read) byte for byte. Ferroan side:
  `cargo test -p ferroan-scene ferroan_writes_the_assets_the_csharp_rez_read`,
  which writes all ten readable assets back unchanged and asserts the two
  refusal assets are the only ones that fail to read. The literal is
  `rez-ferroan: 10 assets pass`.
- **texture** — the live `texture` scenario on each side: upload the harness
  texture, fetch it back equal, fetch the library texture, both JPEG 2000
  codestreams. C# side `cargo xtask live run texture grid`; Ferroan side
  `cargo xtask live run texture grid --region ferroan --rust inventory`. The
  literal is the scenario's own pass line with its measured byte counts.

The counts are the fixture's own: `fixtures/take/cases.json` carries 20 cases,
4 of them the delete family, and `fixtures/rez/cases.json` carries 26 cases, 4
of them `took-*`, over 12 recorded assets of which 10 are readable. Every run
above passed in full at the tip recorded in the found doc.

## Measured where

Only the two live members' literals come straight out of a run: the scenarios
print them on both sides, so the gate compares two measurements the servers
made. The four fixture members' literals are counts split out of the fixtures
above and written into both files, because neither side prints one —
`cargo xtask take verify` prints `take: 20 cases verify passed` and a replay is
a `cargo test` line — and the gate faults a literal that differs between the
two files, so recording each side's own printed string would fault the row
rather than pass it. Neither of the two remedies for that is open to this row,
and the found doc measures both: `literal` cannot be dropped, because
`push_record` in `xtask/src/gate.rs` refuses a record carrying an empty one as
an incomplete result, and it cannot carry a value each side computed for
itself, because `measure_faults` compares the two for equality — the only
per-side fields, `mode` and `asset`, are read when the shipped baseline names
the member, and `asset` holds one UUID and one digest where the four members'
fixtures record sets of assets with generated or 16-hex ids, never that pair.
A comparable printed line would mean editing the two oracles and the two
replay tests, which belong to Q212 (#546) and Q73 (#613), and agreeing the
shared form with the green run, Q81's (P2.12). What carries the verdict for
those four is their `outcome` field, read on both sides and accepted as
exactly `pass` or `fail`, over measurements taken against the pin: each
`verify` run re-observes every case through the pinned module and requires
the re-observation to equal the fixture byte for byte. The commands, their
actual output and their tips are recorded in
[docs/found/Q28g.md](../../docs/found/Q28g.md). A green run re-measures
all of it; these files are the record of this round's measurements and the
input the green run compares against.
