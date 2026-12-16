# `script.command-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.command-queue` | 64 commands | `crates/ferroan-scripting/src/thread.rs` | hard | no | The default-script command channel has no cap in the engine. Ferroan refuses a command once 64 are already waiting, including a schedule command. The source length is checked before the command copies it. An eval uses `script.thread-mailbox`. |
