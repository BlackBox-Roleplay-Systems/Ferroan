# Group members recording

`observations.json` is the complete recorded output of [tools/group-members-oracle](../../tools/group-members-oracle/README.md): a group's member list read through both of the pin's own doors, fifteen (366)/(367) packet cases and thirty-one `GroupMemberData` cap cases, each carrying the exact bytes Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` wrote and beside them the rows the case fed and the module calls it received. `cargo xtask group-members members-generate` rewrites it, `members-verify` rebuilds the oracle and requires the same document byte for byte, so a pin move moves the fixture instead of passing quietly. No region, store, group service or listener starts, and no Ferroan round trip is in the fixture.

| File | Backend |
| --- | --- |
| [observations.json](observations.json) | In process: the pinned `LLClientView` over a `FixtureScene` and a recording `DispatchProxy` client, and the pinned `BunchOfCaps.GroupMemberData` over an instance carrying only the two private fields it reads; 15 packet cases and 31 cap cases (Q762) |

Top level: `tool` and `sources` (the eight pin files the recording was read against, recorded so a reader can re-check every citation without opening the checkout), `revision` (the 40-digit pin the tool was handed by the runner), the four rig ids, and the two case lists. The ids are fixed constants — agent `00000000-0000-4000-8000-000000000762`, session `…0763`, group `…0765`, the second group `…0766`, member rows from `0x7700` upward and role rows from `0x7800` upward — none minted per run, so two generations agree byte for byte. The fixture carries no timestamp, hostname, username or path.

Every hex in the file is uppercase and separator-free. A row's `agent_powers` and a role's `powers` are **decimal strings** and not numbers, because both are the pin's `ulong` and a JSON number cannot hold the full 64 bits: `powers-hex-form`'s last member carries `18446744073709551615`. `null` is a value the service really produces — a member whose selected role is not a visible one carries a null `Title`, and one whose grid-user row is missing carries a null `OnlineStatus` — so null, the empty string and a bare NUL are three distinct rows and not one.

## The viewer's door

The call chain the recording stands in for: `LLClientView.ProcessInPacket` (12990) dispatches through `ProcessPacketMethod` (777-810) onto the client's own `JobEngine`, because the registration at 8683 marks `HandleGroupMembersRequest` (11941-11985) async; the handler asks the region's `IGroupsModule.GroupMembersRequest` (11948) and walks the answer in blocks of 25 (`if (blockCount > 25) blockCount = 25;`, 11955-11956), building one (367) per block and sending each on `ThrottleOutPacketType.Task` (11983). What went out is read from `TestLLUDPServer.PacketsSent` and `CategoriesSent` (45-67) and serialised by `Harness.Wire`, the pin's own `ZeroEncode` taken through the send path's two rules.

Row keys: `case`; `module`, whether a groups module was registered on the scene before the view was built (`LLClientView` reads it once, in its constructor at 529, into a readonly field at 335, so no later registration can reach it); `in`, the whole (366) datagram as the pin's own packet serialises it — `Harness.Wire`'s first branch, because the request carries no zerocode flag, so the bytes start `40 00 00 00 00 00` (reliable, sequence zero, no extra header) then `FF FF 01 6E` for `MsgId::Low(366)`; `members` and `roles`, the rows the stub answered; `calls`, every module call in order, as `GroupMembersRequest:<uuid>` or `GroupRoleDataRequest:<uuid>`; and `sent`, one entry per packet the pin wrote.

A `sent` entry's keys: `type` (65903, the (367)), `name` (`GroupMembersReply`), `category` (4, `ThrottleOutPacketType.Task` at `ThrottleOutPacketType.cs` 43), `mtu` (1400), `length` and `bytes`. **`length` is the header plus the uncoded message and is not the datagram's size**: OpenMetaverse's `Packet.Length` counts the plain payload, and zero-coding shrinks the datagram while leaving that length alone. `one-member`'s recorded 113 is a 107-byte plain message that reaches the wire as an 89-byte datagram with an 83-byte coded payload, and `exactly-25`'s 1225 is an 858-byte datagram. A reader who compares `length` against the byte count of `bytes` will read the recording as broken, and it is not.

The cases, in order:

- `no-module` — the handler's only refusal, `m_GroupsModule is null` (11943-11944): no packet and no call, because the field was never set.
- `no-members` — the module answers an empty list, `members.Count` is zero (11950), the `while` at 11952 never runs and **nothing is sent**: there is no (367) carrying a zero `MemberCount`. The call is recorded, so the row shows the handler asked and then had nothing to walk.
- `one-member` — the `Rich` row, every field set to something that is not its default: contribution 1536, status `12/31/2026`, powers `0x0000_00FF_FFFF_FFFF`, title `Founder`, owner. 113 bytes.
- `exactly-25`, `twenty-six`, `fifty-one` — the boundary the row closes on, on both sides of it and once past it: one packet (1225), two (1225 then 108) and three (1225, 1224, 115). The first block is 1225 in all three because `Crowd` builds its rows by index, so the first 25 are the same rows in each case and the one field that differs — `IsOwner`, on the last row — is a fixed-size `BOOL`; the tail carries the remainder.
- `null-title-and-status`, `empty-title-and-status`, `nul-title`, `long-title` — the member's two text fields, both through `Util.StringToBytes256`'s live overload (`Util.cs` 2880-2883, whose `params` neighbour at 2866 sits inside a block comment at 2864-2870 and is not compiled) and so through the package's `Utils.StringToBytes(str, 255)` at 2882. The first three leave **byte-identical packets**, a `length` of 94 each: a null title never reaches the call — 11979 substitutes an empty array — a null status does, and all three spellings cost the packet nothing, which the wrapper's own doc comments at 2875 and 2876 deny. The rule is not new here: Q661 called the package's conversion directly and recorded `empty` and `nul-only` both at zero bytes ([../alert-bytes/str2bytes.txt](../alert-bytes/str2bytes.txt)), and these three rows confirm the same answers end to end through the (367). `long-title` puts 300 characters through each field and comes back at 604, every field having been cut to 255 bytes — 254 content plus the terminator, the saturation Q661 recorded as `a300`.
- `owner-and-wide-powers` — three rows: `ulong.MaxValue` and the owner flag, a value past 32 bits (`(1 << 40) | 0x2A`) and not the owner, and powers zero and the owner. The flag is a `BOOL` field and not a byte the packet's own zerocoding touches.
- `date-and-unknown-status` — what the service writes into `OnlineStatus` (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs` 363, 369): `Online` for an online agent, the word `unknown` for a zero login and `Util.ToDateTime(unixtime).ToString("MM/dd/yyyy")` otherwise. The field is bytes and not a date, so the three rows carry `unknown`, a `MM/dd/yyyy` date and a longer date-with-time string; `Online` needs a grid-user row and is the one spelling not carried.
- `zero-group-request` — a zero group id in the request is answered like any other: the handler passes it straight to the module (11948) and tests nothing, and the `calls` row carries the zero id.
- `echoed-request-id` — the request's own ids: `AgentData.AgentID` is the *client's* (11964) and not any member's, `GroupData.GroupID` is the request's (11965) and `GroupData.RequestID` is the request's echoed back (11966). This case's request id is `…0767`, distinct from every other case's, so the bytes prove the echo and not a constant.
- `powers-across-the-seam` — 26 rows whose powers differ row to row, so the `U64` field's encoding is recorded at the seam the loop cuts (1225 then 108).

