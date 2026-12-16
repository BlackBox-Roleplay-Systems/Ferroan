# `object.coalesced-prims`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.coalesced-prims` | 100,000 prims per coalesced asset | `crates/ferroan-scene/src/coalesced.rs` | hard | no | The pin has no aggregate cap. Reading and writing apply the same prim budget as a full region and refuse the whole asset on overflow. |
