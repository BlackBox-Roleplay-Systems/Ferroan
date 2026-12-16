# `object.task-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `object.task-items` | 10,000 items | `crates/ferroan-scene/src/frame.rs`, `crates/ferroan-scene/src/xml_read.rs`, `crates/ferroan-scene/src/objects.rs` | hard | no | The pin has no cap on task-inventory items in one part. Ferroan refuses a part past 10,000 items, including a store load and an `osMakeNotecard` add: the notecard write checks the bound at admission, before its asset job queues, so a refused call answers void and leaves neither the item nor an orphaned asset. A store load also refuses when the kept item rows for the region pass `region.objects` times this cap. |
