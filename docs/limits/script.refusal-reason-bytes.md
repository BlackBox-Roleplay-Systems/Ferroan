# `script.refusal-reason-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.refusal-reason-bytes` | 512 bytes | `crates/ferroan-scripting/src/routing.rs` | hard | no | No matching cap; the YEngine-only refusal is a Ferroan rule. The reason a refusal carries is the compiler diagnostic the shim wrote into its `err` buffer, and `ERR_BYTES` in `executor.rs` is that buffer; `REFUSAL_REASON_BYTES` ties to it, so the bound and the buffer cannot drift. A reason from a compile refusal is already inside the buffer and is never cut. A caller handing the public refusal a longer reason has it cut at a character boundary, and the readout is a truncate. |
