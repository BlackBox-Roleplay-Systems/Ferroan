# `groups.request-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.request-bytes` | 1 MiB | `crates/ferroan-services/src/groups/http.rs` | hard | no | `GroupsServiceRobustConnector.ProcessRequest` (Pin10 `7dbaf74dd6`) reads the whole `POST /groups` body with a `StreamReader` and no cap, and the regions send it a 1 MiB reply allowance of their own (`http.response-bytes`). Ferroan bounds the body before it is copied: `to_bytes` stops at the cap, the refusal is reported, and the answer is 413 rather than the failure document, because the pin never sees the body to throw on. |
