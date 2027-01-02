# NPC

The output of [tools/npc-oracle](../../tools/npc-oracle/README.md) on Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the configuration verdicts Q627
compares against, the create, appearance and delete verdicts Q628 compares
against, the move, sit and stand verdicts Q629 compares against, the
bot-session verdicts Q631 compares against, the say, shout and whisper
verdicts Q630 compares against, and the bot navigation and follow
verdicts Q634 compares against. The stack is .NET 10 (no patch
recorded, see below), Nini
0.9.2.16 and OpenMetaverse 1.2.9; the first lines of every file here record the
pin, the two packages and the sender.

`config.txt` holds one block per variant, each the escaped section text the
pinned `NPCModule.Initialise` ran on and the fields read back out of it —
`Enabled`, `NPCOptionFlags` as an int and as the four booleans the pin's own
enum gives, and `m_MaxNumberNPCperScene`, the private cap field the create test
at `NPCModule.cs` 162–166 reads — or the exception `Initialise` threw with its
message. There are thirty-two blocks: thirty synthetic variants and two
runs of the pin's shipped `RegionServerDefaults.ini`, `shipped-section` on the
`[NPC]` block extracted from that file (2829–2850, every key commented) and
`shipped-master` on the whole file. The two agree: `enabled true`, `flags 15`
— the four option flags at `0x01`, `0x02`, `0x04` and `0x08`; `objectGroup`
`0x10` is never set by `Initialise` — and `max 40`, the field initial. A
missing section records `enabled false` with the flags at 0, `section-lower-miss`
records the same for a section spelled `[npc]` — Nini matches the section name
exactly as it matches the keys, and a keyless lowercase section is the one
spelling that tells an exact-case test from a case fold, since `[npc]` carrying
`Enabled = false` answers false either way — and
`disabled-keeps-initial-cap` sets the cap to 7 and every flag false beside
`Enabled = false` and still records `max 40`, because those reads sit inside
`if (Enabled)` (60–75). Four variants record a throw: `ArgumentException` on an
`Enabled` that is neither `true` nor `false` (including empty), `FormatException`
on `MaxNumberNPCsPerScene = seven` and `OverflowException` on `2147483648`.

The thirty synthetic variants are twenty configuration cases, four that
clear exactly one option flag, and six cap-gate cases. The four flag cases exist
because `flags-false` clears all four and every other variant sets them, so on
those two alone the recorded int is 15 or 0 and a wrong bit position would still
match; `flags-not-owned-false`, `flags-sense-false`, `flags-clone-false` and
`flags-group-false` record 14, 13, 11 and 7, which pins each of the four bits of
`NPCOptionsFlags` (`INPCModule.cs` 38–41) on its own.

The six `gate-` variants go past `Initialise`: the oracle runs the pinned
`CreateNPC` with a root-presence count recorded as `create_count`, and records
`circuits` — how many circuits the create registered at `NPCModule.cs` 227, which
the cap test at 162–166 returns before — and `avatar_exception`, whether the
avatar constructor's catch logged (190–194). A refusal at the gate is therefore
`circuits 0` with no exception, and a create the gate admitted is `circuits 1`.
The returned id cannot carry that: the stub avatar draws none and the real
constructor draws a random id. The six are cap 40 at count 40 and at 39, cap 7 at
7 and at 6, and cap 0 and −1 each at 1000 — the last two are the row's "a
configured 0 is unlimited, and so is a negative value", recorded rather than read
off five lines, and the boundary pair at each of the two caps is what tells a `>`
from a `>=`.

`digest.txt` is the lowercase hex SHA-256 of `config.txt`'s text plus a
newline, `create-digest.txt` the same of `create.txt`,
`move-sit-stand-digest.txt` the same of `move-sit-stand.txt`,
`session-digest.txt` the same of `session.txt`, `say-digest.txt` the same of
`say.txt`, `navigation-digest.txt` the same of `navigation.txt` and
`movement-digest.txt` the same of `movement.txt`. The
fixtures record
no runtime line on purpose: neither a Nini read nor the module's field
assignment nor a create verdict consults a runtime table, so a .NET 10 patch
change alters no byte and `verify` stays green across one. The run is
reproducible — two runs over the same pin write identical bytes, and regenerating
over the committed files leaves `git status` clean.

