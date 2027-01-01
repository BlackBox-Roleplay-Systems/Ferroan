## Avatar picker reply packets

`tools/profiles-oracle picker` (Q920, row P6.46) writes
[fixtures/avatar-picker/picker.json](../../../fixtures/avatar-picker/picker.json),
and like `botprofile` it is one of that oracle's three modes whose product is
a datagram rather than a reply body, a grammar or a database row. The difference is
the seam, and it is the whole reason this recording exists. `botprofile`
overrides `LLUDPServer.SendPacket` (687-709), which is `virtual`, and collects
what the override is handed; the picker does not go through `SendPacket` at all.
`LLClientView.SendAvatarPickerReply` (`LLClientView.cs` 3096-3160) hand-writes
the datagram into one `UDPPacketBuffer` — the ten bytes of
`AvatarPickerReplyHeader` (3089-3094) copied at 3102, `m_agentId.ToBytes(data,
10)` at 3103, `QueryID.ToBytes(data, 26)` at 3104 — and hands each buffer to the
three-argument `LLUDPServer.SendUDPPacket` (912-922) at 3110, 3141 and 3158.
That overload is **not virtual** and `LLUDPClient` is sealed (60), so there is
nothing to override, and `AvatarPickerReplyPacket`, which exists in the NuGet
package with ID 28, is never constructed: the pin writes the bytes the packet
class would have written and not the packet. The capture therefore fills
`LLUDPClient.m_packetOutboxes` (156) the way that class's own constructor does at
226-236, one `DoubleLocklessQueue<OutgoingPacket>` per throttle category, which
makes `EnqueueOutgoing` (513-528) answer true for `ThrottleOutPacketType.Task`
(category 4 of 8) and so keeps `SendPacketFinal` (1077) unreached: no socket is
opened, no sequence number is written over bytes 1-4, no ACK block is appended,
no buffer is freed and no `TickCount` is taken. The queues are drained
afterwards in the order they were filled, which is the order the pin sent in, and
every field in the file is read back out of the collected datagram. The drain is
the same read `tools/compressed-split-oracle/Program.cs` 445-465
(`TaskDatagrams`) already makes of those queues; that oracle is a different
recording at a different pin and never calls `SendAvatarPickerReply`, so only the
drain is shared. `PickerCases` builds every object it needs with
`RuntimeHelpers.GetUninitializedObject` and reflection, as the other modes do,
because `LLClientView`'s constructor wants a scene, a circuit code and a socket.
It needs no database, no server, no stdin and no wall clock, and two consecutive
runs produced the same 160742 bytes, SHA-256
`12e7de794d0eae5344a2dd4648fa961aded7add2d8486d239b58e86d7e6b2ddd`.

The pin's split rule is its own and is the reason a Ferroan round trip proves
nothing here. The flush test at 3137 is `pos >= LLUDPServer.MAXPAYLOAD - 120`,
which is 1080 against `MAXPAYLOAD = 1200` (`LLUDPServer.cs` 239), and a flush
that is not the last user's re-arms from a copy of the first **42** bytes with
`pos = 43` and `count = 0` (3142-3151). `crates/ferroan-protocol/src/split.rs`
packs with `TRIGGER_MARGIN = 20` and per-section counts, so the two rules
disagree on where a reply breaks and on what the continuation carries, and only
the recording settles which bytes a C# region actually puts on the wire.
`AvatarPickerReply` is `Unencoded`
(`crates/ferroan-protocol/message_template.msg` 559-575, the declaration at 563),
which is why the file carries no zero-coded form: `Unencoded` is also why the
three-argument overload has no `zerocode` parameter and never reaches `ZeroEncode`
— only the five-argument one at 896-910 does, at 900 — so `zerocoded` is false on
every row and the plain datagram is the whole of it.

