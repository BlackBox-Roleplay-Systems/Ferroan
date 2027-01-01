# Group notices fixture

The notice rows' evidence: what the pinned `GroupsModule` does with a group notice,
recorded at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Thirty-six cases, and
four rows own them: Q767 (P5.28), the reading half, reads 7a, 7b, 8, 9 and 10;
Q942 (P5.28a) owns the create path, its fan-out and the `OnGridInstantMessage`
delivery — 0a-0c, 1a-1d, 2, 3, 4, 5, 6 and 11a-11e — by the manager's ruling of
30 December 2026; Q759 (P5.24c) owns the (370) write, 12a-12d; and Q760 (P5.26,
with the invitation message of P5.26b) owns the invite and the two answers that
follow it, 13a-13d and 14a-14f.
[tools/group-notices-oracle](../../tools/group-notices-oracle/README.md) writes
`group-notices.txt` and `cargo xtask group-notices verify` holds it against the
pin, so a pin move fails until someone re-runs `generate` and confirms the
behaviour still matches. Every string, count and byte in the file comes from the
pin's C# or from the OpenMetaverse assembly it references; the values the rig
chose as inputs appear only on `in` lines and in the `env` and `rig` blocks, so a
reader can always tell the pin's answer from the question.

## How to read a line

A `case <id> <title>` line opens a block; `in` lines are what the rig handed the
pin and `out` lines what the pin produced, in the order the block was read. Every
line is `key=value` and **the value runs to the end of the line**, so a `|` or an
`=` inside one is literal — `body=Subject One|Message` and
`rejoined_message=Subject One|Message|still message` both parse without
escaping. Split on the FIRST `=` only.

An `in` line carries several pairs at once, and one rig value holds a space
(`from_agent_name=Ann Noticegiver`), so a pair ends where the next `key=` begins
rather than at the next space. A scanner that splits on spaces and then on the
first `=` of each word reads the file correctly; one that splits the line on
`=` does not.

UUIDs are the pin's own lowercase dashed form. Byte arrays are uppercase hex with
no separator and `-` is an empty or null array. `1` and `0` are true and false.
`(empty)` is an empty or null string. `env` lines are measurements taken once
from the assembly and the pin, `rig` lines the inputs the oracle chose.

## The three values that cannot be pinned

All three are recorded as relations rather than numbers, the way
[fixtures/physics-sit/responses.txt](../physics-sit/responses.txt) records a
randomly allocated LocalId, because `Scene` takes it from a random start
(`Scene.cs` 870) and a fixture that could never match would fail `verify` on
every run.

- **The notice id.** `UUID.Random()` at GroupsModule.cs:453 mints it, and the
  package gives no way to seed the generator — six calls in a row answer six
  different ids, and `UUID` holds no static state to set. It appears in three
  places: masked out of every `wire_N_datagram` as sixteen `3F` bytes (ASCII
  `?`), recorded as `datagram_masked_at` / `datagram_masked_length` /
  `datagram_masked_what` so the mask is locatable rather than implied, and
  replaced by `wire_N_im_session_id_is_the_minted_notice_id=1` wherever the
  decoded packet's session id would have carried it. Cases 7a, 7b and 10 call
  `CreateGroupNoticeIM` or the connector with a rig-chosen id, so their ids are
  literal and nothing is masked.
- **The invite id.** `UUID.Random()` at GroupsModule.cs:1423 mints it, under the
  pin's own `// Todo: Security check` comment, and it has the same shape as the
  notice id: masked out of every `wire_N_datagram` as sixteen `3F` bytes,
  locatable through `datagram_masked_at` / `datagram_masked_length` /
  `datagram_masked_what`, and replaced by a `…_is_the_minted_invite_id=1` relation
  wherever the decoded packet's session id would have carried it. Cases 14a-14f
  store their row under a `rig` id, so theirs are literal and nothing is masked.
  Cases 13a and 13d call `InviteGroup`, which mints its own, and both record
  relations instead of the number: the stored row, the message's session field and
  the datagram all carry the *same* id, and that id is none of the group's, the
  inviter's or the invitee's.
