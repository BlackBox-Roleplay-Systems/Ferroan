### Inventory edit, copy and link worker

The inventory-operations worker (`inventory_ops_drive.rs`) gained Q912's three
edits (P5.118) beside Q854's move and Q855's removals: `UpdateInventoryItem`
(266), `CopyInventoryItem` (269) and `LinkInventoryItem` (426). One job is one
packet's worth of blocks and the frame posts exactly one per packet, because
`LLClientView.HandleUpdateInventoryItem` (`LLClientView.cs` 10479-10509),
`HandleCopyInventoryItem` (10511-10523) and `HandleLinkInventoryItem`
(10429-10442) at Pin10 `7dbaf74dd6` each raise their event once per block and
`Scene.SubscribeToClientInventoryEvents` (`Scene.cs` 3672, 3679, 3680) binds
each to one method, so a packet of N blocks is N invocations of that method in
packet order — which is what `perform_update`, `perform_copy` and `perform_link`
run. A link's packet carries one block whatever it held: 426's `InventoryBlock`
is a `Single` (`crates/ferroan-protocol/message_template.msg` 9133).

`Scene.UpdateInventoryItem` (`Scene.Inventory.cs` 1016-1166) reads the item at
1027, refuses another agent's at 1030-1032, merges the packet's low flag byte
into the stored flags at 1035, applies the two landmark rules at 1036-1052 and
then — only inside the `itemUpd.NextPermissions != 0` block at 1062 — sets the
three overwrite bits, the creation date, the inventory type, the sale fields and
the wearable low-nibble rule, and writes once at 1141. The worker runs all of
it and the three overwrites are the reason the packet's masks are merged rather
than assigned: 1071, 1105, 1109 and 1113 each read the *stored* item's
permissions beside the packet's, so a mask the packet left at zero keeps the
store's and a mask it set clears the store's under the bit 1104, 1108 or 1112
sets. The transaction split at 1144-1158 is the one place the pin's half is not
ported: a non-zero id goes to `AgentTransactionsModule.HandleItemUpdateFromTransaction`
at 1145-1147 and the `sendUpdate` bulk element is sent only on the zero side at
1148-1158, and Ferroan has no asset-transaction machinery, so the write runs
whatever the id is and the answer is sent only when the id is zero.

`GetItem`'s failure and `UpdateItem`'s are two different roads and the worker
keeps them apart as the pin does. `GetItem`'s connector catches its own request
exceptions (`XInventoryServicesConnector.cs` 536-561) and answers null, so 1028's
`is not null` is false, 1162-1164 logs, the block is skipped and the next one
runs. `UpdateItem`'s connector catches nothing (448-485), so its throw escapes
1141 and out of the handler's loop at 10485 — which carries no `try` — and the
blocks behind it are neither written nor answered. A reply the reader cannot
parse is the same second road, and a reply that names no `Content-Length` is
neither: `MakePostDicRequest` tests the header at 838 and answers the empty
dictionary at 862, `CheckReturn` (131-146) reads that as a refusal, and the
worker ends the job on the `Err` and not on the `false`.

`Scene.CopyInventoryItem` (1592-1645) reads the library first at 1599-1601 and
only then the inventory service at 1605, which is why the two library cases'
recorded `calls` carry no `getItem`. The `PermissionMask.Copy` test inside the
null branch at 1613 refuses silently, as do 1609-1614's two bare returns and the
missing `else` on 1634: a refused copy sends the editor nothing at all. The
other-agent arm at 1631-1644 asks
`m_permissions.BypassPermissions() || m_permissions.CanCopyUserInventory(...)`
at 1635-1636, and that clause is true in all three states a region can be in —
no permissions module at all, the module loaded and bypassing, and the module
loaded and enforcing, whose handler `PermissionsModule.CanCopyUserInventory`
(`PermissionsModule.cs` 2496-2502) reads neither of its two arguments and
answers `true` — so the arm reduces to the `Transfer` bit at 1634 and the two
mask sets each arm builds are 1628-1629 and 1641-1642. An empty `NewName` takes
the source's own name at 1617-1618.

