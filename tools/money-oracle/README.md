# Money oracle

Runs the pinned `SampleMoneyModule` — compiled from the pin as a single file —
against the pin's own `LLClientView`, `LLUDPServer` and `LLUDPClient`, and
writes the wire evidence under `fixtures/money` for Q614 and Q615: the
`EconomyData` answer (shipped section and a custom one), the
`MoneyBalanceReply` for a matching balance request and the alert for a
mismatched one, the `PayPriceReply` a `RequestPayPrice` earns from the root
part's `PayPrice` (the default five −2s, a priced part's values, and a child
part's answer with its linkset root's values), the silence verdicts for the
paths that send nothing (the all-zero price `SendPayPrice` skips, the missing
part, the missing scene, the child and deleted presences, the deleted group,
the disabled module), the module's configuration verdicts (the same Nini reads
the Rust `[Economy]` resolver reproduces, including the exceptions the pin
throws on bad values), the `economy` key `GridInfo.cs` 507 reads for
`SceneGridInfo` measured over the pin's own Nini and `Util` at eleven
cases (Q709's review fix), and the packet identities and id validation the
UDP gate enforces. Every datagram is decoded back through the pin's own
`Packet.BuildPacket` and its fields are checked before it is recorded, so the
capture cannot drift from the module.

For Q709 it also writes `currency.txt`: the four handlers `AddRegion`
registers, driven directly over a `methodCall` body the pin's own
`XmlRpcRequestDeserializer` read and each reply serialized by the pin's
`XmlRpcResponseSerializer` the way `BaseHttpServer.HandleXmlRpcRequests`
(1406–1417) does; `RegionLoaded` driven over a scene shell;
`Util.AppendEndSlash` measured on the pin's own; and, for Q709's second
self-review, the blank-URI guard's `string.IsNullOrWhiteSpace` (184),
per-unit `char.IsWhiteSpace` and `AppendEndSlash` verdicts measured on the
pin's own for the characters that decide the guard — the full White_Space
set, the mixed candidate and the ones that could divide the runtimes (NUL,
the separators U+001C-U+001F, U+180E and U+200B) — in `currency.txt`'s
`blank_uri_guard` lines, candidates and results spelled as UTF-16 code
units in hex. See
[fixtures/money/README.md](../../fixtures/money/README.md) for what the file
holds and why the member lines, not the raw bytes, are what a run reproduces.

The reference root for the build must hold a **full** `OpenSim-Tranquillity`
clone at the pin: the pin's `Directory.Build.props` injects
Nerdbank.GitVersioning, which stops a shallow checkout with "Shallow clone
lacks the objects required to calculate version height" — the shared
`~/Git/reference` checkout is depth-1 and cannot build. A local
`git clone` of any full clone of the pin works, and the oracle verifies the
root: its `OpenSim-Tranquillity` HEAD must equal the `REFERENCES.md` pin and
be clean.

It is not part of `cargo xtask check`. Set `FERROAN_REF` to the absolute
reference root for both the build and the run (the program rejects a
mismatch, and the shared reference root above is unusable). The fixture
records .NET 10.0.14; the host default rolls to a newer patch, so run the
built DLL with `--fx-version 10.0.14`:

```sh
FERROAN_REF=/abs/path/to/reference-root dotnet build tools/money-oracle/MoneyOracle.csproj
FERROAN_REF=/abs/path/to/reference-root dotnet exec --fx-version 10.0.14 \
  .scratch/money-oracle/Debug/MoneyOracle.dll /abs/path/to/fixtures/money
```

The run is reproducible: two runs over the same pin write identical bytes.
The harness primes each throttle bucket's first-drip skip (`TokenBucket.cs`
184 holds the first drip for 1000 clock seconds) and subscribes the
queue-empty no-ops `LLClientView`'s real constructor would have; the packet
classes, serializers and send path are the pin's own.

The pay price captures fire the view's own
`HandleRequestPayPrice` (the handler-table entry at 8649) against
a seeded scene shell — the presence map and the parts-by-full-id map
`GetSceneObjectPart(UUID)` reads — because `requestPayPrice` reads the scene;
the subscription the shell reproduces is the one `OnNewClient` makes at 302
for an enabled module, and a disabled module's `AddRegion` guard leaves both
the subscription and `m_scenes` unwired, which is what its silence verdict
records.

