# Presence module recording

`observations.json` is the complete recorded output of [tools/presence-module-oracle](../../tools/presence-module-oracle/README.md): what the pinned `PresenceModule` (`PresenceModule.cs` 116-146 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers when a viewer's `GenericMessage` (261) names `requestonlinenotification`, recorded over the pin's own client stack. `cargo xtask presence-module generate` writes it and `verify` recomputes and compares; ordinary CI does not run the oracle, and the three Rust tests that read this file do.

Top-level keys: `tool`, `sources` (the thirteen pin-relative C# files the run reads or builds against), `env`, `cases`, `revision` (the 40-hex pin the recording was made at).

## `env`

`openmetaverse` is the assembly version the run linked — `1.2.0.0`, the `UtopiaSkye.OpenMetaverse` 1.2.9 package the pin's `Directory.Build.props` references — and every test that reads this file requires it, because the uuid constructor the `uuid-ctor` and `uuid-ladder` rows measure lives in that assembly and not in the pin's source. `agent`, `session` and `region` are the three ids the world is built from, `00000000-0000-4000-8000-000000000862` and the two above it; `ids` names the five agents the cases ask about, `a` to `e`, at `…8700` to `…8704`, and every other id in the recording counts up from there so a list reads as a list of names and no two cases collide. `registered` is the method table the client built — `autopilot` and `requestonlinenotification`, the two names `PresenceModule` and `LLClientView` register — and `method` is the one the cases send.

`terminator` records what `Util.FieldToString` does to a field's end, which is the rule a fixture written without terminators would get wrong: `written` is the method text and its NUL in hex, `read-back` is what the handler was handed, and the `unterminated` pair is the same text with no NUL, whose read-back loses its last character. A field with no terminator does not fail loudly; it answers one character short.

## A case

Every case carries `case` and `module`. A case that reached the door also carries `in`, `calls`, `answer`, `online`, `offline` and `sent`.

- `in` — the datagram the viewer's own send path would put on the wire, hex. This is `Packet.ToBytes()` run through the pin's `ZeroEncode` and `SendPacketData`'s two-step rule (767-784), not `ToBytes` alone: the flag says the body is coded, so the body has to be. A case whose coded form came out longer than its raw one carries the flag cleared and the raw bytes.
- `calls` — one list per `getagents` call the stub service received, each holding the parameter texts the handler handed it. An empty list is a call with no terms, which is what `no-parameters` produces.
- `answer` — what the stub answered: the `UserID` texts of the rows, JSON `null`, or the word `throws`.
- `online`, `offline` — the two lists `PresenceModule.cs` 126-140 built. `online` is the service's own echo in the order it answered, not filtered by what was asked for; `offline` is every requested parameter the service did not report, in request order and de-duplicated.
- `sent` — the packets `TestLLUDPServer` recorded, each with `type` (the wire number plus `0x10000`, so 322 reads 65858), `name`, `category` (4, `ThrottleOutPacketType.Task`), `length`, `mtu` (1400) and `bytes`, the same datagram rule as `in`. The sequence number is zero and no acks are appended: the recording is made before `SendPacketData` and the outgoing queue write them.

The two probe cases carry `rows` and no `in`, and are replayed where their rule lives rather than through the door.

## The cases

Eighteen of the twenty carry a datagram and the other two are probes with none; of the eighteen, seventeen ran with the module registered and one did not.

**The two walks.** `two-of-three` asks about three and answers two, so `offline` holds the third and both packets go out — 43 bytes for the (322) and 27 for the (323), which is `10 + 1 + 16n` for n ids. `all-online` and `none-online` are its two ends, each answering with one packet. `no-parameters` sends an empty list, the service still gets called with no terms, and nothing goes out: both of the handler's `Count > 0` guards (142-145) hold both packets back. `no-parameters-service-echo` is the same message with one row answered for an id nobody asked about, which lands in `online` and sends a (322) — the service's echo is not filtered by the request.

**Order and repeats.** `service-order-differs` answers the rows in the reverse of the request order, and `online` keeps the service's order while `offline` keeps the request's. `duplicate-parameter` asks about one id twice and answers it once: one (322), one block. `duplicate-parameter-unanswered` asks about two ids, repeats one and answers nothing, and `offline` holds two blocks — the repeat is de-duplicated. `duplicate-echo` answers one id twice, and `online` holds one block.

**What the service did not answer.** `service-echo-unrequested` answers an id that was never asked about. `service-answers-null` is the connector's null (322-326) — a reply that arrived and held nothing — and `service-throws` is the stub's exception. Both send nothing, because the caller's first `foreach` (129) throws on null and the catch at `LLClientView.cs` 9008-9012 swallows it; `echo-user-id-unparseable` is the same silence from the other side, a row whose `UserID` is `not-a-uuid` and which `new UUID(pi.UserID)` (131) will not read. These three are the recording's only refusals, and [TB461](../../docs/tranquillity-bugs/tb461-getagents-answers-null-for-one-failure-and-an-empty-array-for-the-rest.md) is why the first two are not the same thing.

**The method name.** `method-lowercase`, `method-mixed-case-and-padded` — the name the packet carries is lower-cased and trimmed before the table is searched (`LLClientView.cs` 8990, `AddGenericPacketHandler` 765-770 on the registration side), so a padded, mixed-case name reaches the handler. `method-unknown` sends a name no module registered: the dictionary miss at 8992, no call, no packet.

**The size.** `long-list` sends 86 parameters, a 3370-byte (261) whose coded form came out longer than its raw one, so the flag is cleared and the raw bytes go. The service answers all 86 and one (322) of 1387 bytes leaves — past `MTU` 1400 minus 20, which is where the pin would split and the override does not.

**The gate.** `no-module` ran with the pin's module configuration not naming `PresenceModule`, so nothing was registered: no call and no packet, with a datagram on the wire exactly as `method-lowercase`'s. Ferroan has no module configuration for presence to gate on, so the case has no port side to compare with.

**The two probes.** `uuid-ctor` puts thirty texts through `OpenMetaverse.UUID`'s string constructor and records the sixteen bytes each produced or `throws`. The rule they fit and no single row states alone: skip leading spaces and nothing else; when thirty-six or more code units remain and the units at 8, 13, 18 and 23 are all `-`, read the thirty-two hex digits at 0-7, 9-12, 14-17, 19-22 and 24-35 and ignore everything past 35; otherwise when thirty-two or more remain, read 0-31 and ignore the tail; refuse anything shorter, and refuse any pair that is not two hex digits in either branch. So `0000-0000-0000-4000-8000-000000000861` throws, which rules out stripping the dashes and reading what is left; thirty-three digits are accepted as their first thirty-two and thirty-one are not; a tab, CR, LF, vertical tab, form feed, U+00A0 or `+` in front throws and a space does not; and the brace and `urn:uuid:` forms throw where `Uuid::parse_str` accepts them.

`uuid-ladder` puts fourteen of those through the whole handler and records the (323) each became, or the silence when the constructor threw: `dashed`, `nodash`, `uppercase`, `padded`, `short` and `long` are read and answer one offline block, while `braces`, `urn`, `hex31`, `dash-extra`, `tab-padded`, `nonhex`, `empty-field` and `raw16` throw and send nothing. `raw16` is the `Util.FieldToString` rule made visible: sixteen raw bytes arrive at the handler as a hex dump with a dot-mapped tail, which is not a uuid the constructor can read.