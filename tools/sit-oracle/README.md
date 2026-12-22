# Sit oracle

A `cargo`-free companion to Q198a (P3.78a), the viewer-facing sit pipeline. It
records the one `AvatarSitResponse` wire-layout fact the seated-cross capture
cannot carry: the camera-offset order. The capture's response
(`fixtures/seated-cross/rider-home.cap`, see
[the fixture README](../../fixtures/seated-cross/README.md)) carries both
offsets zero, so its bytes cannot distinguish the eye-before-at order the
template records from the at-before-eye order the assignment code uses, and a
Ferroan round trip cannot either — the encoder and the decoder agree with each
other whatever the order. This oracle serializes the packet through the pinned
C# writer with distinct non-zero offsets and asserts the layout, so the
recorded order in [docs/found/Q198a.md](../../docs/found/Q198a.md) is
re-verifiable without an untracked scratch recipe.

What it records, and where each piece comes from:

- **The writer.** `AvatarSitResponsePacket.ToBytes()`, the exact method
  `LLUDPServer.SendPacket` 705 calls for an unsplit packet, from
  `UtopiaSkye.OpenMetaverse` 1.2.9 — the package the pin references in its
  `Directory.Build.props`; `OpenMetaverse.dll`'s sha256 (net10.0 lib) is
  `6D0272C7C705FCAEEE31B99EED694142BB28E6BED055EFC823A58DDE04EE6653`.
- **The framing.** The 6-byte header — flags `0xC0` (ZEROCODED|RELIABLE, the
  capture's flag byte), the sequence, the extra-header length — then the
  message number 21, the template's "High 21", then the 66-byte body.
  `ToBytes` returns the payload unzero-coded under the coded flag bit; the
  send layer zero-codes it when the coded form is not longer, which is what
  the capture keeps: a 20-byte datagram whose zero-decoded payload is the same
  66-byte body.
- **The order — the finding.** The eye floats land at bytes 48/52/56 and the
  at floats at 60/64/68, EYE_FIRST: the order `message_template.msg`
  3624-3625 records and Ferroan's encoder writes, and the reverse of the
  assignment order `LLClientView.SendSitResponse` 3498-3513 uses.
- **The body arithmetic.** The 16-byte id first, then the SitTransform block
  in the template's field order (3616-3626): AutoPilot, SitPosition
  (1.5/2.5/3.5 at 24/28/32), SitRotation, CameraEyeOffset, CameraAtOffset,
  ForceMouselook — every slot asserted at its offset, the 66-byte length
  asserted against the capture's decoded body.
- **The quaternion packing.** The stored components are normalized by the full
  norm (w included) and w is reconstructed, so the stored floats are absent
  from the bytes and the packed ones sit in the SitRotation slot — the rule
  `ferroan-protocol`'s `quat()` reader documents from `Quaternion.FromBytes`.

The id's groups are byte-palindromic, so the id assertion fixes the layout
but not the UUID's endianness; the capture's own id is redacted. The test
values are the oracle's, not the capture's: the capture carries the real sit
transform with both offsets zero.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

## Running

The oracle is wired into the CI oracle gate:

```
cargo xtask sit-oracle verify
```

That resolves the pin checkout, gates the package version — the pin's
`Directory.Build.props` `UtopiaSkye.OpenMetaverse` reference must equal the
version `SitOracle.csproj` records, so a pin move that takes the package
elsewhere fails the step until the csproj moves with it and the facts are
re-recorded — then runs the assertions and echoes the revision it checked.
It exits non-zero on any FAIL. A manual run with the .NET SDK still works;
it needs the two NuGet packages the pin references, from the local NuGet
cache or a feed.

```
dotnet run --project tools/sit-oracle
```

It prints the datagram's hex, the float positions it found and one `ok` or
`FAIL` line per recorded fact, and exits non-zero on any FAIL. The layout
facts were read from runs against the pinned package on 2026-12-11; after a
pin move that touches OpenMetaverse or the sit packets, re-run it and record
what changed rather than editing the numbers to match.
