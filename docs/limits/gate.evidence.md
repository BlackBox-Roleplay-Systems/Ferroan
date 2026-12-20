# `gate.evidence`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `gate.evidence` | 64 records and 16 KiB of text | `xtask/src/gate.rs` | hard | no | No C# counterpart. A gate citation or a recorded C# or Ferroan result is a harness file. A file past 16 KiB, or a citation or result past 64 records, is refused and the command fails. The readout's configured value is the threshold that failed. The observed value is the file length or the record count. |
