# `inventory.fetch-folders`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `inventory.fetch-folders` | 64 | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | `FetchInvDescHandler.cs` loops every requested folder, with no cap. |
