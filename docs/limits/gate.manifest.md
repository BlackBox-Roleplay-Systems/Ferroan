# `gate.manifest`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `gate.manifest` | 64 entries, 256 bytes per field, and 32 KiB of text | `xtask/src/gate.rs` | hard | no | No C# counterpart. The Phase 2 gate manifest is a harness file. A text past 32 KiB, an entry past 64, or a field past 256 bytes is refused and the command fails. The readout's configured value is the threshold that failed. The observed value is the text length, the entry count, or the field length. |
