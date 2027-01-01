# Profiles fixtures

`service.json` is the recorded `POST /` JSON-RPC sequence the pinned
`UserProfilesConnector` answers on SQLite. It was produced by
[`tools/profiles-oracle`](../../tools/profiles-oracle/README.md) at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10), against a `BaseHttpServer`
the oracle starts on loopback with the real connector registered on it. It is
not a Ferroan round trip and not a hand-written expectation.

Each step is

| field | meaning |
| --- | --- |
| `label` | what the case is for |
| `body` | the exact request body posted |
| `shard` | whether `X-SecondLife-Shard` was sent |
| `requestType` | the `Content-Type` sent; every case but the last two is `application/json-rpc` |
| `status` | the HTTP status. `-1` marks the two cases the pin answers with a 500 and no body, where the oracle could not read a reply |
| `contentType` | the response `Content-Type`, which the pin leaves at its `text/html; charset=UTF-8` default |
| `reply` | the response body, lower-case hex |
| `clock` | on a classifieds write, the `CreationDate` epoch the pin stamped |
| `expiration` | on the same, the `ExpirationDate` epoch |

`clock` and `expiration` are the only values in the file that vary between
runs: `MySQLUserProfilesData.cs` 186-201 (and the PostgreSQL and SQLite
equivalents) compute both from `DateTime.Now`, seven days out when `Flags` is
2 and 365 days otherwise. A comparison pins the Rust clock to `clock` and then
compares every other byte exactly, so a wrong duration rule still fails.

`trust.json` is the same shape and the same revision, and records the seventeen
observations `service.json` carries none of
(`ProfilesOracle.dll trust generate <pin> <port> <path>`, one loopback
`BaseHttpServer`, five phases): the five caller-state observations, the six
strict-constructor refusals the handlers' five
`new UUID(request["<key>"].AsString())` sites answer
(`UserProfilesHandlers.cs` 88, 145, 199, 277 and 499), and the six cast
refusals the ten `ContainsKey` handlers' hard `(OSDMap)` cast answers:

| step | what it measures |
| --- | --- |
| `empty handler table` | the pin's `POST /` before any connector touches the server, so its JSON-RPC handler table is empty |
| `disabled section` | the same body after the connector a section that is not enabled builds, whose constructor returns at `UserProfilesConnector.cs` 71-75 |
| `forged shard marker, no shard header` | a body carrying `__opensim_llhttprequest: true` with no `X-SecondLife-Shard` header |
| `forged untrusted address` | a body carrying `__opensim_remote_address: "10.1.2.3"` from the loopback the trust list answers |
| `forged loopback address and false marker` | a body carrying both keys, posted **with** the shard header |
| `strict uuid avatarclassifiedsrequest creatorId missing` | the whole `-32604` envelope the pin answers `avatarclassifiedsrequest` with an empty `params` map |
| `strict uuid classified_delete classifiedId missing` | the same for `classified_delete` reading its absent `classifiedId` |
| `strict uuid avatarpicksrequest creatorId missing` | the same for `avatarpicksrequest` reading its absent `creatorId` |
| `strict uuid picks_delete pickId missing` | the same for `picks_delete` reading its absent `pickId` |
| `strict uuid image_assets_request avatarId missing` | the same for `image_assets_request` reading its absent `avatarId` |
| `strict uuid avatarclassifiedsrequest creatorId not a uuid` | the same refusal for a `creatorId` whose text is not a UUID |
| `cast params array` | the whole `-32604` envelope the pin answers `classified_delete` with a `params` of `[1,2]`, whose hard cast throws |
| `cast params string` | the same for a `params` of `"text"` |
| `cast params integer` | the same for a `params` of `7` |
| `cast params real` | the same for a `params` of `7.5` |
| `cast params boolean` | the same for a `params` of `true` |
| `cast params null` | the same for a `params` of `null` |

The first two are byte-identical, which is the measurement behind
`a_disabled_section_registers_nothing`: `POST /` is the server's route
(`BaseHttpServer.cs` 639-667) and not the connector's, so a disabled section
leaves the server answering 200 with `-32600` "No handler defined for
picks_update" and not a 404. The forged three are the replacement measurement:
each body's forged value and the dispatch's own value have opposite answers, so
the recorded reply says which one the gate read. The strict six carry the whole
envelope the server's catch (`BaseHttpServer.cs` 1471-1477) formats around the
constructor's own `Invalid UUID` message, so
`a_strict_uuid_site_answers_the_recorded_refusal` compares the pin's answer
byte for byte; every one of those bodies is refused before the store is
reached. The cast six carry the same whole envelope around the
`InvalidCastException` each `params` form throws at the cast (`UserProfilesHandlers.cs`
144), so `a_non_map_params_answers_the_cast_text_the_record_carries` compares
the wrapper's wording and composition against the pin's bytes and not against a
string it formats from its own reading of the catch; the bodies are
`scalars.json`'s `cast_errors` literals and the oracle posts `ScalarCases.CastBodies`,
the same six, so the two records cannot drift. No step of this file carries a
wall-clock stamp, so `cargo xtask profiles trust-verify` compares the replies as
recorded and masks nothing.

