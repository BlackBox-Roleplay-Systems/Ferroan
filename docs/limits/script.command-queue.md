# `script.command-queue`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.command-queue` | 64 commands | `crates/ferroan-scripting/src/thread.rs` | hard | no | The default-script command channel has no cap in the engine. Ferroan refuses a command once 64 are already waiting, including a schedule command. The script loop defers nothing, so no command sits outside the count: while a batch of start and stop requests stands it takes the channel's own commands in the channel's own order through the ordinary match and stops taking at 64, the channel's own depth, and the pass that applies the batch runs then, so a producer that keeps refilling cannot hold it. The source length is checked before the command copies it. An eval uses `script.thread-mailbox`. |
