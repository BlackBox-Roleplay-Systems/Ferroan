# `regions.null-regions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regions.null-regions` | 4,096 regions per process | `crates/ferroan-services/src/regions/mod.rs` | hard | no | The Null provider has no cap: its dictionary grows with every region stored. Ferroan refuses a region id that is not already held at capacity. Replacement and removal still work. |
