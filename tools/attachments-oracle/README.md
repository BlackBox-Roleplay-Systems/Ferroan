# Attachments oracle

Runs the pin's own types over the Q571b rows, and over real test scenes for the
Q571d detach rows, the Q571c attach rows, the Q571h exits and the Q571i crossing
rows, and writes the evidence under `fixtures/attachments`: which
`[Attachments]` section enables the module and what the gate's input reads, the
report formats `GetAttachmentsReport` (`AttachmentsModule.cs` 223–251) writes,
every verdict the four console commands give over a fixture scene, the
detach outcomes and save-queue close outcomes the pinned `AttachmentsModule`
and `AvatarFactoryModule` write, the attach outcomes the pinned module's own
private handler writes, the six exit outcomes the pinned `AttachmentsModule`,
`ScenePresence.HasMovedAway` and `Scene.RemoveClient` write, and the crossing
outcomes the pinned `CopyAttachments` and the pin's own entity-transfer landing
chain write in both directions. The stack is .NET 10 (no patch recorded,
see below), Nini 0.9.2.16 and OpenMetaverse 1.2.9; the first lines of every
file record the pin, the packages, the recording host's culture and the cited
sources. See [the fixture README](../../fixtures/attachments/README.md).

It is not part of `cargo xtask check`. Set `FERROAN_REF` to the absolute
reference root:

```sh
FERROAN_REF=/abs/path/to/reference-root cargo xtask attachments-oracle verify
FERROAN_REF=/abs/path/to/reference-root cargo xtask attachments-oracle generate
```