`service-mysql.json` and `service-postgres.json` are the same 61 steps
recorded over the MySQL and PostgreSQL backends, by the `service-mysql` and
`service-postgres` modes of the oracle (Q34f). Their replies differ from
`service.json` where the backends do — the differences
[docs/found/Q34.md](../../docs/found/Q34.md) lists — and each is re-recorded
from the pin, replayed through the Rust service over the same dedicated
database and compared with the wall-clock stamps normalised by
`cargo xtask profiles service-verify mysql` and `... postgres` — the stamped
arithmetic compared exactly on PostgreSQL and within the two runs' recorded
write intervals on MySQL, whose upsert leaves `creationdate` at the row's first
write.

`conv.json` is a different kind of record: 65 strings and what .NET 10 makes of
each, written by `ProfilesOracle.dll conv` at the same revision and checked in
so `crates/ferroan-services/src/profiles/convert.rs` is tested against the
pinned runtime rather than against a reading of it. Each record is

| field | meaning |
| --- | --- |
| `input` | the string, which is what a column value reaches after `System.Data.SQLite` materialises it |
| `bool_try_parse` | `{ok, value}` of `bool.TryParse`, which trims whitespace and NUL and accepts only the two words |
| `int_try_parse` | `{ok, value}` of `int.TryParse` |
| `uuid_try_parse` | `{ok, value}` of `UUID.TryParse`, which leaves the zero UUID on failure |
| `new_uuid` | `{ok, value}` of `new UUID(string)`, which throws where `TryParse` refuses and keeps the first 32 hex digits |
| `convert_to_int32` | `{ok, value}` or `{ok: false, error, message}` of `Convert.ToInt32` |
| `convert_to_int16` | the same for `Convert.ToInt16`, which is the line a classified price past 32767 stops at |
| `convert_to_uint32` | the same for `Convert.ToUInt32`, which `classifiedflags` goes through before a `(byte)` cast |

The inputs are the grammar's edges rather than random text: the two words in
each case, padded with whitespace and with NUL; the int bounds and a value past
each; a UUID with and without its hyphens, short, long and non-hex; and the
number forms `Convert.To*` accepts and refuses.

`members.json` is `ProfilesOracle.dll members` at the same revision: the
`OSD.SerializeMembers` and `OSD.DeserializeMembers` forms of the six
`UserProfiles` model classes, each at its set values and at its C# defaults. It
is checked in so `crates/ferroan-services/src/profiles/wire/members.rs` is
tested against the pinned runtime rather than against a reading of it. Each
record is

| field | meaning |
| --- | --- |
| `label` | the class, and whether the case is at its set values or its defaults |
| `serialized` | what `OSDParser.SerializeJsonString` writes for the class, the members a `false`, the integer `0`, an empty string, the zero UUID or undef drops left out |
| `types` | the OSD type `OSD.SerializeMembers` reflection gives each public field, in declaration order, the fields `serialized` drops included |
| `round_trip` | what `SerializeMembers` writes after `DeserializeMembers` reads `serialized` back into a fresh instance |
| `same` | whether `round_trip` equals `serialized`, true for every case |

The defaults cases are what settles the dropping rule: a default
`UserClassifiedAdd` lists all fifteen field types but its `serialized` is
`{"GlobalPos":"<0,0,0>"}` alone, and a `UserAppData` keeps its `UserId` because
that field is a `string` holding the zero UUID's text while a `UUID` field at the
zero UUID is dropped.

The file carries two more arrays beside `members`, both about a map whose member
is the wrong OSD type for the field it lands in. `DeserializeMembers` reads a
field by the type the field declares, so such a member is coerced rather than
skipped, and the coercion is the rule `wire/members.rs` implements.

`mismatch` is one map per class in which every member carries the same OSD type:

| field | meaning |
| --- | --- |
| `label` | the class |
| `variant` | the OSD type every member carries: `OSDString`, `OSDInteger`, `OSDReal` or `OSDBoolean` |
| `value` | that variant's own `SerializeJsonString` text, which is what the Rust side rebuilds the map from |
| `after` | what `SerializeMembers` and `SerializeJsonString` write for the instance `DeserializeMembers` left, or `{ok: false, error, message}` where the pin threw |

`coerce` is one row per (declared kind, form a body can carry that field), and
it is the finer record: which of the five kinds and the one field whose C#
default is null, and what the field holds afterwards.

| field | meaning |
| --- | --- |
| `kind` | `uuid`, `int`, `byte`, `bool`, `string`, or `string, null default` for `UserProfileNotes.Notes` |
| `field` | the field the row reads, which the test asserts against the kind so a cell cannot be read by a kind that does not carry it |
| `input` | the OSD type the member carries |
| `text` | its `SerializeJsonString` text |
| `bits` | on a Real only, its IEEE-754 bits: `NaN` and the two infinities have no JSON number that round trips to them |
| `value` | the field afterwards, or `{ok: false, error, message}` where the pin threw |