`create.txt` is Q628's: sixteen scenarios that run the pinned `CreateNPC`
(151–244), `SetNPCAppearance` (121–149) and `DeleteNPC` (417–449) whole over the
Q628 doubles — `Scene`'s `AddNewAgent`/`CloseAgent`/`RemoveClient`, the
`ScenePresence` constructor and the two `CompleteMovement` facts the recording
reads, `NPCAvatar`'s constructors and `Close`, the circuit manager — and record
what each decided. The create scenarios hold the seat's identity (presence type,
root after the arrival, the name), the stored owner, sense flag, born instant
and active group, the group title stored after the arrival, the appearance copy
the circuit data carries, the arrival's `ground false`, the attachments rez, the
local id and the circuit's shape; the collision scenarios record the `UUID.Zero`
answer, the refusal log line's presence name and the untouched seat; the
appearance scenarios record the delete–rez–send order — the send entry being
the pair `AvatarFactoryModule.SendAppearance` runs, the appearance and then the
animator's pack — the replaced look and the
id `SendAppearance` carried; the delete scenarios record the cleanup — presence,
circuit and client record gone, the kill of the seat's local id, the derez — and
the record check that refuses an unknown or non-NPC id. Every value the module
draws (agent ids, circuit codes, born instants) is recorded as a relation —
nonzero, distinct, matching, below the bound — never as a value, so the bytes
are stable across runs. The arrival's look and turn are not fixture keys: the
pinned look chain is cited and its constants recorded in
[DECISIONS.md](../../docs/DECISIONS.md) (D193), and the scene tests pin the
constant and the formula's f32 result themselves.

`move-sit-stand.txt` is Q629's: sixteen scenarios that run the pinned
`MoveToTarget` (246–266), `Sit` (329–340) and `Stand` (364–375) over the Q628
doubles and record the module's own verdicts — the record check, the presence
check and the `IsSatOnObject || SitGround` refusal, each single-flag case apart
so the disjunction is told from a conjunction; the four arguments the presence
move is handed, each on its own line and with two mixed cases so a swapped pair
cannot match; the zero offset the sit passes; and the three answers. The
presence-level half of the row is not here: `ScenePresence.cs` is not compiled,
so the clamp, the terrain lift, the fly rule, the sit pose and the stand pose
are ported constants cited in the scene tests, as
[DECISIONS.md](../../docs/DECISIONS.md) (D193) records.

`session.txt` is Q631's: twenty-one scenarios that run the pinned `BotManager`
(`CreateBot`'s two doors 423–431 and 434–446 over the shared body `CreateBotIn`
486–556, `RemoveBot` 558–574, `IsBot` 576–580, `GetBotOwner` 590–594,
`GetBotName` 582–588, `OutfitKey` 323–327, `SaveOutfitToDatabase` 1594–1625 and
`RemoveRegion` 229–250) over the Q631 doubles, and record what each decided. The
six `outfit-key` literals are the pinned `OutfitKey`'s own answers — the digest
is the OpenMetaverse build's `Utils.MD5String` over UTF-8 and `UUID.Parse` reads
32 hex characters as those bytes in the canonical 8-4-4-4-12 order — beside
seven relations that tell the derivation apart from one that drops the owner,
drops the name, skips the fold, hashes ASCII, expands U+0130 or applies the
final sigma. The last two literals are the two characters that part the pin's
`ToLowerInvariant` (326) from Rust's full special casing, and D220 records the
measurement beside them. The create scenarios hold the seat's identity, the
stored record (bot id, owner, script item, scene, path-event list),
the sense flag, the appearance the resolution picked read back as the look's
marker word, and the registration the `bot*` door gives the creating script; the
appearance scenarios record which of the pin's four fallbacks ran
(494–527) — a saved outfit, the owner's own look, the avatar service's stored
appearance or the empty one — and that the owner's entry is keyed by the owner,
so a second owner's create takes its own look and the first still gets what it
saved. The refusal scenarios record the pin's three `reason` strings and the
`UUID.Zero` answer for a manager with no scene, no NPC module and a scene at its
cap. The remove scenarios record the gate's four clauses (276–282 against
`NPCModule.cs` 451–467 and 482–486) — the owner, the bot's own id, a zero caller
and a stranger — and the state each left: the presence, the record, the
persistence notification, the velocity and the move-stop count. As everywhere
else here, every value the pin draws is recorded as a relation, never as a
value.

