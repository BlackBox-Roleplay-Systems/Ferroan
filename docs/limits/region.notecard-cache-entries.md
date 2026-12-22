# `region.notecard-cache-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.notecard-cache-entries` | 64 cards | `crates/ferroan-scene/src/notecard.rs` | soft | no | The pin's `PhloxNotecardCache` (Q375's source) holds every parsed notecard of the region's engine with no bound (`PhloxNotecardCache.cs` at Pin10), sweeping only the entries not read for 60 s. Ferroan bounds the per-region cache at 64 cards; a card past the bound is answered from its fetch and not cached, reported here, and the region's next reads of it fetch again. |
