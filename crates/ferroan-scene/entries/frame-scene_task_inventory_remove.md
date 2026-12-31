## `src/frame/scene_task_inventory_remove.rs` (Q938)

Q938 (P5.120) added `src/frame/scene_task_inventory_remove.rs` beside Q915's
`scene_task_inventory_move.rs` the same way, a feature file and not a split of a
banner. It holds the two `Scene` methods the viewer's delete out of an object's
contents runs: `apply_remove_task_inventory`, which is
`Scene.RemoveTaskInventory` (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs`
1899-1944 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) up to its 1922, and
`apply_remove_task_item_done`, which is the same method's 1931-1943 run when the
region's inventory worker answers the add 2067 made. The split is D39's and the one
Q915 gave the drag: the circuit decodes and posts, the frame thread runs every step
that reads the store, the worker makes the service calls, and the answer comes back
through the frame's request channel.

What runs here and not on the worker is the whole of 1901-1922 before the move — the
part and group lookups, `CanEditObjectInventory` (1909), the row lookup (1912) and
`CreateAgentInventoryItemFromTask`'s transfer test and mask fold (1950-2023) — because
all of it reads the store and the store's lock is the frame thread's. What runs there
and not here is 1916's Trash read and the inside of 2056-2073: the service add, the
`UpdateCreateInventoryItem` (267) it owes the remover whatever the add answered
(711-715), and `RemoveNonCopyTaskItemFromPrim` (2028-2047).

No gate and no builder is ported twice. 1909 is Q856's
[`can_edit_object_inventory`](task-inventory-q856.md), the method
`PermissionsModule.CanEditObjectInventory` (1390-1403) is, reached through the same
door Q856's file request reaches; the copy the job carries is Q683's
`crate::buy::agent_item_from_task`, the one port of `CreateAgentInventoryItemFromTask`
that Q915's move also calls, so 1975's owner, 1979's asset type and 1989's fold are
one implementation over both packets. `RemoveTaskOutcome`'s three arms are the pin's
outcomes between 1912 and 1922 and not its four returns: the gate's refusal runs
before the walk, so a stranger is turned away without the walk starting, and what is
left carries the answer its own line gives — a row no part holds is silence (1913), a
refused build is the viewer's own alert (1927-1928) and a built copy is the job.

The queue is Q915's and it is now shared. `Scene::task_move_waits` carries
[`TaskWait`](../src/frame/scene_state.rs) in two arms, `Move` and `Remove`, and
`admit_task_wait` in `scene_task_inventory_move.rs` admits either, because the pin
registers 287 and 288 on one `JobEngine` per view (`LLClientView.cs` 555, with the two
handlers queued at 8612-8613) and one engine runs one handler to the end before the
next. A delete deferred behind a drag therefore re-runs against the row the drag left,
and a drag deferred behind a delete against the row the delete took out; the bound
[`region.task-move-queued`](../../../docs/limits/region.task-move-queued.md) (16 per
seated circuit) counts both. The admission generation is the seated circuit's and is
stamped by the circuit before the post leaves, for the reason Q915's entry gives: a
replaced circuit's first operation must not be refused by the queue the one it replaced
filled, and a departed circuit's must not be attributed to the replacement.

Two things a delete does that a drag does not, and the fixture carries a case for
each. **1931 takes out whatever is left.** 2069's `RemoveNonCopyTaskItemFromPrim`
fires only when permissions are not bypassed and the row cannot be copied (2034, 2036),
so a copyable row stays in the part after a drag; 1931 then re-reads the row *after*
1922's add and takes out whatever is still there, so the delete empties the part
either way. Over both, the row always leaves, and Ferroan's completion removes it once
and unconditionally — the same observable outcome, and the reason the two removals
collapse into one. **1943 sits outside 1931's `if` and 1494 inside it.**
`SendPropertiesToClient` runs whatever the re-read found, so a completion that finds
the row gone still sends the part's properties; the move's completion returns early
instead, and the two differ on that line. `ScheduleFullUpdate`
(`SceneObjectPartInventory.cs` 1494) is the other side of that line and not the same
packet as 1943's reply: it sits inside `RemoveInventoryItem`'s own `m_items.Remove`
test, so a row already gone schedules no entity update for any viewer, while 1943
enqueues one `ObjectProperties` (Medium 9) on `m_entityProps` for the remover alone.
Ferroan carries the two as the two offers they are —
[`Offer::Full`](../src/object_change.rs) inside the re-read's `if` and
[`Scene::offer_properties`](../src/frame.rs) outside it — and the reply is what tells
the remover the part's new `InventorySerial` (`message_template.msg` 3687), a field
the entity update does not carry.

Four things this module does not carry, all recorded rather than invented. The pin has
no null check between its 1916 Trash read and its 1922 move, so `destFolder.ID` raises
a `NullReferenceException` for an agent the service answers no Trash folder for and the
handler ends with nothing stored and nothing replied; Ferroan's worker reads the same
absence as the threw completion, which frees the job's place, releases the circuit's
queue and runs no removal, and the fixture's `remove-task-no-trash-folder` case
records the pin's throw beside it. 1940's `InvalidateEffectivePerms`
(`SceneObjectGroup.Inventory.cs` 274-278) marks the group's cached owner mask stale;
Ferroan recomputes the fold from the parts whenever it answers one and caches no mask
across a removal, so there is no flag to set, the same absence Q915's completion
carries. 2038-2042's script end has no `RemoveScriptEvents` counterpart on any path
here, which is Q466's gap and not this row's. And a script that is *dropped in* does
not start here: 286 is the other half of the row's third part and is left to it, its
start belonging to Q897's `feat/q897-contents-editing` and not to a second copy.

The busy files carry declarations and call sites only, as the rule asks.
`src/frame.rs` holds the `mod` line, the `Request::RemoveTaskItemDone` and
`Request::RemoveTaskItemThrew` variants with their two arms, the three
`TerrainFrame` doors that post them, and the fixture replay
`replay_remove_task_case`; `src/frame/inbound.rs` the post and its apply arm;
`src/inventory_ops.rs` `RemoveTaskItemJob` and its `OpJob` variant;
`crates/ferroan-client/src/circuit.rs` the 287 decode and the post stamping the
circuit's generation, with `crates/ferroan-region/src/scene_call.rs` routing the call;
and `crates/ferroan-region/src/inventory_ops_drive.rs` the worker's leg, whose add
posts `remove_task_item_done` and whose error posts `post_remove_task_threw`.

The evidence is four-sided, and the first side is bytes.
`the_recorded_remove_task_inventory_posts_the_prim_and_the_item_it_names` in
`crates/ferroan-client/src/circuit_tests.rs` reads
`fixtures/oracle/packet/RemoveTaskInventory.bin`, requires its length, its number
and its flags to be the manifest's, decodes it and requires its two ids and its
local id to be the capture's own, then splices the circuit's agent and session
ids over the capture's and a third, distinct id into the item's cell, and holds
the one posted scene call to all four apart — the item to the cell it was written
into and to not being either `AgentData` cell, which is the swap 287 can still
make now that its body carries one unchecked UUID and not two. `every_packet_matches_openmetaverse`
holds the capture's re-encoding; what is new here is the dispatch off it. Then
`src/frame/tests/task_inventory_remove.rs` drives the
twelve frame cases over the production doors with no worker behind them: the admitted
delete and its completion, the copyable row that leaves and the drag's that stays, the
completion that finds the row gone and is still owed 1943, the stranger 1909 turns
away, the alert 1927 sends over a refused build, the two silences 1913 and 1901-1903
give, the departed generation refused ahead of the queue and the gate, the queue's
bound, and the four queue-sharing cases that put a drag and a delete on one circuit
from either side. `the_buy_fixture_matches_pin10` replays the recording's nine
`remove-task` cases against a world rebuilt from it, comparing the job's payload
against the recorded service row, the two viewers' properties replies against the
recording's `props` rows, and the stored scene after the completion against the
recorded part. And `a_packet_287_over_a_real_circuit_stores_the_copy_in_trash_and_empties_the_prim`
in `crates/ferroan-region/src/main.rs` walks the door from the viewer's packet: a real
circuit, a stub inventory service over the pin's own Trash folder, the `ADDITEM` body
read against the recording's stored row, the (267) read off the wire, a second
identical delete answered by nothing and the copyable row deleted twice over.
[081, a delete out of a prim](../../../docs/testing/entries/honest-status/081-a-delete-out-of-a-prim-is-the-pins-recorded-datagram-and-not-a-viewer-q938.md)
carries what none of that reaches, 1943's reply first among them: it is
witnessed at this crate's own property queue and in the replay's comparison against
the recording's `props` rows, and not as a packet read back off the region test's
socket. The row's findings are in
[docs/found/Q938.md](../../../docs/found/Q938.md) and its notice is
[notice/q938-task-inventory-delete.md](../../../notice/q938-task-inventory-delete.md).