`navigation.txt` is Q634's: thirty-two scenarios that run the pinned
`BotManager`'s navigation and follow doors — `SetBotNavigationPoints` (620–647),
`StartFollowingAvatar` (1082–1105) and the 500 ms poll's `NavPollTick`
(749–837) — with the module's `MoveToTarget` (246–272) and `StopMoveToTarget`
(274–292) under them, over the Q631 doubles extended with the doubled
`ScenePresence` constructor's `AbsolutePosition = ControllingClient.StartPos`
copy (`ScenePresence.cs` 1226–1227, without which every bot sits at the origin)
and the group's `TestIntersection` fallthrough to an empty intersection
(`SceneObjectGroup.cs` 2415–2460). Each stage records the record's navigation
state — the points and the mode list, the pin's never-set list as `-1`, the
index, the in-flight and waiting flags, the hold deadline as a relation, the
current target and the resolved teleport-after milliseconds — the follow state
(the target as relations, the lost and at-avatar flags, the jump counter, the
resolved option group, the offset and the three distances) and the move the
module received: its call count, the four arguments each on its own line, and
the stop's call count. The pin's own timer is stopped by reflection and
`NavPollTick` fired through `MethodInfo`, so a scenario drives exactly the
polls it records; the wait stages hold a deadline in the future, and the zero,
negative and NaN holds expire at the next poll. The extreme hold records its
deadline far below the door's own reading — the pin's cast saturates past the
range of long and its unchecked sum wraps — and the NaN hold's two deadline
flags record `Math.Max(0f, X)` answering the zero seconds. The option's cast
stages record the pin's whole past-int32 answers — MaxValue, MinValue, and
zero for a NaN float — which Rust's `as` gives identically (docs/found/Q634.md). The jump scenarios block the climb
with a group whose fixed intersection answers the doubled `TestIntersection`,
set the doubled presence's `IsColliding` and `Appearance.AvatarHeight` and
record the impulse the pin's actor would raise — a no-op on Ferroan's stand-in
(docs/found/Q634.md). The sight scenario's zero-scale intersection records a
part neither side's storage can hold: Ferroan's admission clamps it to the
0.001 m nonphysical floor and the pin's load path would too, so the frame test
skips that stage and `the_sight_height_test_is_strict` covers the strict
comparison at the height the oracle sets.

