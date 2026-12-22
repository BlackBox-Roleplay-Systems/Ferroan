# `event.bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `event.bytes` | 256 KiB | `crates/ferroan-client/src/event_queue.rs` | hard | no | One event has no matching cap. A default whole-region ParcelProperties element is 46,750 bytes at 2048 m, 71,326 bytes at 2560 m and 177,823 bytes at 4096 m. 256 KiB is the next power of two above the 4096 m element, so that element fits with room for parcel text. |
