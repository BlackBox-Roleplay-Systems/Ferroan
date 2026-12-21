# `groups.column-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.column-bytes` | 1,024 bytes per selected value | `crates/ferroan-region/src/groups.rs` | hard | no | Pin8 reads each GroupID, OwnerRoleID, RoleID, Powers and PrincipalID in full. Ferroan measures `length()` of those selected values before fetching them, on the membership, group, role and held-role reads, and measures `GroupID` on the `os_groups_groups` row `GetGroupRecord` reads. The active-membership read measures the same columns and adds `ActiveGroupID`, `Name`, `Title` and `SelectedRoleID` on its principal, group, membership, role and held-role reads. A longer value refuses the lookup. |