## The service's door

The call chain: `BunchOfCaps.GroupMemberData` (2167-2321) is called directly on an instance carrying the two private fields it reads and nothing else — its constructor is not run and cannot be, because it reads three services and then registers every cap of the class. The handler reads the method (2169), the module (2180), the presence (2184) and four flags off it (2185, 2188), the body (2196), `m_AgentID` (2298) and the controlling client's `ActiveGroupId` (2191, 2210), asks the module twice (2215, 2219) and writes the status (2171, 2200, 2306, 2320) and the `RawBuffer` (2305, 2319). It sets **no content type on any path**.

Row keys: `case`; `method`; `module`; `presence`, `null` where the row has no presence and otherwise the five flags the guard reads — `child`, `deleted`, `in_transit`, `in_local_transit` and `active_group`; `body`, uppercase hex, `-` where the request carries no body at all and `''` where it carries an empty one, two different requests; `members` and `roles`, the rows the stub answers; `members_null` and `roles_null`, the two flags that make a stub answer `null` rather than an empty list, recorded beside the rows and not read off them because 2216 and 2220 refuse both the same way; `status` and `status_set`; `content_type_set` and `content_type`; `default_content_type`, `HttpResponse.DefaultContentType` read out of the pinned assembly by reflection; `raw_buffer` and `raw_text`, the same bytes in hex and as UTF-8, both `-` on the five rows that write none; and `calls`.

