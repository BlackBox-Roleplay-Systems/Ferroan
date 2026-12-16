# `client.chat-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.chat-queue` | 64 queued local chat lines or freeze alerts per viewer | `crates/ferroan-client/src/chat.rs` | hard | no | Pin8 sends through the client UDP server. Ferroan drops the newest message for a viewer whose queue is full. |
