# NPC oracle

Runs the pinned `NPCModule` — compiled from the pin as single files — against
the pin's own Nini, and writes the evidence under `fixtures/npc` for Q627: which
`[NPC]` section enables the module, the four option flags it sets, the per-scene
creation cap it read, and what the cap test at `NPCModule.cs` 162–166 answered.
For every variant it records the three resolved fields and the private
`m_MaxNumberNPCperScene`, or the exception `Initialise` threw with its message;
the six `gate-` variants then run the pinned `CreateNPC` and record whether it
registered a circuit. It also runs the pin's shipped `RegionServerDefaults.ini`
twice, once through the `[NPC]` block extracted from that file and once through
the whole file, so the stock region is recorded from the pin's own bytes and not
from a transcription.

Q631 adds the fourth fixture, `session.txt`: twenty-one scenarios that run the
pinned `BotManager` — `CreateBot`'s two doors (423–431, 434–446) over the shared
body `CreateBotIn` (486–556), `RemoveBot` (558–574), `IsBot` (576–580),
`GetBotOwner` (590–594), `GetBotName` (582–588), `OutfitKey` (323–327),
`SaveOutfitToDatabase` (1594–1625) and `RemoveRegion` (229–250) — and record what
each decided: the six `OutfitKey` literals beside the seven relations that tell
the derivation apart, the seat and the stored record for each create, which of
the pin's four appearance fallbacks (494–527) ran, the three refusal reasons, and
the gate's four clauses and the state each remove left. Every drawn value is
recorded as a relation, never as a value; see
[the fixture README](../../fixtures/npc/README.md).

Q628 adds the second fixture, `create.txt`: sixteen scenarios that run the
pinned `CreateNPC` (151–244), `SetNPCAppearance` (121–149) and `DeleteNPC`
(417–449) whole over the Q628 doubles, and record what each decided — the seat
and its stored owner, sense flag, born instant, active group, group title and
appearance copy, the arrival's `ground false`, the attachments rez, the
collision refusal and the ids it refuses, the appearance change's
delete–rez–send order — the send entry being the pair
`AvatarFactoryModule.SendAppearance` (274–282) runs, the appearance and then
the animator's pack — the id `SendAppearance` carried, and the delete's
cleanup. Every drawn value is recorded as a relation, never as a value, so the
bytes are stable; see [the fixture README](../../fixtures/npc/README.md). The
oracle does not record the arrival's look and turn: the pinned
`ScenePresence.cs` is not compiled here, and [DECISIONS.md](../../docs/DECISIONS.md)
D193 records the cited constants instead.

Q629 adds the third fixture, `move-sit-stand.txt`: sixteen scenarios that run
the pinned `MoveToTarget` (246–266), `Sit` (329–340) and `Stand` (364–375) over
the same doubles, and record the module's own verdicts — the two lookups and
the seated/ground-sitting refusal, the arguments the presence move is handed,
the zero offset the sit passes, and the three answers. The presence-level half
of the row is not recorded here: `ScenePresence.cs` is not compiled, so the
clamp, the terrain lift, the fly rule, the sit pose and the stand pose are
ported constants cited in the tests, as D193 records.

Q630 adds the fifth fixture, `say.txt`: eighteen scenarios that run the
pinned `Say` (294–312), `Shout` (314–327) and `Whisper` (348–362) over the same
doubles, and record the module's answer and the call it handed the avatar — the
channel, the text, the text's UTF-8 byte length, and the `ChatTypeEnum` the
avatar's method names (`NPCAvatar.cs` 143–156). The three methods read
`m_avatars` alone and never the scene, so `say-record-without-presence`
answers true where Q629's `move-record-without-presence` answers false; that
asymmetry is the fixture's strongest verdict. `NPCAvatar.cs` is not compiled
here either — the real one implements `IClientAPI` whole — so the trim (260),
the empty channel-0 drop (261–262) and the null-handler return (257–258) are
cited lines and not recordings, and `broadcast-no-module-route` records by
reflection over the two compiled pin types that neither declares a broadcast.

Q634 adds the sixth fixture, `navigation.txt`: thirty-two scenarios that run the
pinned `BotManager`'s navigation and follow doors — `SetBotNavigationPoints`
(620–647), `StartFollowingAvatar` (1082–1105) and the 500 ms poll's
`NavPollTick` (749–837) — with the module's `MoveToTarget` (246–272) and
`StopMoveToTarget` (274–292) under them, and record what each stage decided:
the record's navigation state, the follow state with its resolved option group,
and the move and stop calls the module received, each argument on its own line.
Every drawn value is recorded as a relation, never as a value; see
[the fixture README](../../fixtures/npc/README.md).