`content_type` is `null` and `content_type_set` is `false` on **all thirty-one rows**, and `default_content_type` is `text/html;charset=UTF-8` on all thirty-one: that is what the HTTP layer would have written, and a fixture that invented one would record a header the pin does not send.

The document is one LLSD map with six keys, in this order: `group_id`, `agent_id`, `member_count`, `defaults`, `titles`, `members`. An empty document is 294 bytes and writes `<map></map>` and `<array></array>` and not self-closing tags. `group_id` is `UUID.Zero` (2176) on the **eight** rows that break before 2208 assigns it, the active group's on `group-id-zero-and-active`, the request's on the other **seventeen**, and the five rows answering 404 or 400 leave the loop before it assigns anything and carry no `group_id` key at all — 5 + 8 + 1 + 17 = 31. `member_count` is the member list's length (2223, 2299) and not the number of titles or of keys. Inside `members`, each key is the agent id (2287) and each value a map whose five conditional keys appear in insertion order — `last_login`, `powers`, `title`, `owner`, `donated_square_meters` (2271-2285) — and only when the rule at their line lets them. **`title` is an integer index into `titles` and not the title's text**, and the `value != 0` test at 2277 and 2280 drops the array's first entry, so a member holding the first title carries no key at all. `powers` is uppercase hex and is omitted when it equals `default_powers`; `owner` is the **string** `true`; the member keys come out in the order the service answered them and are not sorted.

The cases, in order.

The method and the body:

- `get-is-404`, `put-is-404`, `delete-is-404` — the one refusal that is a refusal: a non-POST answers 404 (2171) and returns before the loop (2169-2173), so no body is read, no document is written and no call is made. The first two carry a well-formed body that is never parsed; the third carries none.
- `bad-llsd-is-400` — the only `return` inside the loop (2198-2202): the body is not LLSD XML and the cast at 2196 throws into the catch.
- `empty-body-is-400` — an empty body is the same answer, and `body` is `''` and not `-` to say the two requests apart.

The guard chain, whose eight rows all answer 200 with the empty document:

- `no-module` — `RequestModuleInterface<IGroupsModule>` is null (2180-2182), the break before the module is used.
- `no-presence` — `TryGetScenePresence` answers nothing (2184-2186).
- `child-agent`, `deleted-presence` — the two flags inside 2185's test, each alone.
- `in-transit` — `sp.IsInTransit && !sp.IsInLocalTransit` (2188-2189) with both flags set the one way. **Ferroan reproduces this row now**: the frame's `Avatar` holds both words, `Seat` carries both, and the circuit raises them from the destination base region's `RegionLocY`, so a mid-crossing agent is answered the way the pin answers it and the row is compared byte for byte. It sat on the replay's `NOT_REPRODUCED` table until that guard's third leg was ported, and the one corner of the guard still a departure is the varregion landing offset — the pin reads the destination region *object*'s flag and Ferroan decodes the handle's own `y` — which [docs/found/Q762.md](../../docs/found/Q762.md) records.
- `local-transit-is-answered` — the same two flags the other way, and 2188's test is false, so a local crossing is answered like a seated agent: the full document, and both module calls recorded.

The group id:

- `group-id-missing` — an empty map, so 2205's `TryGetValue` fails and `groupID` stays zero.
- `group-id-not-a-uuid` — a `group_id` that is text, which 2205's `is not OSDUUID` test rejects.
- `group-id-zero-and-no-active` — a zero id and a zero active group: 2209-2213 falls back and breaks. The rows fed to the stub are non-empty, so the document is empty because of the id and not because there was nothing to answer with.
- `group-id-zero-and-active` — the same request with `active_group` set to `…0766`: the fallback resolves, both calls carry `…0766`, and the document's `group_id` is `…0766`.

The two list reads:

- `roles-null`, `roles-empty` — 2216-2217 refuses a null and an empty role list alike, and the document carries the **resolved** group id because `groupID` was assigned at 2208 before either read. Only the first call is recorded: the second is never reached.
- `members-null`, `members-empty` — 2220-2221 the same on the member list, with both calls recorded.

