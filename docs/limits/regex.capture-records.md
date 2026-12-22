# `regex.capture-records`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `regex.capture-records` | 65,536 records | `crates/ferroan-regex/src/match.rs` | hard | no | .NET stores every successful group, including one whose value is empty. Ferroan refuses before appending a record that would make the gathered list longer than 65,536 records. `regex.capture-chars` is checked first, so a group that would pass the text cap still reports that id. An empty group adds no text and still counts as one record. A list at the cap is kept. The readout's observed value is the count that would have been stored. The call returns no partial list. This is not a .NET refusal. |