`movement.txt` is Q635's: twenty-two scenarios that run the pinned
`BotManager`'s wander, pause, resume, speed and rotation doors — `WanderWithin`
(1311–1337), `PauseBotMovement` (1270–1278), `ResumeBotMovement` (1280–1298),
`SetBotSpeed` (1300–1309) and `SetBotRotation` (1397–1405) — with the private
`NewWanderPath` (1341–1373) and the 500 ms poll's pause skip, elapsed stamps and
teleport fallback (761, 781–802) under them, over the Q634 doubles extended with
a reflection write of `NavLastPoll` — the pin's own stamp, which no door sets
from outside — and a doubled `ITerrainChannel` whose indexer answers the
scenario's height. Each stage records the record's Q635 fields — the pause flag,
the speed multiplier and the presence's own modifier, the wander flag with its
resolved mode and wait, the origin and the box — beside the navigation state
Q634's fixture records, the move and stop calls the module received, and, for the
drawn point, its relation to the box it came from: within on each axis, clamped
inside the region, and lifted onto the terrain only where the stage's ground is
above it. The zero-distance stages carry the origin's own answer as literals,
two zeros leaving nothing to relate, and the teleport stages record the pose
written onto the bot and the velocity the stop zeroed. Four shapes work around
the doubled presence, which has no move update and keeps the last argument across
a stop: the terrain stage's origins stand two metres off the bot's axis, the
new-path stage's bot stands one metre off the drawn point — inside the 1.5 m
arrival window (778–780), outside the 0.5 m move window — the lifted stage
records counts and flags only, the double's raw argument being the module's
pre-lift target while Ferroan's move door applies the presence's own lift
(`ScenePresence.cs` 3253–3260) on top, and the wait stage's float form puts the
bot back on the seat the create gave it before it re-wanders. That last is the
one shape whose divergence is a draw rather than a placement, and so the only
one of the four that was a rare red rather than a certainty: the arrival leaves
the bot standing on the first draw, the re-wander draws into the same 20 m box,
and the two draws meet inside the move window about one run in 500. The seat is
88 m off the box's nearest corner and nothing the stage records reads the
position, so the recording is unchanged by the reset. The mode stage boxes
the two in-range integers no other stage reaches — `1`, which the default
answers but never from that input, and `2`, Run — so the one mode whose move
carries `running` true (`BotManager.cs` 710–711) is recorded from its own
input; before those two every `move_running` line in the file was false.
The mode stage's fly
scenario runs last
for the same family of reasons: the fly rule keeps a bot already flying flying
(3266–3272). The wall-clock stamps are pushed into the past on both sides and
never recorded as values, so the 60 s default and the option's own bound are
reached without waiting for them. A stamp the code writes therefore has to be
carried by its consequence: the node start's reset (737–738) is recorded by the
fallback scenario's second poll with no new push, which answers that the
fallback does not run again and leaves the index, the in-flight flag, the current
target and the module's move as they were, and the wander path's own reset of the
bound (1368–1372) by a pair of stages in `wander-teleport-after` — the set
carrying the option answers 2000 ms and the wander over it answers the default
60000 — since a reset is distinguishable from a bound the wander never saw only
beside the bound it replaced.

`bot-actions.txt` is Q636's: forty-nine scenarios that run the pinned
`BotManager`'s five doors — `BotChat` (1411–1447), `SendInstantMessageForBot`
(1449–1467), `SitBotOnObject` (1470–1477), `StandBotUp` (1479–1486) and
`BotTouchObject` (1488–1493) — over the Q634 doubles, extended with a doubled
`NPCAvatar` that records the parts the pinned `NPCModule.Touch` handed it at
388, each with the answer the double gave, behind a settable touch answer, a
doubled `ScenePresence` that records the sit and the stand it receives — the
module hands a touch to the avatar and never to the presence, 388 against 338
and 373 — and a doubled `Scene` whose object-part list a scenario can read.
Every stage records the four gate flags first — the session's record, the
module's, the scene's presence and whether the id is a bot at all —
because a port that reached the body without the gate, or the gate without the
body, shows there and nowhere else; then the chat keys (the channel, the kind,
the text and its byte length), the twelve instant-message fields, the five call
counters, and the sit, stand and touch verdicts the module and the avatar
returned. `all-five-over-one-bot` runs all five doors over one bot in one world
so the counters are each other's evidence. Four scenarios have no Ferroan
counterpart and are kept as reasons rather than values: the three typing
scenarios run the switch's cases at 1430–1446, which build an `OSChatMessage`
and raise `EventManager.TriggerOnChatBroadcast`, an event Ferroan has no
counterpart for, and `chat-other-types-have-no-case` runs `DebugChannel` (6) and
`Direct` (9), neither of them a `NpcChatKind` variant. Three shapes work around
the doubles. The console route's instant message sends `Vector3.Zero` and a
`UUID.Random()` session where the avatar sends `Position` and `UUID.Zero`, so
`im0_position_zero`, `im0_session_id_nonzero` and `im_session_ids_distinct`
record the route the row does not follow; the fixture's sit and touch parts are
`UUID.Random()` ids the doubled scene holds none of, so no key witnesses which
part either resolved and the counterpart is the verdict, which two dedicated
tests measure against a rezzed sit-target part and a rezzed linkset; and the
doubled avatar's `Touch` answer is a double's own field, so `touch0_answer`,
`module_answer_is_the_avatar_answer` and `avatar_touch_calls` are premises about
the pin's object graph and not verdicts.
`bot_actions_match_the_bot_actions_oracle` in `crates/ferroan-scene/src/frame.rs`
runs all forty-nine through the Ferroan doors and compares every recorded verdict
that has a counterpart, its doc comment naming the keys that do not and why; six
tests beside it carry what the fixture cannot record — the instant message's
twelve fields, the `NoEntity` refusal where the pin throws, the sit and stand
against the seat Q629's row already stores and clears, the touch against a
rezzed linkset whose child names a scripted root, the chat bound at the door and
the character-border cut the instant message runs.

