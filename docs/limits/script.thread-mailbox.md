# `script.thread-mailbox`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.thread-mailbox` | 1 waiting command | `crates/ferroan-scripting/src/thread.rs` | hard | no | The script thread's mailbox for an eval or a memory call holds one command. A caller that finds it full is refused before the source is copied. This is separate from `script.command-queue`. `stop` still waits until the channel accepts it. A later chunk, once the slot is free, is still the engine's one-chunk refusal. |