`generate` rewrites `fixtures/attachments/config.txt` and its `config-digest.txt`,
`fixtures/attachments/report.txt` and its `report-digest.txt`,
`fixtures/attachments/commands.txt` and its `commands-digest.txt`,
`fixtures/attachments/detach.txt` and its `detach-digest.txt`,
`fixtures/attachments/attach.txt` and its `attach-digest.txt`,
`fixtures/attachments/exit.txt` and its `exit-digest.txt`, and
`fixtures/attachments/crossing.txt` and its `crossing-digest.txt`; `verify`
regenerates all seven into memory, compares each byte for byte, names the
first differing line, and then checks each digest. The run is reproducible:
two runs over the same pin write identical bytes. The first three fixtures
record the recording host's culture — the report's float rows are the culture's
own `ToString` answers and its name matching its own fold — and deliberately
**no runtime line**: no verdict there consults a runtime table, so a .NET 10
patch change alters no byte and `verify` stays green across one, the same
reasoning [the npc oracle's](../npc-oracle/README.md) fixtures carry. The
detach round does consult a clock — the save queue's deadline and the
`Rezzed` stamp — and records neither as an absolute time: the deadline as a
whole number of seconds from the instant before the call, and `Rezzed` against
a fixed past instant the harness writes before the call. The attach round, the
exit round and the crossing round consult no clock at all: the save queue is
read as present or absent and not as a deadline. All four rounds' floats are
invariant `R` rather than the host culture's, so the `env culture` line
documents the other three rounds and not these four. The exit round adds one
naming rule of its own: the stored asset's xml is recorded by its group element
and its part count and not by its byte length, because the scene serialises
every part under the local id its allocation counter handed out
(`Scene.cs` 870, seeded from `Random.Shared`), so the length moves between two
runs of one rig and the digest would never verify.

## The reference root and what the project compiles from it

The Q571b rounds needed no pin `ProjectReference`; the detach round needs one.
`AttachmentsOracle.csproj` references the pin's
`Tests/OpenSim.Tests.Common/OpenSim.Tests.Common.csproj`, which flows in
`Scene`, `ScenePresence`, `SceneObjectGroup`, `AvatarAppearance`,
`AttachmentsModule`, `AvatarFactoryModule`, `BasicInventoryAccessModule`,
BasicPhysics and the services `SceneHelpers` starts, so the round runs the
pin's own scene and not a stub of one. The pin's `Directory.Build.props` would
inject Nerdbank.GitVersioning tree-wide and a depth-1 checkout would fail; the
task clone `xtask` prepares under `.scratch/oracle-sources` carries the history
the versioning walks, which is how the take oracle builds too.
`RestoreUseStaticGraphEvaluation=false` keeps the `ProjectReference` on the
restore graph and `UseSharedCompilation=false` keeps the build off a shared
compiler server; both are recorded at the project.

The project still compiles one pin file as a single one —
`Source/OpenSim.Framework.Console/ConsoleDisplayList.cs`, the table layout the
report rows are printed by — and embeds the pin's shipped
`RegionServerDefaults.ini`, `config-include/Standalone.ini`,
`Avatar/Attachments/AttachmentsModule.cs` and
`Avatar/AvatarFactory/AvatarFactoryModule.cs` as resources, so the shipped
`[Attachments]` block, the shipped `[Modules] InventoryAccessModule` key, the
gate's warning line, the four registrations' strings, the three refusal texts,
the four interpolated success outputs' templates, every text the report
assembly writes and the save queue's two close-out warnings run from the pin's
own bytes and not from transcriptions. The `RequireFerroanRef` target rejects a
root and fails the build when the root lacks `AttachmentsModule.cs` or
`Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs` — a relative value would
resolve against the msbuild process directory rather than this project's, so the
build could read a checkout `xtask` never validated — and `xtask` still checks
that the root's `OpenSim-Tranquillity` HEAD equals the `REFERENCES.md` pin and
is clean before it runs, and the program takes the 40-hex revision as an
argument and rejects anything else. The console list, the two inis and the two
module sources stay under their original licence in the reference tree; only
their bytes enter this assembly.

## What runs the pin and what is transcribed

The **config round** runs the pin's own Nini over every variant and reads the
section the way `AttachmentsModule.Initialise` (64–76) reads it:
`Configs["Attachments"]`, then `GetBoolean("Enabled", true)` and
`GetBoolean("WearReplacesAll", true)` when the section exists, and the else
branch's `Enabled = true` (74) when it does not. Nothing here is transcribed —
the reads, the exceptions and their messages are the pinned ones, and the
gate's warning line is the `LogWarning` literal the embedded
`AttachmentsModule.cs` holds at 119, read out of the pin's source and not
typed into the program. The round additionally records the gate's two inputs
from the pin's shipped files (`Standalone.ini` 22's quoted
`BasicInventoryAccessModule` and the master's absent key,
`BasicInventoryAccessModule.Initialise` 76–91 comparing the value to the
module's name) and the gate's warning text, which `RegionLoaded` (119) logs
when the scene holds no inventory-access module — typo included.

The **report round** runs the pinned `AttachmentPoint` enum — the enum lives in
the OpenMetaverse package, not the pin tree, and the fixture's overflow rows
prove its underlying type is a byte: `(AttachmentPoint)256` answers `Default`,
`300` answers `TailTip` (44), `200` answers itself. Every defined value's
`ToString` is recorded, the two duplicated values (`40` and `55`) recorded once
per member with the one name each resolves to, and the pin's own typos
(`LefHandRing1` 41, `HIndLeftFoot` 54) reproduced rather than corrected. The
fixture ids' `UUID.ToString` and `Vector3.ToString`, and the pin's
`ConsoleDisplayList` over the row sets both branches build, are the pinned
types' own answers. The assembled report text for the seven cases is built in
`Program.cs` from the cited lines (`HandleShowAttachmentsCommand` 179–221,
`GetAttachmentsReport` 223–251, `SceneGraph.GetScenePresence` 1027–1037 and
`ForEachRootScenePresence` 1449–1466) over the doubled fixture. What is
transcribed is the control flow and nothing else: the row order, the
Temporary/From Item branch, the total line before the table and the all-avatars
walk's child skip. Every text the assembly writes is read out of the embedded
source instead — the header's `Append` prefix, the eight `AddRow` keys in
source order and the `AppendFormat` total template, each anchor's occurrence
count checked and the keys mapped positionally the way the registrations' five
strings are — and so are the one-name rule's refusal text (183) and the
all-avatars header the walk prints before its first presence (214), out of
`HandleShowAttachmentsCommand`'s own body, whose `sb.Append` literal the
show-prefix reader takes the same way the report's prefix is taken.
Regenerating after that change left all three fixtures
byte-identical, which is the measure that the extraction reproduces the audited
transcription and that the positional mapping is the pin's own order; asking
the reader for seven keys instead of eight fails the run naming the eight it
found. Every format primitive the assembly uses is the pin's, not a
transcription. The presence-name fold is the pinned
`StringComparison.CurrentCultureIgnoreCase` itself.

The **command round** records the four registrations read out of their
`AddCommand` calls (`RegionLoaded` 123–150: module, words, shorthelp,
longhelp, descriptive help), each anchor's occurrence count checked and the
strings mapped positionally, and the sixteen cases over the fixture scene.
The scene calls carry no shared-flag argument, so their `shared=false` is the
`SceneBase` overload's default (531–593) — the one field inferred rather
than read. The handler
bodies — `HandleDebugAttachmentsLog` (160–171), `HandleDebugAttachmentsStatus`
(173–177), `HandleSetAutoGrantAttachPerms` (261–282) — are transcriptions of
the cited lines, because the pin's own cannot compile here without the scene's
whole dependency web; their texts are not. The three refusal texts are read
out of the bodies' own literals — the log and show handlers' plain `Output`
(164, 183) and the set handler's equal `SendConsoleOutput` pair (268, 275),
the count checked and the pair required to agree — and so are the four
interpolated success outputs (169, 175, 176, 281), read by a template reader
that converts each `$"…"` literal into an indexed format template, records
every hole's expression beside it and steps over the nested literals,
brackets and braces a hole may hold. The handler fills the holes by name from
its own runtime state — the session's debug level, the fixture scene name and
the validated value — so a pin move that edits a template's text, renames a
hole or changes their count fails the run instead of recording a stale text,
and a reordered pair still renders in the pin's order. The only
pinned runtime primitive the bodies use is `int.TryParse`, whose admitted and
refused texts are recorded per case. The extra-setting store
follows `Scene.StoreExtraSetting` (6776–6792) with the same-value skip, minus
`SaveExtra` and `TriggerExtraSettingChanged`, which persist and notify and have
no subscribers at this pin — the divergence is recorded in
[docs/found/Q571b.md](../../docs/found/Q571b.md). The header lines document the
region console's invoker UUID (`RegionConsoleModule.RunCommand` 125–126 appends
it, `HandleSetAutoGrantAttachPerms` 263 drops it) and that the verdicts are
over the words after the registered ones, the remote console having no invoker.

