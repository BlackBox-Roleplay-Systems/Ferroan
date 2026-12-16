# `config.include-files`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.include-files` | 10,000 | `crates/ferroan-config/src/load.rs` | hard | no | `ConfigurationLoader.LoadConfigSettings` and `GridServerConfigSource` follow every `Include-*` and every `*.ini` in the ini directory with no count cap. `push_unique` already refused the 10,001st distinct file; Q587 gave that refusal a readout. The bound is on distinct paths, so a repeated include is not counted twice. |
