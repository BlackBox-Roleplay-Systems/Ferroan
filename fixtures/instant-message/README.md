# Instant-message fixtures

`cases.json` is the input. `tools/instant-message-oracle` runs on .NET 10.0.14
with culture `en-US` and writes `digest.json` and `literals.json`. The digest
is the SHA-256 of one canonical line per case. Wire fields use `Guid`,
`Convert.ToBase64String` and `float.ToString`. Inbound positions use the pin's
`(uint)Convert.ToInt32` then `float`. A `send` line carries the method name, the
raw body's length and the member table sorted by member name, and the body itself
is recorded in `literals.json` beside it. An `offline` body is the query string
`ServerUtils.BuildQueryString` made of the thirteen fields of
`OfflineIMDataUtils.GridInstantMessage`, so its escaping is the pin's and not a
restatement of it, and the replay reads its table off the `off-encode` case.

The six kinds are not one stance, and the split is the point. `wire` and
`route` are recorded from a model of the pin, because the outbound send reaches
`PresenceService`, `GridService` and `Util.FireAndForget`'s real background
threads and a fixture cannot supply any of them; routing follows
`MessageTransferModule` at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` with scenes, presence and the
XML-RPC transport supplied by the case, and privilege uses `IPAddress.IsLoopback`
and `MapToIPv4`, the same normalization as `ControlPlaneAccess.NormalizeAddress`.
`inbound`, `deliver`, `send` and `offline` are recorded from the pin's own
assemblies, and in those four nothing is a description of the pin: the pin's code
runs.

`inbound` and `deliver` were the first two, and they answer Q868's finding 7. The
recorder builds `OpenSim.Region.CoreModules`
at that revision and drives `MessageTransferModule.processXMLRPCGridInstantMessage`
213-434 over bare `Scene`s holding seated presences, subscribes
`InstantMessageModule` to each scene's event manager the way `RegionLoaded`
76-97 does, and puts a recording `IClientAPI` on every seated root, so a
`SendInstantMessage` that reaches 168 or 177 is heard. Nothing here overrides
`SendInstantMessage`: wrapping it would put a test double between the pin's own
subscription and the pin's own delivery, which is the chain `filter` witnesses.

`offline` (Q869) is recorded from the pin's own assemblies too and is the only
kind that runs the addon. `FixtureTransfer` subclasses `MessageTransferModule`
solely to reach its `public virtual HandleUndeliverableMessage`, the line
production reaches through the subscription `OfflineIMRegionModule.RegionLoaded`
109 made, and the addon's own `OfflineIMRegionModule` is built, configured and
region-loaded over a bare `Scene` with the agents a case names seated on it. The
case writes `[Messaging]` — `module` is the value of the `OfflineMessageModule`
key and defaults to the addon's own `Name`, `forward_group` is
`ForwardOfflineGroupMessages` — and `reply` and `status` are what the loopback
listener answering the store's POST returns, defaulting to a `ServerResponse`
carrying `RESULT` `True` and 200, so `posted` and `body` on the recorded line
are what the store really received and `notice` is what the sender's recording
client really heard. Three of the addon's off-routes have no case and are
recorded as having none, and each is a gap in this harness rather than a fact
about the pin: it always writes the `[Messaging]` section, so 53-54 cannot be
reached; it always writes a URL, so the local-service branch at 58-76 — and with
it the 67-72 return for a store that could not be loaded — cannot be reached; and
it always adds the transfer module before the addon, so `RegionLoaded` cannot meet
a null. That last one is [tb476](../../docs/tranquillity-bugs/tb476-the-offline-module-throws-instead-of-staying-off.md),
and no case could reach it anyway: the pin throws there.

An `IPresenceService` proxy stands behind every case, answering `GetAgents` with
no presence and failing on any other method. The `offline` kind registers the
same one and never calls it — `FindClient` 158-167 reads the scene graph, not the
service — so a call this arm did not mean to make is the loud `Unexpected`
rather than a null reference the run would report as the pin's own propagation.
The one case that reaches the grid branch then runs deterministically to
`HandleUndeliverableMessage` 186-205 instead of throwing a null reference into the
catch at 475-478, and that branch's own outcome is recorded nowhere.

`send` is the third and the one Q944's closing evidence asked for: the request
bytes of the pinned C#. Q944 replaced the modelled outbound transport with a real
one, so the fixture now records what the real one writes. The recorder builds the
hashtable with `ConvertGridInstantMessageToXMLRPC` 678-707, adds 562's
`region_handle`, and hands it to `doIMSending` 610-647 with a `GridRegion` whose
`ServerURI` names an `HttpListener` on the loopback interface — the setter at
`IGridService.cs` 162-178 is what appends the `/` — so 618's
`WebUtil.GetNewGlobalHttpClient(10000)` and 619's `GridReq.Send` are the pin's
own and a fixture hears what a far region would have heard. Neither method is
overridden. The one thing the fixture repeats is 558-563, because
`SendGridInstantMessageViaXMLRPCAsync` 489 is private and needs a presence
service and a grid service to reach; the reply is written by `Nwc.XmlRpc`'s own
`XmlRpcResponse` and read by its own deserializer, so a reply the pin would
refuse cannot be mistaken for one it accepted.

What goes into the digest is not the body. `XmlRpcRequest` enumerates a
`Hashtable`, and .NET randomizes string hashes per process, so two runs of the
same recorder over the same cases write the same seventeen members in two
different orders: one run began `send-agent`'s struct with `from_group` and the
next began it with `region_handle`. A hash over the raw bytes would be a
different number on every regeneration and would witness nothing but the process
that wrote it. The canonical line therefore carries the method name, the body's
length and every member as `name/type/text` sorted by member name, and the raw
body goes into `literals.json` beside it as evidence and not as a key — which is
also why that file's `send` rows change order between regenerations while
`digest.json` does not. The type in the table is the element's own name as it
came off the wire and not a CLR type name, because the element name is what is
being compared: 562's boxed `int` becomes `<i4>0</i4>` and an empty message
becomes `<string />`, and a table of `System.Int32` would agree with a serializer
that wrote `<int>` and `<string></string>` instead and so would never say.

The Rust side parses `request_body`'s output the same way and compares the two
sorted tables, so the comparison is order-insensitive on purpose; pretending
otherwise would be a fixture that passes by luck. It also compares the two bodies
with their `<member>` elements put into name order, and on every recorded case
they are the same bytes in the same spelling — the same declaration, the same
`<i4>`, the same `<string />`, the same `&amp;`, `&lt;` and `&gt;`, the same
UTF-8 for a name carrying `é` and a message carrying `中` — and differ only in
the order of the members. They are therefore not byte-identical, and cannot be
made so, because the order is the one thing .NET will not hold still. The lengths
are equal on every case and are compared.

Three controls run before any case and stop the run on failure. One says the
pinned dispatch, the pinned subscription and the recording client all ran; the
second says the subscription's switch at 146-156 refused a dialog the raise loop
402-411 still raised on; the third says the pin's serializer reached the
loopback listener, that the reply came back readable, and that the body it wrote
carries seventeen members with `region_handle` the one `<i4>` among them. They
are not decoration. The handler's catch-all at 425-429 answers
`{"success":"FALSE"}` for a wiring failure exactly as it answers a refusal,
`EventManager` 2136-2140 swallows a delegate that throws, and `doIMSending`'s
catch at 637-640 turns a client that never got as far as the wire into the same
plain `false`, so a harness that proved nothing would still write a digest that
reads like a record. A control failure means the harness broke, not that the pin
refused.

Regenerate from the repository root. `FERROAN_REF` names the directory holding
the reference checkouts; `RequireFerroanRef` in the project file errors when the
four files behind the recorded kinds are missing from it —
`MessageTransferModule.cs`, `InstantMessageModule.cs`, `OfflineIMRegionModule.cs`
and `Library/xmlrpc.dll`.

The run measures the pin it labels the digest with rather than asserting it.
`ReferenceCheck` in `Program.cs` binds three things — the assembly's `FerroanRef`
metadata, the revision `docs/REFERENCES.md` records for `OpenSim-Tranquillity`
through `tools/oracle-pins`, and that checkout's own HEAD — and stops when the
last two differ, so a checkout that had moved cannot write a digest under a pin
it claims. The refusal was exercised: from a copy of the output placed under a
tree whose `REFERENCES.md` names another revision it answers, naming the root it
was built with — written `$FERROAN_REF` here because this repository keeps no
home path — and exits 1 with neither output file written:

    instant-message: $FERROAN_REF/OpenSim-Tranquillity is at
    7dbaf74dd6d4c520d31875b7e37a31fade29323a, so the sources compiled are not
    the pin 0000000000000000000000000000000000000000 this fixture would be
    labelled with

```sh
dotnet build tools/instant-message-oracle/InstantMessageOracle.csproj -c Release \
  -p:FerroanRef="$FERROAN_REF" -p:UseArtifactsOutput=true \
  -p:ArtifactsPath="$PWD/.scratch/instant-message-oracle/artifacts" \
  -p:GeneratePackageOnBuild=false -p:ContinuousIntegrationBuild=true \
  -p:NBGV_SetCloudBuildVersionVars=false -m:1

