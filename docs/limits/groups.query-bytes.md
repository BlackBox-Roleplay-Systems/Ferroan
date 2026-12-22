# `groups.query-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.query-bytes` | 8,192 bytes | `crates/ferroan-services/src/groups/http.rs` | hard | no | `FINDGROUPS` passes its `Query` to `RetrieveGroups`, which binds it as a `LIKE` parameter with no length limit, and `GroupsService.FindGroups` then reads a member count per matching row. Ferroan measures the decoded text in bytes before the search and answers the failure document past 8,192 bytes, reporting the hit. |
