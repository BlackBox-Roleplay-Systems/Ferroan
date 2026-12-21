# `mutelist.rows`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mutelist.rows` | 4,096 rows per `MuteList` read | `crates/ferroan-services/src/mutelist/store.rs` | hard | no | `MuteListService.MuteListRequest` turns every row it reads into one line of reply text and base64-encodes the whole of it. Ferroan streams the rows and refuses past 4,096, which answers Failure on `POST /mutelist`. |
