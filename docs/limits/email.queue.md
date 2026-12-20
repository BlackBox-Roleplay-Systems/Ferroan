# `email.queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `email.queue` | 50 messages by default | `crates/ferroan-region/src/email.rs` | hard | the module's queue length | `InsertEmail` returns when a real list is already at `m_MaxQueueSize`. A null list still takes one message. Ferroan reports the refusal. The digest outcome stays the pin's drop. |
