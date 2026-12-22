# `region.name-circuit-lookups`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.name-circuit-lookups` | 512 waiting lookups per circuit | `crates/ferroan-client/src/names.rs` | hard | no | C# does not bound one client's share of the job queue. A `UUIDNameRequest` carries at most 255 ids, because the template's block count is one byte, and C# looks up every one. Ferroan refuses a lookup for a circuit that already has 512 waiting, so one viewer cannot fill `region.name-lookups`. A refused id gets no reply. Cached ids are answered without a lookup and do not count. |
