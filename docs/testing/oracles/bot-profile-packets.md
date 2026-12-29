## Bot profile packets

`tools/profiles-oracle botprofile` (Q885, row P5.47d) writes
[fixtures/profiles/botprofile.json](../../../fixtures/profiles/botprofile.json),
and it is the only mode of that oracle whose product is a *packet* rather than a
reply body, a grammar or a database row. It builds the pinned
`UserProfileModule`, a scene holding the eight presences its cases need and the
pinned `LLClientView` whose `SendPacketFinal` a capture collects, runs
`RequestAvatarProperties` (`UserProfileModule.cs` 1629) once per case and records
the two datagrams the NPC arm (1647-1655) raises — `AvatarPropertiesReply` (171)
and `AvatarInterestsReply` (172) — each in the plain and the zero-coded form the
sender can write, with `plain_len` and `zero_len` the length `SendPacketFinal`
reported, and every field read back out of the datagram by name. It needs no
database, no server, no stdin and no wall clock: `BornMs` is a fixed constant, so
a fresh run is a whole-file compare and both this file and `conv.json` were
re-run byte-identical after `BotProfileCases.cs` joined the project.

Four cases are root NPCs the arm answers — one with text and a picture, one with
neither, one whose text runs 300 units past the 255-unit cut `NPCAvatar`'s setter
applies, and one of 200 two-byte characters followed by 100 one-byte ones, which
is 455 UTF-8 bytes inside the 510 the setter's unit bound allows and past the
255 width the sender would otherwise cut at. The other four are controls that
send nothing: a zero id, a child presence, a presence that is not a bot and no
presence at all. Three of those four record `threw:
NullReferenceException`, and the throw is the probe's harness rather than the
pin's behaviour — `presence-not-an-npc` reaches
`m_userManagementModule.IsLocalGridUser` (1708) with the module the probe never
sets, and `child-presence` and `no-presence` dereference the null `FindPresence`
answers (1956-1963) — so what a control witnesses is that nothing reaches the
wire, not that the pin throws for a real user. The zero id is the one stopped by
the pin's own early return (1631-1636), with the bot in the presence graph beside
it. Beside the eight scenarios the file carries `cuts`, seven rows of
`Utils.StringToBytes` at the two widths this route uses and the longest text the
arm can hold, and `born`, six instants with the `en-US` text
`DateTime.UtcNow.ToString()` answers for each under the culture the region
installs (`ProcessSetupService.cs` 31-35) — including the U+202F the general
form puts before `AM` and `PM`, which is why `crates/ferroan-scene/src/npc.rs`
formats the birth text itself rather than reaching for
`ferroan_services::griduser::wire::en_us_general`, which is test-only and writes
a plain space.

Two tests read the file through `include_str!` and neither reads it back through
Ferroan's own encoder. `the_two_replies_are_the_recorded_bytes_for_every_bot_case`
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
and the (171) on both sides of its birth field, which is the one field the route
cannot reproduce because the pin stores the formatted string at create
(`NPCModule.cs` 179, 232) where Ferroan stores the instant and formats it at
read. The birth field's formatter is therefore pinned by `npc.rs` against the
`born` rows and its cut by the client's width test, and the route test compares
the field's two neighbours byte for byte rather than the field itself. The four
controls run first in that test, while a quiet socket still means something, and
the bystander's socket is required to hear nothing at the end.
[docs/found/Q885.md](../../found/Q885.md) records the three parts of the handler
with no counterpart here and why each is a decision.