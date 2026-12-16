# `iar.link-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.link-bytes` | 64 MiB | `crates/ferroan-scene/src/iar/load.rs` | hard | no | The deferred-link buffer one IAR load retains. `LoadItem` (473–479) pushes every `AssetType.Link` item onto `m_invLinks` with its name, description, creator id and creator-data strings, and `LoadInventoryLinks` (642–665) drains the buffer only after the last member: the pin caps the retention nowhere, and a small gzip archive of repetitive link text could hold `iar.members` times the member cap before the first `AddItem` cap was reached. Ferroan charges each pushed link's own four strings, after the OSPA rewrite, and refuses the load past 64 MiB retained: above 65,536 links — `iar.load-items`'s own ceiling — of 1 KiB each, and every fixture link is a few hundred bytes. |