Both reach `CreateNewInventoryItem`'s private core (1745-1786), which narrows an
animation set's permissions at 1772-1774 over `AnimationSet.createBasePermitions`
and `createNextPermitions` (`AnimationSet.cs` 39-40) and `CustomInventoryType.AnimationSet`
(`CustomTypes.cs` 36-40, an `sbyte` and so 96), adds the item at 1775, answers
with `SendInventoryItemCreateUpdate(item, callbackID)` at 1777 and raises the
dialog module's "Failed to create item" alert at 1781 when the add was refused.
The alert **is** a delivery of the job's own and not a second door (Q912 FIX 5):
the worker answers `OpDelivery::FailedToCreate`, which carries no text, and the
frame builds the packet from `ferroan_scene::inventory_ops::CREATE_FAILED_ALERT`
— the wording the recording holds for 1781. What the pin calls is
`DialogModule.SendAlertToUser(remoteClient, …)` (`DialogModule.cs` 84-87), whose
body is `client?.SendAgentAlertMessage(message, false)` and is the door every
other module's alert already takes.

`Scene.HandleLinkInventoryItem` (1804-1848, `private`) runs two gates before the
core. `Permissions.CanCreateUserInventory` at 1812 is the hub
(`Scene.Permissions.cs` 1185-1197, which answers `true` when no handler is
subscribed) over `PermissionsModule`'s private gate at 2478-2488, and the worker
runs both halves: the LSL type test at 2483, `m_allowedScriptCreators` at 2484
— read off the `allowed_script_creators` key into
`RegionConfig::script_creators_admins_only` (`config.rs`), through the same
`ParseUserSetConfigSetting` (583-608) the editors key proved against
`fixtures/permissions/script-editors.json` — and `IsAdministrator` (617-631),
whose grid arm `IsGridAdministrator` (640-660) reads the level off the
**presence** at 650-652 and reaches the account service only at 654-656 when no
presence carries the agent. `crate::staff::StaffGate::is_administrator_with_level`
answers it from that presence: `perform_link` hoists `TerrainFrame::viewer_level`
in front of the gate — a request on the frame's own channel beside `viewer_god`
and not an I/O, answering the attached viewer's `GodController::user_level`
(`GodController.cs` 53, 258-262) — so `is_god`'s
`level.or_else(|| self.cached_level(agent))` never consults the region's account
cache while a viewer holds the agent. A read that fails or is refused answers
`None`, which is the pin's `sp is not null` failing and sends the gate to its
654-656 fallback rather than to a false, so the read failing cannot itself
refuse a link. Both answers are false for every agent when the region bound no
gate. The duplicate check at 1817-1835 is
commented out at the pin and stays out. `TryGetScenePresence` at 1815 reads the
frame and not the inventory service: `TerrainFrame::presence` is a request on
the frame's own channel and not an I/O, and a read that is refused answers
absent with a log line rather than failing the job, because the pin has no
failure state there, only false (1844-1847). The new item's asset id slot holds
the id the packet linked, 1839 passing `olditemID` as `CreateNewInventoryItem`'s
`assetID`, and its creator id is the linker at 1838.

What the three read from outside the inventory service is `EditGates`, built
once at the two spawn sites in `startup.rs` and held for the worker's life: the
permissions bypass, the script-creators key, the staff gate and the in-process
library. The bypass is read by the create gate and by no other arm, for the
reason the copy's other-agent branch gives above.

The queue's depth is Q854's bound and not a second one:
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md),
16 jobs, `INVENTORY_OP_JOBS` in `crates/ferroan-scene/src/frame.rs`. A move, a
removal, an edit, a copy and a link compete for the same places, taken before
the job is built so a refused packet allocates nothing, and freed when the frame
applies the job's last delivery. A job that answers nothing — a removal, and an
edit or a copy or a link the pin would have refused — posts no empty completion
and frees its place in the worker instead.

