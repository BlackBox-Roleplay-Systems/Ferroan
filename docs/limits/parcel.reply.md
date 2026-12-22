# `parcel.reply`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `parcel.reply` | `(metres_x/64)*(metres_y/64)`, at most 256 elements | `crates/ferroan-scene/src/parcels/properties.rs` | hard | no | Pin8 sends one element per selected parcel with no cap (D127). A 256 m region allows 16. A 4096 m region allows 256. An edge under 64 allows none of a multi-parcel reply. The single-cell request is not this cap. The drop sends the prefix in scan order. |
