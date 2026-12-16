# `region.parcel-access`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.parcel-access` | 65,536 access entries per region | `crates/ferroan-scene/src/parcels.rs` | hard | no | Pin8 attaches entries by parcel UUID. Ferroan counts matching stored rows before deduplication. Identical rows load once in first-occurrence order. |
