# `yengine.migrate-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.migrate-bytes` | 8 MiB | `crates/ferroan-scripting/src/codec.rs`, `crates/ferroan-scripting/src/write.rs`, `tools/yengine-values-oracle/Program.cs` | hard | no | `SendArrays` has no cap on the blob. Ferroan refuses a larger buffer before it reads a tag. A blob of 8 MiB still reads. The writer refuses a write that would carry the blob past the cap before it writes the bytes, so a blob the writer produces is one the reader accepts. The values oracle's `--receive` mode refuses a case whose decoded blob is past this cap before it allocates it. |
