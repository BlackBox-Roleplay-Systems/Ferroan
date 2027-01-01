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

The seven kinds are not one stance, and the split is the point. `wire` and
`route` are recorded from a model of the pin, because the outbound send reaches
`PresenceService`, `GridService` and `Util.FireAndForget`'s real background
threads and a fixture cannot supply any of them; routing follows
`MessageTransferModule` at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` with scenes, presence and the
XML-RPC transport supplied by the case, and privilege uses `IPAddress.IsLoopback`
and `MapToIPv4`, the same normalization as `ControlPlaneAccess.NormalizeAddress`.
`inbound`, `deliver`, `send`, `offline` and `offer` are recorded from the pin's
own assemblies, and in those five nothing is a description of the pin: the pin's
code runs.

`inbound` and `deliver` were the first two, and they answer Q868's finding 7;
`offline` came with Q869's addon, `send` with Q944's grid send and `offer` with
Q907's offers. The recorder builds `OpenSim.Region.CoreModules`
at that revision and drives `MessageTransferModule.processXMLRPCGridInstantMessage`
213-434 over bare `Scene`s holding seated presences, subscribes
`InstantMessageModule`, `InventoryTransferModule` and `LureModule` to each scene's
event manager the way each one's own `RegionLoaded` does, and puts a recording
`IClientAPI` on every seated root, so a `SendInstantMessage` that reaches 168 or
177 is heard. Nothing here overrides `SendInstantMessage`: wrapping it would put a
test double between the pin's own subscription and the pin's own delivery, which
is the chain `filter` witnesses.

Q907 added the last two subscriptions, seven `deliver` cases and the eleven
`offer` ones. The four answers `del-answer-accepted` and its siblings are what
`InventoryTransferModule` 507-512 posts unchanged, and `del-invite-teleport`,
`del-invite-god` and `del-invite-lure` are what `LureModule` 203-213 forwards for
dialogs 22, 25 and 26.

An offer is not a `deliver` case. Its line carries a read, what the read answered,
the count of bulk updates and the order the client saw them in, because
`InventoryTransferModule` 429-471 and 472-506 read the recipient's own copy first
and what that read answers decides both whether the bulk update goes and whether
the message goes at all: 447-448 and 459-460 return before 469 for `InventoryOffered`
while 485-486 and 493-495 skip the update and fall through to 504 for
`TaskInventoryOffered`. A case may therefore carry an `inventory` block, a sibling
of `fields` and not a member of it, because `MessageTransferModule` 241-251 copies
every member of the hashtable into the message and a nested object there is not a
field the pin could have read. Its `node` names the row the fixture's inventory
service answers and its absence answers nothing, which is the null the pin's four
branches turn on. The node's own id deliberately differs from the id the bucket or
the session names on the dialog-4 cases, so that the rewrite at 465-467 is visible
in the bytes; only its length reaches the line, where `off-folder`'s seventeen and
`off-task-folder`'s one are the two rewrites 465-467 and 499-502 make.

One behaviour of the pin is still no case here, and for the reason the replay's
rest is: every line has to be recomputable from the port, so a case the port has no
code for puts a disagreement in the digest that reads like an agreement. A
`[Messaging]` module gate moves `filter` alone, and the rule that reads it lives in
the region's config and is driven by its own tests. The row each still-unbuilt
subscriber belongs to is named in [docs/found/Q907.md](../../docs/found/Q907.md).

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

Six controls run before any case and stop the run on failure. One says the
pinned dispatch, the pinned subscription and the recording client all ran; the
second says the subscription's switch at 146-156 refused a dialog the raise loop
402-411 still raised on; the third says the pin's serializer reached the
loopback listener, that the reply came back readable, and that the body it wrote
carries seventeen members with `region_handle` the one `<i4>` among them; two
say Q907's modules are subscribed and reach that client, dialog 5 through
`InventoryTransferModule` 507-512 and dialog 22 through `LureModule` 203-213, so
that a digest whose new cases all read `filter=none` cannot be mistaken for a
harness that never wired either; and the sixth asks for
`read=folder copy=yes updates=1 order=update,message` on a dialog-9 case, which is
the only thing that says the `IInventoryService` proxy is registered and the
recording client has a `SendBulkUpdateInventory` arm. That last failure is silent
where the other five are not: `Scene.InventoryService` 636-650 throws when nothing
is registered and the client proxy would throw at 451, 461, 486 or 495, and both
throws leave through `EventManager` 2136-2140's per-delegate catch, so a harness
missing either would record a refusal the pin never made. They are not decoration.
The handler's catch-all at 425-429 answers `{"success":"FALSE"}` for a wiring
failure exactly as it answers a refusal, `EventManager` 2136-2140 swallows a
delegate that throws, and `doIMSending`'s catch at 637-640 turns a client that
never got as far as the wire into the same plain `false`, so a harness that proved
nothing would still write a digest that reads like a record. A control failure
means the harness broke, not that the pin refused.

Regenerate from the repository root. `FERROAN_REF` names the directory holding
the reference checkouts; `RequireFerroanRef` in the project file errors when the
six files behind the recorded kinds are missing from it —
`MessageTransferModule.cs`, `InstantMessageModule.cs`, `InventoryTransferModule.cs`,
`LureModule.cs`, `OfflineIMRegionModule.cs` and `Library/xmlrpc.dll`. It has to
be a real path and not one that runs through a symlink. `Program.cs` 38's
`OpenSim.Framework.Servers.HttpServer` is a project of its own in the pin, not a
namespace of `OpenSim.Framework`, and the oracle reaches it only transitively,
through the relative `../../Source/OpenSim.Framework.Servers.HttpServer/...`
references at `OpenSim.Region.Framework.csproj` 22 and
`OpenSim.Region.CoreModules.csproj` 25. A `FerroanRef` under a symlink gives the
two different project identities for the same tree, the transitive one is not
passed to the compiler, and the build stops with
`Program.cs(38,25): error CS0234: The type or namespace name 'Servers' does not
exist in the namespace 'OpenSim.Framework'`. Measured both ways on one checkout:
through a symlink, 1 error and exit 1; with the resolved path, 0 errors and
exit 0. Resolve it first — `readlink -f` — and pass that.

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
The oracle takes the thirteen `InstantMessageDialog` bytes it writes into the
digest from the pin's own enum and not from the case file: the five the addon's
filter at 208-215 admits, in the order it tests them, the sixth the V1 core
module's filter at 228-233 adds, `GodLikeRequestTeleport` 25, which the `deliver`
cases carry, and the six after those that Q907's two modules read — the four
answers `InventoryTransferModule` 507-512 posts unchanged and the two invitations
`LureModule` 203-213 forwards beyond that teleport. The enum is declared in the
OpenMetaverse assembly and not anywhere in the pin's `Source/`, so a dialog number
typed by hand into a case or into an assertion would be a guess the digest could
not check. `InventoryOffered` is 4 and `TaskInventoryOffered` is 9, and
`digest.json`'s `dialogs` string carries all thirteen; the eleven `offer` cases
reach those two and nothing else.
