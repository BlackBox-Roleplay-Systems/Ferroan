# `bakes.local-assets`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bakes.local-assets` | 64 temporary local bakes | `crates/ferroan-region/src/viewer_bakes.rs` | hard | no | Ferroan bound. The oldest local bake is dropped when another would pass 64. C# does not cap this cache. The id is not stored in the asset service. |
