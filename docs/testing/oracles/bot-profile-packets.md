## Bot profile packets

`tools/profiles-oracle botprofile` (Q885, row P5.47d) writes
[fixtures/profiles/botprofile.json](../../../fixtures/profiles/botprofile.json),
and it is the only mode of that oracle whose product is a *packet* rather than a
reply body, a grammar or a database row. It builds the pinned
`UserProfileModule`, a scene holding the eight presences its cases need and the
pinned `LLClientView`, whose `LLUDPServer.SendPacket` (687-709) a capture
overrides and collects, runs `RequestAvatarProperties` (`UserProfileModule.cs`
1629) once per case and records the two datagrams the NPC arm (1647-1655) raises
— `AvatarPropertiesReply` (171) and `AvatarInterestsReply` (172) — each in the
plain and the zero-coded form the sender can write, with `plain_len` and
`zero_len` the two lengths `Wire` (`BotProfileCases.cs` 357-371) measured by
serialising the collected packet itself: `packet.ToBytes()` (705) for the plain
form, and the zero coder over it — the capture calls OpenMetaverse's
`Helpers.ZeroEncode`, the pin's send path its own `LLUDPServer.ZeroEncode`,
declared at 711 and called at 777 inside `SendPacketData`'s zerocode branch. No
length in the file is one the final send reported, because `SendPacketFinal`
(1077) is never reached here — the override replaces `SendPacket` whole, so
neither `ToBytes` at 705 nor `SendPacketData` at 706 runs, and `SendPacketFinal`
is what 828 inside `SendPacketData` calls when the client's own outgoing queue
refuses the packet. The capture's seam is therefore `OutPacket`'s hand-off
(`LLClientView.cs` 12970), and every field is read back out of the datagram by
name. It needs no
database, no server, no stdin and no wall clock: `BornMs` is a fixed constant, so
a fresh run is a whole-file compare and both this file and `conv.json` were
re-run byte-identical after `BotProfileCases.cs` joined the project.

Four cases are root NPCs the arm answers — one with text and a picture, one with
neither, one whose text runs 300 units past the 255-unit cut `NPCAvatar`'s setter
applies, and one of 200 two-byte characters followed by 100 one-byte ones. The
cut keeps the first 255 of those 300 units, which is the 200 two-byte characters
and 55 one-byte ones the file records as `about_kept`: 455 UTF-8 bytes
(`about_kept_bytes`). The setter's bound is 255 code units and a code unit carries
at most three of them, so the longest text the arm can hold is 765 bytes — the
`the-arm-s-longest` cut row measures the two-byte fill of it at 510 — and the
1024-byte field `LLClientView.cs` 3387 writes `AboutText` through holds all of it
with room for the terminator. The other four are controls that send nothing: a
zero id, a child presence, a presence that is not a bot and no presence at all.
Three of those four record `threw: NullReferenceException`, and all three throws
are one and the same thing — the probe's harness and not the pin's behaviour.
None of them dereferences a null `FindPresence` answer: the NPC arm's two tests
are `p is not null` and `p.IsNPC` (1648, with `FindPresence` at 1957-1964), so a
null presence and a presence that is not a bot each fall past the arm rather than
crash in it, and all three go on to the profile-service path and reach
`m_userManagementModule.IsLocalGridUser` (1708) with the module the probe never
sets. What their empty captures establish is therefore only that the NPC arm
emitted neither reply, and that is all a control witnesses — not that the pin
throws for a real user. The zero id is the one stopped by the pin's own early
return (1631-1636), with the bot in the presence graph beside it. Beside the eight
scenarios the file carries `cuts`, seven rows of `Utils.StringToBytes` at the two
widths this route uses and the longest text the arm can hold, and `born`, six
instants with the `en-US` text `DateTime.UtcNow.ToString()` answers for each under
the culture the region installs (`ProcessSetupService.cs` 31-35) — including the
U+202F the general form puts before `AM` and `PM`, which is why
`crates/ferroan-scene/src/npc.rs` formats the birth text itself rather than
reaching for `ferroan_services::griduser::wire::en_us_general`, which is
test-only and writes a plain space.

Three crates read the file through `include_str!` — one of them in each — and
none reads it back through Ferroan's own encoder.
`the_two_replies_are_the_recorded_bytes_for_every_bot_case`
in `crates/ferroan-client/src/circuit_avatar_properties.rs` is the packet half:
it builds both replies for all four answering scenarios and compares the whole
datagram, header and zero-coding included, against the recording, and
`the_text_widths_this_route_uses_are_the_recorded_ones` and
`the_birth_text_goes_through_the_256_width_unchanged` bind the two
`StringToBytes` widths and the six birth texts to the `cuts` and `born` arrays.
`a_169_for_a_bot_answers_both_packets_to_the_viewer_that_asked` in
`crates/ferroan-region/src/main.rs` is the route half: it seats a real viewer and
a bystander, sends the (169) through the production route, and compares both
datagrams against the same recording — the (172) whole from its `AgentData` on,
and the (171) on both sides of its birth field. The field is the one the route
test does not compare, and the reason is circularity and not care: its expected
bytes would have to come from the production lookup it is testing, so a lookup
that answered the wrong text for every bot would move the expectation with it and
leave the test green. The birth field is therefore pinned three times and none of
them circularly — `born_text` in `crates/ferroan-scene/src/npc.rs` against
all six `born` rows, its cut by the client's width test, and
`the_profile_lookup_returns_the_recorded_birth_text_of_the_bots_own_instant` in
`crates/ferroan-scene/src/frame/tests/avatar_properties.rs`, which seats a bot and
gives it each of the six recorded instants in turn, requiring the lookup itself to
answer the recording's text for it. That third test is also what says the pin's
stored string and Ferroan's formatted instant are the same text, the pin storing
the formatted string at create (`NPCModule.cs` 179, 232) where Ferroan stores the
instant and formats it at read. The route test compares the field's two
neighbours byte for byte rather than the field itself, runs the four controls
first while a quiet socket still means something, and ends with the bystander's
socket required to hear nothing.
[docs/found/Q885.md](../../found/Q885.md) records the parts of the handler with no
counterpart here and why each is a decision.