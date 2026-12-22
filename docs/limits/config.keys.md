# `config.keys`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.keys` | 8,192 per section | `crates/ferroan-config/src/parse.rs` | hard | no | Nini keeps every key a section holds, with no cap. The bound was already in `Config::parse`; Q587 gave it a readout and applied it to `Config::merge`. The observed value is the key count the section would have reached. |
