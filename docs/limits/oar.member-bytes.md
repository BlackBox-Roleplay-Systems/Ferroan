# `oar.member-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.member-bytes` | 1,610,612,736 bytes (1536 MiB) | `crates/ferroan-scene/src/oar/tar.rs` | hard | no | Pin8 allocates the declared size. Ferroan refuses a larger declaration before the body is read, whether the member is kept or skipped. This is the cap for `assets/`, `inventory/`, `userprofiles/` and any other path with no class row. 1536 MiB is above the 1,227,133,512 bytes a 200-byte header's octal field wraps to, so that short header still reports Pin8's short read. A kept `assets/` member is also checked against `oar.asset-bytes` on its own. A kept member under this cap can still hit its path-class row. |