- **The empty branch's timestamp.** `(uint)Util.UnixTimeSinceEpoch()` at
  GroupsModule.cs:1200, and the same call at 392 for the added-member message the
  accept builds. The oracle proves it against the wall-clock window
  around its own call with a `Require` and records nothing but
  `empty_timestamp=(not recorded)`, `timestamp_source`,
  `timestamp_is_not_the_stored_one` and `timestamp_is_not_zero` — and, for 392,
  `accept_timestamp=(not recorded)`. Case 13a's invitation carries the opposite
  shape: 1440 sets `timestamp = 0` under a commented-out wall clock at 1439, so
  that one is a literal and the two messages are told apart by it.

One more part of a datagram is not a property of the notice:
`LLUDPServer.SendPacketFinal` assigns each client's sequence number at
`Data[1..4]` big-endian (LLUDPServer.cs 1124-1127), so it counts the packets that
client has already sent. `header_sequence_at_1` says the number instead of
hiding it, and a comparison normalises it.

## The header, and why every field is read twice

`header_at_0` is the whole ten-byte UDP header, broken out beside it into
`header_sequence_at_1`, `header_extra_length_at_5` and `packet_id_at_8`. The pin
states its layout in two places: `LLClientView.cs` 1258-1263's
`GenericMessageHeader` writes a flags byte, a four-byte sequence, one extra byte
and then `0xff 0xff` followed by the two-byte big-endian id, and `LLUDPServer.cs`
1190-1200 sizes the header from `Data[5]` plus that `FF FF` test — base 7, or 8,
or 10 when both marker bytes are there, which is the form all seventeen datagrams
with a breakout in this file carry. `packet_id_at_8` is those two bytes: `0087`
for the five alert datagrams, `00FE` for the ten improved instant messages,
`010B` for the two create-updates Q771's accept and decline record, and `003B`
for case 10's `GroupNoticesListReply`. Twelve cases put nothing on the wire
and record `wire_datagrams=0`, which is the record — 2, 3, 11c, 11d, 11e, 13b,
13c, 14a, 14c, 14d, 14e and 14f — and eleven more record no wire line at all
because they call the module with no client view to write to. Case 10's reply is a
serialised packet rather than a hand-written one, so its datagram is
`wire_datagram` and its fields are read back without the header breakout.

Nothing here is a restating of what the rig wrote. Each `wire_N_*` field is the
datagram as it arrived on the loopback socket, decoded again by the pin's own
`Packet.BuildPacket` — the same decoder `LLUDPServer` calls at 1223 — so the
fields are a second, independent reading of the bytes. `LLClientView` hand-writes
the improved instant message at 1167-1256 rather than serialising a packet, which
is exactly why a second reading is worth having: a Ferroan encoder that agreed
with the rig's own struct would still not have agreed with the wire.

## The thirty-nine cases

Group notices live in `OnInstantMessage`'s `GroupNotice` arm (GroupsModule.cs
427-533), so the cases follow that arm's order and then the three paths that read
a notice back. The invitations live in the same method's first arm (358-424), and
the notices arm is an `else if` at 427 rather than a second test, so a dialog that
is neither an answer nor a notice reaches nothing and 14f records that as
`connector_calls=-` rather than as a refusal.

