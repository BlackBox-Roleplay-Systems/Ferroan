# `oar.save-path-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `oar.save-path-bytes` | 1024 bytes | `crates/ferroan-scene/src/oar/save.rs` | hard | no | One member path of a saved OAR. The pin writes a GNU `././@LongLink` member ahead of any path over 100 UTF-16 units and caps nothing. The same figure as `oar.path-bytes`, the read side's cap on a member path, so a member Ferroan saves is one Ferroan's own reader accepts. A region or object name reaches this path, and an object name is viewer text. |