The **detach round** (Q571d) runs the pin's own modules over a real test scene
and records what `DetachSingleAttachmentToGround` leaves behind — the
unpositioned form at 818–824 and the body both forms run at 826–904 — and what
`AvatarFactoryModule`'s save queue does when a close or a fired save meets a
presence that is gone. Nothing in it is transcribed: the wear is
`AttachmentsModule.AttachObject` (594–601) over `AttachObjectInternal`
(613–746), the detach is the pin's own method, and the appearance record is
populated by the pin's own `AddSceneObjectAsNewAttachmentInInv` (1189–1208)
and `ShowAttachInUserInventory` (1391–1423). The scene is the one the pin's own
`AttachmentCameraTests` (55–80) builds — `SceneHelpers.SetupScene`,
`SetupSceneModules` with `AttachmentsModule`, `BasicInventoryAccessModule` and,
for this round, `AvatarFactoryModule` so `Scene.AvatarFactory` is not null — one
fresh `SceneHelpers` and `Scene` per case, so no case sees another's presence,
group, queue or timer. The wearer's inventory is seeded with
`InventoryService.CreateUserInventory`, the call the pin's own
`UserAccountHelpers.CreateUserWithInventory` (150–157) makes: the test scene's
presence never logs in through the account service, which is the production path
that creates the root and the system folders, and without the seeding the wear's
copy path reads a null folder at 1200. The pin's own `AttachmentCameraTests`
does not need it because its wear passes `addToInventory` false (76–77).

