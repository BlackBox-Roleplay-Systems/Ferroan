## Avatar picker reply packets

`tools/profiles-oracle picker` (Q920, row P6.46) writes
[fixtures/avatar-picker/picker.json](../../../fixtures/avatar-picker/picker.json),
and like `botprofile` it is one of that oracle's three modes whose product is
a datagram rather than a reply body, a grammar or a database row. The difference is
the seam, and it is the whole reason this recording exists. `botprofile`
overrides `LLUDPServer.SendPacket` (687-709), which is `virtual`, and collects
what the override is handed; the picker does not go through `SendPacket` at all.
`LLClientView.SendAvatarPickerReply` (`LLClientView.cs` 3096-3160) hand-writes
the datagram into one `UDPPacketBuffer` — the ten bytes of
`AvatarPickerReplyHeader` (3089-3094) copied at 3102, `m_agentId.ToBytes(data,
10)` at 3103, `QueryID.ToBytes(data, 26)` at 3104 — and hands each buffer to the
three-argument `LLUDPServer.SendUDPPacket` (912-922) at 3110, 3141 and 3158.
That overload is **not virtual** and `LLUDPClient` is sealed (60), so there is
nothing to override, and `AvatarPickerReplyPacket`, which exists in the NuGet
package with ID 28, is never constructed: the pin writes the bytes the packet
class would have written and not the packet. The capture therefore fills
`LLUDPClient.m_packetOutboxes` (156) the way that class's own constructor does at
226-236, one `DoubleLocklessQueue<OutgoingPacket>` per throttle category, which
makes `EnqueueOutgoing` (513-528) answer true for `ThrottleOutPacketType.Task`
(category 4 of 8) and so keeps `SendPacketFinal` (1077) unreached: no socket is
opened, no sequence number is written over bytes 1-4, no ACK block is appended,
no buffer is freed and no `TickCount` is taken. The queues are drained
afterwards in the order they were filled, which is the order the pin sent in, and
every field in the file is read back out of the collected datagram. The drain is
the same read `tools/compressed-split-oracle/Program.cs` 445-465
(`TaskDatagrams`) already makes of those queues; that oracle is a different
recording at a different pin and never calls `SendAvatarPickerReply`, so only the
drain is shared. `PickerCases` builds every object it needs with
`RuntimeHelpers.GetUninitializedObject` and reflection, as the other modes do,
because `LLClientView`'s constructor wants a scene, a circuit code and a socket.
It needs no database, no server and no stdin. It does read a clock and bind three
ports — see `search` below — and thirty consecutive runs of the build then in the
tree all produced 362651 bytes, all thirty exited 0 with an empty stderr, and all
thirty are the file they were compared against once the compare masks four field
names and nothing else: 6029 compared fields, 91 masked, none differing in any of
them.
SHA-256
`ce0d087fcbc504520119bfe50a5ce73277469429d11a55676114ea27733c4e33`. Of the four
masked names one path in the whole file actually moved over those thirty runs,
`search.cases[21].cache_after[1].stamp_ms`, in all thirty of them and inside a band
of 28 ms — 3600034 to 3600062. The file the repository carries now is a later one
and not the subject of that measurement: **477755 bytes** over 14,104 lines and
SHA-256 `64ec2fea64f1aa4a038239c519e062da436e3bbfc45f10addf1345845cf1d853`, because
`search.culture` carries the `mark` and `boundary` rows beside `ignorable` and
twenty-five pairs where those runs measured seventeen. That same path is still
`search.cases[21].cache_after[1].stamp_ms` and still reads inside the band, at
**3600036**. Eleven of the thirty were run under `LANG=en_US.utf8` and nineteen
without a locale variable, and the file came out the same; the one field in it that
names the machine is the top-level `runtime`.