`bot-anim-profile.txt` is Q637's: thirty-three scenarios that run the pinned
`BotManager`'s four animation and profile doors — `StartBotAnimation`
(1515–1524), `StopBotAnimation` (1526–1535), `SetBotProfile` (1541–1563) and
`GetBotProfile` (1565–1588) — over the Q636 doubles, extended with a doubled
`ScenePresenceAnimator` that records the add and the remove each door hands it,
in call order, with the pair of arguments the add carried, and with the doubled
`NPCAvatar` the pinned `NPCModule.GetNPC` (406–415) hands back so that the
module's record and the NPC's two fields are the pin's own objects. Every stage
records the four gate flags first, as the eight earlier fixtures do; then the
animator's call counts, the record's four fields and the NPC's two beside them,
and the read's four outs against both stores. `all-four-over-one-bot` runs all
four doors over one bot in one world, as Q636's does for five.

The give is **not** in this fixture and cannot be. `IBotManager.cs` declares no
give door, nothing in the tree calls `NPCAvatar.GiveMoney` (163–166) and
`NPCAvatar.cs` is not compiled here, so there is no pinned method to run and no
recording to write; Ferroan's `bot_give_money` door gates where the pin has
nothing to gate, and `the_bot_give_raises_the_transfer_the_avatar_would_raise`
holds its five arguments against 165 and the gate against 276–282 instead.
Nothing in a stock region delivers the transfer either way — the pin's chain runs
to `EventManager.TriggerMoneyTransfer` (1468) and the only subscriber the tree
ships, `SampleMoneyModule.MoneyTransferAction` (736–739), is empty — so the money
server is Q38b's and is left open. Two more of the row's numbers are cited and
not recorded, each for the same reason that the avatar is a double here. The
sequence number a bot's animation carries is `NPCAvatar.NextAnimationSequenceNumber`'s
(654–658), which answers the literal 1 and whose setter does nothing, so
`check_animation_held` asserts 1 on every animation the set holds and a test
contrasts it with the climbing counter a scripted add spends. The about text's
cut to the first 255 code units is `NPCAvatar.profileAbout`'s setter (101–111),
and the double's property has no setter body, so the door's pass-through is what
`profile-about-past-255-is-passed-whole` and `profile-about-non-ascii-past-255`
record — `profile_about_length`, `npc_about_length` and `data_about_length`
reading 300 and 600 where Ferroan's module record holds 255 — and the comparison
holds that divergence from both sides, naming the five keys it moves, rather than
comparing two answers that differ. `bot_anim_profile_matches_the_bot_anim_profile_oracle`
in `crates/ferroan-scene/src/frame.rs` runs the thirty-three through the Ferroan
doors and compares every recorded verdict that has a counterpart; the tests
beside it carry the give, the sequence number, the stop's reset of the default
rather than no default, the cut over ASCII, multibyte and astral text, the
profile bound at the door with its readout, and the read's missing gate against
the write's.