Three recording proxies catch what the pin sends. A `DispatchProxy` over the
presence's `TestClient` (`ScenePresence.ControllingClient` 769) records
`SendRemoveInventoryItem` (892) and `SendClearFollowCamProperties` (913, reached
from 899); one over the scene's `LocalInventoryServicesConnector`, cached back
into `Scene.m_InventoryService` (337), records the tail's `DeleteItems` (891);
and one over an `IAvatarService` the harness installs in `Scene.m_AvatarService`
(346) records `SaveAppearance`'s `SetAppearance` (923). The first two forward
every other call to the pin's own object, which is what keeps the wear genuine;
the third forwards to nothing, because the test scene registers no avatar-service
module and there is no object to forward to, and it answers `default` where the
pin does not read the answer (923). The reflection is only where the pin keeps
what the oracle must observe private: the save queue and the update timer
(`AvatarFactoryModule` 55–56), the two close-out paths (129 and 884),
`AttachmentsModule.Enabled`'s private setter (59) and the scene's two cached
services. The factory's update timer is
disarmed at once — stopped, its interval raised — so no queued save fires
asynchronously and every queue observation is synchronous; the detach cases also
drain the queue before the call, because the presence's login (267) and the wear
(1421) each queue an entry and only a drained queue makes an entry present
afterwards evidence of the tail's own re-queue at 861.

What the round cannot record is everything the pin's own copy path generates at
random. `InventoryAccessModule.CreateItemForObject` (722–889) gives the new
attachment's inventory item `UUID.Random()` and a wall-clock creation date
(879–886), so `FromItemID` — and with it the appearance entry's item id (1414),
the delete's argument (891) and the send's (892) — differs on every run. Those
are recorded by role and by the facts that tie them together, which is all a
port can match: that the wear set it (1205), that the appearance entry carries
the same one, that the delete and the send carry the same one, and that the tail
zeroed it (866). The same reasoning covers the scene's local ids, whose
allocation counter its constructor seeds from `Random.Shared` (`Scene.cs` 870,
`SceneBase.AllocateLocalId` 290–293): the fixture records whether the id asked
for is the group's own or an offset past it. And `RootPart.Rezzed` is left at a
fixed past instant before the call rather than read as it arrived, because the
pin stamps it unconditionally (884) and a case inside one clock tick could not
tell stamped from not stamped by comparing two `DateTime.Now` readings.

The three save-queue cases name what they called and what it found — `invokes`,
`presence-gone`, `entry-removed-by` and `warning-witness` — and `write` reports
the avatar-service write rather than the invoked method's return, because
`FlushAppearanceSaveOnClose` returns normally on its own loss leg (136–142) and
`SaveAppearance` on its own (891–901), so a return-based key would read
`completed` on all three. The presence is removed first by
`SceneGraph.RemoveScenePresence` (758–800), which raises nothing:
`Scene.RemoveClient` (4009) would raise `OnRemovePresence` and run the very path
the case drives by hand. Without the recording avatar service the write would die
on the null `Scene.AvatarService` (749–756) and every case that reached it would
record the same `NullReferenceException`, which tells a loss leg apart from the
flushed one by nothing; with it the two loss legs read `write not-attempted` by
measurement and the flushed one reads `write completed` with its call observed.
Both warning templates are read out of the embedded `AvatarFactoryModule.cs` by
the same reader the module's texts use — `MethodWindow` and `LiteralsAfter` now
take the embedded file as an argument and `FactorySource()` mirrors
`ModuleSource()` — and are recorded verbatim including the one `{AgentId}` hole
each carries, because the oracle captures no log output. The window scan steps
over comments as well as literals: `SaveAppearance`'s body holds "THIS region's
inventory view", and an apostrophe read as the start of a character literal that
never closes is exactly the failure that scan exists to avoid.

