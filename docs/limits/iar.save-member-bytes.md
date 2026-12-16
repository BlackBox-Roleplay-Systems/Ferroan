# `iar.save-member-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `iar.save-member-bytes` | 1,610,612,736 bytes (1536 MiB) | `crates/ferroan-scene/src/iar/save.rs` | hard | no | One IAR save member body. `TarArchiveWriter` declares a size as an `int`, so a body over 2 GiB wraps into the negative octal size field and the archive it writes is unreadable; the save layer refuses that body first. The same value and the same reason as `oar.save-member-bytes` and `iar.member-bytes`. A pin item XML is a few hundred bytes and a folder member is empty, so the ceiling loses no real archive. **It cannot fire either**: every body `save.rs` writes is charged against `iar.save-control-bytes` (8 MiB) before `write_member` sees it, and a directory member is empty, so no member body reaches 1536 MiB. The figure stays at the family's because `TarArchiveWriter`'s `int` size field is the reason the row exists. |
