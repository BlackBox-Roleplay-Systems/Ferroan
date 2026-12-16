# `script.perms-sessions`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.perms-sessions` | 64 sessions | `crates/ferroan-scripting/src/thread.rs` | hard | no | Permission-grant sessions the script thread keeps (P4.12). Each keeps a native script instance between its question and its answer. Pin10 caps no per-thread session count; its scripts are region objects. Ferroan refuses the 65th open before the engine opens it, and a close frees the slot. |