`coerce_numbers` is the JSON number texts a body can carry where an `int` field
is expected, and what the pin's reader boxes each into:

| field | meaning |
| --- | --- |
| `text` | the number as a body writes it |
| `type` | the OSD type it becomes — an `OSDInteger` is thirty-two bits wide, so `2147483648` and the values around it are a Long |
| `osd` | `SerializeJsonString` of that value |
| `field` | what a fresh `UserClassifiedAdd`'s `CreationDate` holds after the read |

The one text the pin's cast throws on, `9223372036854775808`, is recorded as
`{ok: false, error, message}`; it is the literal `service.json`'s "number past
long" step carries, and the capture answers it 500 with no body.

`scalars.json` is `ProfilesOracle.dll scalars` at the same revision: the two
texts a Real goes out as, the answer to a UUID text, what the pin's own JSON
reader makes of an `id`, what `OSD.AsString` answers for each OSD type a body can
carry, what its reader and writer make of the request bodies a body can
arrive in, and what the ten `ContainsKey` handlers' `(OSDMap)` cast throws for
each variant. Every value is a
literal in `ScalarCases.cs`, so the file is that mode's stdout byte for byte and
carries no clock, no database and no server. `reals` is

| field | meaning |
| --- | --- |
| `label` | the value as it is written in `ScalarCases.cs` |
| `bits` | its IEEE-754 bits in lower-case hex, which is what the Rust side rebuilds it from: a negative zero, `NaN` and the subnormal have no JSON number that round trips to them |
| `as_string` | `{ok, value}` of `OSD.AsString`, the text the reply's `id` carries when the request sent a number |
| `json` | the same of `OSDParser.SerializeJsonString` |
| `to_string_invariant` | `double.ToString(CultureInfo.InvariantCulture)`, recorded beside the two OSD answers |
| `to_string_g_invariant` | the same under the `"G"` format |

and `uuid_text` is

| field | meaning |
| --- | --- |
| `input` | the text, as a request body carries a UUID field |
| `try_parse` | `{ok, value}` of `UUID.TryParse` |
| `new_uuid` | the same of `new UUID(string)` |
| `field` | what `OSD.DeserializeMembers` leaves in a fresh `UserClassifiedAdd`'s `ClassifiedId` after reading `input` as a map member |

and `json_id` is the sixteen bodies the wire layer's end-to-end test posts, read
by the pin's own `OSDParser.DeserializeJson` — the call `BaseHttpServer.cs` 1433
makes inside a `try` that catches only `LitJson.JsonException`. Nine of them are
numbers, spanning .NET's exponent window and a literal past `double`'s range; the
other seven are the `id` forms that are not a Real — a boolean both ways, an
integer, a JSON string, and the `null`, `{}` and `[]` bodies — because the
handler copies `val.AsString()` whatever the value turned out to be:

| field | meaning |
| --- | --- |
| `literal` | the `id` the body sends |
| `body` | the whole request body, which is what the test posts |
| `id_type` | the OSD type the reader boxed the `id` as |
| `as_string` | `OSD.AsString` of that value, which is what `HandleJsonRpcRequests` copies into the reply's `id` |
| `id_json` | `{ok, value}` of `SerializeJsonString` of a one-member map holding `OSD.FromString(as_string)`, which is the reply's opening for that `id` — the text the wire carries, not the characters above, so an infinity is an escape and not U+221E |
| `error` / `message` | where the reader threw, in place of the three above |
| `json_exception` | whether the throw is a `LitJson.JsonException`, the one type the catch clause names |

`json_exception` is what decides the status, and the record says so rather than
assuming it: the one body it is false for, `9223372036854775808`, throws
`System.InvalidCastException`, escapes the catch clause, and answers the 500 with
no body that `service.json` records for the same literal.

Three of those bodies — `null`, `{}` and `[]` — answer the empty string, and the
reply therefore carries **no `id` member at all**: `JsonRpcResponse.Serialize()`
ends in `OSDParser.SerializeJsonString` of the reply map, and that writer drops a
member whose value is the empty string. `service.json`'s "null id" step is the
capture of the same rule, answering `{"jsonrpc":"2.0","result":[]}`.

`osd_as_string` is `OSD.AsString` of each OSD type a body can carry, recorded
beside the JSON the same value writes as:

| field | meaning |
| --- | --- |
| `label` | the form, as it is written in `ScalarCases.cs` |
| `type` | the `OSDType` the pin boxed it as |
| `as_string` | `{ok, value}` of `OSD.AsString` |
| `json` | the same of `OSDParser.SerializeJsonString` |
| `bits` | for the five Reals, its IEEE-754 bits in lower-case hex, since `NaN` and the two infinities have no JSON number that round trips to them |

The row that matters is the first: a boolean answers **`"1"` or `"0"`**, not
Rust's word for it, and `wire/value.rs`'s `as_string` models that call while
`wire/members.rs`'s `text_of` delegates to it, so one measurement covers both.
The empty-string row is the other one: its `json` is the two quote characters,
which is what `SerializeJsonString` writes for a bare empty string, the drop
being a rule about map members and not about a value written on its own.

