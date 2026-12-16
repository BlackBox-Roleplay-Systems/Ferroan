# `bakes.bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bakes.bytes` | 78,905,344 bytes | `crates/ferroan-services/src/bakes.rs` | hard | no | Pin8's HTTP request parser checks `64 * 1024 * 1204` before dispatch and returns 400 for a larger declared body. Ferroan also bounds streamed uploads and disk reads. A refused upload leaves the previous file intact. An oversized file on disk gives 500. Replacements are published by rename (D98). |
