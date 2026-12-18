# Parcel media packets

`observations.json` is the output of [the parcel media oracle](../../tools/parcel-media-oracle/README.md) at pin `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10). It carries 25 cases: nine `ParcelMediaUpdate` (420) and sixteen `ParcelMediaCommandMessage` (419). Each runs the pin's own `LLClientView.SendParcelMediaUpdate` (`LLClientView.cs` 13081–13097) or `SendParcelMediaCommand` (13071–13079) over a real `LLUDPClient` at sequence 1, flushes the `Task` outbox the way the server's send loop does, and receives the datagram off a loopback socket. Nothing in the oracle reimplements a decision: the bytes are the pin's own packet classes' and the text cut is the `UtopiaSkye.OpenMetaverse` 1.2.9 package's own answer.

The top of the file carries the pin, the .NET runtime and the OpenMetaverse assembly version the run used. The oracle refuses an assembly other than 1.2.0.0, because that is the package the pin's `Directory.Build.props` references and the one `Util.StringToBytes256` (`Util.cs` 2880–2883) hands its text to.

## One case

Every case records three things, and all three are compared:

- `input` — the arguments the case passed to the pin's method. The three text fields are the upper-case hex of their UTF-8 bytes, not JSON strings, because a case carries a NUL and a lone surrogate pair would not survive the trip.
- `datagram` — the whole captured UDP datagram in upper-case hex, the way `Convert.ToHexString` writes it: the six-byte LLUDP header, the message id, then the packet body. `sequence`, `reliable` and `zerocoded` repeat what the pin's own decoder read off the header, so the framing is recorded and not assumed.
- `decoded` — every field read back out of the datagram through the pin's `Packet.BuildPacket`. For the update that is `MediaURL`, `MediaID`, `MediaAutoScale`, `MediaType`, `MediaDesc`, `MediaWidth`, `MediaHeight` and `MediaLoop`; for the command, `Flags`, `Command` and `Time`. The oracle checks each against the argument it passed before recording it, so a capture that decoded to something else never reaches the file.

`crates/ferroan-client/src/circuit_tests.rs`, `the_parcel_media_packets_match_the_pinned_sender`, rebuilds each case with `ferroan_scene::parcel_media::parcel_media_update` and `parcel_media_command`, frames it with a test helper that calls `ferroan_protocol::build_packet` with the reliable flag hardcoded, and compares the whole datagram with `datagram` and every field with `decoded`. Both packets are `Unencoded` in the template (`message_template.msg` 8978 and 8991) and the pin's packet classes set `Header.Reliable`, so the capture's flag byte is `0x40` — reliable, not zero-coded — which is what `encode_payload` gives for a message whose `ZEROCODED` is false. The same file's `the_parcel_media_packets_leave_on_the_task_outbox_as_the_pinned_sender_frames_them` then pushes the same 25 cases through the circuit's real send path — the feed, `take_avatar_packets`' two arms, the task outbox and `drain_task` — and compares every framed datagram with `datagram`, with the circuit's own monotonic sequence in the recording's place, so a change to either encode arm or to the outbox routing reddens it.

## What the text cases decide

`Util.StringToBytes256` is one line over the package's `Utils.StringToBytes(str, 255)`, and the four cases around it are the whole of that function's behaviour on a text field:

- `empty-texts` and `max-size-nil-texture` carry no text at all, and all three fields decode to zero bytes. An empty string is an empty field, not a field holding a lone NUL — the wrapper's own doc comment says otherwise and the assembly does not.
- `all-three-cut` passes 300 bytes to each of the three fields and all three decode to 255: 254 text bytes and the NUL. A port that cut only the URL would leave the type and the description at 256 bytes and fail here.
- `nul-in-text` passes `"ab\0cd"`, `"x\0y"` and `"z"` and gets 3, 2 and 2 bytes back. The text stops at the NUL and the two-argument overload writes **no padding** after it — TB298's zero padding belongs to the one-argument overload, which this path does not use.
- `mb-straddle` passes 253 `a` and `é` (255 bytes) and gets 254 back: the character did not fit in the 254 bytes of room and was dropped whole. `mb-exact` passes 252 `a` and `é` (254 bytes) and gets 255 back: it fitted exactly and was kept. The cut is on a character boundary.

## Reproduce

```sh
cargo xtask parcel-media generate
cargo xtask parcel-media verify
```

Leave `FERROAN_REF` unset; the oracle's `ValidateReferenceRoot` target refuses a build whose `FerroanRef` property and environment disagree, and `cargo xtask` passes the prepared clone under `.scratch/oracle-sources` as that property. See the [oracle README](../../tools/parcel-media-oracle/README.md).