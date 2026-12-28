# ferroan-protocol

LLUDP messages and packet framing for the template Tranquillity speaks.

The generator, codec and reliability window were written for Ferroan from C# sources and contain no Aurora Viewer code (Q406): libopenmetaverse `ProtocolManager.LoadMapFile` (template grammar), `_Packets_.cs` (block layout, `ValidIDs`), `Header`, `Helpers.ZeroDecode` and `Quaternion` at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, and Tranquillity `LLUDPServer.ZeroEncode`, `SendPacketFinal` and `UnackedPacketCollection` at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`. `message_template.msg` keeps all 478 messages, headers and existing blocks from libopenmetaverse `data/message_template.msg` at `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`, and appends one block: `ImprovedInstantMessage`'s `EstateBlock` (Single, `EstateID` U32), the four bytes Tranquillity's `LLClientView.SendInstantMessage` writes after `BinaryBucket` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Since Q409 nothing in the crate comes from the Second Life viewer template: the eight viewer layouts it used to append were re-derived from Tranquillity, and only that one is kept.

[docs/PROTOCOL.md](../../docs/PROTOCOL.md) lists the template differences and the C# sender and reader audit behind the added block. Generated `omitted_trailing_blocks` metadata preserves missing Single blocks and absent Variable counts without turning them into explicit zero-count bytes. The five Aurora-only messages remain undefined.

`build.rs` emits encode and decode for every message. `scrub_datagram` replaces session UUIDs; UUIDs whose names end in `ID`/`Id` and name an agent, user, owner, creator, abuser or reporter; circuit codes; every `IPADDR`, and variable fields named Name, FromName, FromAgentName, FirstName, LastName, UserName, NameValue or ObjectOwner. A variable field whose name contains password, passwd, secret, token or email is replaced the same way. The placeholders are fixed. Other object UUIDs stay. `SourceID` stays. Chat text stays. Quaternion fields use `Quaternion.ToBytes` / `FromBytes`, not `GetBytes` and not a glam normalize-and-flip. `IPADDR` is stored as the four little-endian wire bytes. `IPPORT` is big-endian.

## Overview

LLUDP messages generated from libopenmetaverse's `message_template.msg`, plus framing, zero-coding, appended acks and capture redaction. See [docs/PROTOCOL.md](../../docs/PROTOCOL.md).

The bot and region circuit share bounded sequence, duplicate-history and retry-window accounting in `ferroan-protocol::reliability`; each keeps its own ACK timing and retry policy.

## Identifiers

`uuid_from_text` is `OpenMetaverse.UUID`'s string constructor, which the pin's presence walks call (`PresenceModule.cs` 131 and 137) and not `Uuid::parse_str`. It skips leading spaces and nothing else; when thirty-six or more code units remain and the units at 8, 13, 18 and 23 are all `-` it reads the thirty-two hex digits at 0-7, 9-12, 14-17, 19-22 and 24-35 and ignores everything past 35; otherwise it reads the first thirty-two units of any bare run of thirty-two or more and ignores the tail. Anything shorter is refused, and so is any pair that is not two hex digits in either branch. The two rules disagree on texts a viewer can send — the constructor reads the space-padded and tail-carrying forms and throws on the brace and `urn:uuid:` forms `parse_str` accepts — so `tests/presence_module_uuid.rs` holds it against the thirty texts [tools/presence-module-oracle](../../tools/presence-module-oracle/README.md) measured on the assembly the pin links, `UtopiaSkye.OpenMetaverse` 1.2.9 at version 1.2.0.0, in `fixtures/presence-module/observations.json`.

## String rules

