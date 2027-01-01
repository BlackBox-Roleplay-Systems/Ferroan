# Simulator features and the SimulatorFeatures cap

`cases.json` is the output of [the simulator-features oracle](../../tools/simulator-features-oracle/README.md) at pin `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10), and `digest.txt` is the SHA-256 of it that `verify` recomputes. `revision.txt` names the revision the observations were taken at and must be the Pin10 row of [docs/REFERENCES.md](../../docs/REFERENCES.md). Every row is what the pin's own `SimulatorFeaturesModule`, `Caps` and HTTP response objects answered; nothing here is transcribed from the C# and nothing here went through a Ferroan round trip.

The file carries five recording sets. `registration` is 2 rows, `requests` 9, `store` 8, `defaults` 7 — 26 observations in all, each a fresh module built from a Nini config the oracle wrote and then driven through the pin's own methods.

## The two registration rows

`initialised-no-syntax-file` and `uninitialised` run `Initialise` — or not, for the second — and then `RegisterCaps` over a `Caps` on an unbound `BaseHttpServer`, and record the cap names the registration left (`SimulatorFeatures` on both), the path each name maps to, whether that path has the shape `UUID.Random()` mints (`path_is_uuid_shape`) and how long it is (`path_length`, 37 for `/` plus a hyphenated UUID), and whether the listener holds every path it registered (`listener_has_every_path`). The literal path is **not** recorded: it is minted per call and would move the digest between two runs of one revision, so both rows record `/<uuid>` and measure the shape instead. Both rows also record the state of the two `static` fields `ReadScriptSyntax` caches into before they run — the all-zero UUID and the string `null` — because a row later in the file changes them process-wide.

## The nine request rows

Each finds the handler `RegisterCaps` put on the listener and calls it through a fake `IOSHttpRequest` and a stub `IOSHttpResponse`, then records the status, the content type, every header the handler added, the whole body text with its length and its SHA-256, and — on a 200 — the reply's key order with the runtime type of each key at both levels.

| row | what it fixes |
| --- | --- |
| `get-no-tpbr`, `get-tpbr` | the default set a viewer is answered with, and the two keys the handler inserts on its copy when the seed asked for `VTPBR`/`VETPBR`: 17 top-level keys and 6 extras without the flag, 19 and 6 with it. 1301 and 1404 bytes |
| `post-is-404` | a method other than GET answers 404 with no body (322–326) |
| `destination-guide`, `destination-guide-no-placeholder`, `destination-guide-empty` | the three shapes of a `destination-guide-url` another module published, and what `Replace` (442–448) does to each: the placeholder row comes back with the agent's id in it and the `&` XML-escaped, the other two come back as published. Each holds 7 extras, the seventh being the URL itself |
| `get-over-an-uninitialised-store` | a GET over the module's own map at 66, before `AddDefaultFeatures` writes into it: 200 and `<llsd><map></map></llsd>`, 24 bytes |
| `get-tpbr-over-an-uninitialised-store` | the same store with the flag on: 200, 2 keys, 127 bytes — the two PBR keys and nothing else, because the handler inserts them on an empty map |
| `get-with-extras-that-are-not-a-map` | the state the unguarded casts at 337–343 meet. The pin answers **500 with no body**; Ferroan answers 200 with the array serialised, and the difference is recorded rather than reproduced |

`headers` is `{}` on every row: the handler sets no header of its own, and `content_type` is `OSHttpServer.HttpResponse.DefaultContentType` read out of the pinned assembly by reflection rather than transcribed, because the handler leaves the response unset on every path.

## The eight store rows

The seven `ISimulatorFeaturesModule` methods (248–306) and the private `DeepCopy` beside them (308–316), over the states the pin's own guards choose. Every return value is recorded as the pin produced it and not collapsed into a count: the two removal verdicts, the four lookups with the `out` argument's state on a miss, the three containment answers, the publisher's verdict or the exception type it threw, and on the copy row the three reads of the deep copy beside the two of the field itself.

`add-feature-on-an-empty-store` and `add-extra-on-an-empty-store` hold nothing but what the row itself wrote, so their bodies are compared byte for byte — 71 and 107 bytes. The rest are compared as trees with the keys the Rust side omits taken out of both sides, because Ferroan states a smaller default set than the pin does and the omission is the finding, not a difference to hide. `extras-that-are-not-a-map` is the one row whose document is **not** compared: the pin's writer throws `System.NullReferenceException` at 266 and leaves an array in the store, Ferroan's replaces it with a map holding what was published, and both halves of that are asserted instead.

`rewrite-keeps-the-position` rewrites a key that is already there and records the body, which still carries `<key>MaxAgentGroups</key><integer>61</integer>` at the position the defaults put it in — the dictionary indexer at 251 takes the later value and keeps the earlier place. `remove-and-miss` removes a key that is there (`removed_present` true) and one that is not (false), and its `try_get_present` comes back `{"type": "null"}` because the removal ran first. `deep-copy-is-independent` mutates the copy in both maps and reads the store back through every reader, recording `get_features_keys` **0** beside `m_features_holds_the_original` true: `GetFeatures` (302–306) builds `new OSDMap(m_features)` and the recording counts nothing in it, while the field holds the defaults. No code at the pin calls it, so the difference is unobservable there and Ferroan's `get_features` returns the whole map.

## The seven default rows

`Initialise` over each shape of `[SimulatorFeatures]` the reader takes: the section absent, the section present without the key, `ExportSupported` true and false, `ScriptSyntax` false, and a value `GetBoolean` refuses. The first four and the last-but-one are the same 17 top-level entries, 6 extras and 1301 bytes; `export-supported-true` adds one extra and 46 bytes.

`export-supported-not-a-boolean` carries no document at all — only `initialised` false, the exception type `System.ArgumentException`, and the config text — because Nini's `GetBoolean` throws and the throw leaves `Initialise` before `AddDefaultFeatures` runs, so no defaults are filled and nothing is served.

`script-syntax-file-present` runs last and records `caps` `["LSLSyntax", "SimulatorFeatures"]`, `LSLSyntaxId` as the eighteenth top-level entry — the other rows' seventeen plus this one — the cached UUID and the cached byte count after the read. The file it writes is 60 bytes and carries a literal UUID; the one the region server's AppData ships is 352 KB and 9901 lines with the same first line, so the row records the shape of the leg and not that file. The row is last because `ReadScriptSyntax` (450–493) caches into `static` fields and every module built afterwards in the process would see the same cache.

## What is not here

`RegionLoaded` is never called, so `GetGridExtraFeatures` (378–440) does not run and the recording carries no grid key — no `GridName`, `GridURL`, `search-server-url`, `map-server-url`, `stun-servers`, `say-range`, `whisper-range` or `shout-range`. Those are other rows' publications; P6.47's row closes on the region serving the cap and accepting `AddFeature` for the keys they write. The cap body carries the whole map, so what a viewer is answered with is whatever the modules above it published, and this fixture records the store's own answer with nothing published into it but the rows below.

No viewer id, session id or capture appears anywhere: the agent is the literal `00000000-0000-0000-0000-000000000918` and the syntax file's UUID is the literal `3c5411df-387f-39c3-345f-4e1b7c7e7c45`.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask simulator-features generate
FERROAN_REF=<the reference checkouts root> cargo xtask simulator-features verify
```

`verify` rebuilds the oracle, repeats all 26 observations and requires the same digest, so a pin move moves the fixture instead of passing quietly. The build needs the task-owned clone at `.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with "Shallow clone lacks the objects required to calculate version height" (`docs/found/Q341.md` records the repair).

The Rust side is `cargo test -p ferroan-region --test simulator_features`, which replays all 26 rows through the real path — a `CapsRegistry` over `caps_policy::cap_grants`, one registered agent, a seed POST whose body names the caps, and a GET or POST to the URL the seed answers — and compares the status, the content type, the document with the omission table taken out of both sides, the key order at both levels and the runtime type of every key Ferroan states.