Q635 adds the seventh fixture, `movement.txt`: twenty-two scenarios that run the
pinned `BotManager`'s wander, pause, resume, speed and rotation doors —
`WanderWithin` (1311–1337), `PauseBotMovement` (1270–1278), `ResumeBotMovement`
(1280–1298), `SetBotSpeed` (1300–1309) and `SetBotRotation` (1397–1405) — with
the private `NewWanderPath` (1341–1373) and the 500 ms poll's pause skip, elapsed
stamps and teleport fallback (761, 781–802) under them, and record what each
stage decided: the record's Q635 fields, the drawn point's relation to the box it
came from, and the move and stop calls the module received, each argument on its
own line. The point is drawn from `Random.Shared` per run, so the random-point
stages carry relations and the zero-distance stages carry the origin's own answer
as literals; the wall-clock stamps are pushed into the past on both sides — the
double through a reflection write of `NavLastPoll` — and never recorded as
values. The presence-level half is not recorded here either: `ScenePresence.cs`
is not compiled, so the rotation setter's usability guard and the move's speed
product are ported constants cited in the tests, as D193 records.

Q636 adds the eighth fixture, `bot-actions.txt`: forty-nine scenarios that run
the pinned `BotManager`'s five action doors — `BotChat` (1411–1447),
`SendInstantMessageForBot` (1449–1467), `SitBotOnObject` (1470–1477),
`StandBotUp` (1479–1486) and `BotTouchObject` (1488–1493) — over the pinned
`NPCModule`'s `Say`, `Whisper`, `Shout`, `Sit`, `Stand` and `Touch`, and record
what each stage decided: the four gate flags every stage carries, the chat call
the module made with its channel, kind, text and byte length, the twelve fields
of the instant message both routes build, the five call counters, and the sit,
stand and touch verdicts the module and the avatar returned. `all-five-over-one-bot`
puts all five doors on one bot in one world so the counters are each other's
evidence. The avatar-level half is not recorded here: `NPCAvatar.cs` and
`ScenePresence.cs` are not compiled, so the instant message's `Position` and
`UUID.Zero` reads, the stand's ground half and the grab's three handler calls
are ported constants cited in the tests, as D193 records, and the doubled
`NPCAvatar`'s settable touch answer is a double's own field rather than a
verdict. One number the fixture records comes from outside the pin's tree:
`InstantMessageDialog.MessageFromAgent` is an OpenMetaverse enum, the pin carries
no OpenMetaverse, and the byte is read from the `UtopiaSkye.OpenMetaverse` 1.2.9
package the project file references, which puts it at 0 and `MessageFromObject`
at 19 — the second agreeing with the byte the script oracle recorded.

Q637 adds the ninth fixture, `bot-anim-profile.txt`: thirty-three scenarios that
run the pinned `BotManager`'s four animation and profile doors —
`StartBotAnimation` (1515–1524), `StopBotAnimation` (1526–1535),
`SetBotProfile` (1541–1563) and `GetBotProfile` (1565–1588) — over the pinned
`NPCModule`'s `GetNPC`, and record what each stage decided: the four gate flags,
the animator's add and remove call counts with the pair of arguments each add
carried, the record's four fields and the NPC's two beside them, and the read's
four outs against both. `all-four-over-one-bot` puts all four doors on one bot in
one world, as Q636's does for five. Three things the row names are **not** in the
recording, and each is measured at its own test instead. The give is not:
`IBotManager.cs` declares no give door, nothing in the tree calls
`NPCAvatar.GiveMoney`, and `NPCAvatar.cs` is not compiled, so the fixture's
subject is the four `BotManager` doors and the give's evidence is the pin's lines
plus a test. The sequence number a bot's animation carries is the avatar's
(`NPCAvatar.NextAnimationSequenceNumber` 654–658 answers the literal 1 and its
setter does nothing), and the avatar is a double here. The about text's cut to
255 code units is `NPCAvatar.profileAbout`'s setter (101–111), the double's
property has no setter body, and so the two past-255 scenarios record the door's
pass-through whole — `profile_about_length`, `npc_about_length` and
`data_about_length` reading 300 and 600 — which is why the comparison holds that
divergence from both sides rather than pretending the fixture and Ferroan agree.
The doubled `ScenePresenceAnimator` records the add and the remove the pinned
doors hand it, in call order, and the doubled `NPCAvatar` is the instance the
pinned `NPCModule.GetNPC` hands back, so the module's record and the NPC's two
fields are the pin's own objects and not a Ferroan reading of them.