The **attach round** (Q571c) runs the same stack and records what the pin's own
private `Client_OnObjectAttach` (1454–1503) leaves behind when a viewer asks to
wear an object. The handler is reached by reflection because the module keeps it
private, so the point chain (628–675), the duplicate refusal (684–691), the
append split (1485–1486), the wear-replace lift (716–723), the bound (703) and
the save queue (1496) are the pin's and not a transcription of them. Everything
else is the detach round's: the rig holds a `DetachRig` for the scene, the three
modules, the two presences and the disarmed update timer, and adds the pre-worn
groups, the call and the attach side's own reads. The pre-worn groups are worn by
`AttachObject` (594–601) with `append` true so nothing replaces anything, at the
point the case names, and with or without an inventory item, which is what 720's
`IsNotZero` guard tests. The recording proxies are the detach round's two plus an
`AttachClientProxy` over each presence's client, which adds the kill
(1164–1168, whose argument is the local id list) and the alert (1481, whose
argument is the text) beside the two the detach tail makes and still forwards
everything to the pin's own client. The wearer's save deadline is removed before
the call, because the pre-worn groups each queue one through 1421 and only a
drained queue makes an entry present afterwards evidence of the call's own
re-queue at 1496.

Three things this stack cannot record, and the fixture's own `harness` lines say
so. The take refusal and its alert never run: `m_scene.Permissions` is a
`ScenePermissions` whose `CanTakeObject` (`Scene.Permissions.cs` 323–340) is an
event fan-out that answers true with no handler subscribed, `SetupSceneModules`
installs no permissions module, and `PermissionsModule`'s own `CanTakeObject`
(1964–2003) with its `IsAttachment` arm at 1973–1975 is therefore never reached,
so an already-worn group meets 684 instead — which is what
`attach-refusal-duplicate-worn-group` records, and what
`attach-actor-other-wears-the-group` records from the other side. The
private-HUD kill is not witnessed either: `ForEachClient` is
`m_clientManager.ForEach` (`Scene.cs` 5957–5960) and the manager holds the
client `IntroduceClientToScene` registered during the emulated login, while the
rig wraps its proxy onto `presence.ControllingClient` afterwards, so the loop
yields the pin's original test client; a case at `HUDCenter2` recorded zero kills
and was dropped, and the kill is carried by the Rust side's own test over every
viewer the scene holds. And the offset the chain resolves is not observable,
because `before attached-pos` is `0 0 0` in every case — nothing on the rig's
path leaves a non-zero `AttachedPos` before the call — so 628, 637–640 and
644–647 are indistinguishable in the recording.

No local id reaches the file, for the reason the detach round's own header gives:
the allocation counter is seeded from `Random.Shared` (`Scene.cs` 870), so
`asked-local-id` is `own` or `miss`, the parent 1144 writes is `zero`, `own` or
`other`, and the `kill` lines are ordinals. One case records the reference
exceeding its own bound — `attach-bound-temp-at-point-exceeds-38`, whose
thirty-eight temp groups at the asked point are counted as removed by 703 and
lifted by nobody because 720 requires an item id, leaving the wearer at 39
against `Constants.MaxAgentAttachments` of 38 — and its counterpart
`attach-bound-wear-replace-frees-a-slot`, whose thirty-eight all carry one, ends
at 1 from the same start.
[TB408](../../docs/tranquillity-bugs/tb408-a-temp-attachment-at-the-point-is-counted-but-not-lifted.md)
names the bug.

