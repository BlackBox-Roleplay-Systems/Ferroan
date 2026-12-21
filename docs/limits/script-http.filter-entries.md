# `script-http.filter-entries`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script-http.filter-entries` | 256 blacklist or exception entries | `crates/ferroan-outbound/src/lib.rs` | hard | no | `ParseConfigList` keeps every entry that parses. Ferroan refuses the entry past 256. |