| case | what it decides | the pin line |
| --- | --- | --- |
| 0a | `NoticesEnabled` unset leaves `m_groupNoticesEnabled` true | 87's `GetBoolean("NoticesEnabled", true)` against the field initializer at 55 |
| 0b | the key set false turns the arm off | 87, read back through the private field |
| 0c | the key set true leaves it on | 87 |
| 1a | no membership answers `Group membership not found` | 433's `GetAgentGroupMembership` returning null, 436 |
| 1b | membership without `SendNotices` answers `No permission to send notice to group` | 440's `(grpMemberData.GroupPowers & (ulong)GroupPowers.SendNotices) == 0`, 442 |
| 1c | a bucket whose `owner_id` is not the sender's answers `A group notice can only carry an item from your own inventory` | 468-469's decode, 480's `ownerID != remoteClient.AgentId`, 482 |
| 1d | an item without Copy and Transfer answers `Item must be have Copy and Transfer rights to attach to group notice` — the pin's grammar kept exactly | 485's `GetItem`, 488-489's `PermissionMask.Transfer \| PermissionMask.Copy` test, 491 |
| 2 | notices off is silence: no alert, no stored notice, no fan-out | 429-430's `if (!m_groupNoticesEnabled) return;`, which is before 433 — witnessed by `connector_calls=-` |
| 3 | a body with no `\|` is silence after the membership read | 446-448's `IndexOf('\|')` and `if (index < 0) return;` |
| 4 | the split is at the FIRST `\|` and the second stays in the message | 450-451's `Substring(0, index)` and `Substring(index + 1)` |
| 5 | the fan-out filter, per member, in the order `GetGroupMembers` answered | 513-531; 518's `!member.AcceptNotices \|\| (member.AgentPowers & (ulong)GroupPowers.ReceiveNotices) == 0`; 522's `CreateGroupNoticeIM(UUID.Zero, …)`; 524's `GetActiveRootClient`; 526's `SendInstantMessage` |
| 6 | the delivered instant message's fields, with an attachment | 1170-1194: 1172 `fromAgentID = info.GroupID.Guid` (the GROUP, not the sender), 1173-1175 the stored stamp, name and rejoined pair, 1177-1183 the bucket, 1193 `ToBytes(bucket, 2)` |
| 7a | the attachment bucket, byte for byte | 1180-1183 and 1193, called directly so the notice id is the rig's |
| 7b | the plain bucket: nineteen bytes, all zero but the group id | 1187-1190 and 1193 |
| 8 | `GetGroupNotice` returning null composes the empty message | 1169's null, 1196-1204: 1199 `UUID.Zero`, 1200 the wall clock, 1201-1202 empty, 1203 `Array.Empty<byte>()` |
| 9 | the list request has no membership gate | 1024-1039, whose 1028 comment is the pin's own `// ToDo: check if agent is a member of group and is allowed to see notices?` |
| 10 | the reply's per-notice fields, in the connector's order, uncapped and unsorted | 1030-1036's `ToGroupNoticeData` loop into LLClientView's `HandleGroupNoticesListRequest` 12135-12167 |
| 11a | a grid `GroupNotice` from a group reaches the agent's active root | 738-751: 743's case, 745's `GetActiveRootClient`, 748's `SendInstantMessage` |
| 11b | a grid `GroupInvitation` takes the same branch | 742's case beside 743's |
| 11c | a from-group message with any other dialog is not forwarded | the switch at 740-751 has no case for it |
| 11d | a child agent's client is not chosen | 1471's `!sp.IsChildAgent` |
| 11e | a deleted presence is not chosen | 1471's `!sp.IsDeleted` |
| 12a | the module hands the service the same agent twice and runs no permission test of its own | 960-966, whose 962 comment says the checking is the service's, and 965's two `GetRequestingAgentIDStr(remoteClient)` |
| 12b | the ordinary write: read, set both keys, store | GroupsService.cs 865-882: 874's `RetrieveMember`, 878-879's two assignments, 881's `StoreMember` |
| 12c | a same-agent mismatch writes nothing, and no power check runs anywhere | 868-872's `SameAgent` guard and its early return |
| 12d | an absent membership writes nothing after the read | 874-876's `if (membership == null) return;` |
| 13a | the invite's message, field for field, to an invitee who is an active root | 1408-1456: 1412's `GetUserName`, 1415's `GetGroupRecord`, 1423's minted id, 1425's store, 1430-1449's message with 1436 and 1439 commented out, 1451 into 1660-1664's local branch |
| 13b | no such group answers false and writes nothing | 1416-1420's `if (group == null) return false;`, witnessed by `connector_calls=GetGroupRecord` alone and `invite_store_calls=0` |
| 13c | the store refusing answers false and sends no message | 1425's `AddAgentToGroupInvite` returning false, so 1426's `if (invited)` skips 1428-1452 whole |
| 13d | the (349) handler is void, invites every block, and answers the inviter nothing | 12247-12260's loop into 1403-1406's `InviteGroupRequest`, which puts the requesting client's own id where the agent argument goes; `reply_datagrams_to_the_inviter=0` and `alerts_to_the_inviter=0` are the record |
| 14a | the accept: the member add, the added-member message, and the invite withdrawn | 384's `AddAgentToGroup`, 388-401's message, 403's `OutgoingInstantMessage`, 411's withdrawal |
| 14b | a refused accept raises the alert and sends no message | 385's `"Unable to add you to the group: " + reason` with `false`, beside 386's `else` |
| 14c | the decline: the invite withdrawn and the member removed, in silence | 420-421, under 415's test beside 378's |
| 14d | an invite id no row carries does nothing past the read | 361's `GetAgentToGroupInvite`, then 363-367's `return` |
| 14e | a row whose agent is not the sender does nothing | 371-374's parse and 375's `fromAgentID == invitee` test |
| 14f | a dialog that is neither answer reaches no group call at all | 358's test, and 427's `else if` so the notices arm is not reached either |
| 15a | the hold **takes** the copy, so the notice carries the group's own and not the sender's item — case 6's other branch | 685-719 with `AddItem` answering true: 688's `GetFolder(groupID, groupID)`, 689's `AddFolder` under 677's constant, 694-708's copy with the group as owner and folder, 709's `AddItem`, then 503-508 storing `attached` and 508's `Owner.ToString()` being the group's |
| 15b | the accept gives the copy to the recipient in the folder the bucket names | 535-587: 549-556's `new UUID(im.binaryBucket, 0)`, 559's `GetGroupNotice`, 568-570's `ParseUniversalUserIdentifier` overwriting `im.toAgentID`, 575's `GiveInventoryItem`, 586's `SendInventoryItemCreateUpdate(itemCopy, 0)` |
| 15c | the decline moves the attachment into the recipient's trash | 589-648: 611-615's three-way refusal, 621's `GetItem(remoteAgentID, …)`, 624's `GetFolderForType(…, Trash)`, 632-633's two silent returns, 635-636's `MoveItems(itemCopy.Owner, …)`, 643's create-update |