`string_bodies` is 31 request bodies whose `v` member carries one escape form,
each recorded three ways because one is not enough:

| field | meaning |
| --- | --- |
| `label` | the form, as it is named in `ScalarCases.cs` |
| `body` | the whole request body, which is what the test parses |
| `type` | the `OSDType` the reader boxed `v` as, always `String` |
| `units` | the UTF-16 code units the .NET string holds, which is what it can hold that a Rust `char` cannot |
| `utf8_hex` | the bytes .NET puts on the wire for it, in upper-case hex |
| `serialized_hex` | the bytes of `SerializeJsonString` of the whole map, hex so that a lone surrogate cannot break the record's own encoding |

The array measures the reader's escapes and the writer's, and the two rules are
not the same one. The reader turns a high escape and the low one after it into the
one astral character, and answers U+FFFD for a broken half — which is what .NET's
own UTF-8 encoding writes for it, so those rows matched before the rejoin existed.
The writer escapes **every** character outside `0x20..=0x7E` as a `u` escape with
upper-case digits; `/` and the raw run from space to tilde are the exceptions,
measured at both ends, and an astral character goes back out as the two escapes
its units are.

One form is recorded and not matched: a lone surrogate. The pin's string keeps the
unit and writes it back unchanged, while a Rust `String` holds no surrogate, so
the port reads U+FFFD and writes that. The four rows whose units hold a broken
half are asserted to *differ* rather than to match.

`malformed_bodies` is 17 bodies the handler answers for, each recorded as the
throw it raises:

| field | meaning |
| --- | --- |
| `label` | the body, as it is named in `ScalarCases.cs` |
| `body` | the whole request body |
| `serialized_hex` | where the body reads, the bytes of `SerializeJsonString` of the map it produced |
| `error` / `message` | where it threw: the exception's full name and its message, which is what the reply's `error.message` carries |
| `json_exception` | whether the throw is a `LitJson.JsonException`, the one type the catch clause names |

Two bodies read and one throws a cast that escapes the catch clause; the other
fourteen are caught. Ten of those fourteen carry a message the port does not send,
and the rule separating LitJson's three texts is not derivable from them —
[docs/found/Q34d.md](../../docs/found/Q34d.md) records the table and why.

`decoder_bodies` is nine bodies in the four byte orders a request can arrive in,
each recorded as the bytes the pin read and what it made of them:

| field | meaning |
| --- | --- |
| `label` | the body, as it is named in `ScalarCases.cs` |
| `codec` | the encoding it was written with: 0 UTF-16LE, 1 UTF-16BE, 2 UTF-32LE, 3 UTF-8 with a mark, 4 UTF-8 without |
| `body_hex` | the bytes the pin read, mark included, so a test drives that body rather than one it re-encodes |
| `units` / `utf8_hex` / `serialized_hex` | where it reads, as for `string_bodies` |

All nine read. The pinned reader honours every byte order mark, so the port's
decoder switching on the mark is the pin's rule and not a tolerance it added, and
the four rows carrying U+1F600 decide the reader's surrogate rejoin: a UTF-16
body holds that character as two units and the pin rejoins them. The first run of
this array measured nothing and said the opposite, because `Encoding.GetBytes`
does not write the preamble and every "with BOM" row went out unmarked.

`cast_errors` is the `(OSDMap)json["params"]` cast the ten `ContainsKey`
handlers make, once per arm of `cast_params` in `handlers.rs`:

| field | meaning |
| --- | --- |
| `label` | the variant, as it is named in `ScalarCases.cs`: one of the six bodies a request can carry, the `uuid` form the mode builds in code, or the `map` the cast accepts |
| `params_literal` | the member's own JSON text, on the six body rows, which is what the end-to-end test puts in a whole request envelope |
| `ok` / `count` | where the cast accepted, the map's member count |
| `error` / `message` | where it threw: `InvalidCastException` and the pinned package's own text, which the handler's catch wraps in the server's `[BASE HTTP SERVER]:` form |

The seven throws are what no capture step carries: every captured `params` that
reaches one of the ten is either absent or a map, so the cast texts rest on this
array alone, and both tests that read it — the arm loop in `handlers.rs` and
the end-to-end test in `profiles_service.rs` — go red on a reworded arm.

`as_string` and `json` are **not** the same text for the same value. Over the
thirty-two values the record shows the exponent letter's case (`1e-05` against
`1E-05`) and what an infinity is (U+221E against `Infinity`) as their only two
differences, both texts fixed from -4 to 16 and exponential below -4 and from 17
up; the writer appends `.0` to a text carrying neither a decimal point nor an
exponent, so `2.0` goes out as `2.0` and `NaN` as `NaN.0`. `field` equals
`try_parse`'s answer wherever that succeeds and the zero UUID wherever it
refuses, which is the rule `wire/members.rs` reads a UUID field through.

