# fixtures/landmark

The landmark asset text, scalar parsing and region-handle arithmetic at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`, recorded by
[tools/landmark-oracle](../../tools/landmark-oracle/README.md). `cargo xtask landmark
generate` writes `round.json`; `cargo xtask landmark verify` rebuilds the recording from
the same pin and fails when a byte differs. The Linux live workflow runs `verify` in the
"Verify the scene, sit and physics oracles" step of the `scenarios_scene` job. The
commands do not start a region or the live harness, and `cargo xtask check` does not build
the oracle.

The recording is the pin's own code answering, not a description of it: every decode row
calls the pin's `AssetLandmark(AssetBase)` constructor, every scalar row calls the pin's
private `TryParseScalar` by reflection beside a hand-written copy of the same two
`float.TryParse` calls, and every compare row calls one of the pin's three
`Util.CompareRegionHandles` overloads. The only rows that are not executed are the six
under `sourceText`, and each is labelled with the `kind` that says so.

The Rust side replays every section: `crates/ferroan-scene/src/landmark_oracle_tests.rs`,
declared from `landmark_asset.rs`, runs with the ordinary test suite and needs no reference
checkout. Floats are compared as the IEEE-754 bit patterns the file carries and not as its
decimals, because .NET spells an infinity `Infinity` and a subnormal in a notation Rust's
`Display` does not; the region handle is compared as a decimal too, being an exact integer.
One part is not replayed through a port — `compareRegionHandles`'s 20 cases and its three
overload signatures, whose port is `ferroan_client::teleport::compare_region_handles` in
ferroan-client, which ferroan-scene does not depend on — and a test in that file names the
section and discloses it rather than the replay dropping it in silence. The section's eight
handle round trips are replayed, through `inventory_edits::long_to_uints`, this crate's port
of `Util.RegionHandleToWorldLoc`.

## What the file holds

`round.json` is `pin`, `runtime`, `method` and six sections. `method` is a long string and
it is part of the recording: it says what was measured, how, and what the measurement
answered about the culture question. `runtime` is the one field `verify` exempts, and only
in its patch number.

| section | rows | what it is |
| --- | --- | --- |
| `utf8` | 1 | `Util.UTF8`'s web name, that invalid bytes do not throw, and what they decode to |
| `culture` | 3 worlds | `CurrentCulture.Name`, `DefaultThreadCurrentCulture?.Name`, the separators, and the two-argument `float.TryParse` of `"10,5"` and `"1,000"` in each |
| `decode` | 63 | one `AssetLandmark` walk per recorded asset text |
| `scalars` | 22 | one row per literal text, each carrying the invariant half, the current-culture half and the reflected `TryParseScalar`, under two worlds |
| `compareRegionHandles` | 3 + 20 + 8 | the three overload signatures, 20 `(handle, position, region, size)` verdicts and 8 handle round trips |
| `sourceText` | 6 | the five teleport sentences — including the two the viewer's own handler gives — and the region handle's delivery category, all read out of the pinned text |

## decode

Each row carries `name`, `origin` (the pinned method or test it comes from, with line
numbers), `world`, `dataKind`, `inputBytes` in hex, `decodedText`, `outcome`, and then
either the five fields the walk produced — `version`, `regionId`, `position` with its
`positionBits`, `regionHandle` with its `regionHandleBits`, `gatekeeper` — or `errorType`
and `errorMessage`. 43 rows read and 20 throw, and only two messages exist in the whole
set: `landmark has no valid region_id` (16 rows) and `landmark has no valid local_pos`
(4 rows). `dataKind` is `bytes` for 62 rows and `null` for one: a null `Data` is replaced
with `string.Empty` at `AssetLandmark.InternData` 66 before the walk, so that row throws
exactly like zero bytes.

Two rows are the text the two inventory modules write and the pin's own tests read back:
`simulator-written` and `hypergrid-written`. Five are
`AShortOrReorderedLandmarkIsRead`'s `InlineData` verbatim — the viewer minimum with no
`region_handle`, a `region_handle` line with no value, one with a trailing space, CRLF
endings with extra spaces, and the reordered form carrying `gatekeeper` first. Nine are
`ALandmarkWithoutRegionOrPositionIsRefused`'s. The other 47 are adversarial.

What the adversarial rows settle, and what a port gets wrong by guessing:

- The walk splits on `'\n'` and nothing else. CRLF works only because each line's trailing
  `'\r'` is removed by the `Trim()` that follows; a text separated by carriage returns
  alone is one line and throws `landmark has no valid region_id`.
- Keys are case-sensitive and a key glued to its value is not a key: `REGION_ID` and
  `region_id:x` both leave the field unset. Unknown keys, blank lines and separator-only
  lines are ignored, and a missing final newline is not an error.
- A repeated key is last-wins, and a later *invalid* value overwrites an earlier valid
  one: `repeated-region-id-last-invalid` throws where the same text with the two lines in
  the other order reads, and `region-handle-repeated-last-invalid` reads with handle 0.
- `local_pos` splits with `RemoveEmptyEntries`, so five scalars silently use the first
  three and two fail the `Length >= 3` test — but a later good `local_pos` line recovers
  where the first was partial, and a later *invalid* one throws even after a good one.
- `region_handle` parses with `NumberStyles.Integer`: a leading `+` is accepted, while a
  negative, an overflow past `ulong` and a thousands-separated value all yield 0 with no
  error, and `ulong.MaxValue` reads exactly.
- The version line is the loosest of the four. `Landmark version` with no number, with
  `2x`, with trailing text, past `int`, or spelled `Landmark 2` all leave `Version = 0`
  without throwing; `-3` reads as -3 and `+2` as 2.
- `gatekeeper` is assigned whatever follows the first separator, trimmed, so a line with no
  value assigns the empty string and overwrites an earlier one; inner spaces inside a value
  are preserved.
- Invalid UTF-8 never throws. `[0x41, 0xC3, 0x28, 0xFF, 0x42]` decodes to
  `A<U+FFFD>(<U+FFFD>B`. In a line the walk ignores the landmark still reads; on the
  `region_id` line the substitution makes the UUID unparseable and the row throws.

## scalars

The 22 texts are `"10"`, `"10.5"`, `"10,5"`, `".5"`, `"5."`, `"+3"`, `"-0"`, `"1e5"`,
`"1E5"`, `"1e+5"`, `" 7 "`, `""`, `"NaN"`, `"Infinity"`, `"-Infinity"`, `"0x10"`, `"1d"`,
`"1,000"`, `"3.4028235e38"`, `"1e39"`, `"inf"` and `"7e-40"`. Each row carries
`invariantFirstHalf`, and under each of the `pin-forced` and `de-de` worlds the
`secondHalf` and the reflected `tryParseScalar`, each as `ok` plus the float's IEEE-754
bit pattern. The reflected verdict equals `first || second` in all 44 world-and-text
combinations, which is the witness that the two hand-written halves are the pin's method
and not an approximation of it.

`TryParseScalar` is `first || second`, so it short-circuits and its verdict is the
invariant answer everywhere the invariant half succeeds. Under the pin's en-US the two
halves disagree on four of the 22 texts, and on two of them the disagreement is what
`TryParseScalar` returns:

| text | invariant half | second half under en-US | `TryParseScalar` under en-US | second half under de-DE |
| --- | --- | --- | --- | --- |
| `"1,000"` | refused | 1000 | **1000** | 1 |
| `"10,5"` | refused | **105** | **105** | 10.5 |
| `"Infinity"` | +Infinity | refused | +Infinity | refused |
| `"-Infinity"` | -Infinity | refused | -Infinity | refused |

The first two are `NumberStyles.AllowThousands`, which only the two-argument overload asks
for, and .NET strips a group separator without checking `NumberGroupSizes` — en-US declares
`[3]` and the group here is one digit. The last two are the infinity *symbol*:
`CultureInfo("en-US", false).NumberFormat` names it `∞` (U+221E) and not the word, so the
current-culture half cannot read a text the invariant half reads, and only the
short-circuit keeps `TryParseScalar` from losing them. `"NaN"` is read by both, because all
three cultures spell it `NaN`.

Under de-DE seven texts differ between the halves, and the separator swap moves values
rather than refusing them: `"10.5"` reads 105 because `.` is de-DE's group separator,
`"1,000"` reads 1 because `,` is its decimal separator, `".5"` is refused and
`"3.4028235e38"` overflows to +Infinity. In every one of those seven the reflected
`TryParseScalar` still returns the invariant answer, except `"1,000"` and `"10,5"`, which
the invariant half refuses and the current-culture half supplies.

## compareRegionHandles

`overloadTheLandmarkLegCalls` names the overload the landmark path uses and why;
`overloads` carries the three signatures as the compiled assembly states them —
`(ulong, Vector3, RegionInfo, out Vector3)`, `(ulong, Vector3, ulong, int, int,
out Vector3)` and `(ulong, Vector3, int, int, int, int, out Vector3)` — read by reflection
rather than out of the source, so a pin that adds or removes one shows up here.

`cases` is 20 rows. The bounds are `px >= 0 && px < sizeX`, so the upper edge is
exclusive: an offset of 255.5 inside a 256 m region reads and an offset of 256 does not.
A failure returns `Vector3.Zero` and a success always takes Z from `handleOffset.Z`. The
arithmetic is C#'s, in which `uint - int` promotes to a signed `long` rather than wrapping,
and two rows exist to hold that. Handle 0 against `regionX` 1000 with an offset of 1000
reads **true** at offset `(0, 0, 0)`, because `0u - 1000` is `-1000` as a `long`; a port
that subtracts in `u32` gets 4294966296 and reads false. A handle word of `0xFFFFFFFF`
against `regionX` -1 reads **false**, because the difference is 4294967296 and not less
than 256; a port that subtracts in `u32` gets 0 and reads true. One grid slot north
(regionY 256256, offset Y 300) reads true with offset `(0, 44, 5)`, and the same row
without the offset reads false.

The sum is a `double` and never a `float`: `Util.cs` 487–488 add `(double)handleOffset.X`,
so no float rounding enters it, and one row holds that. An offset of `1 - 2^-24`, the
largest float below 1, against `regionX` 255745 and a handle word of 256000 makes the exact
sum `256 - 2^-24` — inside a 256 m region — and the row reads **true** at offset `(256, 0,
0)`, the pin's own `(float)px` landing on the exclusive edge. The same sum rounded to a
float before the bound is `256.0f` and would refuse, so this is the row a port summing in
`f32` fails and the pin's own verdict answers.

`roundTrips` is 8 pairs through `Util.UIntsToLong` (`Util.cs` 398–401, `((ulong)X << 32) |
(ulong)Y`) and `Util.RegionHandleToWorldLoc` (426–430, `X = handle >> 32` and
`Y = handle & 0xffffffff`), including `uint.MaxValue` in each word and both at once. All 8
are exact, the two are inverses, and the handle carries no grid mask. The mask a port is
most likely to import by mistake belongs to a different method: `RegionWorldLocToHandle`
408–414 masks each word with `0xffffff00` before packing it, and `RegionGridLocToHandle`
417–423 packs a *grid* coordinate as `(X << 40) | (Y << 8)` and not as `(X << 32) | Y`.
The landmark door uses the first pair; `EntityTransferModule.cs` 654, on the generic
teleport leg, goes through the `RegionInfo` overload instead.

## sourceText

Six rows: five `kind: "source-text"` and one `kind: "source-category"`.

| row | kind | file | line | sentence |
| --- | --- | --- | --- | --- |
| `llTeleportAgent-miss` | `source-text` | `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` | 4630 | `llTeleportAgent: Could not find landmark 'My Landmark' in the object's inventory.` |
| `landmark-region-not-found` | `source-text` | `Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs` | 1656 | `Landmark region not found` |
| `landmark-region-not-found-hypergrid` | `source-text` | `Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/HGEntityTransferModule.cs` | 568 | `Landmark region not found` |
| `landmark-no-asset` | `source-text` | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` | 10730 | `Could not find the landmark asset data` |
| `landmark-unreadable` | `source-text` | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` | 10743 | `Could not read the landmark asset data` |
| `region-handle-delivery` | `source-category` | `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` | 3833 | `Land` |

Each also carries the verbatim `sourceLine`, the `stringLiterals` the line holds, a
`fileSha256` of the whole file and a `note` saying what the call site needs that an oracle
cannot stand up. The first row's sentence is composed from its two literals with the
argument interpolated, which is what the concatenation at that line does; the argument is
the oracle's own and not the pin's. The last row holds no literal at all —
`SendRegionHandle`'s line names a `ThrottleOutPacketType` member and not a string — so its
`sentence` is that member's name and its `stringLiterals` is empty. Its marker spans two
lines, the `RegionHandle` assignment above the send and the send itself, because the send
alone is not unique in `LLClientView.cs`: `SendParcelInfo` delivers on the same category at
3868. An `anchor` names the line the recording is about, and the extractor requires the
marker to occur exactly once and the anchor to fall inside it.

These are recordings against the reference and not behavioural ones: they witness the text
and its position, and a pin move that rewrites, moves or duplicates a sentence or a category
changes a recorded byte and fails `verify`. Four rows have a circuit-side reader and two do
not. Q916's viewer tests read back the two rows for its own handler and for its delivery
rather than restate them: the two sentences are what `LandmarkAssetOutcome`'s four failure
answers must put on the wire, and the category is what the region-handle reply must leave
through. A fourth, `landmark-region-not-found`, is read by the destination door's case,
which asserts its `line` is 1656 and its `sourceLine` carries the `sentence`, and then
drives both a grid with no such region and the connector's outage through to that one
sentence, the pin returning null for both. `landmark-region-not-found-hypergrid` and
`llTeleportAgent-miss` stay recordings: neither has a Ferroan call site yet.

## Determinism

No timestamps, no paths and no random ids appear anywhere in the file. The probe sets
`Culture.SetCurrentCulture()` and `Culture.SetDefaultCurrentCulture()` before every
measurement and restores both afterwards, so no recorded name depends on the runner's
locale: regenerating under `POSIX`, `en_US.utf8` and `C.utf8` produced byte-identical
files. The one field that may move is `runtime`, and only in its patch number.
