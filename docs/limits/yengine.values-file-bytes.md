# `yengine.values-file-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `yengine.values-file-bytes` | 64 MiB per file, 64 cases per manifest | `tools/yengine-values-oracle/Program.cs`, `xtask/src/yengine_values.rs` | hard | no | No C# counterpart: the values tool reads the files its own tooling wrote, and the review found the receive path unbounded. The oracle reads the manifest from one open stream and stops at the 64 MiB cap, so a file that grows while it is read cannot push the bytes past the bound; its parse stops at the 65th row, so a row past the 64-case cap is never allocated; and a case whose hex is past twice the 8 MiB snapshot cap (`yengine.migrate-bytes`) is refused before the blob is allocated. The xtask comparison refuses a fixture or received file past 64 MiB before it parses it. |