Three of the case groups carry a comparison rather than a value, because the
value alone would not decide the question:

- **Case 5's two skipped members.** MemberC carries `SendNotices | MemberVisible`
  and is skipped; MemberD carries `SendNotices | ReceiveNotices` and is
  delivered. The pair witnesses that 518 reads `ReceiveNotices` and nothing else,
  in both directions — a filter that also tested `MemberVisible` would skip D,
  and one that ignored `AcceptNotices` would deliver B.
- **Case 10's three rows** are ordered newest, middle, oldest by timestamp, so a
  port that sorted them — by id, by timestamp, by name — moves the row order
  instead of passing quietly. `order_is_the_connector_order` and
  `reply_rows_in_the_connector_order` are the pin's answer.
- **Case 1's four alerts, and case 14b's fifth** are recorded twice:
  `alert_literal` is the text the module handed `SendAgentAlertMessage`, and
  `wire_N_alert_message_text` is what the viewer received, which
  `LLClientView.cs` 3237-3238 prefixes with `/` for a non-modal alert that is not
  already prefixed and not one of the four special forms.
  `alert_message_is_a_recorded_literal_slash_prefixed` states the rule, so the
  difference between the two columns is witnessed rather than assumed. 14b's is
  the one that matters most here, because the text is a concatenation and only the
  fixed half is a literal.

## What this fixture does not carry

Stated so that nothing looks covered that is not.

- **The away queue.** 528-529 collects members with no local root and hands them
  to `m_noticeSender.Send`, which is Q768 (P5.28b) and depends on P4.30. Case 5's
  `transfer_module_calls=-` witnesses that its queue was empty, not what the
  sender would have done with one.
- **A bucket that fails to decode.** 471-475 catches the decode failure, logs and
  `return`s — silently, with no alert and nothing stored. Real behaviour, not
  recorded: the brief's twelve groups did not name it and every bucket here
  decodes.