Q638 adds the tenth fixture, `bot-outfits-tags.txt`: fifty-three scenarios that
run the pinned `BotManager`'s four outfit doors — `SaveBotOutfit` (1628–1651),
`RemoveOutfitFromDatabase` (1652–1664), `ChangeBotOutfit` (1666–1691) and
`GetBotOutfitsByOwner` (1693–1702) — and its six tagging doors (`AddTagToBot`
1708–1713, `RemoveTagFromBot` 1715–1720, `BotHasTag` 1722–1727, `GetBotTags`
1729–1734, `GetBotsWithTag` 1736–1754, `RemoveBotsWithTag` 1756–1776), over
the Q636 doubles with no double added, and record what each stage decided:
the four gate flags, the reason verbatim with `<null>` where the pin cleared
it and no branch set it, the returned key against the one `OutfitKey`
(323–327) derives, both private outfit maps' entry counts and memberships
read by reflection because no door shows both — the list door reads the names
map alone (1698–1699) and the change door the saved map alone (1676–1680) —
the stored look's tag and copy flag against the seat's, the module chain a
change hands `SetNPCAppearance` in call order, and the name, tag and bot-id
answers in the order the pin's own containers enumerate them.
`all-outfits-tags-over-one-bot` puts every door on one bot in one
world, as Q636's and Q637's do for five and four, and ends with the remove:
the tags die with the record and the store outlives it. Three of the pin's own
asymmetries are recorded rather than smoothed over. The store key is the
caller argument (1636–1637, 1672–1673), not the record's owner, so the zero
caller saves and changes under the zero key and finds nothing of the owner's.
`SaveBotOutfit` has no child test where `SaveOutfitToDatabase` refuses a child
owner (1634–1635 against 1601–1606), and one scenario carries both halves.
`ChangeBotOutfit` drops what the module answers (1688–1690), so a child seat
and a removed presence both answer a null reason with no call run, and
`RemoveOutfitFromDatabase` takes no caller and runs no gate (1652–1657): the
owner id is an argument, and every remove scenario runs it with no permission
context at all. The order of the three lists is recorded raw and matched, not
sorted. The pin answers `names.Values.ToList()` (1699) over a
`Dictionary<UUID, string>` (150–151), `data.Tags.ToList()` (1733) over a
`HashSet<string>` (67), and `foreach (var kvp in m_bots)` (1744, 1761) or
`GetAllBots()`'s `m_bots.Keys.ToList()` (601–605) over a
`Dictionary<UUID, BotData>` (144). No contract fixes those orders, but they are
not free: .NET enumerates both containers by walking the slot array from index
0 and skipping holes, so an add appends, a removal frees its slot onto a
last-in-first-out stack the next add pops, a re-set of a held key replaces in
place, and a growth reorders nothing. [docs/found/Q638.md](../../docs/found/Q638.md)
carries the measurement — run on the pinned runtime with per-process-randomised
`string` hashes, repeated across two processes, held to 2048 entries and across
the growth that follows a free, and ruling out both `Vec::swap_remove` and an
insertion-ordered map as the answer. Six scenarios carry it.
`outfits-list-two-raw` saves beta then alpha and answers `[beta, alpha]`.
`outfits-list-remove-then-add` saves alpha, beta and gamma, removes alpha and
saves delta, and answers `[delta, beta, gamma]`: delta in the slot alpha freed,
where neither an ordinal sort nor a swap-remove puts it.
`outfits-list-fold-replace` re-saves a folded name and answers `[red, Blue]`.
`tag-get-raw` adds quick, alpha and mid and answers them in that order, which
is insertion order and not the ordinal one, and `tag-remove-then-add` does for
the record's tags what `outfits-list-remove-then-add` does for the store's
names. `bots-list-position-after-removal` carries the third container: three
bots, the second removed, a fourth created, so `GetBotsWithTag("")` answers
`[first, fourth, third]` — the fourth in the slot the second freed, at index 1,
and the third pushed to index 2 — and it records each id's `answer_position`
beside its `answer_has_id`, because a position is what a deletion followed by
an insertion moves and a sorted list cannot. Ferroan answers these orders
through `crate::bot::TagSet` and `crate::bot::SlotMap`. The LSL doors are not
here: `LSLSystemAPI.cs`'s `NpcSaveOutfit` and the two `osNpc*Appearance` forms,
the five `bot*Outfit` functions and the six `bot*Tag` functions are
script-engine code this oracle does not compile.

Q639 adds the eleventh fixture, `bot-collision.txt`: nineteen scenarios that run
the pinned `BotManager`'s two collision doors — `BotRegisterForCollisionEvents`
(1801–1807) and `BotDeregisterFromCollisionEvents` (1809–1815) — over the
subscription and its two guards `SubscribeBotCollision` (852–862) and
`UnsubscribeBotCollision` (864–870) carry, the lazy attach `NavPollTick`'s last
statements run (823–836), and the two joins `CreateBot` (423–431) and `RemoveBot`
(558–574) make, over the Q638 doubles with no double added and one member added
to the existing `PhysicsActor`: `CollisionSubscribers` (`BotStubs.cs` 94–95), the
doubled actor's own invocation list, and the only witness of the `+=` at 861 and
the `-=` at 867. Each stage records one block of eight lines — the stored host
null or the group, the bridge actor null or the presence's own, the handler null
or attached, and the actor's and the presence actor's subscriber counts —
thirty-five blocks in all, beside the gate flags and the rig facts each scenario
reads directly. The fixture witnesses both guards: a seat with no physics actor
leaves the bridge unattached for the poll to retry (855–857), and an attached
bridge answers a second registration without a second write (854). It witnesses
what the doors do not do as well — the deregistration never compares the group it
is handed against the stored host (1813), so
`collision-deregister-ignores-host-argument` deregisters from a second group and
from `null`, and both take the first group's host with them — and what the gate
refuses: a stranger's caller, and a bot the session holds no record of.
`collision-remove-region` records `RemoveRegion`'s cleanup (235–249), which
unsubscribes every bot of one scene (242), drops the records (244) and
unregisters the module interface (249); it is the one scenario the frame-side
comparison does not drive, that crate holding no bot-region-removal walk. The LSL
doors are not here: `LSLSystemAPI.cs`'s `botRegisterForCollisionEvents` and
`botDeregisterFromCollisionEvents` (18884–18902) are script-engine code this
oracle does not compile.

