# Instant-message fixtures

`cases.json` is the input. `tools/instant-message-oracle` runs on .NET 10.0.14
with culture `en-US` and writes `digest.json` and `literals.json`. The digest
is the SHA-256 of one canonical line per case. Wire fields use `Guid`,
`Convert.ToBase64String` and `float.ToString`. Inbound positions use the pin's
`(uint)Convert.ToInt32` then `float`. An `offline` body is the query string
`ServerUtils.BuildQueryString` made of the thirteen fields of
`OfflineIMDataUtils.GridInstantMessage`, so its escaping is the pin's and not a
restatement of it, and the replay reads its table off the `off-encode` case.

The five kinds are not one stance. `wire` and `route` are recorded from a model
of the pin, because the outbound send reaches `PresenceService`, `GridService`
and `Util.FireAndForget`'s real background threads and a fixture cannot supply
any of them; routing follows `MessageTransferModule` at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` with scenes, presence and the
XML-RPC transport supplied by the case, and privilege uses `IPAddress.IsLoopback`
and `MapToIPv4`, the same normalization as `ControlPlaneAccess.NormalizeAddress`.

`inbound` and `deliver` are recorded from the pin's own assemblies, which is
what Q868's finding 7 asked for. The recorder builds `OpenSim.Region.CoreModules`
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

Two controls run before any case and stop the run on failure. One says the
pinned dispatch, the pinned subscription and the recording client all ran; the
other says the subscription's switch at 146-156 refused a dialog the raise loop
402-411 still raised on. They are not decoration. The handler's catch-all at
425-429 answers `{"success":"FALSE"}` for a wiring failure exactly as it answers
a refusal, and `EventManager` 2136-2140 swallows a delegate that throws, so a
harness that proved nothing would still write a digest that reads like a record.
A control failure means the harness broke, not that the pin refused.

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
