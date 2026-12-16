# `region.give-walk-items`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.give-walk-items` | 65,536 items | `crates/ferroan-region/src/give_drive.rs` | hard | no | The pin's walk sends five items per packet from its own inventory service in-process and caps the item count nowhere; Ferroan's folder give accumulates the walk's item rows in one `Vec` before the frame delivers the packets one at a time, so the total is bounded here: the walk collects at most this many items per job — the same value as `iar.walk-items` and `iar.load-items` — and past it stops the walk and posts no packet and no message, with `region.give-walk-items` reported once; the refusal alerts the give raised before the walk still reach the sender. The per-reply bounds do not bound the total: `inventory.reply`'s 8 MiB bounds one reply's bytes and `inventory.content-rows` bounds one folder read's rows. |