It is not part of `cargo xtask check`. Set `FERROAN_REF` to the absolute
reference root:

```sh
FERROAN_REF=/abs/path/to/reference-root cargo xtask npc-oracle verify
FERROAN_REF=/abs/path/to/reference-root cargo xtask npc-oracle generate
```

`generate` rewrites `fixtures/npc/config.txt` and its `digest.txt`,
`fixtures/npc/create.txt` and its `create-digest.txt`,
`fixtures/npc/move-sit-stand.txt` and its
`move-sit-stand-digest.txt`, `fixtures/npc/session.txt` and its
`session-digest.txt`, `fixtures/npc/say.txt` and its `say-digest.txt`,
`fixtures/npc/navigation.txt` and its `navigation-digest.txt`,
`fixtures/npc/movement.txt` and its `movement-digest.txt`,
`fixtures/npc/bot-actions.txt` and its `bot-actions-digest.txt`,
`fixtures/npc/bot-anim-profile.txt` and its `bot-anim-profile-digest.txt`,
`fixtures/npc/bot-outfits-tags.txt` and its `bot-outfits-tags-digest.txt`, and
`fixtures/npc/bot-collision.txt` and its `bot-collision-digest.txt`;
`verify` regenerates all eleven into memory, compares each byte for byte, names the
first differing line, and then checks each digest. The
run is reproducible: two runs
over the same pin write identical bytes. The fixtures record the pin, Nini
0.9.2.16 and OpenMetaverse 1.2.9 but deliberately **no runtime line** — neither
a Nini read, the module's field assignment nor a create verdict consults a
runtime table, so a .NET 10 patch change alters no byte. The recording host had
SDK 10.0.114 with
`Microsoft.NETCore.App` 10.0.14 and 10.0.15 installed; the project's
`runtimeconfig` asks for 10.0.0 and rolls forward, so no `--fx-version` flag is
needed and none of the verdicts depends on which patch answered.

## The reference root needs no full clone

[The money oracle](../money-oracle/README.md) builds against the pin's project
references, so the pin's `Directory.Build.props` injects Nerdbank.GitVersioning
tree-wide and a depth-1 checkout fails with "Shallow clone lacks the objects
required to calculate version height". This oracle has **no pin
`ProjectReference`**: it compiles `NPCModule.cs`, `INPCModule.cs`,
`PresenceType.cs`, `IRegionModuleBase.cs` and `ISharedRegionModule.cs` from the
reference checkout as single files (`NpcOracle.csproj`) against the NuGet
packages and the world doubles in `Stubs.cs`, so the shared depth-1 reference
root builds it as it stands, and Q631 adds four more single files to that list —
`BotManager.cs` and `IBotManager.cs`, the two the row ports, and
`ColliderData.cs` and `ChatTypeEnum.cs`, the two `BotManager.cs` names by type
(`NpcOracle.csproj`). `xtask` still checks that the root's
`OpenSim-Tranquillity` HEAD equals the `REFERENCES.md` pin and is clean before
it runs, and the program takes the 40-hex revision as an argument and rejects
anything else.

## What the doubles stand in for

`Stubs.cs` holds the world the pinned module touches and nothing else:
`RegionInfo` and the logging provider, `IAvatarFactoryModule` and
`IAttachmentsModule` (with the recording doubles and the `CallLog` that orders
their calls), `AvatarAppearance`, `AgentCircuitData`, `AuthenticateHandler`,
`ScenePresence` and `Scene`, `KillObserver`, and an `NPCAvatar` implementing
`INPC`. They exist so the real `NPCModule.Initialise` compiles and runs;
`Initialise` reads only the `IConfigSource`, so **no configuration verdict in
the fixture depends on a double**. Q627's cap-gate verdicts depend on two of
them and only on their counts: `Scene.GetRootNPCCount` answers the number the
variant supplies, and `AuthenticateHandler` counts the circuits `CreateNPC`
registers, which the cap test returns before; a create the gate admits reaches
`AddNewAgent`, whose Q627 stub recorded nothing, so the admitted path was
exercised far enough to count a circuit and no further.

