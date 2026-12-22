# `region.give-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.give-items` | 65,536 items | `crates/ferroan-region/src/give_drive.rs` | hard | no | The pin passes every item under the given folder through `GiveInventoryItem` without a count bound — the top's filtered by the bucket's id set (1567–1580), the recursion's given whole (1508–1514) — and the item set is derived: the bucket names it, and the protocol's 256 KiB decoded-packet ceiling holds a folder bucket to `(262144 - 17) / 17` = 15,419 extra chunks — 15,420 ids in the set with the folder itself — far under this cap. Ferroan charges every item the job hands to the item give — the same value as `iar.load-items`, the most items one IAR load can place — and past it stops the job the way the pin's throw stops it, the copies stored before the stop staying with the recipient, with `region.give-items` reported once. |