`OpenMetaverse.Utils.StringToBytes` has two forms the packet senders use, and both are here so a sender does not write its own a third time. `string_to_bytes(text, maxlen)` is the bounded form: the content stops at the first NUL, keeps whole UTF-8 characters within `maxlen - 1` bytes and appends one terminator inside the bound, so the field is at most `maxlen` bytes; an empty content answers the empty array with no lone terminator, which is how it differs from `str_field`, the workspace's other terminator. `string_to_bytes_uncapped(text)` is the one-argument overload and caps nothing: an empty input — or one whose first character is a NUL — answers the empty array, and otherwise the array is the **whole input's** UTF-8 length plus one, zero-filled, with the input's bytes copied in up to but not including the first NUL. A NUL is the only byte that can stop the copy, every UTF-8 continuation byte being at or above `0x80`, so a multi-byte character never holds one and a character count is not a byte count. `string_to_bytes_uncapped_within(text, max)` keeps that rule's shape and narrows only its width: the array is the whole input's UTF-8 length plus one, cut at `max` **before** it is allocated, and the copy stops with it. For every input whose array fits inside `max` the two answer the same bytes, and past it the caller reports the cut — the field's own count would not carry those bytes either, so the narrowing moves no encoded field.

Q368 (P4.F3.4a) added both; a second pass over the row added the bounded width, because the teleport names' array was sized from a script argument, up to the megabyte a scene text slot allows, to carry the 255 bytes of wire the field holds. The bounded form moves here from `ferroan-client`'s `arrival.rs`, which had carried a second copy of it for the channel version's 1024 and now delegates; two other private helpers named `string_to_bytes` — `ferroan-scene`'s `oar/assets.rs` and `ferroan-services`' `asset/fservice.rs` — are **not** this rule, neither stopping at an embedded NUL, and are left alone. The uncapped form is new for `LLClientView.SendScriptTeleportRequest`'s object and sim names (`LLClientView.cs` 3875-3876 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), which no Ferroan witness covered before it: the overload neither cuts at a bound nor stops the array at the NUL, and only the assembly knows the difference. [fixtures/dialog-bytes](../../fixtures/dialog-bytes/README.md) records the one-argument form and the 512- and 24- bounds the dialog family's fields take, and `ferroan-scene`'s `dialog_wire` tests compare both ports against every case; the 255 bound the alert and the family's names take is recorded whole in [fixtures/alert-bytes](../../fixtures/alert-bytes/README.md).

## Fixtures

`tests/oracle_fixtures.rs` re-encodes every `family = packet` file under `fixtures/oracle` and requires the same bytes. There are 478 of them. `cargo xtask oracle generate` writes them and checks each class packet against `Packet.ToBytes`. `cargo xtask oracle verify` repeats that check in the [Linux live workflow](../../.github/workflows/live.yml). Ordinary CI runs the Rust fixture tests; fixture generation remains an explicit update step.

One `packet-extension` case, `ImprovedInstantMessage`, checks the extended layout and its unchanged raw libopenmetaverse prefix. The separate [C# IM capture](../../fixtures/trailing/README.md) shows the actual server writes `EstateBlock` and nothing after it; it re-encodes at exactly 191 bytes. `tests/estate_block.rs` checks both, the default message's four zero bytes, a partial block, and bytes after the block, which are left unread as the C# library leaves them.

387 messages have an OpenMetaverse packet class and match `ToBytes`. `TestMessage` and `ViewerStats` then throw inside `BuildPacket` because a fixed-count block is left as nulls. The oracle does not require `BuildPacket`. The other 91 messages have no class. They use the same encoder, which the class matches justify.

## Limits

A datagram over 4096 bytes, or a zero-code expansion over 256 KiB, is `DecodeError::Malformed`. OpenMetaverse does not apply the expansion cap. Appended acks stop at 255 or when another ack would make the datagram reach `LLUDPServer.MTU` (1400). The framer appends the acks it is given. Tranquillity's send path usually does not append acks on a reliable or still-zerocoded packet. That policy belongs to the circuit.

`protocol-fuzz` reads one datagram from stdin and parses it. `cargo xtask check` compiles it.

## Not claimed

No viewer has been shown these datagrams. Message splitting (`ToBytesMultiple`, the 1200-byte variable-block size) is not implemented. A non-empty extra header is rejected on re-encode. Zero-coding with a non-empty extra is not claimed.
