# `script.say-list`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.say-list` | 256 lines | `crates/ferroan-scripting/src/executor.rs` | hard | no | Phlox has no cap on how many lines one script says. A recorded run (`ScriptThread::run_script_says`) keeps every `ll.Say` up to 256 lines and 1,048,576 message bytes (`script.chunk-bytes` again, `SAY_LIST_BYTES`), and Ferroan stops the run and refuses the line past either cap so a say loop cannot fill the script thread's memory. The readout reports the cap that tripped and the value that crossed it: one more than the cap for the line cap, the message-byte total including the refused say for the byte cap. The shim writes the says recorded before the cap into the record buffer even on that path. |
