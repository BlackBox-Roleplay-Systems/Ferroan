# `parcel.text`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `parcel.text` | empty element for the region plus 8192 bytes | `crates/ferroan-scene/src/parcels/properties.rs` | hard | no | Pin8 does not bound one event (D127). Arrival, a walk and a request all refuse an element longer than the empty element for the region plus 8192 bytes. The empty element already holds the region's bitmap and the fixed fields. `event.bytes` remains the queue's 256 KiB cap. |
