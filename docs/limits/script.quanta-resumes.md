# `script.quanta-resumes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `script.quanta-resumes` | 32 resumes | `crates/ferroan-scripting/src/executor.rs` | hard | no | The pin's quanta test resumes until the handler finishes and has no cap. Ferroan stops at 32 resumes of one slice so a stuck script cannot spin the script thread. |
