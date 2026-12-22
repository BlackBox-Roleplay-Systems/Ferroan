# `oar.landdata-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.landdata-bytes` | 32 MiB | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | A kept member whose relative path starts with `landdata/`. Checked after `oar.member-bytes`, and only when the caller keeps the body. Pin8 has no such cap. |
