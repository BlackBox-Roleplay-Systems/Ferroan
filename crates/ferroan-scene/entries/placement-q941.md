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
| `BulkFullMask` | `0x07ffffff` | the give's rows, recomputed by `ObserveElementCrc` (`tools/give-oracle/Program.cs` 3471) |

The give's last is the one that matters: a placement element pushed through the
oracle's CRC block would land in `crc.mismatched` and stale what that block
witnesses, so the rig does not run one through it. Since Q941's FIX 4 and FIX 6 it
records the placement bytes a different way — the `WriterHarness` drives a real
`LLClientView` over the scene's own event queue for the three fallback cases, and
the recording tokenises the CRC among the four varying fields — and
`ferroan-region`'s replay recomputes it through `inventory_crc` over
`PLACEMENT_CRC_MASK`, the mask this table's first row names. The give's
`BulkFullMask` block is left untouched and the placement mask is witnessed on both
sides: the element the replay compares is built off the same notice the pin's writer
enqueued.

The alert's leading slash is not here. `SendAgentAlertMessage` prepends it at
3236-3237 before `Util.StringToBytes256` cuts the field at 3241, and Ferroan's
alert encoder does the same, so the text this module builds carries no slash and
the packet carries one. No new bound comes with the module: both folder names are
already bounded by
[`inventory.row-bytes`](../../../docs/limits/inventory.row-bytes.md) and
[`inventory.fields`](../../../docs/limits/inventory.fields.md), and the cut is the
client stack's.