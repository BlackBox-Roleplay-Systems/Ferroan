# `oar.asset-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.asset-bytes` | 1 GiB per asset | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | Pin9 holds at most 32 asset bodies and stores each one at once. Ferroan refuses one kept `assets/` member whose declared size is over 1 GiB, before that body is read. Other assets are not added together. The member count stays on `oar.members`. A walk error still drops the unfinished batch. |