The Q628 scenarios drive the whole create, appearance change and delete, so the
doubles mirror the pin in the parts the recording reads back: `Scene`'s
`AddNewAgent` (the circuit lookup, the seat from the circuit data's appearance,
the client record), `CloseAgent` (the dead-client branch, the controlling
client's close) and `RemoveClient` (the circuit lookup first, the root branch's
derez and kill to the `KillObserver`s, the cleanup), the `ScenePresence`
constructor's identity members and its `PresenceType`/`IsNPC` setter, the two
`CompleteMovement` facts the recording reads — `MakeRootAgent`'s promotion and
the NPC attachments rez — `AuthenticateHandler`'s two dictionaries and three
removals, `NPCAvatar`'s two constructors (the zero-id one drawing `UUID.Random()`
as `NPCAvatar.cs` 80 does), its `Name` and its `Close` → `RemoveClient(AgentId,
false)`. Q630 adds the `NPCAvatar` double's chat recording: `Say`, `Shout`,
`Whisper` and `Broadcast` append the channel, the text and the type to a list
the scenarios read back, which mirrors the one line each avatar method forwards
to `SendOnChatFromClient` with (143–161) and records the module's own decision
— which of the three ran, with what channel and what text. What a double leaves
out is noted at each member and carries no recording. The logger records only while a probe runs, so a configuration
recording that reaches it still throws. The move and sit paths are driven
(Q629) and the chat paths are driven from Q630; the permissions and the world
map are P5.44 and are not.

`BotStubs.cs` is Q631's: the world the pinned `BotManager.cs` names and `Stubs.cs`
does not carry, so that file compiles as a single one and the Q631 scenarios run
it. `ContactPoint`, `CollisionEventUpdate` and an abstract `PhysicsActor` with
the one `OnCollisionUpdate` event the collision bridge subscribes to;
`ICommands`, `ICommandConsole` and the `MainConsole` static holder
`RegisterConsoleCommands` (1821–1834) writes through; `OSChatMessage`,
`GridInstantMessage`, `EventManager` and the `scriptEvents` mask the typing and
collision branches build; `IScene`, `IScriptModule`, `IAvatarService`,
`AvatarData`, `SceneObjectPart`, `SceneObjectGroup`, `EntityIntersection`,
`ITerrainChannel`, `ScenePresenceAnimator`, `ColliderData` and `ChatTypeEnum`;
`PersistentBotRecord` and `BotPersistenceManager`, the two the persistence field
(157) needs and P5.45a will replace; and a partial `Scene`, `ScenePresence`,
`NPCAvatar`, `AvatarAppearance` and `RegionInfo` carrying the members
`BotManager.cs` reads and `Stubs.cs`' copies do not. Each member's comment names
the pin line it stands in for and says what it leaves out. Nothing in
`BotStubs.cs` is copied from the reference tree, and no Q627 or Q628 verdict
depends on a double here: `Stubs.cs` changes are five `partial` keywords, the
appearance copy constructor carrying the Q631 marker so a recording can read
which look a create took, and a counter on `ResetMoveToTarget`.

Q634 adds the members the navigation and follow scenarios read: the doubled
presence's `IsColliding` and `Appearance.AvatarHeight` — the jump gate's two
inputs (`BotManager.cs` 1219, 1240) — and the group's `TestIntersection`, which
answers the scenario's fixed `EntityIntersection` when it set one and a fresh
empty intersection when it did not (`SceneObjectGroup.cs` 2415–2460), so a
cleared line is a miss the way the pin's is. Two fidelity fixes ride with them:
the doubled `ScenePresence` constructor now copies `ControllingClient.StartPos`
into `AbsolutePosition` (`ScenePresence.cs` 1226–1227) — without it every bot
sat at the origin and each scenario's geometry was meaningless, and the four
earlier fixtures were byte-identical after the fix — and the scenarios' targets
stand off each bot's axis where the real `ScenePresence.MoveToTarget`'s first
update would end a straight-overhead move on its XY tolerance (3090–3100),
which the doubled presence, a pure recorder of the module's argument, has no
update to do (docs/found/Q634.md).

Q636 adds the members the action scenarios read, and corrects one that was
misnamed. The doubled `NPCAvatar`'s `Touch` now records each part the pinned
`NPCModule.Touch` (383–392) handed it, in call order, with the answer the double
gave, behind a `TouchAnswer` a scenario sets: `NPCAvatar.cs` is not compiled, so
what the recording witnesses is the module's own dictionary gate (387) and the
passthrough at 388, and not the avatar's part lookup, its touchability test
or its grab, which are cited lines. The instant-message double is the
correction: its sixth parameter was called `offline` and its ninth
`parentEstate`, where the pin's sixth is `_fromGroup` (`GridInstantMessage.cs`
76, written at 84) and its ninth `_offline` (77, written at 88–91). Both pinned
callers pass `false` at 1461, so no recorded value was ever wrong, but a double
that names an argument after a field it does not fill cannot witness which field
a scenario read; Q636 renames the two, adds `FromGroup` and `AddTimestamp`, and
records the dialog byte the pinned cast wrote. Three of the constructor's writes
stay unrecorded, each for a reason the doubles cannot answer: `ParentEstateID`
and `RegionID` (97–98) read `scene.RegionInfo` and the doubled `IScene` carries
none, and `timestamp` (101–102) reads `Util.UnixTimeSinceEpoch()` and `Util` is
not among the pin's single files this oracle compiles; `AddTimestamp` records the
flag the call passed, which is what decides whether the stamp exists.