`bot-outfits-tags.txt` is Q638's: fifty-three scenarios that run the pinned
`BotManager`'s four outfit doors — `SaveBotOutfit` (1628–1651),
`RemoveOutfitFromDatabase` (1652–1664), `ChangeBotOutfit` (1666–1691) and
`GetBotOutfitsByOwner` (1693–1702) — and its six tagging doors, `AddTagToBot`
(1708–1713), `RemoveTagFromBot` (1715–1720), `BotHasTag` (1722–1727),
`GetBotTags` (1729–1734), `GetBotsWithTag` (1736–1754) and
`RemoveBotsWithTag` (1756–1776), over the Q636 doubles with no double added.
Every scenario records what its door decided and what the pin's state holds
after it: the four gate flags, the reason verbatim — `<null>` where the pin
cleared it and no branch set it — the returned key against `OutfitKey`'s
(323–327), both private outfit maps' entry counts and memberships, read by
reflection because no door shows both (the list door reads the names map alone,
1698–1699, and the change door the saved map alone, 1676–1680), the stored
look's tag and copy flag against the seat's, the four-line module order a
change hands `SetNPCAppearance`, and the name, tag and bot-id answers in the
order the pin's own containers enumerate them. That order is recorded raw and
matched, not sorted: `names.Values.ToList()` (1699) walks a
`Dictionary<UUID, string>`'s slots (150–151), `Tags.ToList()` (1733) walks a
`HashSet<string>`'s (67), and `GetBotsWithTag` (1744) with `GetAllBots`
(601–605) walk `m_bots` (144), so an add appends, a removal frees its slot onto
a last-in-first-out stack the next add pops, and a growth reorders nothing. Six
scenarios carry it — `outfits-list-two-raw`, `outfits-list-remove-then-add`,
`outfits-list-fold-replace`, `tag-get-raw`, `tag-remove-then-add` and
`bots-list-position-after-removal`, the last recording each bot id's
`answer_position` beside its `answer_has_id` rather than the list alone — and
the measurement behind the rule is in
[docs/found/Q638.md](../../docs/found/Q638.md); Ferroan answers the same orders
through `crate::bot::TagSet` and `crate::bot::SlotMap`.
Three of the pin's own asymmetries are recorded rather than smoothed over: the
outfit store is keyed by the caller argument (1636–1637, 1672–1673) and not by
the record's owner, so the zero caller saves and changes under the zero key and
finds nothing of the owner's; `SaveBotOutfit` has no child test where
`SaveOutfitToDatabase` refuses a child owner (1634–1635 against 1601–1606), and
one scenario carries both halves; and `ChangeBotOutfit` drops what the module
answers (1688–1690), so a child seat and a removed presence both answer a null
reason with no call run. `RemoveOutfitFromDatabase` takes no caller and runs no
gate (1652–1657): the owner id is an argument, and every remove scenario runs
it with no permission context at all. `all-outfits-tags-over-one-bot` runs
every door over one bot in one world, as Q636's and Q637's do for five and
four, and ends with the remove: the tags die with the record and the store
outlives it. The LSL doors — `NpcSaveOutfit`, the two `osNpc*Appearance` forms,
the five `bot*Outfit` functions and the six `bot*Tag` functions in
`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` — are script-engine code and not
compiled here.

