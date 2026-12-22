# `friends.rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `friends.rows` | 4,096 rows per `Friends` read | `crates/ferroan-services/src/friends/store.rs` | hard | no | The pin's three `IFriendsData` plugins return every row the join finds, and `PackageFriends` copies every one into the reply. Ferroan streams the rows and refuses past 4,096, which answers Failure on `POST /friends` and leaves the table alone. |