The cap field `m_MaxNumberNPCperScene` (`NPCModule.cs` 48) is private, so the
oracle reads it by reflection with `BindingFlags.Instance | BindingFlags.NonPublic`
and throws `the pin's cap field moved or was renamed` if the field is gone,
rather than recording a default that would look like a verdict. The root-presence
count the gate compares is `Scene.GetRootNPCCount`, which at this pin delegates
to the root-agent count (`Scene.cs` 5708–5711, TB308); the oracle supplies that
number, so no verdict here depends on which counter the pin meant and the
count's source is P5.41's decision (`docs/found/Q627.md`).

## Variants

Thirty synthetic sections plus the two shipped runs, chosen to tell apart
the implementations a wrong port would have.

Twenty configuration cases: a missing section against a bare one
(`Configs["NPC"]` null against a keyless section that exists); `Enabled` true,
false, padded and upper-cased, empty and garbage (the two throws); the cap at its
default, 0, −1, 7, `+12` and `007`, plus `seven` and `2147483648` as the
`FormatException` and `OverflowException`; the four flags all false; a wrongly
cased `enabled` and a wrongly cased set of flags, which miss their exact-case
reads and leave the defaults; a keyless section spelled `[npc]`, which records
`enabled false` because the section name is exact-case too — and only that
spelling tells an exact match from a fold, since `[npc]` carrying
`Enabled = false` answers false either way; and a disabled section that sets the
cap to 7 and every flag false, which records the cap still at 40 because the flag
and cap reads sit inside `if (Enabled)` (60–75).

Four clear exactly one option flag, because with `flags-false` (all four false)
and every other variant (all four true) the recorded int is only ever 15 or 0,
and a comparison that got a bit position wrong would still match. They record
14, 13, 11 and 7, pinning each of `NPCOptionsFlags`' four bits
(`INPCModule.cs` 38–41) on its own.

Six run the pinned `CreateNPC` against the cap test: cap 40 at a root count of 40
and of 39, cap 7 at 7 and at 6, and cap 0 and −1 each at 1000. The boundary pair
at each cap is what tells a `>` from a `>=`, and the last two are the row's "a
configured 0 is unlimited, and so is a negative value" recorded from the pin's
own gate rather than read off its five lines. Each records `circuits`, which the
cap test returns before (`NPCModule.cs` 162–166 against 227), and
`avatar_exception`, so a refusal at the gate cannot be confused with a create
that failed after passing it.

## Scenarios

Sixteen run the whole module over the Q628 doubles, six creates, five
appearance changes and five deletes:

- `create-chosen` and `create-random` run the two `CreateNPC` overloads and
  record the seat's identity, the stored owner, sense flag, born instant and
  active group (drawn and zero), the group title (stored and empty), the
  appearance copy, the arrival's `ground false`, the attachments rez, the local
  id and the circuit's shape. The drawn id, circuit code and born instant are
  recorded as relations only.
- `create-two-chosen` and `create-two-random` record the two circuits and the
  drawn ids differing.
- `create-collision` and `create-collision-viewer` record the `UUID.Zero`
  answer, the refusal log line and the presence name it carries, the circuit
  count the refusal left, the untouched seat, and — for a plain seated presence
  — that the collision check reads every presence, the module's own included.
- `set-appearance-full` and `set-appearance-no-attachments` record the
  delete–rez–send order with the `silent` argument, the replaced look and the id
  `SendAppearance` carried, and the null-module case where the two gated calls
  do not run. The `send-appearance` entry is the avatar-factory double standing
  in for `AvatarFactoryModule.SendAppearance(ScenePresence)` (274–282), which
  sends the appearance and then `sp.Animator.SendAnimPack()` (854–868, reaching
  `ScenePresence.SendAnimPack` 4652–4665); the double has no scene to fan
  either one out to, so it logs both and Ferroan's counterpart is the
  `Appearance` and `Animations` packets the other open viewer's feed receives.
  The interface's `bool` answer (IAvatarFactoryModule.cs 45) matches the pin's
  declaration; `NPCModule` ignores it (145–146), so no verdict reads it.
- `set-appearance-not-npc`, `set-appearance-child` and `set-appearance-missing`
  record the three refusals (123–129) and that none runs a module-interface
  call.