The file the repository carries now has a measure of its own, and it is the stronger
of the two: six runs of the same built oracle at Pin10 with the reference clone clean —
`git status --porcelain` empty and `rev-parse HEAD`
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` — the build exit 0 with no warning and no
error, all six exit 0 with an empty stderr, and all six **477755 bytes and
byte-identical to the committed file and to each other**, each compared whole against
it at **9425 compared fields, 91 masked, none only in one side and none differing in
any of them**. Runs three and six were under `LANG=en_US.utf8` and the other four with
no locale variable set, so the earlier round's property holds on a file that now
carries three host-derived fields. The mask had nothing to mask on that set: the one
path that moved over the earlier thirty did not move over these six, so this file is
one of its own runs and the file those thirty measured was not.

The pin's split rule is its own and is the reason a Ferroan round trip proves
nothing here. The flush test at 3137 is `pos >= LLUDPServer.MAXPAYLOAD - 120`,
which is 1080 against `MAXPAYLOAD = 1200` (`LLUDPServer.cs` 239), and a flush
that is not the last user's re-arms from a copy of the first **42** bytes with
`pos = 43` and `count = 0` (3142-3151). `crates/ferroan-protocol/src/split.rs`
packs with `TRIGGER_MARGIN = 20` and per-section counts, so the two rules
disagree on where a reply breaks and on what the continuation carries, and only
the recording settles which bytes a C# region actually puts on the wire.
`AvatarPickerReply` is `Unencoded`
(`crates/ferroan-protocol/message_template.msg` 559-575, the declaration at 563),
which is why the file carries no zero-coded form: `Unencoded` is also why the
three-argument overload has no `zerocode` parameter and never reaches `ZeroEncode`
— only the five-argument one at 896-910 does, at 900 — so `zerocoded` is false on
every row and the plain datagram is the whole of it.

Sixteen cases cover the reply's own shapes and its three bounds. The zero-user
case is the early return at 3106-3112, which writes `data[42] = 0` by hand and
fixes `DataLength` at 43, so its datagram is 43 bytes and its record loop never
runs. Eight cover the name write at 3121-3127 and 3128-3134: one ordinary ASCII
pair, an empty first name, an empty last name, both empty (the 18-byte minimum
record that decides how many users fit before the split), a multi-byte pair whose
length bytes are wider than the names are in code units, an astral pair, a name
whose `StringToBytes` array is exactly 255 bytes and one whose array is 256 —
where `(byte)256` at 3122 writes **0** while the guard at 3123 is true and the
`BlockCopy` at 3125 still copies all 256, so the datagram carries a 256-byte name
behind a length byte of zero and every field after it is misaligned. That last
one is recorded as the pin writes it and nothing in the file repairs it;
[TB471](../../tranquillity-bugs/tb471-the-picker-writes-a-name-with-an-uncapped-length-byte.md)
and
[`client.avatar-picker-name-bytes`](../../limits/client.avatar-picker-name-bytes.md)
are where the divergence from it is decided. Three cover NULs in a name — an
embedded one, which the encoder stops at and drops the rest of, a trailing one,
which the count takes out, and a name that is only a NUL, which produces the
empty array. The sixteenth is the bound: a 4100-unit name makes the uncapped
one-argument `StringToBytes` return 4101 bytes, `(byte)4101` is 5, and the
`BlockCopy` at 3125 asks for 4101 bytes at offset 60 of a 4096-byte buffer and
raises `ArgumentException`. The case records the exception text and zero
datagrams, because nothing between the viewer's request and that copy bounds the
name — the flush test runs only *after* a whole record, so it cannot catch a
record that is itself too wide — and the mode catches it and carries on rather
than throwing, which is what keeps the run exit-0.

Three cases are the split. At 27 users of 40-byte records `pos` reaches 1083 on
the 26th, the count byte at 42 is set to 26 at 3139, the datagram goes out at
1083 bytes, `u < users.Count - 1` at 3142 is true so a fresh buffer is taken at
3144 and given nothing but the first 42 bytes at 3146, and the 27th user goes out
alone at 83 bytes with a count of 1 — the file carries `prefix42_hex` on every
datagram and `prefix_matches_first` on every one after the first, all true, which
is the continuation-equality the wire depends on and the part a Ferroan
re-encoder gets wrong most easily. At 26 users the same 26 records fill `pos` to
1083 and the flush block runs on the last index, where 3142 is false: no fresh
buffer, `count` reset to 0 at 3151, the `count > 0` test at 3154 false, and one
datagram and no second. At 300 users of the 18-byte minimum the split fires five
times, at indices 57, 115, 173, 231 and 289, each datagram 1087 bytes with a
count of 58, and the last ten go out through the trailing send at 223 bytes with
a count of 10. That case is also the answer to whether `(byte)count` at 3139 and
3156 can wrap: the largest count byte any datagram in the file carries is **58**,
because 58 eighteen-byte records already put `pos` past 1080 and the split always
fires first, so a 256-user reply is not reachable through this route however
many users are handed to it. Beside the cases the file carries `name_arrays`,
fourteen rows of `Utils.StringToBytes` over the shapes 3121 and 3128 can be handed
— including a lone high surrogate, which throws `IndexOutOfRangeException` — and
`bytes_to_string`, thirteen rows of the inbound `Utils.BytesToString` at
`LLClientView.cs` 9535 over the `Data.Name` field shapes a viewer can put in one,
so the two directions read against each other. `overloads` names every public
static signature the package declares under either name, sorted, because the
package carries a bounded two-argument `StringToBytes` the picker does not call
and a citation has to say which one it means.

Q953 added one top-level key to the same run, `search`, and it is the other half of
the door: where the sixteen cases above hand `SendAvatarPickerReply` a list the
oracle builds, `search` runs the code that decides the list. Thirty cases
give `UserManagementModule.HandleAvatarPickerRequest` (240-247) an account service
and a name cache and record the lookup `GetUserData(query, 500, 1)` (276-323) makes
and the reply or the silence it produces, in three passes — the account service at
285-306, the cache at 309-319 and `HGUserManagementModule.AddAdditionalUsers`
(64-155) at 321 — behind the five shapes the `[Modules]` section can take,
including the TB427 row where `Initialise` throws at 97 before it can decide
anything. Two of the three passes need a world outside the region and the file
brings one in: a recording `IUserAccountService` on the scene, and an `HttpListener`
stub on `127.0.0.1` at one of three **fixed** ports, `38081` to `38083`, answering
with a UUID, with a fault, or not at all. The ports are fixed rather than chosen
because the fixture is compared whole and cannot carry a moving address, and a host
that holds one of them fails the run naming the constant to change rather than
recording a port it did not mean to.

Two recorded fields decide what the region's nineteen-case replay can ask of the
file, and each is one the replay reads rather than restates. Every case carries
`scope_id` and every lookup carries it with it: **twenty-eight of the thirty** read
`44444444-4444-4444-4444-000000000001` and two read nil,
`a-disabled-module-subscribes-nothing-and-is-never-asked` and
`no-modules-section-raises-out-of-initialise`, neither of which reaches a handler.
The scope is recorded per case and not assumed because the region reads it off the
*regions* ini at `config.rs` 1450 and the assertion compares the posted field
against it, so a replay that configured its own region with nil and asserted nil
would pass with every account search losing its scope — which is what putting nil in
place of `config.scope_id` at `circuit_dispatch.rs` 189 measured, nineteen cases and
all green. `expired_stamps` is on all thirty cases and is `[]` on twenty-nine. It
is non-empty only on `an-expired-entry-is-still-searched-until-a-sweep-takes-it`,
whose row carries the seed's ids beside the two booleans `stamp_is_positive` and
`stamp_is_behind_now`, `Purge`'s own test at `ExpiringCacheOS.cs` 117-118 taken
apart into figures, and `search.stamps` says the Rust side reads the ids and those
two booleans and not the four masked figures beside them. The never-stamped and the
future-stamped cases stay recorded outcomes and not intervals: the stamp there is
the case's `expiry_ms` on the pin's side and the arrival path's on this one, two
figures no read inside a run of a few seconds can tell apart.

`culture` is the rule the cache pass's `ToLower` and one-argument `StartsWith`
follow, measured with the pin's own two culture setters installed rather than
assumed: `Culture.SetCurrentCulture()` and `SetDefaultCurrentCulture()`
(`Culture.cs` 99-107), applied by `ProcessSetupService.Apply` (31-35), both options
defaulting true at `ProcessSetupOptions.cs` 18-19, giving `en-US` and lcid 1033.
The row's nine keys are `installed_by`, those three values,
`expression_at_310_and_317`, `pairs`, `ignorable`, `mark` and `boundary`.
**Twenty-five** pairs carry the name and the query, the
lower-cased form of each side under both `ToLower` and `ToLowerInvariant`, and the
pin's own expression at 317 against six comparisons. The rule they settle: the
pin's expression agrees with `CurrentCulture`, `CurrentCultureIgnoreCase`,
`InvariantCulture` and `InvariantCultureIgnoreCase` on all twenty-five and disagrees
with `Ordinal` and `OrdinalIgnoreCase` on **ten**, in three groups — the three whose
two sides are two Unicode spellings of one accented letter, the four whose two sides
differ by a U+200C join control one carries and the other does not, and the three
whose first letter carries a mark under it; it does not treat an accented
letter as its base letter, does not expand ß
or Æ, and an empty query matches everything. The pin answers true on sixteen of the
twenty-five. Three rows,
`a-dotted-capital-I-under-a-plain-i`, `a-dotted-capital-I-pek` and
`a-dotted-capital-I-in-the-middle-of-a-name`, are decided by the lower-casing and
not by the comparison — en-US maps U+0130 to a single U+0069 where
`char::to_lowercase` follows Unicode's full mapping and gives U+0069 U+0307 — and
`lower_is_invariant` is false on those three and on no other. That was recorded here
as a divergence a Rust port inherits and it is not one any more.

Three elements of the row are a measurement of one runtime's collation data and not
of the C# source, and each is something the prefix rule rests on. `ignorable` is the
first and the one this file described before the boundary was in it: asking every
code point in U+0000..U+10FFFF whether `("Qa" + c + "Zb").ToLower()` begins with
`"QaZb".ToLower()` under the same culture, and the 962 code points in 88 ranges it
found were then the whole of what the rule dropped, which is why the paragraph that
introduced it called them the strip the rule carries. They are not that any more. A
code point carries more than one element wherever it has a canonical decomposition,
and a mark follows the letter the query ends on, so a rule with one boundary and one
element past it gets the boundary wrong in both directions; the rule now decomposes
each side into elements and walks the two streams in lockstep, an ignorable on either
side being skipped without the other moving, and the 962 are the set the walk skips
and not a set the walk erases — `collect` keeps them precisely because the walk has
to see them. `mark` is the second set the boundary needs and the one `ignorable`
does not reach: the code points whose collation element weighs as nothing at the
primary level and as something at the secondary one, **678 code points in 163
ranges**, asked of every code point in U+0000..U+10FFFF for the same reason and
being the code points the boundary branch turns away. Its probe is `ignorable`'s
with the tail taken off — does `("Qa" + c + "Zb").ToLower()` *not* begin with
`"Qa".ToLower()` — so no code point is excluded the way U+005A and U+007A are, and
two counts beside the ranges say the branch looks at one element and no further:
`join_control_before` is zero for every code point, because an ignorable is skipped
before the combining-character test is reached, and `join_control_after` equals
`count` exactly, because a mark still answers false with a join control behind it.
`nonstarter_count` 934 and `nonstarter_in_mark` 458 are a Python
`unicodedata.combining` measurement and not a .NET one, and they say the set is not
the set of marks in the Unicode sense: U+093F the Devanagari vowel sign I is one of
the 476 outside it and carries a primary weight of its own, so
`a-spacing-mark-with-a-primary-weight-of-its-own` answers true.

`boundary` is the third and is not a set but the rule's own answers, row for row.
Twelve atoms are asked over the lengths 1 and 2 and five over the length 3, and
every prefix of every string the enumeration produces is a row, the empty prefix
included: 24 rows at the first length, 432 at the second and 500 at the third,
**956 rows of which 843 answer true**, each row `[name, query, answer]` and the
answer the pin's own expression gave. The enumeration is recorded beside the rows —
`atoms`, `triple_atoms`, `lengths`, `probe`, `row_shape`, `count` and `true_count` —
so the Rust test checks the row count against a spec and not against a figure typed
twice. The case table is a measurement of the same kind and the only one the
fixture does not carry: 21 code points out of 1,112,064 where the two runtimes'
lower-case maps differ, recorded in `CASE_DELTA` in
`crates/ferroan-client/src/name_prefix.rs`.

**Three fields of `search.culture` are the host's and the rest are not, and they are
named here rather than left for a compare on another machine to
discover.** The fixture is compared whole against a fresh run with four field
names masked, so a field the machine decides fails the compare on a machine that
differs. Three used to be written here and are not. `culture_before` and
`default_thread_current_before` read `CultureInfo.CurrentCulture` and
`DefaultThreadCurrentCulture` *before* the pin's two setters run, so what they
carry is the host's locale environment and not the pin's: the same built oracle,
run on this host once with no locale variable and once under `LANG=en_US.utf8`,
wrote `""` and `"en-US"` — five bytes in a file the mask does not cover, and the
committed recording was the `""` one. `installed_cultures` was
`CultureInfo.GetCultures(CultureTypes.AllCultures).Length`, a count over the
runtime's own ICU culture data; nothing in the pin calls `GetCultures`, and no
knob on this host moved it — `DOTNET_SYSTEM_GLOBALIZATION_PREDEFINED_CULTURES_ONLY`
as an environment variable and as a `runtimeOptions` config property,
`--fx-version 10.0.14` against the installed `10.0.15`, `LC_ALL=C` — so what it
recorded was this host's ICU build and not a revision's, and it went rather than
stay unexplained. `DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1` is the one setting
that does change the picture, and it changes it completely: the pin's own
`Culture.cs` 84 constructor throws under it and the run dies with a
`TypeInitializationException` before it records anything, which is the same
dependency seen from the other end. What is left in the row is the three values
the pin's setters install — `culture`, `default_thread_current` and `lcid` — the
two literal sentences beside them, and `pairs`. `ignorable`, `mark` and `boundary`
are the three exceptions and the generator says so of each in as many words:
`IgnorableRow`, `MarkRow` (3095) and `BoundaryRow` (3205) in
`tools/profiles-oracle/PickerCases.cs` each ask this runtime's collation data a
question, over every code point in U+0000..U+10FFFF for the first two and over a
corpus of twelve atoms for the third, so 88 ranges in the first, 163 in the
second and 956 answers in the third are a function of the host's ICU build and not
of the pin's C# — `BoundaryRow`'s own remarks say it of itself. This paragraph said
one and named `ignorable` alone for as long as the row carried one such element,
and `mark` and `boundary` are what made it three. A whole-file compare on
a host with different ICU data fails on any of the three, and that failure means
the table in `crates/ferroan-client/src/name_prefix.rs` — `IGNORABLE` for the first
and `MARK` for the second — is to be re-measured and not that the recording is
wrong. `pairs` is the same data over twenty-five fixed pairs, so an
ICU build can move it too, but only if one of those twenty-five answers flips, and
`boundary` is the same data over 956 fixed rows and moves the same way, a single
flipped row reddening far more of the compare than one of twenty-five does. The
one field in the whole file that *names* the machine is the top-level `runtime`,
which the README already states and which no mask covers; it is a statement of
what produced the file and not an input to any comparison the Rust side makes.

`purge` witnesses the sweep on two caches built at the 500 ms floor rather than at
the module's own 120000. `explicit` plants one entry a millisecond behind the clock
by writing the control table directly — `Add`'s clamp at 184 makes the smallest
positive deadline the cache's whole interval, so no argument to `Add` can produce
one already past — and calls `Purge` reflectively without waiting, so the sweep
recorded is the one it asked for: the planted entry goes and the `int.MinValue` one
stays. `self_sweep` adds one positive entry and waits for `Values` to drop rather
than for a schedule, bounded and throwing rather than recording a sweep that did not
happen. A fixed sleep was the shape this row first carried and it was a coin flip,
because `CheckTimer` (65-68) arms a one-shot timer at the same interval the clamp
forces the deadline to: over twelve runs the entry was gone after a 600 ms wait in
two and still there in ten.

What the recording does not witness is as much as what it does. Every
`sequence_number` is 0 and every `sequence_hex` is `00000000`, because those four
bytes are `SendPacketFinal`'s to write and that method is never reached here; on a
real region they carry the client's own counter, and a Ferroan implementation
compared against this file is compared against the pin's bytes and not against a
region's. Nothing is zero-coded, nothing is socketed and nothing is throttled:
`unacked_method_assigned` is true on every row because the header's flags byte is
`Helpers.MSG_RELIABLE` (64) and 917-918 assigns the resend delegate, and the
delegate is recorded as assigned and never run. The sixteen `cases` do not witness
the search that produces their user list — they call `SendAvatarPickerReply`
directly with a list the oracle builds, so row order, the prefix match,
deduplication, the account service's three disagreeing backends and the
`m_userCacheByID` leg are all outside them, and
[`region.avatar-picker-rows`](../../limits/region.avatar-picker-rows.md) is where
those bounds are recorded instead. `search` witnesses the search. What it does not
witness is the other world: the four rows that reach a grid ask a stub, and nothing
in the file is what a real agent service would say, so the request body is the
whole of what the pin sends — and Ferroan has no client for that call, `get_uuid`
over XML-RPC to another grid's agent service, behind the bad-URL gate at
`HGUserManagementModule.cs` 128, which `a-url-already-marked-bad-is-not-asked-again`
witnesses by starting the stub and recording zero calls. Every id, name and address
is invented by `PickerCases.cs` and names nobody: the viewer is the nil-ish id
`botprofile` uses, the query and user ids are counter-filled placeholders in two
distinct blocks and `search` adds four more of its own, `88888888-…` for seeded
cache entries, `77777777-…` for the account rows the stub answers with,
`55555555-…` for the UUID the stub answers a `get_uuid` call with and `44444444-…`
for the region scope the lookups are posted under, and the endpoint is the RFC 5737
documentation address `192.0.2.7:54616`. `Placeholder` mints a digit from 2 to 9 and
no other, so three ids in the file are not its: the viewer above, the nil
`00000000-0000-0000-0000-000000000000` that stands for an entry no cache holds, and
`11111111-1111-0000-0000-000100bba000`, the pin's own `Constants.m_MrOpenSimID`
(Constants.cs 84-85). The `Initialise` rows carry the last because `Initialise`
1344-1354 calls `AddSystemUser` twice (1346-1347) and one of the two it adds is
`Mr Opensim`. `$.synthetic_values` in the file carries a shorter version of this
sentence with no count, and still says every id is invented.

Four readers hold it, and none restates a row.
`recording()` in `crates/ferroan-client/src/circuit_avatar_picker.rs` 476
`include_str!`s the file, and the seven tests beside it compare a Ferroan datagram
against the rows: the header, the flags, the empty extra block and the body of
every case the pin answered; the empty list as one short datagram and not the tail
of an empty loop; the two flush offsets against the recording's own figures;
`name-array-256-count-wraps` as a cut and not a match; `name-wider-than-the-buffer`
as a refusal and not a match; and the fourteen `name_arrays` between them, ten
matched, two cut and two witness-only, the three counts required to add up to the
fixture's own. `picker_recording()` in `crates/ferroan-region/src/main.rs` 6865
does the same on the route side: a real (26) over a real socket through the real
circuit and dispatch, the (28) required byte for byte on the socket that asked.
`the_name_array_count_is_the_one_the_pinned_encoder_allocated_for` in
`crates/ferroan-protocol/src/tests.rs` 307 reads the file off the filesystem rather
than `include_str!`ing it, and takes the count rule over the twelve rows a Rust
`String` can hold an input for. `recording()` in
`crates/ferroan-client/src/name_prefix.rs` 859 is Q953's and reads the
`search` block rather than the datagram cases: eleven of its thirteen tests take the
twenty-five pairs under `search.culture.pairs`, the 962-entry `ignorable` table, the
678-entry `mark` table, the 956-row `boundary` corpus or
`search.cases` out of the fixture, and `the_recorded_cache_pass_replays_over_every_seed_it_decides_alone`
replays the cache pass at 309-319 over fifteen of the thirty cases' own seeds,
asserting the rows the pin answered and not a list any of them restates, with the
other fifteen named in a second list the test holds against the recording in both
directions. `a_26_replays_the_recorded_search_cases_through_the_regions_own_dispatch`
in `crates/ferroan-region/src/main.rs` reads the same block on the route side and
drives nineteen of the thirty through a real region, eighteen of them under the
scope their own case records, written into the region's `[Fixture Region]` because
`config.rs` 1450 reads `ScopeID` off the regions ini, and the expired one given its
interval and not its outcome: a deadline a millisecond behind the clock, written
through `RegionNames::expire` at `names.rs` 523, because `Add`'s clamp at
`ExpiringCacheOS.cs` 184 leaves no argument to `Add` that produces one.

What those settle is the (28)'s bytes, the name field's width under
[`client.avatar-picker-name-bytes`](../../limits/client.avatar-picker-name-bytes.md)
and the count rule beside it. What they do not settle is everything above them:
how many searches one circuit may have out
([`client.avatar-pickers`](../../limits/client.avatar-pickers.md)), the 256-datagram
backstop, the sequence numbers, the socket, the throttle and the other world's
answer all stay where the paragraphs above put them. Regenerate the file from the
repository root with the build command at the top of
[tools/profiles-oracle/README.md](../../../tools/profiles-oracle/README.md) and
then

```sh
dotnet .scratch/profiles-oracle/artifacts/bin/ProfilesOracle/release/ProfilesOracle.dll picker \
  > fixtures/avatar-picker/picker.json
```

The mode takes no arguments and the `pin` it writes is measured, not recorded: the
project binds the reference root it compiled against into the assembly as
`FerroanRef` metadata, `PickerCases.MeasuredPin` reads it back, runs
`git rev-parse HEAD` on that checkout, requires it to equal the revision
[docs/REFERENCES.md](../../REFERENCES.md) lists for the `OpenSim-Tranquillity`
row through `ReferencePins.Revision`, and requires `git status --porcelain` to be
empty, so a pin move, a dirty checkout or a build against the wrong revision fails
the run rather than write a revision it did not run against. There is no `verify`
counterpart the way `tools/compressed-split-oracle` has `generate|verify` against
a digest: this mode is generate-only, the fixture is checked by re-running it and
comparing, and the sha256 above is a check a reader can run rather than one the
oracle runs for them. [docs/found/Q920.md](../../found/Q920.md) records the rest
of what the two doors do and what this item did not build.