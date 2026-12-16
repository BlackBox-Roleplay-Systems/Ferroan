# `groups.membership-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `groups.membership-rows` | 4,096 rows | `crates/ferroan-region/src/groups.rs` | hard | no | Pin8 reads every membership, every matching group, every role of those groups, and every role the agent holds. There is no row cap. Ferroan refuses a read that returns more than 4,096 rows from any of those four queries, and from the two the active-membership read adds: the group's roles and the agent's held roles in that group. |
