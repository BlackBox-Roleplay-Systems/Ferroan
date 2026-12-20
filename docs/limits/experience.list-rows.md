# `experience.list-rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `experience.list-rows` | 4096 rows per read | `crates/ferroan-services/src/experience/store.rs` | hard | no | `MySqlExperienceData` reads every matching row of permissions, searches, owner and group lists and `GETKEYS` windows with no cap (a `GETKEYS` count can be any `int`). Ferroan streams the rows and refuses the read past the cap without changing the SQL; the handler answers with its failure document, as for any store error. |
