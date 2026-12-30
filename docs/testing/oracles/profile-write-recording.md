## Profile write recording

`tools/profiles-oracle writes` (Q905, row P5.108, after Q861) writes
[fixtures/profiles/writes.json](../../../fixtures/profiles/writes.json), and it is
the only record here of what the pinned region does for the four writes a viewer's
packet asks for:
[`UserProfileModule.NotesUpdate`](../../../fixtures/profiles/writes.json)
(`UserProfileModule.cs` 1438-1470), `ClassifiedDelete` (828-860), `PickDelete`
(1352-1383) and `UpdateUserPreferences` (1487-1507). Q861 ported all four and
tested them against a stub, so what its tests pinned was Ferroan's reading of the
handler and the stub's answer to it; nothing compared either against the pin. This
mode closes that: it builds the pinned module over a real `Scene`, a real presence
graph, a real `UserManagementModule` and a real `LLClientView` whose
`LLUDPServer.SendPacket` (687-709) a capture overrides and collects — the seam
`tools/dwell-oracle` and Q885's `botprofile` mode both use — calls each handler
once per scenario and records, for every one, **the outgoing service call (endpoint,
method, body) and what the viewer got, silence included**.

The post is read off the wire and not off the module. Two loopback
`BaseHttpServer`s stand in for the grid's two profile endpoints: the region's own
`[UserProfiles] ProfileServiceURL`, which the local branch of
`GetUserProfileServerURI` (1918-1934) answers with, and a visitor's home
`ProfileServerURI` server URL, which the foreign branch answers with through
`UserManagementModule.GetUserServerURL` (893-959). Each carries the four method
names the pin's own connectors register (`UserProfilesConnector.cs` 91-101 and
`LocalUserProfilesServiceConnector.cs` 137-147), so the handler that answers is the
pin's `HandleJsonRpcRequests` route at `BaseHttpServer.cs` 639-701 and the JSON-RPC
table at 1426-1495, and a recorded post is one the region sent with the
`application/json-rpc` 659-668 asks for. The endpoint is the pin's server and not a
socket the probe speaks HTTP to; ports are chosen at run time and so are not
recorded, and the endpoint is recorded by name. `header_names` records what
`OSHttpRequest.Headers` (85) carries on each post, because `WebUtil.cs` 640-647 sets
a `Connection` on every one and no handler can read it back.

Twenty-seven scenarios stand in three arrays of facts and one of rows. Nine are
notes, six classifieds, seven picks and five preferences; twenty post and seven post
nothing, `sent` is empty on fourteen, `["alert"]` on eight and `["picks_reply"]` on
five, and no row throws. The axis that separates the rows is the viewer's locality,
which is the pin's own and not a stub's — nineteen rows a resident the account
service holds, four a visitor whose arrival carried a home profile address and four
one that carried none — because that is what 1918-1934's two answers and the
empty-URI return each of the four handlers has (831, 1355, 1460 and 1497) turn on,
and it decides both which endpoint the post reaches (seventeen local, three home)
and whether the handler runs at all. The second axis is the
presence graph, which one row makes a root NPC, its neighbour a child NPC and a
third an arrived resident, because 1445-1450's `FindPresence` question (1957-1964) is
the one guard `NotesUpdate` has and a child agent answers null from it exactly as no
row does. The third is the service's answer, in five shapes: the two models'
acceptance, the two deletes' `-32604`, the preferences' refusal, and a bare reply
with neither a `result` nor an `error`.

That last shape is the row the file exists for.
`avatar_notes_update` and `user_preferences_update` go through
`JsonRpcRequestManager.cs` 65's `ref object` overload, which requires a `result`
(113-118); `classified_delete` and `picks_delete` go through 142's `ref OSD`
overload, which tests only `error` (174-179) and otherwise assigns the reply and
returns true (182-183). So the same bytes are a **failure** to one pair and a
**success** to the other, and no reading of the module settles which method is bound
to which overload — `rpc_overloads` names it, and `notes-no-result-refused` against
`classified-local-no-result-accepted` is the pair that reddens if the two are ever
swapped. The bare reply is also the shape
`UserProfilesHandlers.NotesUpdate` 339 puts on the wire when the write failed
([notesupdate-returns-true-when-the-write-failed.md](../../tranquillity-bugs/notesupdate-returns-true-when-the-write-failed.md)),
which is why `notes-no-result-refused` carries the alert 1466-1468 raises and no
reason: the module never learns one, because none was sent.

What the viewer got is the pin's own sender and not a field list. The (135) rows are
`LLClientView.SendAgentAlertMessage` (3232-3244) read back out of the captured
datagram — its type, its `modal`, its sender and `message_hex`, the bytes
`StringToBytes256` made of 3241's text, terminator included — and `message_text` is
that text decoded, so a non-modal alert carries the leading slash 3237-3238 prepends
and the one modal row does not. The (178) rows are `SendAvatarPicksReply`
(4374-4409): the reply's own two ids, its `data_count`, and its rows in the order
the reply carries them. The `cache_before` and `cache_after` pairs on each row are
the module's own state, which is what makes the classified delete's effect on cached
picks a measurement rather than a claim: `picks-local-success-leaves-the-other-picks`
holds three picks, deletes one and records the two that survive with their names and
ids. `module_state` records what the run had to establish by hand because
`UserProfileModule.Initialise` (275-315) throws at 301 on an unset
`MainConsole.Instance` before 314 sets `Enabled` — the two fields it would have left,
the scene, the subscriptions at 378-379 and the canonical form of the URI.