Sixteen cases cover the reply's own shapes and its three bounds. The zero-user
case is the early return at 3106-3112, which writes `data[42] = 0` by hand and
fixes `DataLength` at 43, so its datagram is 43 bytes and its record loop never
runs. Eight cover the name write at 3121-3127 and 3128-3134: one ordinary ASCII
pair, an empty first name, an empty last name, both empty (the 18-byte minimum
record that decides how many users fit before the split), a multi-byte pair whose
length bytes are wider than the names are in code units, an astral pair, a name
whose `StringToBytes` array is exactly 255 bytes and one whose array is 256 —
where `(byte)256` at 3122 writes **0** while the guard at 3123 is true and the
`BlockCopy` at 3125 still copies all 256, so the datagram carries a 256-byte name
behind a length byte of zero and every field after it is misaligned. That last
one is recorded as the pin writes it and nothing in the file repairs it;
[TB471](../../tranquillity-bugs/tb471-the-picker-writes-a-name-with-an-uncapped-length-byte.md)
and
[`client.avatar-picker-name-bytes`](../../limits/client.avatar-picker-name-bytes.md)
are where the divergence from it is decided. Three cover NULs in a name — an
embedded one, which the encoder stops at and drops the rest of, a trailing one,
which the count takes out, and a name that is only a NUL, which produces the
empty array. The sixteenth is the bound: a 4100-unit name makes the uncapped
one-argument `StringToBytes` return 4101 bytes, `(byte)4101` is 5, and the
`BlockCopy` at 3125 asks for 4101 bytes at offset 60 of a 4096-byte buffer and
raises `ArgumentException`. The case records the exception text and zero
datagrams, because nothing between the viewer's request and that copy bounds the
name — the flush test runs only *after* a whole record, so it cannot catch a
record that is itself too wide — and the mode catches it and carries on rather
than throwing, which is what keeps the run exit-0.

Three cases are the split. At 27 users of 40-byte records `pos` reaches 1083 on
the 26th, the count byte at 42 is set to 26 at 3139, the datagram goes out at
1083 bytes, `u < users.Count - 1` at 3142 is true so a fresh buffer is taken at
3144 and given nothing but the first 42 bytes at 3146, and the 27th user goes out
alone at 83 bytes with a count of 1 — the file carries `prefix42_hex` on every
datagram and `prefix_matches_first` on every one after the first, all true, which
is the continuation-equality the wire depends on and the part a Ferroan
re-encoder gets wrong most easily. At 26 users the same 26 records fill `pos` to
1083 and the flush block runs on the last index, where 3142 is false: no fresh
buffer, `count` reset to 0 at 3151, the `count > 0` test at 3154 false, and one
datagram and no second. At 300 users of the 18-byte minimum the split fires five
times, at indices 57, 115, 173, 231 and 289, each datagram 1087 bytes with a
count of 58, and the last ten go out through the trailing send at 223 bytes with
a count of 10. That case is also the answer to whether `(byte)count` at 3139 and
3156 can wrap: the largest count byte any datagram in the file carries is **58**,
because 58 eighteen-byte records already put `pos` past 1080 and the split always
fires first, so a 256-user reply is not reachable through this route however
many users are handed to it. Beside the cases the file carries `name_arrays`,
fourteen rows of `Utils.StringToBytes` over the shapes 3121 and 3128 can be handed
— including a lone high surrogate, which throws `IndexOutOfRangeException` — and
`bytes_to_string`, thirteen rows of the inbound `Utils.BytesToString` at
`LLClientView.cs` 9535 over the `Data.Name` field shapes a viewer can put in one,
so the two directions read against each other. `overloads` names every public
static signature the package declares under either name, sorted, because the
package carries a bounded two-argument `StringToBytes` the picker does not call
and a citation has to say which one it means.

