# `script.perms-slices`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.perms-slices` | 8 slices | `crates/ferroan-scripting/src/executor.rs` | hard | no | The slices one permission session's `state_entry` or one `run_time_permissions` dispatch takes (P4.12): eight one-second run windows, the slice shape of `script.quanta-resumes`. Pin10's scheduler pumps events on its own passes and caps no per-dispatch slice count. Ferroan stops at eight so a handler that never returns cannot hold the script thread past eight seconds per dispatch; the refusal keeps the dispatch's own reason text, and on the answer path the session is sealed, as nothing may dispatch on an unfinished handler. The observed value is the budget: the dispatch ran all eight slices and the handler was still mid-run. |