`bot-collision.txt` is Q639's: nineteen scenarios that run the pinned
`BotManager`'s two collision doors, `BotRegisterForCollisionEvents` (1801–1807)
and `BotDeregisterFromCollisionEvents` (1809–1815), over the subscription and
its two guards `SubscribeBotCollision` (852–862) and `UnsubscribeBotCollision`
(864–870) carry, the lazy attach `NavPollTick`'s last statements run (823–836),
and the two joins `CreateBot` (423–431) and `RemoveBot` (558–574) make. Each
stage records one block of eight lines — the stored host null or the group, the
bridge actor null or the presence's own, the handler null or attached, and the
actor's and the presence actor's subscriber counts — thirty-five blocks in all,
beside the gate flags and the rig facts each scenario reads directly. Both
guards are witnessed: a seat with no physics actor leaves the bridge unattached
for the poll to retry (855–857), and an attached bridge answers a second
registration without a second write (854). So is what the doors do not do — the
deregistration never compares the group it is handed against the stored host
(1813), and `collision-deregister-ignores-host-argument` deregisters from a
second group and from `null`, both taking the first group's host with them.
`bot_collision_matches_the_bot_collision_oracle` in
`crates/ferroan-scene/src/frame/tests/bot_collision_replay.rs` compares every
key that has a counterpart; the two subscriber counts, the delegate and actor
references and the doubled region's persistence manager are skipped with the
reasons recorded at the test, and
`the_collision_fixture_accounts_for_every_key` panics on a key neither of them
names. The removed record's block is not a skip:
`collision-remove-after-register` compares its six state keys too, read off the
record the removal's drop took and not off the session, and the two subscriber
counts are the only keys of that block the walk does not reach. One scenario is
not driven: `collision-remove-region` records `RemoveRegion`'s cleanup
(235–249), and the frame holds no
bot-region-removal walk to run it against. The row's other half is not recorded
here at all: the pin's `PathEventScripts` (102) is the list `FirePathEvent`
(366–417) posts to, no scenario raises it, and
[docs/found/Q639.md](../../docs/found/Q639.md) carries the two events' standing
in the pinned SLua engine beside the edit list: `path_update` is already
declared there, at `builtins.txt` 1649 and
`LSLBuiltins/include/Luau/LSLBuiltins.h` 93, and Ferroan posts nothing to it,
while `bot_update` is in no engine list and needs one appended declaration in
`crates/ferroan-scripting/slua-patch/ll-builtins.txt`. The LSL doors —
`botRegisterForCollisionEvents` and `botDeregisterFromCollisionEvents` in
`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` (18884–18902) — are script-engine
code and not compiled here.