`service.json`'s nine envelope steps are read by
`crates/ferroan-services/src/profiles/wire/tests.rs` through `include_str!`; the
other fifty-two steps and the eighteen handlers themselves are replayed by
`crates/ferroan-services/tests/profiles_service.rs` (P1.11e), and
`cargo xtask profiles service-verify` re-records this file from the pin and
compares the two with the wall-clock stamps normalised — the six stamped steps'
`clock` and `expiration` fields are what make that byte compare possible.
`trust.json` is read by the four tests at the top of
`crates/ferroan-services/tests/profiles_service.rs` — the disabled section
against its recorded reply, the three forged bodies from both peers, the
six strict-constructor refusals byte for byte, and the six cast refusals byte
for byte — and `cargo xtask profiles trust-verify` re-records it from the pin.
`conv.json` is read by `convert.rs`'s tests, and `members.json` and
`scalars.json` by the wire layer's member and scalar tests, each through
`include_str!`, so a missing file fails the build rather than skipping the
check. `scalars.json`'s `uuid_text` array is read by `convert.rs`'s tests as
well, so both UUID readers are proved against the record and not only against
the literals beside their assertions; `cast_errors` is read twice — by the arm
loop in `handlers.rs` through `include_str!` and by the cast test in
`profiles_service.rs` through the file, which drives each literal's recorded
body from `trust.json` and compares the whole reply the pin answers, checking
the reply also carries the row's message; every array in `members.json` and
`scalars.json` is read by a test, and one that is not would be a column nobody
checks.

