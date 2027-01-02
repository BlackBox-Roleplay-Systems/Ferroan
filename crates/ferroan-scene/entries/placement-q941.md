## `src/placement.rs` (Q941)

Q941 (P5.120). The two LLSD elements and the one sentence `Scene.ChangePlacement`
(`Scene.Inventory.cs` 674-688) puts in front of a viewer when the shared add's
fallback moved an item into a folder the packet did not name, built once on the
region's worker thread and written by
[`Scene::write_placement`](frame-scene_placement.md) on the frame thread in the
pin's order.

`PlacementNotice` carries the create reply 1777 built, the fallback folder's name
and its parent's, and derives all three messages from that one value:
[`alert`](../src/placement.rs) is 683-685's sentence,
[`remove_element`](../src/placement.rs) is 13561-13586's, and
[`bulk_element`](../src/placement.rs) is 13618-13700's two-array overload — the
`FolderData` empty array at 13637 and the twenty keys at 13662-13693 in their own
order, neither text field cut. The module's tests pin the key order against the pin
and not against this file's reading of it.

Three masks the fixture already carries are **not** the one a placement element
wants, and each is wrong in a way no existing block would report:

| Mask | Value | Where it belongs |
| --- | --- | --- |
| `PLACEMENT_CRC_MASK` | `0x0008_e000` | 13685-13692, `PermissionMask.All` (`Util.cs` 86) |
| `AllAndExport` | `0x0009_e000` | not a placement element |
| the create reply's | `0x7fffffff` | 1777's `UpdateCreateInventoryItem` |
| `BulkFullMask` | `0x07ffffff` | the give's rows, recomputed by `ObserveElementCrc` |

The give's last is the one that matters: a placement element pushed through the
oracle's CRC block would land in `crc.mismatched` and stale what that block
witnesses, so the rig does not run one through it. Since Q941's FIX 4 and FIX 6 it
records the placement bytes a different way — the `WriterHarness` drives a real
`LLClientView` over the scene's own event queue for the two fallback cases, and
the recording tokenises the CRC among the four varying fields. The create's own
refused-first-add case is the third road that reaches 661 and records the same
three call strings through the proxy and no bodies, which
[`refused-add-placement-q941.md`](../../../crates/ferroan-region/entries/refused-add-placement-q941.md)
records with its reason.

That token was the whole of the gap the review round after FIX 6 closed, and the
sentence this entry used to end on — that the mask was "witnessed on both sides" —
was false while it stood. `ferroan-region`'s replay recomputes the field through
`inventory_crc` over `PLACEMENT_CRC_MASK` and only then substitutes the token, so
the comparison was Ferroan's element against Ferroan's arithmetic: `AllAndExport`
or the give's `BulkFullMask` in the constant reddened no test, because both sides
moved together. The fixture now carries the mask twice over, from the pinned
library and not from this module's reading of `Util.cs` 86. `crc.placement` is
`Helpers.InventoryCRC` over the same fixed id set the other two sums use, at
`PermissionMask.All` read off the pin's own enum, so the recorded number is the
compiler's and not a typed literal. `crc.placementElement` is the observation:
`ObservePlacementCrc` in `tools/give-oracle/Program.cs` takes the element the pin's
own writer enqueued for 682, before `Placehold` strips the field, and recomputes it
at that mask over the item's own ids — a twin of `ObserveElementCrc` differing in
the mask alone, which is why the give's block is left untouched.

`the_recorded_placement_crc_pins_the_placement_mask`, in `ferroan-scene`'s
`inventory_transfer` replay beside the two sums it joins, reads both halves, and
each fails on its own wrong implementation: the sum against a wrong constant, the
observation against a wrong reading of 13685-13692's call site. Measured at the pin,
the three sums are 234882773, 771753685 and 237209305 — three mask sets, three
numbers, no two alike — and the observation matched 3 of the 3 elements. Four wrong
constants were tried against it and all four went red.

The alert's leading slash is not here. `SendAgentAlertMessage` prepends it at
3236-3237 before `Util.StringToBytes256` cuts the field at 3241, and Ferroan's
alert encoder does the same, so the text this module builds carries no slash and
the packet carries one. No new bound comes with the module: both folder names are
already bounded by
[`inventory.row-bytes`](../../../docs/limits/inventory.row-bytes.md) and
[`inventory.fields`](../../../docs/limits/inventory.fields.md), and the cut is the
client stack's.