The titles tally:

- `titles-in-members-desc-order` — "titles in members-desc order" (the row): three roles with 3, 1 and 2 members and a distinct title each, so `roles.Sort(CompareRolesByMembersDesc)` (2229) over `-(x.Members.CompareTo(y.Members))` (2085-2088) moves the array's order and the indices together: `Member`, `Founder`, `Officer`, and the members' titles land on indices 0, 1 and 2 with the 0 dropped.
- `titles-tie` — the comparator does not decide a tie: three roles of equal member count come out in the order .NET's unstable introsort happened to produce, `Z`, `A`, `M`, which is the input order here. Measured rather than argued about, and Ferroan's stable sort agrees on this row with nothing guaranteeing it agrees elsewhere.
- `null-and-empty-title-fold` — a null role title and an empty one fold onto the same `string.Empty` key (2238-2250), so two roles contribute **one** array entry, the empty string, at index 0; every member's title lookup then returns 0 and no member carries a `title` key.
- `title-index-zero-is-omitted` — `value != 0` (2277, 2280) on its own: two roles, the array's first title held by one member and the second by the other, and the bytes show one map with no `title` key and one with `<integer>1</integer>`.

The powers:

- `powers-deduplicated` — "powers deduplicated" (the row): the tally at 2235-2236 counts roles and not members, and two roles of one powers value tie two of another, so 2260's strict `>` keeps the one the sorted roles reached first (`0x2A`, written `2A`). The four members answer two spellings of one rule — two carry `powers` `1` and two carry no key — and their titles land on indices 3, 2, 1 and 0, so the entry 2277 drops is measured beside the three it keeps.
- `default-powers-tie` — two powers values with an equal count and one member each: the first inserted wins the tie, `AA`, and the insertion order is the sorted-roles order, which is why this case also fixes the tie. Its first member's map is empty, every rule having dropped a key.
- `powers-hex-form` — `ToString("X")` (2274, 2292): uppercase, no padding and no `0x`, across a member whose powers are zero and written `0`, the default `1F`, and a member whose powers are the full 64 bits, `FFFFFFFFFFFFFFFF`. The default is 31 and not 0 because the three roles each carry a distinct value and 2260's strict `>` keeps the first inserted.

The member map and the document:

- `conditional-keys` — the three conditional keys each present and each absent: `last_login` off a non-empty `OnlineStatus` (2271-2272), `owner` off `IsOwner` (2282-2283) and `donated_square_meters` off a non-zero contribution (2284-2285), the last of them negative at -25. `powers` is in all four rows because none carries the default `2`; `title` is in the first two only, the two Founder rows holding the array's first title.
- `empty-member-map` — every rule dropping a key at once: `powers` equal to the default, `title` at index zero, an empty `OnlineStatus`, not the owner and no contribution. The member's map is `<map></map>` and is still keyed by the agent id (2287) — the key, not the value, is what the viewer reads it back by — and `default_powers` is then written `0` rather than omitted (2292).
- `member-count-is-the-list` — 30 members, one role and one title: `member_count` is 30 (2223, 2299) and not the number of titles or of keys, the largest document in the recording at 6239 bytes.
- `member-key-order` — three members handed over in an order that is neither sorted nor the order the roles came in, `…7709`, `…7702`, `…7707`, and the reply's keys in that same order. `OSDMap` serialises in insertion order, so Ferroan must not sort them.

## What consumes it

`crates/ferroan-client/src/circuit_groups.rs` reads the file with `include_str!`: `every_recorded_packet_case_leaves_as_the_pins_datagram` replays all fifteen cases through `State::send_group_members` and compares each queued packet's whole datagram against the recorded `bytes`, beside the packet count, the block count, the pin's own `length`, the message name and `MemberCount`. Each case's group and request ids are decoded out of its own recorded `in`, so a reply that echoed the wrong one cannot pass. `crates/ferroan-region/src/group_member_data.rs` replays the cap rows through the real handler over a stub connector and compares the status, the content type and the whole body, all thirty-one byte for byte; the table that used to hold one of them out is gone with the leg it named, which is ported now (see `in-transit` above).

Ordinary CI runs only the Rust tests. The oracle is not started by `cargo xtask check` and the fixture is not regenerated by it, but both tests embed it at compile time, so a change to it is a change to the test target.