The **exit round** (Q571h) runs the same stack once more and records the exits a
worn attachment has — the logout derez, the inventory detach on a worn group and
on a temp one whose `FromItemID` is nil, and the two hop arms — over six cases and
four `call` values. Nothing in it is a transcription of the behaviour: the six
cases drive three of the pin's own methods, `DeRezAttachments` (546),
`DetachSingleAttachmentToInv` (916) and `HasMovedAway` (7586), the delete is
`DeleteSceneObject`'s own (2923–2983) and the kill is `DeleteGroupFromScene`'s
(3014–3052) or `SendKillTo`'s (7632–7642), and the write set is
`UpdateKnownItem`'s (1028–1108) reached behind `UpdateDetachedObject`'s 1271. What
the oracle adds is the rig and the two services under it. `ExitRig` is the detach
round's `DetachRig` with the detach round's wear, and it seats the second presence
in every case because 3029's `ForEachScenePresence`, 7618's loop and `SendKillTo`'s
7641 — which has no null guard on the recipient's client — all reach it; one
`ExitClientProxy` per presence, on top of the detach round's own client proxy,
records the kill's local id list, the entity update's flag and 1106's
inventory-item create-update by role and forwards everything to the pin's own
client, and `ExitInventoryProxy` over `m_InventoryService` records the three calls
`UpdateKnownItem` makes with their answers. The scene registers no asset-service
module, so `Scene.AssetService` (609–623) throws `"No IAssetService available."`
when none is registered, and the rig installs a recording `IAssetService` in its
place, because `UpdateInventoryItemAsset`'s first act (431) is `AssetService.Store`
and 1105's answer is what 1106 reads; that one forwards to nothing — there is no
target — and answers `default`, which the pin does not read at the call site. The
save queue is drained before the call, since the presence's login
(`AvatarFactoryModule` 267) and the wear (1421) each queue an entry and none of the
four exits posts to the factory, so an entry left standing would report the wear
rather than the exit.

Some of the rig's moves are forced by the pin rather than chosen, and the
fixture's own `harness` lines say so. The logout cases call `DeRezAttachments`
themselves and run nothing of `RemoveClient` around it: 4083 is the only part of
`RemoveClient` the derez owns, and 4085–4091's kill of the leaver's own local id
goes out through `ForEachClient` — `m_clientManager` (`Scene.cs` 5957–5960),
which holds the client `IntroduceClientToScene` registered during the emulated
login and not the rig's proxy, for the reason the attach round gives — so no case's
kill list carries it, and the wider path `Request::Remove` takes is covered on the
Rust side instead. And the near arm is reached by setting `ScenePresence`'s private
`m_currentParcelHide`, because `ParcelHideThisAvatar` (275–281) is get-only and its
field is written only from a land parcel's `SeeAVs` (224 and 2430); the same case
copies the wearer's private `m_currentParcelUUID` onto the second presence,
because 7601 compares the two presences' parcels and the property setter (203–230)
both clears the hide flag back to what the land says and fires `ParcelCrossCheck`
(7415), whose own kills would land in the recording. `parcel-match` reports the
two after that copy.

The exit disposes the group — 1276 and 947 on the two module paths, 2981 on the
delete path's `removeScripts` true — so the after side reads `IsDeleted`, the
scene's own lookup, the attachment list and the appearance record, and never a
disposed part. No absolute time reaches the file: `Rezzed` is not read, the save
deadline is not rendered and floats are invariant `R`. And the stored asset's
`data` is recorded by fact and not by value, `none`, `group` or `not-group` plus
its part count, because `SceneObjectSerializer` names every part under the local
id the scene's counter handed out (`Scene.cs` 870) and that counter moves between
two runs of one rig.