The door in front of the worker is `scene_call.rs`'s three arms
(`SceneCall::InventoryUpdate`, `InventoryCopy` and `InventoryLink`), the
admissions are `crates/ferroan-scene/src/frame/scene_inventory_ops.rs`'s and the
delivery is `Scene::deliver_op_answer` in the same file; the scene's
[inventory edits entry](../../ferroan-scene/entries/inventory-update-copy-link-q912.md)
holds them and the frame's
[module entry](../../ferroan-scene/entries/frame-scene_inventory_ops.md) holds
the module. Nothing below the circuit reaches a door on its own: the worker's
replays of the recording's `updates`, `copies` and `links` arrays call
`perform_update`, `perform_copy` and `perform_link` against a mock `/xinventory`
service and compare the timeline, the bodies and the deliveries. Those replays
hold each array to the fixture by name rather than to a floor:
`recorded_edit_cases` takes the names a replay walks and the names it lists
together and reddens a case that is in neither list or in both, and a listed
case's reason has to name the item that owes it, so the list cannot widen
quietly. That list held one case and **Q941** emptied it:
`link-the-first-add-is-refused`, the recorded case FIX 4's port needs. The pin
answers a refused first add inside a link with `Scene.AddInventoryItem`'s own
folder resolution (658-662) and then with `ChangePlacement` (674-688): a
`getFolder` for the parent (680), `SendRemoveInventoryItems` (681), the
two-array `SendBulkUpdateInventory` (682) and the alert naming both folders
(686). None of those had a Ferroan path, so the sequence could not be walked
while the port was owed, and 681's and 682's were in no arm of
`recorded_edit_calls`, which failed a case naming a call it did not know rather
than comparing against a timeline that never heard of it. Q941 built the four in
`take_drive::placement_notice`, which this road posts off `AddOutcome::Moved`;
the case is walked with the other six, one `OpDelivery::Placement` per recorded
`removeInventoryItems` with 681 and 682 riding the one notice and the alert
compared beside it, and the two deliveries are in the map as the viewer
deliveries they are and skipped rather than failed. The list stays empty because
its two assertions stay with it: a case both walked and listed reddens, and a
listed reason that names no item reddens. 658-662 runs `ChangePlacement` on the
arm where the *second* add answered and the original folder was not zero, and
the two recorded copies whose add falls back are kept off it from either side —
`copy-into-a-nil-folder` by 616's `IsNotZero` leaving `originalFolder` nil and
`copy-the-service-refuses-the-add` by 652's second add answering false. All
three of the array's newest cases are replayed, and
`link-lsl-creation-restricted-to-administrators` is replayed under the settings
the recording names — `recorded_link_gates` reads its
`scriptCreatorsAreAdminsOnly` flag and builds the shipped `[Permissions]` state
around it, so the module's own rule at `PermissionsModule.cs` 2478-2488 decides
and the recording's four empty arrays are compared directly. `link-into-a-nil-folder`
is FIX 3's witness: 628's `Enum.IsDefined` gate keeps the type lookup out of a
link's asset type 24 and the item lands in the root, which is the leg
`a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root` could only reach by
zeroing a recorded packet. The two roads that lookup's *answer* opens are
`a_copy_whose_type_folder_answer_names_no_folder_stops_before_the_root_and_the_write`
and
`a_copy_whose_root_folder_answer_names_no_folder_stops_before_the_write`, which
post a declared success carrying no `folder` map at each of the pin's two
indices — `BuildFolder((Dictionary<string, object>)ret["folder"])` at
`XInventoryServicesConnector.cs` 198 and the same index at 187. Nothing catches
a `KeyNotFoundException` there (`MakePostDicRequest` rethrows at 847, and
`Scene.AddInventoryItem` 614-672, `Scene.CopyInventoryItem` 1592-1645 and
`LLClientView.HandleCopyInventoryItem` 10511-10523 have no `try`), so both
lookups answer `InventoryError::Reply` and the copy stops: no fall-through to
639's root, no add at 652, and neither 1777's create-update nor 1781's alert.
Each of the three calls that road runs through — the add and both lookups — is
witnessed on **both** of the roads to its exception, because `post` refuses a
503 whatever decode the call site picks and so only a body can tell
`Decode::Throwing` from `Decode::Swallowing`:
`a_malformed_add_reply_ends_the_copy_before_the_next_block`,
`a_malformed_type_folder_reply_ends_the_copy_before_the_root_and_the_write` and
`a_malformed_root_folder_reply_ends_the_copy_before_the_write` each post a
healthy status carrying a document the reader cannot parse. The three were added
because a first-pass review found no test set any of the three body knobs, so a
revert to the swallowing decoder at any of them left the suite green; measured
one line at a time, each revert reddens its own witness and leaves the other two
green, and what it reopens differs per site — the type's writes the packet's own
block twice, the root's posts 1781's alert, and the add's walks both fallbacks
and then makes the second block the pin abandoned.
The genuinely empty document stays `Ok(None)`, which is what
`XInventoryInConnector.cs` 296-310 and 280-294 answer when the service has no
folder of that type — no `RESULT` at all, so `CheckReturn` reads it as false at
134 and the connector returns null — and
`a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root` is the test that
holds that road. And
`main.rs`'s `the_three_edit_packets_over_a_real_circuit_are_spent_by_a_running_inventory_worker`
holds the chain whole over a real circuit, the production `scene_call`, the
frame's admission and bound and a running worker — a real viewer's socket
reading the two 267 replies a copy's and a link's add buy, and the mock service
recording every body the worker posted. The three circuits' decodes are proved
by `crates/ferroan-client/src/circuit_tests.rs`.