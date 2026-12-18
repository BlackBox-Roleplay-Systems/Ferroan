# `sculpt-j2k.codestream-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `sculpt-j2k.codestream-bytes` | 64 MiB | `xtask/src/sculpt_j2k.rs` | hard | no | No C# counterpart: the pin's `Meshmerizer` hands a sculpt codestream's bytes to CoreJ2K with no length bound of its own. `cargo xtask sculpt-j2k` checks a file's size against this ceiling before it reads a byte, so a codestream that grew fails the run instead of being decoded. The pin's largest stock texture is 45,583 bytes and the three preset codestreams run to 4,117, so the ceiling sits far above anything the command measures. The oracle project the command runs carries the same 64 MiB figure for its own input. |