Q614's row is the registered surface — the module name, the `[Economy]` reads,
the two wire answers and the charge properties — and drove none of the
module's XmlRpc handlers. Q709 drives the four of them and `RegionLoaded`.
Two parts of `SampleMoneyModule` stay asserted rather than driven, because
they need a running server: `AddRegion` (130–171) reaches
`MainServer.Instance.DefaultServer` and the scene's event manager, and
`processPHP` (192–195) is the one-line delegation to `HandleXmlRpcRequests`.
The oracle asserts their exact lines with `Require`, so a pin move that changes
one stops the run instead of silently re-recording, and the dispatch
`processPHP` delegates to is reproduced in
`crates/ferroan-region/src/currency.rs` and compared against the replies
below. The gzip branch inside `HandleXmlRpcRequests` (1295–1299) gets the same
treatment, for the same reason: the oracle can never drive it, because it sits
in the dispatch that needs a running server, so its two lines — the exact
`gzip` comparison on both header names and the `GZipStream` the comparison
wraps — are `Require`d here as well, and `currency_endpoints.rs` measures the
header variants on Ferroan's side of the branch.

The features module `RegionLoaded` asks the scene for is a recording double of
`SimulatorFeaturesModule`'s three extra-feature methods (254–300), which the
oracle asserts are still those lines; the real module lives in
`OpenSim.Region.ClientStack.LindenCaps`, which this oracle does not reference.
The decision recorded is the pin's — the double only stores what the pin's
module tells it to store.

A reply's raw bytes are not reproducible on their own: .NET enumerates a
`Hashtable` in an order that moves between processes, so `currency.txt` sorts
every `<struct>`'s `<member>` blocks into ordinal order and asserts the byte
count is unchanged. The datagram captures are unaffected.

Q708 extends the recording with the upload cap's money path: every variant
block carries `apply_upload_charge` (the shipped module's `ApplyUploadCharge`
is empty — the call returns and leaves the balance), beside the `upload_charge`
and `upload_covered` rows Q614 already recorded, and the oracle asserts the
upload cap's flow line by line — `BunchOfCaps.cs`'s priced type set (479–483
pinned as a whole: the gate's span from its `if` to its brace holds exactly
the five spellings, over the `int cost = 0;` initialiser at 468, and the
gate's body — bounded by its matching close brace — holds the registered-
module read, the base-cost initialiser and the charge read, 510, 512, 514),
the offer read (510–514), price (543), offer covered check (570, 573) and
response write (634), the
completion recheck (692, 694) and the call into the inventory (1171), and
`Scene.Inventory.cs`'s `AddUploadedInventoryItem` (588–593), whose
charge-before-add order (591 then 593) it asserts by the two lines'
positions in the member, not only their presence; the completion
recheck's ungated structure — the null-module test its only gate, no
cost gate between the module read and the check, and the refusal
following it before the type mapping — it asserts by positions in
`UploadCompleteHandler`, so a pin that gates or reorders the recheck
stops the oracle too. The two money refusals' field sets are pinned
beside them: the `LLSDAssetUploadComplete` and `LLSDAssetUploadResponse`
class declarations the refusals ride — the class-default ids and
`upload_price` neither refusal path writes — the offer's funds refusal
span (the error map and the fresh response, and no `upload_price`), and
`uploaderCaps`' refusal shape: the request masks written from the
constructor's values, the ids on the success branch alone, and the
failure branch's error and `state` last before the serialisation, so a
pin that changes any of them stops the oracle. The cap itself
is not driven: it needs the whole listener, scene and asset stack, so the
fixture carries the module's answers to the calls the cap makes through it
and the source assertions pin the flow; the Rust side proves the cap reads
those members through `crates/ferroan-region/src/fetch_caps.rs`'s tests.

Build from the canonical path of the reference checkout. A root whose
`OpenSim-Tranquillity` resolves through a symlink breaks the oracle's own
compilation: the pin's transitive project references drop out of the
reference set (CS0234, "OpenSim.Framework does not exist"), after the pin's
chain has built. `readlink -f` the checkout and pass that root.

The findings are recorded in
[docs/found/Q614.md](../../docs/found/Q614.md),
[docs/found/Q615.md](../../docs/found/Q615.md), [docs/found/Q708.md](../../docs/found/Q708.md) and
[docs/found/Q709.md](../../docs/found/Q709.md).
