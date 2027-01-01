# Group notices fixture

The notice rows' evidence: what the pinned `GroupsModule` does with a group notice,
recorded at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Twenty-six cases, and
three rows own them: Q767 (P5.28), the reading half, reads 7a, 7b, 8, 9 and 10;
Q942 (P5.28a) owns the create path, its fan-out and the `OnGridInstantMessage`
delivery — 0a-0c, 1a-1d, 2, 3, 4, 5, 6 and 11a-11e — by the manager's ruling of
30 December 2026; and Q759 (P5.24c) owns the (370) write, 12a-12d.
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

## The two values that cannot be pinned

Both are recorded as relations rather than numbers, the way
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
- **The empty branch's timestamp.** `(uint)Util.UnixTimeSinceEpoch()` at
  GroupsModule.cs:1200. The oracle proves it against the wall-clock window
  around its own call with a `Require` and records nothing but
  `empty_timestamp=(not recorded)`, `timestamp_source`,
  `timestamp_is_not_the_stored_one` and `timestamp_is_not_zero`.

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
or 10 when both marker bytes are there, which is the form all twelve datagrams in
this file carry. `packet_id_at_8` is those two bytes: `0087` for the four alert
datagrams, `00FE` for the eight improved instant messages, `003B` for case 10's
`GroupNoticesListReply`. Cases 2, 3 and 9 put nothing on the wire and carry no
datagram, which is the record; case 10's reply is a serialised packet rather than
a hand-written one, so its datagram is `wire_datagram` and its fields are read
back without the header breakout.

Nothing here is a restating of what the rig wrote. Each `wire_N_*` field is the
datagram as it arrived on the loopback socket, decoded again by the pin's own
`Packet.BuildPacket` — the same decoder `LLUDPServer` calls at 1223 — so the
fields are a second, independent reading of the bytes. `LLClientView` hand-writes
the improved instant message at 1167-1256 rather than serialising a packet, which
is exactly why a second reading is worth having: a Ferroan encoder that agreed
with the rig's own struct would still not have agreed with the wire.

## The twenty-nine cases

Group notices live in `OnInstantMessage`'s `GroupNotice` arm (GroupsModule.cs
427-533), so the cases follow that arm's order and then the three paths that read
a notice back.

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
| 13a | the hold **takes** the copy, so the notice carries the group's own and not the sender's item — case 6's other branch | 685-719 with `AddItem` answering true: 688's `GetFolder(groupID, groupID)`, 689's `AddFolder` under 677's constant, 694-708's copy with the group as owner and folder, 709's `AddItem`, then 503-508 storing `attached` and 508's `Owner.ToString()` being the group's |
| 13b | the accept gives the copy to the recipient in the folder the bucket names | 535-587: 549-556's `new UUID(im.binaryBucket, 0)`, 559's `GetGroupNotice`, 568-570's `ParseUniversalUserIdentifier` overwriting `im.toAgentID`, 575's `GiveInventoryItem`, 586's `SendInventoryItemCreateUpdate(itemCopy, 0)` |
| 13c | the decline moves the attachment into the recipient's trash | 589-648: 611-615's three-way refusal, 621's `GetItem(remoteAgentID, …)`, 624's `GetFolderForType(…, Trash)`, 632-633's two silent returns, 635-636's `MoveItems(itemCopy.Owner, …)`, 643's create-update |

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
- **Case 1's four alerts** are recorded twice: `alert_literal` is the text the
  module handed `SendAgentAlertMessage`, and `wire_N_alert_message_text` is what
  the viewer received, which `LLClientView.cs` 3237-3238 prefixes with `/` for a
  non-modal alert that is not already prefixed and not one of the four special
  forms. `alert_message_is_a_recorded_literal_slash_prefixed` states the rule, so
  the difference between the two columns is witnessed rather than assumed.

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
- **Q771's three, and what they still leave out.** 13a, 13b and 13c are this row's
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
  copy — are `UUID.Random()` and are recorded as relations, with 13b's datagram hex
  and length not recorded at all because the packet is zero-coded
  (`LLClientView.cs` 2917) and its size follows the bytes inside it.
- **Members outside this process.** 527-531 is the same away queue.

The consuming tests are in
`crates/ferroan-region/src/group_notices.rs` (cases 7a, 7b and 8),
`crates/ferroan-region/src/main.rs` (cases 4, 7a and 9, over the region's own circuit
into a seeded groups store),
`crates/ferroan-region/src/group_notice_send/tests.rs` (cases 1-6, 13a, 13b and 13c,
over a seeded store, a real frame and an inventory listener that records every
`METHOD` and body), and `crates/ferroan-client/src/circuit.rs` (cases 10, 32, 33 and
34), each of which reads this file with `include_str!` and holds Ferroan's own answer
against the pin's. The compare is Rust against C# (D150); no Ferroan round trip is
a fixture here.