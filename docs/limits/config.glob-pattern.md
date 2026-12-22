# `config.glob-pattern`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.glob-pattern` | 4,096 bytes | `crates/ferroan-config/src/glob.rs` | hard | no | `Util.Glob` passes the include pattern to `Directory.GetFiles` and `GetDirectories` with no length cap. Ferroan refuses a longer pattern before it reads a directory. Matching inside the cap follows those .NET methods, and a real include pattern keeps the same matches. |
