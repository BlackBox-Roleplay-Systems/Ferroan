# `xmlrpc.channels`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `xmlrpc.channels` | 4,096 open channels | `crates/ferroan-region/src/xmlrpc.rs` | hard | no | `m_openChannels` has no cap and `OpenXMLRPCChannel` adds one entry per item. Ferroan refuses the 4,097th channel. The refusal can be permanent and this cap has no reclaim, unlike `xmlrpc.pending`: a deleted script's channel stays open because `DeleteChannels` is the pin's own defect and `delete_channels` matches it (TB291), so nothing in the module identifies a dead entry, and dropping one would answer a peer posting to it `-1 Invalid channel` where the pin queues a request that waits the full timeout. Nothing calls `open_channel` until P4.G5.1 lands. |