The Rust side compares against these files, never a Ferroan round trip:
`npc_verdicts_match_the_npc_oracle` in `crates/ferroan-region/src/config.rs`
runs every resolvable section through the `[NPC]` resolver and compares
`enabled`, the four flags, the flag int and the cap, requires `cap_allows` to
answer what the pin's own cap test answered for the same count, asserts that the
resolver stops startup where the pin threw, and asserts that `shipped-master` —
which carries no section text, only the marker `<the pin's RegionServerDefaults.ini, embedded>` —
is the one variant it skips, so nothing the pin recorded goes unchecked.
`create_verdicts_match_the_create_oracle`,
`set_appearance_verdicts_match_the_create_oracle` and
`delete_verdicts_match_the_create_oracle` in `crates/ferroan-scene/src/frame.rs`
run their sixteen scenarios through the Ferroan doors and compare every recorded
verdict that has a counterpart; the keys without one — the four log-wording
lines, the object-identity appearance verdicts, and the pin's movement and
module-call counts — are skipped with the reasons recorded at the tests.
`move_sit_stand_verdicts_match_the_move_sit_stand_oracle` does the same for
`move-sit-stand.txt`. The frame-side behaviour the fixtures cannot show (the
seat with no viewer circuit, the module-off refusal, the bounds and the
attachments door order, and the sit and stand poses) is in
`crates/ferroan-scene/src/frame.rs`. `session_verdicts_match_the_session_oracle` in `crates/ferroan-scene/src/frame.rs`
runs the other nineteen scenarios through the Ferroan doors and compares every
recorded verdict that has a counterpart. Two scenarios are not reproduced —
`create-child-owner-service`, which needs an avatar-service door Ferroan does not
hold, and `create-no-scene`, which needs a manager holding no region — and nine
keys of the nineteen have no counterpart: `reason`, `circuits`,
`record_scene_is_the_region`, the three `persistence_notified` keys,
`velocity_zeroed`, `reset_move_calls` and `kill_calls`. `velocity_untouched`
was Q631's tenth skip and Q634 made it comparable: the stop the remove door
runs past the gate now writes the pose, and the test sets the velocity before
the refused remove so the untouched pose is observable. Each key is skipped
where it sits with the reason, and the doc comment on the test lists all nine.
Three further keys are not looked up and are not among the nine:
`npc_door_deleted`, which the test asserts directly from Ferroan's own delete,
and `service_asks` and `service_asked_for_the_owner`, which sit in
`create-child-owner-service`, the scenario that is not reproduced.
`say.txt` is Q630's: eighteen scenarios that run the pinned `Say` (294–312),
`Shout` (314–327) and `Whisper` (348–362) over the same doubles, and record the
module's answer and the call it handed the avatar — `callN_channel`,
`callN_kind`, `callN_text` and `callN_text_bytes`, where `N` counts the calls one
avatar received and `say-two-npcs` prefixes each of its two avatars' blocks with
`first` and `second`. The text is the module's pass-through and is untrimmed, and
the byte length beside it is what proves `say-text-verbatim`'s padding reached
the avatar: ten bytes for `"  padded  "`. The kind is the double's, mirroring the
one line each `NPCAvatar` method forwards to `SendOnChatFromClient` with
(`NPCAvatar.cs` 143–156); what the pin decided is which of the three ran, and
`shout-whisper-say-distinct` puts all three on one record and one channel in one
order. `NPCAvatar.cs` is not compiled here, so the trim (260), the empty
channel-0 drop (261–262) and the null-handler return (257–258) are cited lines
and not recordings: `say-empty-text` records the module's side only, the call it
made with an empty text on channel 0, which Ferroan drops at the avatar's step
and asserts as `NpcChatRaised::EmptyChannelZero`. `broadcast-no-module-route`
records by reflection over the two compiled pin types that neither declares a
`Broadcast`, so the row's broadcast is `NPCAvatar.Broadcast` (158–161) and not a
module route. Every key of the eighteen is compared by
`say_verdicts_match_the_say_oracle`, including the two where Ferroan raises no
line: `say-empty-text` reads the recorded channel, type and empty text, and
`say-record-without-presence` reads the channel, type, text and byte length the
module handed an avatar whose presence is gone.
`navigation_verdicts_match_the_navigation_oracle` in `crates/ferroan-scene/src/frame.rs`
does the same for `navigation.txt`, its skip list on the test naming the counts,
the raw flight arguments, the impulses, the deadlines, the dictionaries and the
one stage the clamp removes; six dedicated tests beside it cover the waypoint
bound at the door, the frame tick's poll hook, the strict sight height, the
runtime layer the sight walk reads, the extreme hold's wrapped deadline and
the follow step's map extent.
`movement_verdicts_match_the_movement_oracle` in `crates/ferroan-scene/src/frame.rs`
does the same for `movement.txt`, its doc comment naming the three statements
the doubles cannot record — the module's raw move argument kept across a stop,
the `Rotation` setter's usability guard and the move's speed product — and two
dedicated tests beside it cover the two guards the fixture cannot reach. The
findings
these rows recorded are [docs/found/Q627.md](../../docs/found/Q627.md),
[docs/found/Q628.md](../../docs/found/Q628.md), [docs/found/Q629.md](../../docs/found/Q629.md),
[docs/found/Q631.md](../../docs/found/Q631.md), [docs/found/Q630.md](../../docs/found/Q630.md),
[docs/found/Q634.md](../../docs/found/Q634.md),
[docs/found/Q635.md](../../docs/found/Q635.md),
[docs/found/Q636.md](../../docs/found/Q636.md) and
[docs/found/Q637.md](../../docs/found/Q637.md).