- `delete-full` records the cleanup — presence, circuit and client record gone,
  the kill of the seat's local id on the observer, the derez, and the module's
  removal log line. `delete-unknown`, `delete-twice` and `delete-recreate`
  record the record check: an unknown id closes nothing, a second delete answers
  false, and a deleted id creates again. `delete-non-npc-presence` records that
  a presence the module does not know survives with its circuit.

Twenty-one more run the pinned `BotManager` over the Q631 doubles:

- `outfit-key` runs the pinned `OutfitKey` and records six literals plus the
  seven relations — the fold, the owner in the key, the name in the key,
  stability, the accented name against its ASCII spelling, and the two
  characters that part `ToLowerInvariant` (326) from Rust's full special
  casing, U+0130 and a word-final U+03A3 — which is what makes the
  OpenMetaverse build's `Utils.MD5String` and `UUID.Parse` byte order recorded
  facts rather than a reading of a transcription.
- `create-bot-door` and `create-osnpc-door-flags` run the two `CreateBot` doors
  and record the seat's identity, the stored record (bot id, owner, script item,
  scene, path-event list), the sense flag, the owner's look the create copied and
  the registration the `bot*` door gives the creating script.
- `create-osnpc-door-unowned` records the `OS_NPC_NOT_OWNED` shape: a zero
  record owner, a zero NPC owner, and a stranger admitted by the remove gate
  because an unowned NPC admits anybody (484).
- `create-outfit-used`, `create-outfit-empty-and-missing` and
  `create-outfit-other-owner` record which of the pin's four fallbacks ran
  (494–527): a saved outfit, the owner's own look, the avatar service's stored
  appearance or the empty one — and that the owner's entry is keyed by the owner,
  so a second owner's create takes its own look and the first still gets what it
  saved. The save runs through the pin's own `SaveOutfitToDatabase`.
- `create-child-owner-service` and `create-child-owner-no-service` seat the owner
  as a child agent, the case that reaches the avatar-service step (515–527), with
  and without a registered `IAvatarService`.
- `create-owner-absent` creates for an owner the region does not hold, which
  `FindSceneForRootAgent` (298–314) still answers with the first scene it holds.
- `create-no-scene`, `create-no-npc-module` and `create-at-cap` record the three
  refusals and their `reason` strings; `create-at-cap` runs the pinned
  `CreateNPC` at its cap through the bot door.
- `create-two-bots` records two creates differing in id, both seated, both bots
  and both owned.
- `remove-owner`, `remove-other-caller`, `remove-self` and `remove-zero-caller`
  record the gate's four clauses (276–282 against `NPCModule.cs` 451–467 and
  482–486) and the state each left: the presence, the record, the persistence
  notification, the velocity and the move-stop count.
- `remove-unknown` and `remove-npc-not-a-bot` record the two ids the session does
  not hold — an id nothing knows, and a plain NPC the module holds but the
  session does not — and that neither runs anything.
- `remove-after-npc-door` records what the pin does when the NPC door already
closed the bot: `DeleteNPC` (417–449) takes the id out of `m_avatars` and leaves
`m_bots`, so `CheckPermissions`'s lookup misses and answers false (462–465)
before any permission clause runs, and both the owner's `RemoveBot` and a zero
caller's are refused — the record survives, the owner still answers, and no
persistence notification is sent.

`session_verdicts_match_the_session_oracle` and
`create_and_remove_a_bot_writes_nothing_to_the_region_store` in
`crates/ferroan-scene/src/frame.rs` run them through the Ferroan doors and
compare every recorded verdict that has a counterpart; the skips and their
reasons are at the tests.
`the_remove_door_refuses_a_bot_whose_npc_is_already_gone` in the same file holds
that last refusal as behaviour rather than as a fixture comparison, because
Ferroan has no persistence call to compare yet.

Thirty-two more run the pinned `BotManager`'s navigation and follow doors over the
Q634 doubles. Each stops the pin's own `m_navPollTimer` by reflection before
any door runs and fires the private `NavPollTick` through `MethodInfo`, so a
scenario drives exactly the polls it records; the helpers are `NavPoll`,
`StopNavPoll`, `NavState`, `MoveState`, `FollowState`, `JumpState` and
`SeatTarget` in `Program.cs`.