The **crossing round** (Q571i) runs the pin's own `CopyAttachments` in both
directions over two real test scenes on the detach round's stack: the sender
(315–345) over the `AgentData` `ScenePresence.CopyTo` (5204) fills and calls it
with at 5269, and the receiver (347–397) through the landing chain
`IncomingAttechments` (`Scene.cs` 3217–3230), `HandleIncomingAttachments`
(3147–3172), `AddSceneObject` and `AttachObject`, with
`DeleteAttachmentsFromScene` (576–593) ahead. The destination rig carries the
pin's own `EntityTransferModule` under its config key, because
`IncomingAttechments` does not null-check `Scene.EntityTransferModule` and the
property is only assigned from `SetModuleInterfaces` (`Scene.cs` 1704); a
stand-in `IScriptModule` is registered on the source scene the way the pin's
own `ForeignObjectExperienceLinkTests` register stand-ins
(`RegisterModuleInterface`, `SceneBase.cs` 407), so `GetStateSnapshot` sees a
state and the wire's `state` key carries one; the destination holds no engine,
so `SetState`'s no-engine return (540–556) is what the recording witnesses and
`dest-engines` measures it. The two owner-filter cases fabricate their batch
the way `ForeignObjectExperienceLinkTests` 283–293 does — the sender only ever
copies the wearer's own dress — with the sender's own three clone writes
(327–331), and still run it through `Pack`, JSON and `Unpack`, so every
receiver case consumes wire bytes. The undecodable case corrupts the first
entry's `sog` in the parsed wire and lets `Unpack` meet it: the pin throws the
whole batch at its caller — a `NullReferenceException` at this pin — where a
port refuses that one object alone, and the fixture records both sides'
outcomes. The rig drains the destination's save queue before it wears the old
dress and keeps the factory's update timer disarmed, so every queue
observation stays synchronous. Two harness fixes the round needed: the
stand-in `IScriptModule` fills its out slots before answering, because the
generated proxy unboxes them and `HasScript`'s out `bool` threw a null
reference; and the `Modules` config section is added once and holds both keys,
because `AddConfig` throws on a name it already holds.

## Variants and cases

Sixteen config blocks: fourteen synthetic variants and the two shipped runs.
The synthetic ones tell apart the implementations a wrong port would have: a
missing section against a bare one; `Enabled` true, false, padded and upper-
cased, empty and garbage (the two `ArgumentException` throws, with Nini's own
message); `WearReplacesAll` false and garbage; the wear key's read when the
module is disabled — recorded `not-read` after an `Enabled` throw, because the
reads sit in sequence and the first failure ends them; a wrongly cased key and
a wrongly cased section, which miss Nini's exact-case reads; a disabled section
carrying both keys false. The two shipped runs record the stock region from the
pin's own bytes: the extracted `[Attachments]` block (`RegionServerDefaults.ini`
1128–1137, `Enabled` uncommented true, `WearReplacesAll` commented) and the
whole master, which carries no section.

Seven report cases: the all-avatars walk over four presences (two wearing, one
child agent, one root with none — the child skipped and the empty block still
printed), the named report in two spellings (the fixture's own casing and a
lower-cased first name against an upper-cased last), the named miss and the
named child (both the empty output the pin still sends), the one-name usage
rule (`cmd.Length != 2 && cmd.Length < 4` at 180) and a name pair with extras
past it, which the handler ignores as it reads only `cmd[2]` and `cmd[3]`.

Sixteen command cases in one session, so the debug level and the extra setting
carry across cases as they do at the pin: the status default and its extra-words
form, the log at one, two, garbage, negative, plus-signed, zero and no argument
(the last the usage rule), and the set at true, false, the same value again
(the store's skip), garbage, no value and the wrong case (the exact-case
refusal). Each records the console outputs, the level it left and the store it
left.

Twelve detach cases, one fresh scene each. Three ground forms: the unpositioned
one (818) over a worn scripted box, and the positioned one (826) with identity
and with a half turn about Z, which shows `UpdateGroupRotationR` (877) writing
the rotation only when it is not identity. Five refusals: the module disabled by
its `[Attachments]` section, the same gate (828) reached on a genuinely worn
object by flipping `Enabled` after the wear, an unknown local id (835), a group
worn by a different presence (839), a temp attach whose `FromItemID` is nil
(845) and a `CanRezObject` (854) handler answering false. Three save-queue
cases: a pending entry flushed with the presence still there, one lost because
the presence went first, and one fired with no presence.