- **Dialog 210.** 728-732 sends an eject notice to `HandleEjectNotice` (658-674)
  and returns before the switch at 740, so no case here reaches it. The literal
  210 is recorded as `env eject_notice_dialog_literal` because 728 compares
  against the number and not against an enum member.
- **The notice inventory's accept and decline, and the folder copy.** 535 and 589
  and 677/685-711 are Q771 (P5.29). `GroupNoticeInventoryAccepted` and
  `GroupNoticeInventoryDeclined` are measured into the `env` block because case
  11c needs a dialog that is one of them and is *not* forwarded. Those are the two
  dialogs a *notice* answers with; the two an *invitation* answers with are 35 and
  36, and 14a and 14c record them.
- **The accept's group data update.** 404-408 asks `GetActiveRootClient` for the
  invitee and calls `SendAgentGroupDataUpdate(inviteeClient, true)` when it answers
  one. Case 14a's invitee is a child agent, so 1471 rejects it, 404 answers null
  and 407 never runs: the case records `group_data_update_calls=0` beside
  `transfer_module_calls=SendInstantMessage` and `local_messages=0`, which
  witnesses the transfer branch at 1666-1673 rather than the update. Rigging the
  update would mean standing in for `SceneAgent.PresenceType`,
  `GetAgentActiveMembership`, `UserAccountService.GetUserAccount` and
  `GetProfileListedGroupMemberships` — four reads on bodies the oracle builds with
  `RuntimeHelpers.GetUninitializedObject` — for a packet the create path already
  records. What 14a decides is 384's add, 388-401's message and 411's withdrawal,
  and 14b the refusal beside them; the invitee's own client is not where the row
  lands, it is where the message lands, and 14a's child agent puts it on the
  transfer module's side of 1666 instead.
- **Q771's three, and what they still leave out.** 15a, 15b and 15c are this row's
  and they carry the hold's success road, the accept and the decline. Four things
  beside them are not recorded and are stated so nothing looks covered that is not.
  (1) The hold's **other** failure roads: 688 answering a folder the group already
  has, which short-circuits 689's `AddFolder`, and 687's `catch` — every case here
  answers null and true. (2) 578-583's refusal alert, which needs `GiveInventoryItem`
  to answer null, and the oracle's rig answers true for every write it is asked; the
  six refusal texts are `Scene.Inventory.cs` 1213, 1222, 1231, 1237, 1249 and 1418
  and are read there and not recorded. (3) 632-633's two silent returns, which need
  an item already in the trash or a decliner answering their own attachment; both
  are recorded as the relations `item_folder_is_not_trash=1` and
  `requester_is_not_the_attachment_owner=1` and neither branch is driven. (4) The
  two ids the pin mints inside these three cases — 694's held copy and 1252's give
  copy — are `UUID.Random()` and are recorded as relations, with 15b's datagram hex
  and length not recorded at all because the packet is zero-coded
  (`LLClientView.cs` 2917) and its size follows the bytes inside it.
- **Members outside this process.** 527-531 is the same away queue.

The consuming tests are in
`crates/ferroan-region/src/group_notices.rs` (cases 7a, 7b and 8),
`crates/ferroan-region/src/group_invites.rs` (Q760's ten, 13a-13d and 14a-14f),
`crates/ferroan-region/src/group_notice_send/tests.rs` (cases 1-6, 15a, 15b and
15c, over a seeded store, a real frame and an inventory listener that records
every `METHOD` and body),
`crates/ferroan-region/src/main.rs` (cases 4, 7a and 9, and Q760's ten over the
region's own circuit into a seeded groups store — the invite from one seated
viewer's packet, the stored row read back over a second connection, and the
invitation and the accept's answer out on the invitee's circuit) and
`crates/ferroan-client/src/circuit.rs` (cases 9, 10 and Q771's 15b and 15c over
dialogs 33 and 34). The four region files read this one with `include_str!` and
hold Ferroan's own answer against the pin's; the client's carries the same values
as literals beside the case they came from. The compare is Rust against C# (D150);
no Ferroan round trip is a fixture here.