- `nav-set-walk`, `nav-set-empty`, `nav-modes` and `nav-options` run the set
  door over a plain path, an empty list, the four travel modes with the
  fallback past the mode list's end, and the option dictionary — the admitted
  integer flag and float seconds, an integer against the wrong type, a string
  where a number is read, the cast's edges (an out-of-range positive and
  negative float, which the pin's `(long)` saturates to MaxValue and MinValue,
  and a NaN float, which it answers zero — the answers Rust's `as` gives, and
  the reason `teleport_after_ms` is recorded as a whole long), and the null
  dictionary — recording the stop's calls, the first node's move arguments,
  the mode list (the pin's never-set list as `-1`) and the two resolved fields.
- `nav-teleport` and `nav-teleport-chain` run the teleport mode: the point
  written onto the bot at once, the move stopped, and a chain of teleports
  walking the list in one pass (672–741's recursion).
- `nav-set-wait`, `nav-wait-zero` and `nav-wait-negative` run the wait hold —
  the seconds ride the point's X (723–727) — recording the hold's deadline as
  the relation it is and letting the zero and negative holds expire at the
  next poll.
- `nav-wait-extreme` and `nav-wait-nan` run the hold at the cast's edges
  (727): X of 1e18 seconds pushes the product past the range of long, and the
  pin's saturating conversion plus its unchecked sum wrap the deadline far
  below the door's own `TickCount64` reading (`hold_wait_in_future false`,
  `hold_deadline_past true`), which the poll ends at once; a NaN X records the deadline at the
  door's own tick (`hold_deadline_at_the_door true`), so `Math.Max(0f, NaN)`
  answers the zero seconds and the NaN hold is the pin's zero hold. Both
  expire the same way the others do — the next poll ends them and the node
  after starts (docs/found/Q634.md records the observation with the platform
  and date).
- `nav-follow-indefinitely` runs the loop arm: the index back to zero at the
  list's end, the restart held to the next poll, and the relaunch.
- `nav-arrive-advance` and `nav-arrive-last` run the arrival test at its
  bound: exactly 1.5 m out arrives, 1.51 m holds, height never counts, and the
  last node ends the list.
- `nav-missing-seat` deletes the seat under a walking bot and records the poll
  ending its flight; `nav-permission` records the set door's gate;
  `nav-stops-prior` runs the set over a follow and the follow over a set, the
  `StopAllMovement` both doors run first (329–343).
- `follow-start` and `follow-gate` run the follow door: the success and the
  first step it sends at the door (1103), and the three refusals — unknown
  bot, unknown target, stranger — each leaving the record untouched.
- `follow-stop-hysteresis` walks a bot through the band: at 2 m the strict
  stop test still follows, at 1.5 m it stops, at 2.5 m the start distance keeps
  it stopped, at 3.5 m it follows again (1179–1192).
- `follow-offset-clamp` adds the offset and clamps X and Y into the region
  (1174–1176): past the east edge, past the west edge, and a lift of 0.2 m too
  flat to reach the climb.
- `follow-lost` and `follow-lost-distance` run the lost branches: the seat gone,
  the seat back and the re-arm, the child agent, and the five-metre option
  against the default's 1000 — `tooFar` raising the flag once and keeping the
  step, `outOfSight` ending it (1195–1207).
- `follow-sight` runs the sight option over three worlds: blocked, cleared and
  the too-short object the clamp would remove from any stored part
  (docs/found/Q634.md).
- `follow-jump`, `follow-jump-unblocked`, `follow-jump-gate` and
  `follow-attempts-cap` run the climb's counters (1209–1236): the blocked jump
  and its impulse, the refused step's minus-one and the 0.15 m lift, the
  gate's span, rise and `IsColliding` refusals, and the cap at six attempts
  flying the bot.
- `follow-fly`, `follow-great-height` and `follow-land` run the flight: the
  flying target and the deep drop, the great height with and without the
  allowance, and the landing that clears a climbed bot's flying and keeps a
  never-climbed one's (1185–1188, 1214–1218).
- `follow-run` records `run = allowRunning && target.SetAlwaysRun` (1238) under
  the allowance and against it.

`navigation_verdicts_match_the_navigation_oracle` in `crates/ferroan-scene/src/frame.rs`
runs them through the Ferroan doors and compares every recorded verdict that
has a counterpart; the skips and their reasons are at the test. Three dedicated
tests beside it cover what the fixture cannot record: the waypoint bound at the
door, the frame tick's poll hook and the strict sight height.

`create_verdicts_match_the_create_oracle`,
`set_appearance_verdicts_match_the_create_oracle` and
`delete_verdicts_match_the_create_oracle` in `crates/ferroan-scene/src/frame.rs`
run every scenario through the Ferroan doors and compare every recorded verdict
that has a counterpart; the skips and their reasons are at the tests.

`move_sit_stand_verdicts_match_the_move_sit_stand_oracle` in
`crates/ferroan-scene/src/frame.rs` runs all sixteen Q629 scenarios through the
Ferroan doors and compares every recorded verdict that has a counterpart. The
keys without one are skipped with the reasons recorded at the test: `no_fly`
and `land_at_target`, which the doubled presence echoes as arguments while
Ferroan's presence applies the pin's fly rule to them; `avatar_is_record` and
`avatar_not_first`, reference equality between the pin's `NPCAvatar`
instances; `agent_matches` and `part_matches`, whose scenario names a part no
scene holds; the four zero-offset lines, structural in Ferroan's door because
`npc_sit` takes no offset; and `sit_calls` and `stand_calls`, call counts the
doubled presence keeps and a door with no tally of has.