Each detach case records the group's absolute position and rotation, its
attachment state and every part's `Shape.State`, `LastAttachPoint`,
`FromItemID`, `AttachedAvatar`, `IsAttachment`, the presence's attachment count,
the appearance record's entries, the script item's `PermsMask` and
`PermsGranter`, `HasGroupChanged`, whether `Rezzed` was stamped, the save
queue's entry and its deadline in whole seconds, the two sends in order with
their arguments and the delete's agent and item count — each on a `before` and
an `after` side, read off the pin's own objects around the call. The three
save-queue cases carry the group's identity lines but no group state, their
subject being the queue.

Sixteen attach cases, one fresh scene each, over the same stack. Eight wear
shapes: the plain Chest wear and the asked-zero one that falls back to the left
hand (664–669); the two the ground detach prepares, asked zero (657–661, the
saved point) and asked the saved point again (644–647, the stored offset); the
asked point that is neither (637–640); the append bit over a pre-worn group at
the point (679, two at one point); and the wear-replace pair, on and off, whose
two pre-worn groups carry an item id so 720 lifts one or both and the count
reads 1 or 2. Four refusals, one of which this stack cannot produce: the module's
gate (1456), an id the scene holds no part for (1473–1475), the duplicate (684)
over a group the wear already put on, and the stranger's presence, whose case
records the admission 1479 should have refused. Four over the bound: 37 worn at
another point admitting the 38th (703), 38 worn at another point refusing the
39th, 38 worn at the asked point all carrying an item id and freeing the slot,
and 38 temp ones at the asked point, which the reference wears to 39.

Each attach case records the group's `IsAttachment`, `Shape.State`,
`LastAttachPoint`, `AttachedPos`, `ParentID` by role, `GroupPosition` and
`FromItemID`, the wearer's `GetAttachmentsCount`, the appearance record's entries
and whether the save queue holds the wearer — each on a `before` and an `after`
side read off the pin's own objects around the call — and then the alerts and
their texts, the kills and their ordinals, and the deletes the lift's tail made.

Six exit cases, one fresh scene each, over the same stack and the same
two-prim linkset the detach round wears. A logout derez at a body point and at
the private HUD point 31, which `HasPrivateAttachmentPoint` (467–474) reads and
3039–3041 turns into a skip of every presence but the wearer's; an inventory
detach on a worn group and on a temp one whose `FromItemID` is nil, the last
writing nothing (930–931); and a far and a near hop, the near one with both
presences on one hidden parcel so 7592's gate lets 7603's list through and its
`parcel-match` row reports the two after the harness's copy. Each records the
group's `IsDeleted`, whether the scene still holds it, `IsAttachment`,
`AttachedAvatar`, the wearer's attachment count and the appearance record's
entries on a `before` and an `after` side, `HasGroupChanged`, whether the save
queue holds the wearer, and whether the call threw; then, on each of the two
clients, the kills in order and their entity updates in order, and the
inventory update the module posted with its six permission fields, its name,
description, asset type, inv type and whether an asset was set; and the three
inventory-service calls `GetItem`, `Store` and `UpdateItem` with their counts
and their arguments, the stored asset's xml named by its group element and its
part count.

Seven crossing cases in two directions, over two scenes on the detach round's
stack. The two sender cases — the wearer undressed, and the wearer with two
groups, one scripted with a state and one plain — record what the sender puts
on the `AgentData` and what `Pack` then writes: the pack and wire key lists,
the `attach_objects` slot, each entry's keys, markers, lengths and round trip.
The five receiver cases — a clean batch, a batch that replaces an old dress, a
batch carrying another owner's group, one carrying nothing but that group, and
one whose first `sog` will not decode — record the destination's start, the
unpack census, what the update carries, what `Incoming` admitted in order,
`attachment-count`, and each landed row's owner, presence and detail reads,
ending with `old-removed` where a case removes an old dress.
