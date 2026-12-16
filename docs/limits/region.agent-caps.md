# `region.agent-caps`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.agent-caps` | 64 granted caps for one agent | `crates/ferroan-client/src/caps.rs` | hard | no | Named seed caps and uploader paths share one list. Each uploader path stays until that upload is posted or its 120 second timer fires. Adding another uploader path past 64 is refused. C# does not cap this list. |
