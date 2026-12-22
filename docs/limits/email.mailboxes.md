# `email.mailboxes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `email.mailboxes` | 100,000 object mailboxes | `crates/ferroan-region/src/email.rs` | hard | no | `AddPartMailBox` inserts a null list for every new object. Ferroan refuses a new mailbox past 100,000. |
