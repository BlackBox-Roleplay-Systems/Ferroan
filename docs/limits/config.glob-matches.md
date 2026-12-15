# `config.glob-matches`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `config.glob-matches` | 10,000 paths | `crates/ferroan-config/src/glob.rs` | hard | no | `Util.Glob` keeps every match and has no count cap. Ferroan checks the remaining room before it stores a path. The 10,001st matching file is refused, and so is the 10,001st matching directory at one level. A list of 10,000 still succeeds. The readout's observed value is the path that would have been stored. |