What the recording does not witness is as much as what it does. Every
`sequence_number` is 0 and every `sequence_hex` is `00000000`, because those four
bytes are `SendPacketFinal`'s to write and that method is never reached here; on a
real region they carry the client's own counter, and a Ferroan implementation
compared against this file is compared against the pin's bytes and not against a
region's. Nothing is zero-coded, nothing is socketed and nothing is throttled:
`unacked_method_assigned` is true on every row because the header's flags byte is
`Helpers.MSG_RELIABLE` (64) and 917-918 assigns the resend delegate, and the
delegate is recorded as assigned and never run. Nor does the file witness the
search that produces the user list. `UserManagementModule.HandleAvatarPickerRequest`
(240-247) calls `GetUserData(query, 500, 1)` and hands the answer to
`SendAvatarPickerReply`; this recording calls `SendAvatarPickerReply` directly
with a list the oracle builds, so row order, the prefix match, deduplication, the
account service's three disagreeing backends and the `m_userCacheByID` leg are
all outside it, and
[`region.avatar-picker-rows`](../../limits/region.avatar-picker-rows.md) is where
those are recorded instead. Every id, name and address is invented by
`PickerCases.cs` and names nobody: the viewer is the nil-ish id `botprofile` uses,
the query and user ids are counter-filled placeholders in three distinct blocks,
and the endpoint is the RFC 5737 documentation address `192.0.2.7:54616`.

Three readers hold it, and none restates a row.
`recording()` in `crates/ferroan-client/src/circuit_avatar_picker.rs` 476
`include_str!`s the file, and the seven tests beside it compare a Ferroan datagram
against the rows: the header, the flags, the empty extra block and the body of
every case the pin answered; the empty list as one short datagram and not the tail
of an empty loop; the two flush offsets against the recording's own figures;
`name-array-256-count-wraps` as a cut and not a match; `name-wider-than-the-buffer`
as a refusal and not a match; and the fourteen `name_arrays` between them, ten
matched, two cut and two witness-only, the three counts required to add up to the
fixture's own. `picker_recording()` in `crates/ferroan-region/src/main.rs` 5508
does the same on the route side: a real (26) over a real socket through the real
circuit and dispatch, the (28) required byte for byte on the socket that asked.
`the_name_array_count_is_the_one_the_pinned_encoder_allocated_for` in
`crates/ferroan-protocol/src/tests.rs` 307 reads the file off the filesystem rather
than `include_str!`ing it, and takes the count rule over the twelve rows a Rust
`String` can hold an input for.

What those settle is the (28)'s bytes, the name field's width under
[`client.avatar-picker-name-bytes`](../../limits/client.avatar-picker-name-bytes.md)
and the count rule beside it. What they do not settle is everything above them:
how many searches one circuit may have out
([`client.avatar-pickers`](../../limits/client.avatar-pickers.md)), the 256-datagram
backstop, the sequence numbers, the socket, the throttle and the search itself all
stay where the two paragraphs above put them. Regenerate the file from the
repository root with the build command at the top of
[tools/profiles-oracle/README.md](../../../tools/profiles-oracle/README.md) and
then

```sh
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll picker \
  > fixtures/avatar-picker/picker.json
```

The mode takes no arguments and the `pin` it writes is measured, not recorded: the
project binds the reference root it compiled against into the assembly as
`FerroanRef` metadata, `PickerCases.MeasuredPin` reads it back, runs
`git rev-parse HEAD` on that checkout, requires it to equal the revision
[docs/REFERENCES.md](../../REFERENCES.md) lists for the `OpenSim-Tranquillity`
row through `ReferencePins.Revision`, and requires `git status --porcelain` to be
empty, so a pin move, a dirty checkout or a build against the wrong revision fails
the run rather than write a revision it did not run against. There is no `verify`
counterpart the way `tools/compressed-split-oracle` has `generate|verify` against
a digest: this mode is generate-only, the fixture is checked by re-running it and
comparing, and the sha256 above is a check a reader can run rather than one the
oracle runs for them. [docs/found/Q920.md](../../found/Q920.md) records the rest
of what the two doors do and what this item did not build.