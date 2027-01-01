### The two group-role read doors

Q763 (P5.25) gives a group's role list and its (role, member) pairs their two
doors and nothing else: a viewer's group panel asks for the roles through (371)
and gets one (372), and asks for the pairs through (373) and gets (374)s in
blocks of 32. Both are answered from the groups connector and neither from the
frame. The row's other closures — create, update and delete, the powers `ulong`
stored as sent, `AgentDataUpdate` to the actor and to a member who is in the
region, and the create failure's alert — are the write doors, and they are not
ported here; [docs/found/Q763.md](../../../docs/found/Q763.md) names what blocks
them, which is a per-agent push the frame does not carry. `GroupTitleUpdate`
(377) is [P5.24a's](groups-requests-q758.md) and is not this row's either.

**The two bridges.** `src/group_bridge.rs`'s `group_role_data` and
`group_role_members` join Q758's five and Q762's `group_members` with the same
shape: `SceneAnswer::wait`, and `SceneReply::Missing` before the spawn when
`GroupsClient::registered()` is false. The pin's two handlers return at their
`m_GroupsModule is null` test and send nothing (`LLClientView.cs` 11989-11990
and 12026-12027), so `Missing` is that shape and not a refusal — the module's
absence is the region's answer and the circuit sends nothing on it.
`circuit_dispatch.rs` routes both calls beside the five above and `scene_call.rs`
keeps the match exhaustive, its one `Missing` arm now carrying nine alternatives.

**What each door reads.** The (371) passes the packet's one group id and the
requester's own id as text to `GroupsModule.GroupRoleDataRequest`
(`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 866-873), which delegates to
`GetGroupRoles` (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs`
466-470) and on to `_GetGroupRoles` (1074-1097): one row per stored role, each
carrying its `Description` (1086), its `RoleMemberCount` (1087), its `Name`,
`Powers` and `Title`. The (373) asks the same service for `GetGroupRoleMembers`
(472-482), which tests whether the requester is a member (477-479) and, when the
requester is not, keeps only the roles whose powers carry
`GroupPowers.MemberVisible` (`1 << 47`) at 1111-1112 and skips every pair whose
role is not among them at 1121-1126. That narrowing is the service's and not this
crate's — `ferroan-services`'s `group_role_members` (`src/groups/service.rs` 604)
reproduces both halves through `retain_visible` (2243) — while the uuid narrowing
of each returned principal is the bridge's, through `groups::member_agent_id`
(`src/groups.rs` 3256): Q762's rule and the same one both connectors apply
through `ForeignImporter.ConvertGroupRoleMembersData`
(`Addons/OpenSim.Addons.Groups/ForeignImporter.cs` 59-70), which keeps only the
uuid of `Util.ParseUniversalUserIdentifier` and answers `Uuid::nil()` for a text
it refuses.

**Neither count is a block size, and the two doors answer an empty list in
opposite ways.** `RoleCount` (12003) and `TotalPairs` (12049) are the whole
list's length written into every packet, each read once before the loop, so both
bridges answer the whole list and the circuit does the cutting: the (372) in one
packet, because 12021's `OutPacket` sits outside the loop at 12006, and the (374)
32 pairs at a time, 12039-12040. A group with no roles still answers one (372)
with `RoleCount` zero; a group with no pairs answers **no packet at all**,
12036's `while (mappings.Count > 0)` never having run. The (366) is the second
shape and the (375) the first, so the two pairs of doors do not agree with each
other and a viewer waiting for a packet is never told which it got. Both shapes
are in the recording and both circuit arms are written from them and not from a
rule.

**Local and Remote show the same replies.** `GroupsClient::group_roles` and
`group_role_members` (`src/groups.rs` 771 and 791) answer the way the row's other
reads do: a `Source::Remote` connector is called with the requester's text id, a
`Source::Local` one reads the store through the same service the region's own
groups module would, and `Source::PendingLocal` answers `not_opened()` rather
than an empty list, so a region whose connector has not opened does not hand a
viewer a group nobody read. The visibility narrowing is applied by both sources
and the uuid narrowing by the bridge above them, so the two show the same
replies, which is the half of the row's contract this hand-in carries.

**Bounds.** The (371) carries no bound of its own: one packet holds every role,
its three text fields are cut at the pin's own 255 and 1024 bytes before they are
measured, and the message the circuit builds is the one
[udp.split-datagrams](../../../docs/limits/udp.split-datagrams.md) already
bounds. The (373) carries [udp.group-role-member-hold](../../../docs/limits/udp.group-role-member-hold.md),
100,000 pairs held per circuit **across every waiting list** and never a cap on
one list, sharing one queue, one policy and one configured figure with the (367)'s
[udp.group-member-hold](../../../docs/limits/udp.group-member-hold.md) in
`State::take_member_blocks`; the two lists differ in the block they cut and in the
id the readout names, so a readout says which request waited. Both requests join
[client.group-requests](../../../docs/limits/client.group-requests.md) at eight
bridges in flight per circuit, an unchanged bound whose C# column this row
completes: it had enumerated the registrations Q758 and Q762 added inside the
block and not these two, and now runs to the pin's own list, 8680-8685, these two
being its last.

**What witnesses it.** On the client,
`every_recorded_role_case_leaves_as_the_pins_datagram` replays the
[25 recorded cases](../../../fixtures/group-roles/README.md) through
`State::send_group_role_data` and `send_group_role_members` and compares each
queued datagram whole against the bytes the pinned C# wrote, beside the packet
count, the echoed ids, both counts and every field of every block;
`a_large_role_member_list_loses_no_block_to_the_task_outbox` answers a 40,001-pair
list and requires all 1,251 blocks to leave, the last of them one pair rather
than a full block. On the region,
`the_role_data_bridge_answers_the_roles_of_the_group_the_packet_named` and
`the_role_members_bridge_asks_the_connector_for_the_requester_and_the_group` read
their expectations off `fixtures/group-memberships/seed.sql` and not off
Ferroan's answer, and the second is the door where the requester is observable:
an unseated principal reads nothing from a group no role of which is visible,
while a seated one reads that group's three pairs, and a second group's one pair
says the bridge passed the packet's group and not an id it was given.
`the_two_role_arms_pass_the_packet_s_group_as_their_third_argument` and
`a_region_with_no_connector_answers_missing_for_the_two_role_requests` hold the
routing and the `Missing` shape.

**One divergence.** One length byte describes `Description`, and the pin fills it
through `Util.StringToBytes1024` (`Util.cs` 2913-2916), whose two-argument
overload cuts at 1023 bytes and appends a NUL, so the payload runs to 1024
bytes in front of a byte that holds only `payload & 0xFF`. That byte is honest up
to 254 bytes of text — 255 payload bytes — and wrong from 255 on: a 312-byte
description was measured leaving as 313 payload bytes under a length of 57, as
[TB298](../../../docs/tranquillity-bugs/tb298-utils-stringtobytes-in-its.md) gives
the same overload's threshold in UTF-8 bytes at its other call site.
`Writer::var1` clamps at 255 and cuts, so Ferroan's packet is the shorter one from
there and `Powers` and `Members` land where the pin's reader does not look for
them. [TB481](../../../docs/tranquillity-bugs/tb481-a-role-description-longer-than-its-one-length-byte.md)
records both measured packets; the recording stops at 254 rather than carry an
exception inside a byte-for-byte compare, and no bound of this row's own follows
from it, the cut belonging to the protocol crate and not to the row.