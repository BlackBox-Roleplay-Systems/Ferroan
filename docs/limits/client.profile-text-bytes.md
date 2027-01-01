# `client.profile-text-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `client.profile-text-bytes` | 255 bytes — 254 text and the NUL — for one profile reply string field | `crates/ferroan-client/src/circuit_profiles.rs` (`profile_text`, `profile_bytes`) and `crates/ferroan-client/src/circuit_avatar_properties.rs` | hard | no | Two of the four profile replies write a string through the one-argument `Utils.StringToBytes(str)` overload, which has no cap of its own: `LLClientView.SendAvatarClassifiedReply`'s `Name` (`LLClientView.cs` 4430 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and `SendPickInfoReply`'s `SimName` (4537). Both template fields are `Variable 1`, so the pin writes a one-byte length over text that may be longer and every reader after it takes the remainder for the next field — the capture `fixtures/parcel-info/observations.json` records exactly that for `RegionInfo.SimName` at 3876 (TB354), where a 300-character name goes out as 301 bytes under a length byte of 45. Both strings come from outside: a classified name is whatever a viewer typed into a classified ad, and a sim name is a region name from the grid's profile data. Ferroan cuts each to the width the template gives — 254 text bytes and the NUL, on a character boundary — and reports the cut, which is the decision TB298 records for the same library behaviour and what `sim_name_field` in `crates/ferroan-scene/src/parcels/info.rs` already does under `parcel.info-text`. A string within 254 bytes and free of U+0000 encodes exactly as the pin does. The other six fields of the four replies go through the two-argument overload at the width the pin passes — 1022 for the notes and the pick description, `maxtrlen` for a pick name, 128 for the pick name, user and original name — and need no bound of their own, because the cut is the pin's. The configured count is the bound and the observed count is the text's length in bytes before the cut. |

Q921 added four fields to this bound and no new one, because all four are the same
shape: a `Variable 1` field the pin writes through the one-argument overload.
`LLClientView.SendAvatarInterestsReply`'s `WantToText` (13430), `SkillsText` (13432)
and `LanguagesText` (13433) are strings from the profile service's row — the
asked-about avatar's own "want to", skills and languages, which a resident typed
into their profile — and `SendAvatarProperties`'s `CharterMember` (3389) is the
same overload's output already turned into a `Byte[]` by its caller
(`UserProfileModule.cs` 130 from the account service's `UserTitle`, or 1651 from
the NPC arm's literal). The first three go through `profile_text`; the fourth
arrives as an array with the terminator already on it and goes through
`profile_bytes`, which reads the content off its end, applies the same width and
puts the terminator back, so an array of 255 bytes or fewer — 254 of text under
the terminator the overload appends — leaves byte for byte. `UserTitle` is short in
every grid this has been run against and Q885's NPC literal is 25 bytes, so neither
cut reaches a recording; both are reported under this id when they do, and the
observed count is the array's length in bytes before the cut.

The array side is witnessed by
`the_charter_member_array_is_cut_at_the_width_and_reported` in
`crates/ferroan-client/src/circuit_profiles.rs`, which drives the door with the
recording's own rows out of `fixtures/region-write/cases/stringtobytes.txt`:
`two-fifty-four` at 255 bytes leaves byte for byte, `two-fifty-five` at 256 is cut
to 255, and a 255-byte array with its terminator taken off the end is cut where the
row above was not — so the byte read off the end and not the array's length is what
decides, and that is the one shape `profile_text` cannot be asked about, because a
`&str` carries no terminator to read. The observed count is the one number the
probe cannot witness, and the reason is the id's sharing rather than the shape:
`ferroan-diag` logs one line per id per minute, two sibling probes on this id run
in the same binary inside the same minute, and whichever of the three wins that
slot is the only one whose line reaches the ring.

Q921 added three more fields to this bound and no new one, for the reason the
paragraph above gives: `LLClientView.SendClassifiedInfoReply`'s `Name` (4332),
`SimName` (4337) and `ParcelName` (4339) at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` are three `Variable 1` fields the pin
writes through the same one-argument overload, and all three are strings from
outside — the classified's own name, the region's name and the parcel's name,
read off the profile service's `classifieds_info_query` answer at
`UserProfileModule.cs` 663 and passed through at 682-684. They go through
`profile_text` like the (42) `Name` and the (184) `SimName` already do. The
packet's fourth text, `Desc` (4333), is `Variable 2` and is **not** here: it has
its own id, [`client.classified-desc-bytes`](client.classified-desc-bytes.md),
because its width is 65535 and not 255.