dotnet exec --fx-version 10.0.14 \
  .scratch/instant-message-oracle/artifacts/bin/InstantMessageOracle/release/InstantMessageOracle.dll \
  fixtures/instant-message/cases.json \
  fixtures/instant-message/digest.json \
  fixtures/instant-message/literals.json
```

`dotnet run` is not usable here: the runtime gate at the top of `Program.cs`
refuses any runtime whose description lacks `10.0.14`, and a host that also has
10.0.15 rolls forward to it and fails the gate silently. The artifacts path
keeps the pin's DLLs, some hundred megabytes, out of `tools/instant-message-oracle/bin`
inside the repository, and `-m:1` is what the other oracles use because parallel
nodes made two builds of `OpenSim.Region.CoreModules` write the same
`deps.json` and fail with MSB4018. A reference clone shallow enough that
Nerdbank.GitVersioning cannot compute a version height needs the deepening at
[tools/llraw-oracle/README.md](../../tools/llraw-oracle/README.md); the pin
projects are built here, so unlike the xtask's own oracles the depth does
matter.

Set `FERROAN_IM_CANONICAL` to a path and the recorded lines are written there
beside the digest. The Rust replay reads the same variable, so two digests that
differ can be diffed line by line instead of guessed at from two hashes.

`position_bits` `1325400064` is the float made from `uint` `4294967295`.
The oracle takes the seven `InstantMessageDialog`
bytes it writes into the digest from the pin's own enum and not from the case
file: the five the addon's filter at 208-215 admits, in the order it tests them,
the sixth the V1 core module's filter at 228-233 adds, and
`GodLikeRequestTeleport` 25, which the `deliver` cases carry.
