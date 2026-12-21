# `gate.fixture`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `gate.fixture` | 64 KiB | `xtask/src/gate.rs` | hard | no | No C# counterpart. A capture named by a gate citation is hashed only up to 64 KiB. A larger file is refused and the command fails. The readout's configured value is 64 KiB. The observed value is the byte count read before the refusal. |
