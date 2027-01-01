## Userinfo packets

`tools/profiles-oracle userinfo` (Q921, row P5.120) writes
[fixtures/profiles/userinfo.json](../../../fixtures/profiles/userinfo.json). It is
the second of the two modes whose product is a *packet* rather than a reply
body, a grammar or a database row — `picker` is a third and records datagrams,
with no packet object — and the cheaper of them: `SendUserInfoReply`
(`LLClientView.cs` 4453-4468 at Pin10 `7dbaf74dd6`) is a public instance method
that reads two things off the client and nothing else — `m_agentId` at 4457 and
`m_udpServer`, which `OutPacket` (12895) reaches — so unlike `botprofile` the probe
needs no scene, no presence graph, no `UserProfileModule` and no database. An
`LLClientView` made without its constructor, with those two fields set and read
back, is the whole harness. The capture overrides `LLUDPServer.SendPacket`
(687-709) and collects, as in `BotProfileCases.cs`, so the two forms in the file are
the probe's own serialisation of the collected packet — `packet.ToBytes()` (705) for
the plain form and the capture's `Helpers.ZeroEncode` over it — and not one the
final send reported: `SendPacketFinal` (1077), which 828 inside `SendPacketData`
reaches, never runs here. The zero coder's buffer is sized from the plain length and
not fixed at the 1400 bytes `BotProfileCases.cs` uses, because the coder's output is
not bounded by its input's and the one row past the width would otherwise run the
encode off the end and record a throw belonging to the probe and not to the pin.

Eleven cases are the three arguments the two callers pass —
`HandleUserInfoRequest`'s `else` (9552) gives `(false, true, "")` and
`UserProfileModule.UserPreferencesRequest` (1532) gives the three the profile
service answered — over an empty email, an ASCII one, one wider than one byte a code
unit, three carrying a U+0000 (inside, leading, trailing), a 300-unit one and one of
70000 units. All eleven send, none throws and none is zero-coded, `UserInfoReply`
being `Unencoded` at `message_template.msg` 8632; the recorded `zero_len` is
nevertheless shorter than the `plain_len` on every one, so both are carried and a
reader comparing sizes alone does not conclude the pin coded them. Every row's
`plain_len` is `38 + email_len` exactly, which is the frame the writer holds and
what says the 70000-unit row put its whole 70001-byte array down under a `Variable 2`
count that cannot hold it. Beside the cases the file carries fifteen rows of
`Utils.StringToBytes` measured apart from any packet, so the rule the seven email
rows show is the rule and not an artefact of the encoder.

Two rows are cut rather than recorded whole. A text or an array above 4096 bytes
carries its first and last thirty-two bytes and its length under `*_head`, `*_tail`
and `*_units`, and only the 70000-unit row reaches that; texts up to 256 code units
are recorded verbatim and the two long ones as one repeated character and its count,
which keeps a 70000-unit string out of a fixture whose other rows are twenty-four
bytes. `System.Text.Json` escapes the NULs as `\u0000`, so a verbatim text
round-trips through JSON with them and a test reads the same string back. No step
carries a wall clock, so a fresh run is a whole-file compare; the file was re-run
byte-identical after `UserInfoCases.cs` joined the project.

Four tests in `crates/ferroan-client/src/circuit_user_info.rs` read it through
`include_str!` and none reads it back through Ferroan's own encoder.
`the_forty_hundred_is_the_recorded_bytes_for_every_case` is the packet half: it
drives all eleven through `send_user_info_reply` and compares the ten the circuit
admits byte for byte against the recording's `plain_hex`, header and coding
included, and asserts the four fields that never part company — the asker's own
id, the bool, the literal and its length — on all eleven: off the bytes the
circuit queued for the ten it admits, and off the reply the sender built for the
eleventh. That eleventh is the 70000-unit row, whose framed form is 65573 bytes
against `udp.datagram`'s 4096 and is therefore refused whole, so there are no
bytes there to decode and no recorded body to compare; what it witnesses is the
refusal and the four fields the sender filled before it. The three NUL cases are
compared whole like the other seven, which is what says the rule below is the
recording's and not a fit to it.
`the_no_subscriber_answer_is_the_recorded_one` binds the (9552) case to the three
values the row is named for.
`the_email_field_agrees_with_the_recorded_rule_on_fourteen_rows_and_parts_on_one`
measures the fifteen `strings` rows against `user_info_email` and names the one
that parts. `the_email_past_the_width_is_cut_here_and_truncated_at_the_pin` is
that parting's own witness.

What the file witnesses and what it does not is in
[docs/found/Q921.md](../../found/Q921.md). The rule's source is OpenMetaverse's
`Utils.StringToBytes`, and it is in a checkout: [docs/REFERENCES.md](../../REFERENCES.md)
line 14 names `OpenSim-NGC/libopenmetaverse` at
`a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, BSD-3-Clause, and there
`OpenMetaverse.Types/UtilsConversions.cs` states it whole — `StringToBytes(ReadOnlySpan<char>)`
1976-1988, the count from `osUTF8GetBytesCount` 2398-2446 which is the text's
whole UTF-8 length less one when the text's last code unit is a NUL (2439-2443),
the allocation of `count + 1` (1984), the copy that stops at the first NUL
(`osUTF8Getbytes` 2050-2052) and the terminator at `[count]` (1986). One formula
reads the C# and answers all fifteen rows, so the five NUL rows that an earlier
rule could not explain are implemented from the source and not recorded as
divergences. The one row that still parts is `past-the-width`, where
`client.user-info-email-bytes` cuts at 65535 and reports and the pin allocates
70001 under a u16 count that cannot hold it; that parting is a decision recorded
in its own limit row and not a gap in the rule.