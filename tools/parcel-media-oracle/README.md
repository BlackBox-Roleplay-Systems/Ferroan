# Parcel media oracle

Runs the pin's own `LLClientView.SendParcelMediaUpdate` (`LLClientView.cs`
13081–13097) and `SendParcelMediaCommand` (13071–13079) at
OpenSim-NGC/OpenSim-Tranquillity `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
(Pin10) over a real `LLUDPClient`, and writes the two parcel media packets'
datagrams to `fixtures/parcel-media` for Q661. Each capture is decoded back
through the pin's own `Packet.BuildPacket` and every field is checked before it
is recorded, so the fixture cannot drift from the sender. It does not run
Ferroan. Ordinary `cargo xtask check` does not run it.

```sh
cargo xtask parcel-media generate   # write fixtures/parcel-media
cargo xtask parcel-media verify     # rebuild and require the same bytes
```

The harness is the one `tools/money-oracle` carries: an uninitialized
`LLUDPServer` over a bound socket, a real `LLUDPClient` at sequence 1 with the
stock throttle rates and its first-drip skip rewound so the `Task` bucket pays,
and an uninitialized `LLClientView` holding the ids and a `Scene` shell whose
`RegionInfo` reports one object capacity. The packet classes, the serializers
and the send path are the pin's own; `LLClientView`'s real constructor's two
subscriptions are replaced with no-ops because the capture needs the send path
only.

The build needs the task clone deepened past depth 1 for NBGV, which
`cargo xtask` prepares under `.scratch/oracle-sources` before it builds.

## What the cases decide

Nine update cases and sixteen command cases. Each one is there because a wrong
implementation would answer differently:

| case | what it pins |
| --- | --- |
| `typical` | the eight fields in template order, every one distinct |
| `empty-texts` | an empty text writes a zero-length field and not a lone NUL |
| `all-three-cut` | all three text fields go through the 255 cut: 300-byte inputs come back at 255 bytes each, so cutting only the URL fails |
| `nul-in-text` | a NUL ends the text and the pin's two-argument overload does not zero-pad after it |
| `mb-straddle` | a multi-byte character that does not fit whole is dropped: 253 `a` + `é` (255 bytes) comes back at 254 |
| `mb-exact` | one that does fit is kept: 252 `a` + `é` (254 bytes) comes back at 255 |
| `loop-and-scale-off` | the loop and autoscale bytes are their own values and not bits |
| `negative-size` | the size pair is signed 32-bit: −1 and `int.MinValue` both reach the packet |
| `max-size-nil-texture` | `int.MaxValue`, a nil texture and an autoscale of 255 |
| `command-stop` … `command-desc` | one case per name of `ParcelMediaCommandEnum` (`ParcelMediaCommandEnum.cs` 30–45), so a renumbered or dropped name changes a byte |
| `command-flags-max` | the whole flags word |
| `command-negative-time` | a negative `Time` |
| `command-extreme-time` | `float.MinValue` |

The three text fields reach the packet through `Util.StringToBytes256`, whose
active overload is one line — `Utils.StringToBytes(str, 255)` (`Util.cs`
2880–2883 at Pin10) — into the `UtopiaSkye.OpenMetaverse` 1.2.9 package
(assembly version 1.2.0.0) the pin's `Directory.Build.props` references. The
oracle refuses any other assembly version, as `tools/alert-bytes-oracle` does,
and the expectation for each text field is **that package's own answer to the
same input**, never a cut this program re-derives. `fixtures/alert-bytes`
records the function over the same boundaries.

The word *active* is load-bearing. `Util.cs` also declares
`StringToBytes256(string str, params object[] args)` at 2866, whose body runs
`string.Format` before the cut — and that overload sits inside a block comment
at 2864–2870, so it is not in the compiled assembly and the span overload at
2880 is the only candidate for the three `string` arguments at 13086, 13090
and 13091. Had it been live, a media text carrying a brace would have thrown
`FormatException` inside the pin's sender instead of reaching the packet, and
this oracle would be recording the wrong behaviour. `docs/found/Q661.md`
carries the measurement that settled which overload is live.

## What this oracle does not cover

The recipient filter. `SendParcelMediaUpdate` sends to the one client it is
called on; the walk over the parcel's root presences lives in the caller,
`llParcelMediaCommandList` (`LSL_Api.cs` 14021–14287), whose two send branches
are `ForEachRootScenePresence` narrowed by
`sp.currentParcelUUID.Equals(landData.GlobalID)` at 14238–14250 and
14271–14278. Those lines are the script half P5.71 leaves on the stage-2 plan,
and Ferroan's own filter is covered by the frame tests in
`crates/ferroan-scene/src/frame.rs` —
`the_parcel_media_update_reaches_only_the_roots_stamped_on_the_parcel`,
`the_parcel_media_command_reaches_the_same_roots_with_its_three_fields` and
`the_parcel_media_sends_reach_nobody_on_an_empty_parcel` — which drive the real
inbound path over four viewers and assert who receives the packet.

## What consumes the fixture

`crates/ferroan-client/src/circuit_tests.rs`,
`the_parcel_media_packets_match_the_pinned_sender`: it rebuilds every case with
`ferroan_scene::parcel_media::parcel_media_update` and
`parcel_media_command` from the recorded input, frames it with a test helper
that calls `ferroan_protocol::build_packet` with the reliable flag hardcoded,
and compares the whole datagram with the capture and each field with the pin's
decode of it. The same file's
`the_parcel_media_packets_leave_on_the_task_outbox_as_the_pinned_sender_frames_them`
then pushes the same 25 cases through the circuit's real send path — the feed,
`take_avatar_packets`' two arms, the task outbox and `drain_task` — and
compares every framed datagram with the capture, with the circuit's own
monotonic sequence in the recording's place, so a change to either encode arm
or to the outbox routing reddens it.

## Regenerating the fixture

**Leave `FERROAN_REF` unset for this oracle.** Its
`ValidateReferenceRoot` target — the one `tools/money-oracle` and
`tools/object-say-oracle` carry — refuses a build whose `FerroanRef` property
and environment disagree, and `cargo xtask` always passes the *prepared clone*
under `.scratch/oracle-sources` as the property. So a `FERROAN_REF` pointing at
the checkouts root fails the build with
`FerroanRef (<scratch>) is not FERROAN_REF (<root>)` rather than building
against it. The reference root is then `$HOME/Git/reference`, which is what CI
has. (The Jolt oracles are the other way round: those tests do want
`FERROAN_REF`, and `FERROAN_REF` set to a review clone is exactly the mismatch
this guard exists to catch.)

1. `cargo xtask parcel-media generate`. It prepares the pinned clone, builds
   this project and overwrites `fixtures/parcel-media/observations.json`.
2. Run `cargo test -p ferroan-client the_parcel_media_packets_match_the_pinned_sender`.
   A changed verdict fails a test where the port and the pin now disagree;
   investigate before touching any expectation.
3. The case list lives in `Program.cs`. Adding a case is an edit there, in this
   README's table and in the count `the_parcel_media_packets_match_the_pinned_sender`
   pins, which is what notices when a regenerated fixture changes shape.