`global-pos.json` is not a service reply but a grammar, and the same shape as
the rest: recorded by `ProfilesOracle.dll global-pos` at
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`, because `Vector3d` is a NuGet
assembly with no source in the pin. It holds three arrays — `culture` (nine
fields of `Utils.EnUsCulture`, the culture the scan forces before it parses
anything), `doubles` (fifty-one components and what
`double.TryParse(text, NumberStyles.Float, EnUsCulture)` makes of each) and
`rows` (eighty texts and what `Vector3d.TryParse` makes of each, with the three
components by IEEE-754 bits so `NaN`, both infinities and `-0.0` survive the
record). It is read by the six tests in
`crates/ferroan-region/src/global_pos.rs` through `include_str!`, which match all
eighty rows and all fifty-one grammars by bits against
`ferroan_region::global_pos::parse_global_pos`. Two of the eighty rows carry an
astral character and record both its UTF-16 unit count and its rune count,
because the pin's scan and its five length guards are arithmetic on units and the
fixture is what shows the difference is not observable here.

`reads.json` is `ProfilesOracle.dll reads` at the same revision: the four reads
Q860's row turned on, in eight top-level keys — five arrays and `pin`, `culture`
and `runtime` beside them, the last two saying which compare produced two of the
five. `applied` is what `OSD.DeserializeMembers(ref parameters,
resultmap)` leaves on a request object a reply does not answer, over five
shapes — the first the one `PickInfoRequest` builds, so the recorded
missing-pick reply's `GlobalPos` alone leaves the two
identifiers the request carried. `ids` is what `AsUUID` answers for a row id
that is not a UUID text, over nine rows, with the pin's own unguarded indexer
beside the row that has no id member at all. `order` is the permutation
`LLClientView.cs` 4387's sort produces over six name sets, before and after the
cut at 4389, the fifth being the second review's boundary case of twenty-one
picks named `01`–`19`, `Alpine` and `azalea` and the sixth the third review's
with `Éclair` and `Elm` in the two places that cut lands between. `pairs` is the
same comparator over 586 whole names — the faces the three reviews of the item
named, beside a systematic cross product of the 23 atoms a pick name is built
from — with the ordinal and the ignore-case answers beside the runtime's. `uri` is
`new OSHTTPURI(ProfileServiceURL, true)` over the eight texts `Initialise`
accepts and refuses, recording the four members written back into
`ProfileServerUri`.

`crates/ferroan-client/src/pick_order.rs` reads `order` and `pairs`
through `include_str!`, and `the_picks_leave_in_the_pins_order` in
`crates/ferroan-client/src/circuit_profiles.rs` reads `order` through it beside
the real reply path, so the order cannot drift from the recording and the
permutation is checked through the packet and not only through the comparator.
The other three arrays are read by no test through `include_str!`: they are the
measurement `ProfilesClient::request_members`'s merge, `profile_bridge::row_uuid`
and the connector's canonical host were written against, and each of the three
has its own test that writes the answer out as a literal and cites the array
beside it.

`redirects.json` is `ProfilesOracle.dll redirects` at the same revision, and it
is the one fixture here that measures a policy rather than a format. It holds
`pin`, `runtime`, a `handler` object — the settings the probe read off the
`SharedSocketsHttpHandler` `WebUtil.SetupHTTPClients` built, with the source,
builder and consumer named beside them — `hops`, five rows of a source answering
a 3xx and a destination counting what reached it, and `chains`, two endless
ones. The measurement it exists for is the first hop: a secure source answering
a 307 whose `Location` is cleartext leaves the cleartext destination with
`received_by_destination: 0` and `destination_failures: 0`, so refused and not
unreachable, and hands the caller the 307 back; the four other hops are followed,
the 307 with the POST and its 56 bytes and the 302 as a GET with nothing; and
both chains reach eleven requests to the source.

Two tests in `crates/ferroan-region/src/profiles.rs` read it through
`include_str!`. `the_recorded_downgrades_are_refused_and_the_recorded_upgrades_are_followed`
requires the handler's two settings, the rule's answer to be the recording's
`followed` inverted on all five pairs, the refused destination to have received
nothing with no failure to explain it, and every followed one to have received
the verb and body its status turns.
`the_recorded_endless_chains_stop_at_the_ceiling_the_pin_stops_at` requires both
chains at eleven requests with the caller handed the 307. Two mutations and
what each reddens: `leaves_tls` to `false` leaves both redirect integration tests
green and reddens only the recorded-downgrade test, which asks the predicate
directly; the composed policy at `profile_client` to
`Policy::limited(PROFILE_REDIRECTS)` reddens neither of those three and only
`a_secure_redirect_down_to_cleartext_reaches_nothing`, which stands up a secure
source under a certificate generated at run time with `rcgen` and never
committed, and requires the cleartext destination to have received nothing.

`botprofile.json` is `ProfilesOracle.dll botprofile` at
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Q885, row P5.47d), and it is the
first record here of a *packet* rather than of a reply body or a grammar: what
`UserProfileModule.RequestAvatarProperties` puts on the wire when a viewer asks
for a bot's profile, read back off a capture of the pinned `LLClientView` rather
than written by it. Eighteen top-level keys name the provenance — `pin`,
`culture`, `runtime`, `openmetaverse`, and the six C# sites the run drives
(`handler`, `npc_arm`, `find_presence`, `senders`, `npc_avatar`,
`npc_born_taken_at`) with `membership_literal` beside them — and the four ids
the run drew, `viewer`, `bot`, `picture` and `born_ms`.

Three arrays carry the measurement. `scenarios` holds eight rows, four the NPC
arm answers and four controls that send nothing: a zero id, a child presence, a
presence that is not a bot and no presence at all. An answering row carries
`about_assigned` and `about_kept` beside their UTF-16 unit and byte counts, the
picture and the birth text assigned and kept, `sent` and `threw`, and then both
packets. Each packet carries `type`, `zerocoded`, the whole datagram in both
forms the pin's sender can write — `plain_hex` and `zero_hex`, each with the
`plain_len` or `zero_len` `Wire` measured for it by serialising the captured
packet with the pinned library (`packet.ToBytes()` at `LLUDPServer.cs` 705, then
the zero coder — the capture's `Helpers.ZeroEncode`, the pin's own
`LLUDPServer.ZeroEncode` declared at 711 and called at 777), header included —
and every field read back out of it by name. `SendPacketFinal` (1077) is never
reached on the capture's path: the capture overrides `SendPacket` (687-709)
whole, so `SendPacketData` (763), which is what calls it at 828, never runs.
`cuts` holds seven rows of
`Utils.StringToBytes` at the two widths this route uses, each with its fill, the
units and bytes of the text, the array and its length; the last is the longest
text the arm can hold, 255 units of a two-byte character, which is over the 255
width and under the 1024 one. `born` holds six instants and the text
`DateTime.UtcNow.ToString()` answers for each under the recorded culture, beside
its units and its cut — the epoch, noon, the next midnight, a leap day and two
whose hours differ only in the `AM`/`PM` designator, which is what puts U+202F
in the record rather than a plain space.

The three tests in `crates/ferroan-client/src/circuit_avatar_properties.rs` read
it through `include_str!` and compare both replies of all four answering
scenarios whole, in both forms, against what the circuit queues; the
`crates/ferroan-region/src/main.rs` route test reads the same file and drives
the (169) through the production route; and
`crates/ferroan-scene/src/frame/tests/avatar_properties.rs` reads the same file
and requires the frame's profile lookup to answer the recorded text of each of
the six `born` instants, which is the one field the route test cannot take from
its own production lookup. One caveat belongs with the file: three of the four
controls record `threw: NullReferenceException`, and all three throws are one and
the same thing — the probe's harness and not the pin's behaviour. None of them
dereferences a null `FindPresence` answer: the NPC arm's two tests are `p is not
null` and `p.IsNPC` (`UserProfileModule.cs` 1648, with `FindPresence` at
1957-1964), so a null presence and a presence that is not a bot each fall past the
arm rather than crash in it, and all three go on to the profile-service path and
reach `m_userManagementModule.IsLocalGridUser` (1708) with the module the probe
never sets. What the four owe the wire is the same — nothing — and that is all
their empty captures establish and all that is asserted; the zero id is the one
control that is stopped by the pin's own early return (1631-1636), with the bot in
the presence graph beside it.

`userinfo.json` is `ProfilesOracle.dll userinfo` at the same revision (Q921, row
P5.120), and it is the second packet record here — the one packet
`LLClientView.SendUserInfoReply` (4453-4468) writes for the asker's own (399)
`UserInfoRequest`, read back off a capture of the pinned `LLClientView`. It needs
no scene, no module, no database and no server, because the sender reads two
fields off the client and nothing else: `m_agentId` at 4457 and `m_udpServer`,
which `OutPacket` (12895) reaches. An `LLClientView` made without its constructor
with those two set is the whole harness, and `SetField` reads each back so a field
name that has moved fails the run and not a later test.

Fifteen top-level keys name the provenance — `pin`, `runtime`, `openmetaverse`,
`sender`, `no_subscriber_answer`, `caller`, `agent_id_is`, `template` and
`email_rule`, the two visibility literals under `visibility_literals`, the ids
`agent_id` and `past_width` — and two arrays carry the measurement. `cases` holds
eleven rows, every one of which sends: the three arguments `HandleUserInfoRequest`'s
`else` (9552) and `UserProfileModule.UserPreferencesRequest` (1532) pass, over an
empty email, an ASCII one, one wider than one byte a code unit, three carrying a
U+0000 (inside, leading, trailing), a 300-unit one and one of 70000 units. An
answering row carries `sent`, `threw`, the input's units and bytes, and then the
(400): `type`, `agent_id`, `im_via_email`, `directory_visibility_hex` and its
length, `email_units_of_input`, the `EMail` array, and the packet in both forms
with the two lengths — `plain_hex` and `zero_hex` cut above 4096 bytes to their
first and last thirty-two bytes and their length, which only the 70000-unit row
reaches. None of the eleven is zero-coded, `UserInfoReply` being `Unencoded` at
`message_template.msg` 8632, though `zero_len` is shorter than `plain_len` on all
eleven; both are carried so a reader comparing sizes alone does not conclude the
pin coded them. `strings` holds fifteen rows of the one-argument
`Utils.StringToBytes` measured apart from any packet, each with its text's units
and bytes, `nul_at_units` — the first U+0000's code unit, or `-1` — the array's
length and its hex, cut the same way above 4096 bytes. Texts up to 256 units are
recorded verbatim and the two long ones as one repeated character and its count;
`System.Text.Json` escapes the NULs as `\u0000`, so a verbatim text round-trips and
a test reads the same string back.

No step carries a wall clock, so the file is a whole-file compare and was re-run
byte-identical after `UserInfoCases.cs` joined the project. Four tests in
`crates/ferroan-client/src/circuit_user_info.rs` read it through `include_str!`.
What the file witnesses and what it does not is in
[docs/found/Q921.md](../../docs/found/Q921.md): nine of the fifteen `strings` rows
agree with Ferroan's rule and six do not, and the six are named in the test rather
than reconciled, because the rule's source is OpenMetaverse's and is not in the
pin's checkout.

`writes.json` is `ProfilesOracle.dll writes` at
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Q905, row P5.108, after Q861), and it is
the record of what the pinned **region** does for the four writes a viewer's packet
asks for — `UserProfileModule.NotesUpdate` (`UserProfileModule.cs` 1438-1470),
`ClassifiedDelete` (828-860), `PickDelete` (1352-1383) and `UpdateUserPreferences`
(1487-1507) — where every other file here records what the **service** answers. Q861
ported those four and tested them against a stub; nothing compared the route or the
stub's answer against the pin. This does, and it records for each call the outgoing
service call and what the viewer got, **silence included**.

The post is read off the wire and not off the module. Two loopback
`BaseHttpServer`s stand in for the grid's two profile endpoints — the region's own
`[UserProfiles] ProfileServiceURL`, which the local branch of `GetUserProfileServerURI`
(1918-1934) answers with, and a visitor's home `ProfileServerURI` server URL, which
the foreign branch answers with through `UserManagementModule.GetUserServerURL`
(893-959) — and each carries the four method names the pin's own connectors register
(`UserProfilesConnector.cs` 91-101 and `LocalUserProfilesServiceConnector.cs`
137-147), so what answers is the pin's own route at `BaseHttpServer.cs` 639-701 and
the JSON-RPC table at 1426-1495. The endpoint recorded is the pin's server and not a
socket the probe speaks HTTP to; the ports are chosen at run time and are not
recorded, and the endpoint is recorded by name.

| key | what it holds |
| --- | --- |
| `pin`, `culture`, `runtime`, `service_rows` | the revision, the culture the region installs, .NET 10.0.15, and the reply grammar `service.json` records |
| `handlers` | the four handler signatures with their line ranges |
| `module_state` | what the run had to establish by hand: `Initialise` (275-315) throws at 301 on the unset `MainConsole.Instance` (`MainConsole.cs` 32, 34-38) before 314 sets `Enabled`, so the two fields it would have left, the scene and the subscriptions at 378-379 are set here, and 297-304's canonicalisation is measured under `uri_form` |
| `endpoint_resolution`, `locality`, `find_presence`, `senders` | the C# sites the run drives, each with its range |
| `rpc_overloads` | which JSON-RPC overload each method binds to, and what that overload tests — the measured row this file exists for |
| `http_clients`, `request_headers`, `uri_form` | the client `BaseOpenSimServer.cs` 105 builds, the four names `OSHttpRequest.Headers` (85) carries on each post — `content-type` and `opensim-request-id` from `WebUtil.cs` 632-633 and 649, `remote_addr` and `remote_port` from the listener — and the canonical form of a URI |
| `id_placeholder`, `id_mask` | the posted `id` is `UUID.Random().ToString()` at 844, 1362, 1464 and 1501; its 36 characters are replaced by a placeholder of the same length, and `id_masked` on each row says the replacement matched exactly once |
| `scenarios` | the twenty-seven rows |

A scenario carries `name`, `actor`, `presence`, `call`, `reply`, `reply_source`,
`reply_note`, `cache_before`, `cache_after`, `posts`, `sent`, `packets` and `threw`.
`actor` is the pin's own locality and not a stub's — nineteen rows `local-resident`,
four `visitor-with-home-profile-address` and four `visitor-without-home-profile-address`
— because that is what 1918-1934's two answers and the empty-URI return each of the
four has (831, 1355, 1460 and 1497) turn on, and it decides both which endpoint the
post reaches (seventeen `local`, three `home`) and whether the handler runs at all.
`presence` is `absent` on twenty-four rows, and one each of `npc-root`, `npc-child`
and `resident`, because 1445-1450's `FindPresence` question (1957-1964) is the one
guard `NotesUpdate` has and a child agent answers null from it exactly as no row
does. `reply` is one of five shapes: the two models' acceptance, the two deletes'
`-32604`, the preferences' refusal, and a bare reply with neither a `result` nor an
`error` — which is the shape `UserProfilesHandlers` 148 and 279 put on the wire and
the shape 339 puts there when the write failed. `reply_source` names the C# line that
produced it and `reply_note` says what it witnesses.

Twenty post and seven post nothing: `sent` is empty on fourteen rows, `["alert"]` on
eight and `["picks_reply"]` on five, and `threw` is null on all twenty-seven — a
field neither side will carry a violation of, because `Observe` refuses a scenario
whose handler threw (on a row that posts nothing the throw leaves `posts`, `sent`
and `packets` empty exactly as the refusal would, so the row would record a silence
that is not one) and the test asserts the field null before it compares anything. Each
`posts` row is what the pin's own HTTP server saw: `endpoint` by name (`local` or
`home`), `path`, `http_method`, `jsonrpc_method`, `content_type`, `header_names` and
`header_names_cut`, `request_id_is_digits`, `status`, the whole `body` with its
`body_len` and `body_cut`, `content_length`, the `reply` the stub answered with its
own `reply_len` and `reply_cut`, `dispatch_keys`, `id_masked` and `threw`. Each
packet holds `type`, `zerocoded`, `kind` and the whole datagram in both forms the
pin's sender can write — `plain_hex` and `plain_len`, `zero_hex` and `zero_len` —
beside the fields read back out of it by name. On the (135) those are `agent_id`,
`modal`, and the message in five forms: `message_hex`, the bytes `StringToBytes256`
made of `SendAgentAlertMessage`'s text (`LLClientView.cs` 3241) terminator included,
with `message_len`, `message_units` and `message_text` that text decoded — so a
non-modal alert carries the leading slash 3237-3238 prepends and the one modal row
(`Please change classifieds on your home grid`, 836's `true`) does not. On the (178)
they are `agent_id`, `target_id`, `data_count` and `data`, in the order the reply
carries them, each row holding the pick's id and its name in four forms — the hex,
its length, its units and its text. `cache_before` and `cache_after` are the module's
own state: `present`, and on an entry present the `picks` and `picks_list`, the
`classifieds` and `classifieds_list` it holds beside each one's `*_nulled` flag. That
is what makes the classified delete's effect on cached picks a measurement rather than
a claim — `picks-local-success-leaves-the-other-picks` seeds three picks, deletes one
and records the two survivors with their names and ids.

Nothing in the file varies between runs, so a fresh run is a whole-file compare, and
two runs of the committed build are byte-identical to each other. Two tests read it:
`the_recording_s_rows_are_what_the_module_posts_and_leaves` in
`crates/ferroan-region/src/profile_writes.rs` drives all twenty-seven rows through
the handler each names and compares every posted body whole — `preserve_order` at
`crates/ferroan-region/Cargo.toml` 54 is what makes the member order part of that
equality — and
`four_profile_write_packets_travel_the_production_route_to_the_service_and_back` in
`crates/ferroan-region/src/main.rs` compares Q861's six legs against the same rows.
One gap belongs with the file and is asserted rather than left implicit: every one of
the four posting preference rows carries `IMViaEmail` **and** `Visible` true, so none
of them reaches the dropped-members case 1489-1494 and `SerializeJsonString` produce,
and Q861's `seen[2]` remains the only witness for that shape.
[docs/found/Q905.md](../../docs/found/Q905.md) records it and the rest.