Three of the recorded texts are bounded, and each carries its **true** length beside
the cut and not only the cut: `body_len` with `body_cut`, `reply_len` with
`reply_cut`, and `header_names` cut at `MaxHeaderNames` (152, 32) with
`header_names_cut`. `Bound` (1854-1855) is what does the first two — a text past
`MaxText` (147, 8192) is stored cut with its real length and flag recorded, so a
reader can tell a short record from a short text and a future case that runs past a
bound says so instead of quietly losing the bytes. All three flags are false on all
twenty-seven rows, so nothing in the file is truncated and the largest is a 235-byte
body and a 44-byte alert message.

The two datagram dumps carry **no** bound of the probe's own: `Wire` (1451-1465)
records `packet.ToBytes()` and `Helpers.ZeroEncode` over it whole, sizing its buffer
from the packet because a picks reply of twenty names is wider than one datagram.
What bounds them is the pin, and each field says which bound it is under. The (135)'s
message is what `LLClientView.cs` 3241 puts there through `Util.StringToBytes256`,
which `Util.cs` 2880-2883 answers with `Utils.StringToBytes(str, 255)` and whose own
summary at 2872 says truncates to 256 bytes, so `message_len` is a length the sender
fixed and not one this probe measured down; `message_units` is that same field decoded
and counted in UTF-16 units, which is what tells a reader the two apart. The (178) is
bounded by `SendAvatarPicksReply` itself, which caps the rows at
`Constants.MaxProfilePicks` (`Constants.cs` 41, 20) at 4389 and each name at
`(MTU - 128) / npicks - 1`, held to 128, at 4390-4392, so `data_count` and
`pick_name_len` report a reply the sender had already cut rather than one this probe
truncated.

Two tests read the file and neither round-trips it through Ferroan's own encoder.
`the_recording_s_rows_are_what_the_module_posts_and_leaves` in
`crates/ferroan-region/src/profile_writes.rs` drives all twenty-seven rows through
the handler each names, on the rig the module's other tests build and over the
recording's **own** ids (`WritesCases.cs` 158's viewer, 161's subject, 162's NPC,
169-171's three picks, 180's absent pick), so each posted body is compared whole —
a handler posting another id, another member set, the members in another order or
another text reddens on the equality itself, and
`crates/ferroan-region/Cargo.toml` 54's `preserve_order` is what makes the last of
those true. Each stub answers with the reply text **its own row** recorded, so the
effect is produced by the pin's answer and not by a canned one.

Before any of that is compared the row's `threw` is asserted null, naming the
scenario, and it is the one field the pin's answer can fill without moving a posted
byte: a handler that threw on a scenario that posts nothing leaves `posts`, `sent`
and `packets` empty exactly as the refusal it would have answered with does, so
every comparison in the loop would read the throw as that silence and pass.
`Observe` refuses such a row at the source for the same reason — the post-count
guard beside it had already caught the half where the scenario asked for a post, and
this closes the `Posts = 0` half — and both halves were mutation-proved: setting a
silent row's `threw` reddens this test alone and nothing else, and forcing a throw
on a `Posts = 0` row aborts the run with the scenario's name and writes no file.
`four_profile_write_packets_travel_the_production_route_to_the_service_and_back` in
`crates/ferroan-region/src/main.rs` is Q861's route test, which gained a block at
its end comparing the same file: its five legs that have a counterpart are checked on
the method, the `params` members and their order and the endpoint the recording
resolved to, its three silent ones against the pin's own silence — which is what
turns Q861's quiet window from "Ferroan sent nothing" into "the pin sent nothing
either" — and its (178) and (135) against the recording's counts and texts. The
sixth leg has no counterpart and the block says so with an assertion: every one of
the four posting preference rows carries both flags true, so none of them reaches
the dropped-members case 1489-1494 and `SerializeJsonString` produce, and Q861's
`seen[2]` remains the only witness for that shape.
[docs/found/Q905.md](../../found/Q905.md) records the gaps.

No part of the file varies between runs. `BornMs` does not arise here, no clock is
recorded, the ports are not recorded and the posted `id` — `UUID.Random().ToString()`
at 844, 1362, 1464 and 1501 — is replaced by a 36-character placeholder of the same
length, with `id_masked` on each row saying the replacement matched exactly once.
`writes.json` was therefore run twice against the committed build and the two runs
are byte-identical to each other, and the eleven recordings already in
`fixtures/profiles/` were each compared against `HEAD` afterwards and did not move.