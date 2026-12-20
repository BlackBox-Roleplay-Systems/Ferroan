// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// bot-create-remove-identity.txt: Q549's recording (P4.G26.1, "Create, remove
// and identity") — the nine `bot*` bodies the row binds, over the pin's own
// bot session, in eleven sections and one harness each.
//
// # What the pin does, and what this records
//
// At Pin10 7dbaf74dd6 the nine bodies are the Phlox host layer's:
// `LSLSystemAPI.cs` 18558-18655 and 18936-18945, over `ParseBotID`
// (18535-18539) and `GetBotManager` (18541-18544), and the compiler table
// `Defaults.cs` 3024-3219 fixes the types a script sees — a key, an integer, a
// vector, a string and two lists back, and a `key` parameter on six of the
// nine and a `string` on `botGetOwner`. Two of them are deferred returns: the
// create posts its value with `SysReturn(m_itemID, retVal, 2000)` in the
// body's `finally` (18580) and the remove posts null with 1000 (18599), so the
// script parks and wakes with the value (`ProcessSyscallReturns`,
// `PhloxExecutionScheduler.cs` 3033-3079). `botChangeOwner` is the pin's one
// line `NotImplemented("botChangeOwner")` (18637). The other six answer inline.
//
// What the recording holds, per section, is the run's own lines and the session
// the doors left behind:
//
// - `said <channel> <hex>` — every line the script said, channel in decimal and
//   the message as lowercase hex, in run order. A script's own text carries the
//   answers it can carry as literals and the relations it cannot: the created
//   bot's key is drawn (`NPCAvatar.cs` 80's `UUID.Random()`), so the create
//   sections say `created=nonzero` and compare the list's one element against
//   the key the call answered instead of printing either.
// - `wake <n|none>` — the pause the run's first deferred return left, read off
//   the frozen clock as `NextWakeup - Clock.Now` (the sleeps set's reading):
//   2000 for the create, 1000 for the remove, none for the seven inline bodies.
// - `state`, `status`, `on-run-queue`, `queue` — what the engine left when the
//   run settled.
// - `session <n>` — `IBotManager.GetAllBots().Count` after the run, the count
//   the two list bodies answer from.
// - `created <yes|no>` and the six `created-*` lines — whether the run's create
//   answered a key, and the session's record for it: `created-owner`,
//   `created-script-item` (the pin's `m_itemID`, stored at 545),
//   `created-path-scripts` (the `bot*` door's registration, 427-429 over
//   1782-1791), `created-presence`, `created-name` and `created-pos`, the last
//   two read through the doors themselves. `none` for a section that created
//   nothing.
// - `seed-presence <uuid> <yes|no>` — one line per bot the section seeded before
//   the run, whether the scene still holds its presence after it. This is the
//   remove's evidence: `RemoveBot` deletes the NPC (565-567) and drops the
//   record (569-570), and the script's own lines read the same two through the
//   calls.
// - `outfits <owner> <names|none>` and `outfit-key <uuid>` — the outfit store's
//   own contents for the sections that save one, the pin's reverse map read
//   through `GetBotOutfitsByOwner` and the key `OutfitKey` (323-327) folds the
//   name to. The create's outfit argument reaches nothing the nine calls read —
//   the saved look is the NPC's appearance and no body carries it out — so the
//   store is the evidence that the argument was looked up, and
//   docs/found/Q549.md records that.
//
// # The scene
//
// A section that needs a bot registers the pin's own module stack the way
// `Tests/InWorldz.Phlox.Tests/OsslNpcTests.cs` 37-52 builds it —
// `AvatarFactoryModule`, `UserManagementModule`, `AttachmentsModule`,
// `NPCModule`, `BasicInventoryAccessModule`, the concrete `BotManager` and
// `ChatModule` through `SceneHelpers.SetupSceneModules`, which runs every
// module's `Initialise`, `PostInitialise`, `AddRegion` and `RegionLoaded`.
// `RegionLoaded` is what gives the session its `m_npcModule` (209), and it is
// safe here: with no `[BotPersistence]` section the persistence manager stays
// off and no database opens (`BotPersistenceManager.cs` 121-128).
//
// The `module-off` section registers the stack **without** `NPCModule`, which is
// the one shape where the pin's `m_npcModule == null` reason (438) is reachable
// from a script: `RegionLoaded` finds no `INPCModule`, warns, sets `m_enabled`
// false and returns (206-215), and `IBotManager` stays registered because
// `AddRegion` registered it before that (199-204). Every other section carries
// `npc-module yes`.
//
// The seeds come back under **fixed** keys through `BotManager.RespawnBot`
// (454-484), the one public door that passes a caller-chosen agent id into
// `CreateBotIn` (486) and so into `NPCModule.CreateNPC` (157-245), which honours
// it at 181-189. `CreateBot` draws its own, which is why the create sections
// carry relations and the seed sections carry literals. `scriptItemID` is the
// zero id for a seed, so a seed registers no path-event script.
//
// The owner is seated where a section names one (`seated`), as a root presence
// through `SceneHelpers.AddScenePresence`, because `SaveOutfitToDatabase`
// (1594-1625) refuses an owner it cannot find seated (1598-1606). The create
// needs no seated owner: `FindSceneForRootAgent` (298-314) falls back to the
// first scene the manager holds (312), and the harness holds one, so the
// appearance resolution (494-527) runs to the pin's `new AvatarAppearance()`.
//
// The prim's owner is a fixed id on every section (`prim-owner`), not the
// harness's own random one (`SchedulerHarness.cs` 118): it is the `m_host.OwnerID`
// the create, the remove, `botGetPos` and `botGetAllMyBotsInRegion` hand the
// session as their caller, and `not-owner-identity` and `remove-other` differ
// from their neighbours in this one line.
//
// # The clock, and the stance the run records
//
// The engine clock is the pin's test seam (`InWorldz.Phlox.Util.Clock.
// SetSourceForTesting`), frozen and moved by hand as the notecard and sleeps
// runs move it, so both deferred returns' wakes are read exactly and the script
// runs on past them when the section advances the clock.
//
// `[InWorldz.Phlox] ChatThrottle = false` on every section, recorded as
// `chat-throttle off`. The shipped default is true (`PhloxEngine.cs` 185, read
// at 304) and `llSay` ends in `ChatSleep` (1539-1545 over 258-261), so with the
// throttle on every one of a section's `llSay` lines parks the script 15 ms and
// the frozen clock would make the three syscall wakes unreadable — the first
// pause would be the first line's, not the call's. The stance is the sleeps
// set's own control ("a sleep with the chat throttle off"), and it costs one
// recorded divergence: `botChangeOwner`'s `NotImplemented` runs
// `ScriptShoutError` (269-273), whose `ChatSleep` leaves 15 ms under the shipped
// stance and nothing under this one. Ferroan carries no pause behind any scene
// handler's shout, as Q365's region-say refusal and Q515's save-appearance
// shouts carry none, and the throttle's implementation is P4.23's;
// docs/found/Q549.md records that, and the `change-owner` section's `wake none`
// is the reading this stance gives.
//
// No section sets an `[OSSL]` key: no `OsslCheck` sits in any of the pin's `bot*`
// bodies (18558-22470), so the nine calls run at the shipped stance and the
// recording's `ossl` line is absent rather than `shipped`.
//
// # The sections
//
// - `empty`: the nine calls with no bot in the session. The two lists answer
//   empty, `botIsBot` answers 0 for `NULL_KEY` and for a key nothing holds,
//   `botGetOwner` answers the empty string for text that does not parse and for
//   the zero key it parses to — the two paths of 18605-18608 — and the all-zeros
//   text for a key the session does not hold, `botGetPos` the zero vector and
//   `botGetName` the empty string for all three keys.
// - `module-off`: the create's `m_npcModule == null` refusal (438), shouted as
//   `Script error: NPC module not available` and answered as the all-zeros key
//   on the body's 2000 ms, beside the reads the empty session gives.
// - `create-plain`: one create without an outfit, then the six reads on the key
//   it answered. The key is drawn, so the section carries `created=nonzero`,
//   the list containment relations and the record's own fields; the owner, the
//   name and the position are literals, and the position is carried through the
//   exact-text `V` renderer every `ExactText` script shares (Program.cs
//   282-283), whose mantissa-and-exponent spelling compares the three floats
//   exactly and not to a rounding.
// - `create-outfit`: the same create with an outfit the owner saved before the
//   run, so the store's entry and the key the name folds to are the evidence.
// - `create-refused`: the cap. `[NPC] MaxNumberNPCsPerScene = 1` with one seed
//   already seated, so `CreateNPC`'s first test (162-166) refuses and the body
//   shouts the pin's one create failure reason (537) and answers the all-zeros
//   key on the same 2000 ms. The seed beside it proves the refusal is the cap's
//   and not an empty session's.
// - `identity`: the five inline getters on a seeded bot, beside the same five on
//   a key nothing holds and on `NULL_KEY`. Every answer here is a literal, so
//   the section compares byte for byte on both sides.
// - `not-owner-identity`: the same reads from a prim another avatar owns.
//   `botGetPos` is the one gated read of the nine — `GetBotWithPermission`
//   (276-282) over `NPCModule.CheckPermissions` (451-467) — so it answers the
//   zero vector here while `botIsBot`, `botGetOwner` and `botGetName` answer
//   what they answer for the owner, and `botGetAllMyBotsInRegion` answers empty
//   while `botGetAllBotsInRegion` answers the seed. An implementation that
//   gated the other reads, or that gated this one on membership alone, answers
//   a different line.
// - `remove-owner`: the remove from the bot's own owner's prim, then the five
//   reads and the two lists again. The record goes (570) and the NPC goes with
//   it (567), so every read after it answers the nothing shape — and the
//   `seed-presence` line is the door's own evidence that the presence went.
// - `remove-other`: the same remove from a prim another avatar owns. The
//   permission predicate refuses it, the session keeps the bot, and every line
//   after the call stands. This is the section that tells an admitted remove
//   from a refused one: both answer void, and only the session tells them
//   apart.
// - `change-owner`: the pin's `NotImplemented` one-liner. The refusal shout on
//   the debug channel, no pause under this set's stance, the call answered void,
//   and the record's owner unchanged after it.
// - `lists`: three seeds, two of them the prim owner's and one another
//   avatar's, inserted in ascending key order. `botGetAllBotsInRegion` answers
//   all three and `botGetAllMyBotsInRegion` the owner's two, as literal ids.
//   The pin's dictionary enumerates in insertion order while nothing is removed,
//   so the ascending seeds make the pin's order and Ferroan's sorted order the
//   same text; docs/found/Q549.md records that Ferroan answers sorted and why.
//
// `crates/ferroan-scene/src/frame/tests/bot_create_remove_identity_replay.rs`
// replays every section on the Ferroan frame and compares the lines above.

using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.OptionalModules.World.NPC;
using BotManagerModule = OpenSim.Region.OptionalModules.World.NPC.BotManager;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class BotCreateRemoveIdentitySet : RecordingSet
    {
        public override string Name => "bot-create-remove-identity";

        public override string Record(string revision, bool yengine) =>
            RunBotCreateRemoveIdentity(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs => new[]
        {
            ("bot-create-remove-identity-empty.lsl", BotCriEmptyScript),
            ("bot-create-remove-identity-module-off.lsl", BotCriModuleOffScript),
            ("bot-create-remove-identity-create-plain.lsl", BotCriCreateScript("")),
            ("bot-create-remove-identity-create-outfit.lsl", BotCriCreateScript(BotCriOutfitName)),
            ("bot-create-remove-identity-create-refused.lsl", BotCriCreateRefusedScript),
            ("bot-create-remove-identity-identity.lsl", BotCriIdentityScript),
            ("bot-create-remove-identity-not-owner-identity.lsl", BotCriNotOwnerScript),
            ("bot-create-remove-identity-remove-owner.lsl", BotCriRemoveScript),
            ("bot-create-remove-identity-remove-other.lsl", BotCriRemoveScript),
            ("bot-create-remove-identity-change-owner.lsl", BotCriChangeOwnerScript),
            ("bot-create-remove-identity-lists.lsl", BotCriListsScript),
        };
    }

    // ── The ids the recording names ──────────────────────────────────────────

    // The key each section rezzes with, for the loader's bytecode cache's
    // reason (`Sets/SaveAppearance.cs` 169-173): the cache is a file keyed on
    // the asset id under a folder every harness of this assembly shares, and two
    // sections on one key would have the second start the first's compiled
    // script. Every section of the set takes its own, in one run. The item id is
    // the section's too: it is the pin's `m_itemID` (`SchedulerHarness.cs`
    // 255-267 rez's with the item it is given), the value the create stores on
    // the record (545) and registers for `bot_update` (427-429), so it is a
    // literal the recording can carry and the replay's drive can carry beside it.
    private const string BotCriAssetPrefix = "00000000-0000-0000-0000-00000549";

    private static UUID BotCriAsset(int section) =>
        new(BotCriAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    private static UUID BotCriItem(int section) =>
        new(BotCriAssetPrefix + "0c" + section.ToString("D2", CultureInfo.InvariantCulture));

    // The three seeds, in the order the `lists` section inserts them and the
    // order they answer in, a key nothing holds, the prim owner every create and
    // remove section runs as, and the second avatar the two refusing sections run
    // as. All are ids no other set uses.
    private static readonly UUID BotCriSeedA = new(BotCriAssetPrefix + "0a01");
    private static readonly UUID BotCriSeedB = new(BotCriAssetPrefix + "0a02");
    private static readonly UUID BotCriSeedC = new(BotCriAssetPrefix + "0a03");
    private static readonly UUID BotCriAbsent = new(BotCriAssetPrefix + "0a04");
    private static readonly UUID BotCriOwner = new(BotCriAssetPrefix + "0b01");
    private static readonly UUID BotCriOther = new(BotCriAssetPrefix + "0b02");

    // The seats: this row's own position, and two beside it for the seeds the
    // `lists` section tells apart. The half and the quarter are what the exact
    // `V` renderer's mantissa shows without a rounding hiding one, and the 30 is
    // a seat over the test scene's flat ground; the recording's `created-pos`
    // line and every section's `pos=` line are what prove both harnesses hold
    // the seat where it was put and lift it by nothing.
    private static readonly Vector3 BotCriAt = new(128.5f, 129.25f, 30f);
    private static readonly Vector3 BotCriAtB = new(130.5f, 129.25f, 30f);
    private static readonly Vector3 BotCriAtC = new(132.5f, 129.25f, 30f);

    private const string BotCriAtText = "<128.5, 129.25, 30>";
    private const string BotCriFirstName = "Test";
    private const string BotCriLastName = "Bot";
    private const string BotCriOutfitName = "Worn";

    // The pin's own texts, spelled as the recording carries them.
    private const string BotCriModuleNameOff = "Script error: NPC module not available";
    private const string BotCriCapRefusal =
        "Script error: Failed to create NPC (max NPC limit may be reached)";
    private const string BotCriNotImplemented =
        "Script error: Command not implemented: botChangeOwner";

    // ── The scripts ──────────────────────────────────────────────────────────

    // The four helpers every section's script shares: `K` spells a key as its
    // text, which is what a `string` parameter takes and what a list's string
    // element compares equal to; `B` is the drawn key's relation, `zero` or
    // `nonzero`, the one thing a recording can carry about a key the engine drew;
    // `YN` is the same relation for the create section's two list-containment
    // cases; and `L` dumps a list's elements in order, which is how the two list
    // bodies' answers are carried as literal text where the ids are the section's
    // own.
    //
    // No helper and no section's line uses `? :`. The pin's Phlox front end has
    // no `?` token at all, so a ternary is three syntax errors and the loader
    // drops the script without starting it — which is what this row's first
    // generate run recorded against `B`'s line 42 (`token recognition error at:
    // '?'`, `mismatched input '"zero"' expecting ';'`), the script never reaching
    // `m_AllScripts`. `DiagnoseLoader`'s outcome is what carried it; the harness's
    // own `Diagnose` reads `interpreter=none` and nothing else.
    private const string BotCriHelpers =
        "string K(key k)\n{\n    return (string)k;\n}\n\n"
        + "string B(key k)\n{\n    if (k == NULL_KEY) return \"zero\";\n    return \"nonzero\";\n}\n\n"
        + "string YN(integer yes)\n{\n    if (yes) return \"yes\";\n    return \"no\";\n}\n\n"
        + "string L(list l)\n{\n    return llDumpList2String(l, \",\");\n}\n\n";

    /// <summary>One section's script: the exact-text helpers, the four above, and the section's lines.</summary>
    private static string BotCriScript(params string[] lines)
    {
        var body = new StringBuilder();
        foreach (string line in lines)
            body.Append("        ").Append(line).Append('\n');
        return ExactText + BotCriHelpers + "default\n{\n    state_entry()\n    {\n" + body + "    }\n}\n";
    }

    /// <summary>The number of channel-0 lines a script says, which is the count the pump waits for.</summary>
    private static int BotCriSays(string script)
        => script.Split('\n').Count(line => line.TrimStart().StartsWith("llSay(0,"));

    // The empty session: the two lists, and the three keys the zero paths answer
    // for. `botGetOwner`'s parameter is the one the compiler table declares, a
    // string (`Defaults.cs` 3139), so the empty text and the key's text are both
    // literal arguments here, and the length line is what tells the empty answer
    // of 18606 apart from the all-zeros text of 18610.
    private static string BotCriEmptyScript => BotCriScript(
        "llSay(0, \"all=\" + L(botGetAllBotsInRegion()));",
        "llSay(0, \"my=\" + L(botGetAllMyBotsInRegion()));",
        "llSay(0, \"is-bot-null=\" + (string)botIsBot(NULL_KEY));",
        "llSay(0, \"is-bot-absent=\" + (string)botIsBot(\"" + BotCriAbsent + "\"));",
        "llSay(0, \"owner-empty=\" + K(botGetOwner(\"\")));",
        "llSay(0, \"owner-empty-len=\" + (string)llStringLength(K(botGetOwner(\"\"))));",
        "llSay(0, \"owner-null=\" + K(botGetOwner(K(NULL_KEY))));",
        "llSay(0, \"owner-absent=\" + K(botGetOwner(\"" + BotCriAbsent + "\")));",
        "llSay(0, \"pos-null=\" + V(botGetPos(NULL_KEY)));",
        "llSay(0, \"pos-absent=\" + V(botGetPos(\"" + BotCriAbsent + "\")));",
        "llSay(0, \"name-null=\" + botGetName(NULL_KEY));",
        "llSay(0, \"name-absent=\" + botGetName(\"" + BotCriAbsent + "\"));",
        "llSay(0, \"done\");");

    // The module-off section: the create's first statement's refusal (438), then
    // the reads the session with no bot gives. The create still posts its return
    // with the body's 2000 ms, the `finally` running on the refusal path as it
    // runs on every path (18578-18581).
    private static string BotCriModuleOffScript => BotCriScript(
        "key b = botCreateBot(\"" + BotCriFirstName + "\", \"" + BotCriLastName + "\", \"\", "
            + BotCriAtText + ", 0);",
        "llSay(0, \"created=\" + B(b));",
        "llSay(0, \"all=\" + L(botGetAllBotsInRegion()));",
        "llSay(0, \"my=\" + L(botGetAllMyBotsInRegion()));",
        "llSay(0, \"is-bot-null=\" + (string)botIsBot(NULL_KEY));",
        "llSay(0, \"owner-empty=\" + K(botGetOwner(\"\")));",
        "llSay(0, \"pos-null=\" + V(botGetPos(NULL_KEY)));",
        "llSay(0, \"name-null=\" + botGetName(NULL_KEY));",
        "llSay(0, \"done\");");

    // The two create sections, one with the outfit name empty and one with it
    // set: the same script and the same reads, so the only difference between
    // them is the argument and the store's two lines. The key the call answered
    // is drawn, so the section carries its relation and the containment of the
    // lists' one element against it, and the owner, name and position are
    // literals.
    private static string BotCriCreateScript(string outfit) => BotCriScript(
        "key b = botCreateBot(\"" + BotCriFirstName + "\", \"" + BotCriLastName + "\", \""
            + outfit + "\", " + BotCriAtText + ", 0);",
        "llSay(0, \"created=\" + B(b));",
        "llSay(0, \"is-bot=\" + (string)botIsBot(b));",
        "llSay(0, \"owner=\" + K(botGetOwner(K(b))));",
        "llSay(0, \"name=\" + botGetName(b));",
        "llSay(0, \"pos=\" + V(botGetPos(b)));",
        "list all = botGetAllBotsInRegion();",
        "list mine = botGetAllMyBotsInRegion();",
        "llSay(0, \"all-count=\" + (string)llGetListLength(all));",
        "llSay(0, \"all-has=\" + YN(llGetListLength(all) == 1 && llList2String(all, 0) == K(b)));",
        "llSay(0, \"my-count=\" + (string)llGetListLength(mine));",
        "llSay(0, \"my-has=\" + YN(llGetListLength(mine) == 1 && llList2String(mine, 0) == K(b)));",
        "llSay(0, \"done\");");

    // The cap section: the create against a session that already holds one NPC
    // and a cap of one, then the reads that prove the refusal is the cap's. The
    // seed's own lines are literals, so a create that had been admitted would
    // answer `nonzero` here and a second element in the region list.
    private static string BotCriCreateRefusedScript => BotCriScript(
        "key b = botCreateBot(\"" + BotCriFirstName + "\", \"" + BotCriLastName + "\", \"\", "
            + BotCriAtText + ", 0);",
        "llSay(0, \"created=\" + B(b));",
        "llSay(0, \"is-bot-seed=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"name-seed=\" + botGetName(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"all-count=\" + (string)llGetListLength(botGetAllBotsInRegion()));",
        "llSay(0, \"done\");");

    // The identity section: the five inline getters on a seeded bot, and the same
    // five on a key nothing holds and on `NULL_KEY`. Every answer is a literal.
    private static string BotCriIdentityScript => BotCriScript(
        "llSay(0, \"is-bot=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"is-bot-absent=\" + (string)botIsBot(\"" + BotCriAbsent + "\"));",
        "llSay(0, \"is-bot-null=\" + (string)botIsBot(NULL_KEY));",
        "llSay(0, \"owner=\" + K(botGetOwner(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"owner-absent=\" + K(botGetOwner(\"" + BotCriAbsent + "\")));",
        "llSay(0, \"owner-empty=\" + K(botGetOwner(\"\")));",
        "llSay(0, \"name=\" + botGetName(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"name-absent=\" + botGetName(\"" + BotCriAbsent + "\"));",
        "llSay(0, \"name-null=\" + botGetName(NULL_KEY));",
        "llSay(0, \"pos=\" + V(botGetPos(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"pos-absent=\" + V(botGetPos(\"" + BotCriAbsent + "\")));",
        "llSay(0, \"pos-null=\" + V(botGetPos(NULL_KEY)));",
        "llSay(0, \"done\");");

    // The not-owner section: the gated read and the three that are not, from a
    // prim another avatar owns, beside the two lists' counts.
    private static string BotCriNotOwnerScript => BotCriScript(
        "llSay(0, \"is-bot=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"owner=\" + K(botGetOwner(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"name=\" + botGetName(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"pos=\" + V(botGetPos(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"all-count=\" + (string)llGetListLength(botGetAllBotsInRegion()));",
        "llSay(0, \"my-count=\" + (string)llGetListLength(botGetAllMyBotsInRegion()));",
        "llSay(0, \"done\");");

    // The remove section, run twice: once from the bot's owner's prim and once
    // from another avatar's. The calls before it are the state the script read
    // before, and the ones after it are what the door left — five reads and the
    // two lists, so an admitted remove and a refused one carry different lines
    // for the same script.
    private static string BotCriRemoveScript => BotCriScript(
        "llSay(0, \"before-is-bot=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"before-name=\" + botGetName(\"" + BotCriSeedA + "\"));",
        "botRemoveBot(\"" + BotCriSeedA + "\");",
        "llSay(0, \"after-is-bot=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"after-name=\" + botGetName(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"after-owner=\" + K(botGetOwner(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"after-pos=\" + V(botGetPos(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"after-all=\" + L(botGetAllBotsInRegion()));",
        "llSay(0, \"after-my=\" + L(botGetAllMyBotsInRegion()));",
        "llSay(0, \"done\");");

    // The change-owner section: the call first, so the pause the recording reads
    // is the one behind it and not one of a line's, then the reads that show the
    // record untouched.
    private static string BotCriChangeOwnerScript => BotCriScript(
        "botChangeOwner(\"" + BotCriSeedA + "\", \"" + BotCriOther + "\");",
        "llSay(0, \"before-owner=\" + K(botGetOwner(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"after-owner=\" + K(botGetOwner(\"" + BotCriSeedA + "\")));",
        "llSay(0, \"after-is-bot=\" + (string)botIsBot(\"" + BotCriSeedA + "\"));",
        "llSay(0, \"after-my-count=\" + (string)llGetListLength(botGetAllMyBotsInRegion()));",
        "llSay(0, \"done\");");

    // The lists section: three seeds, two of the prim owner's and one another
    // avatar's, inserted in ascending key order, and the two lists as literal
    // ids.
    private static string BotCriListsScript => BotCriScript(
        "llSay(0, \"all=\" + L(botGetAllBotsInRegion()));",
        "llSay(0, \"my=\" + L(botGetAllMyBotsInRegion()));",
        "llSay(0, \"all-count=\" + (string)llGetListLength(botGetAllBotsInRegion()));",
        "llSay(0, \"my-count=\" + (string)llGetListLength(botGetAllMyBotsInRegion()));",
        "llSay(0, \"done\");");

    // ── The stances ──────────────────────────────────────────────────────────

    /// <summary>
    /// Every section's config: the `[NPC]` section that enables the manager and
    /// registers the module (184-197 over `NPCModule.cs` 54-76), the inventory
    /// access module the appearance path resolves, the chat module that records
    /// the lines, and the chat throttle off for the reason the header gives.
    /// </summary>
    private static void BotCriConfig(IConfigSource cfg)
    {
        var npc = cfg.AddConfig("NPC");
        npc.Set("Enabled", "true");
        cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        cfg.AddConfig("Chat");
        // The harness already opened `[InWorldz.Phlox]` (SchedulerHarness.cs 73),
        // so this sets the throttle on that section: `AddConfig` on a name it
        // holds throws, and the section exists on every harness.
        cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
    }

    /// <summary>The cap section's config: the same, with the scene's NPC cap at one.</summary>
    private static void BotCriCapConfig(IConfigSource cfg)
    {
        var npc = cfg.AddConfig("NPC");
        npc.Set("Enabled", "true");
        npc.Set("MaxNumberNPCsPerScene", "1");
        cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        cfg.AddConfig("Chat");
        cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// Q549's recording. The engine clock is the pin's test seam, frozen and
    /// moved by hand as the notecard run moves it, so the create's 2000 and the
    /// remove's 1000 are read off it exactly and every section runs on past them.
    /// Each section asserts what it names before it records what the engine left.
    /// </summary>
    private static string RunBotCreateRemoveIdentity(string revision, bool yengine)
    {
        var clock = new BotCriClock { Now = (ulong)Environment.TickCount64 };
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(
            () => clock.Frozen ? clock.Now : (ulong)Environment.TickCount64);
        try
        {
            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            int asset = 1;

            // Every section's script through the pin's own front end before any
            // harness runs, and all ten named in one failure rather than the
            // first. A script the front end rejects never reaches `m_AllScripts`:
            // the loader drops the load with the compile's errors and the
            // harness's diagnose reads `interpreter=none` and nothing else, so
            // without this check a bad script costs a run and leaves a reader to
            // guess the errors from a dropped load. Ten sources for the eleven
            // sections — the two remove sections run one script, as the tool's
            // inputs name one file for both.
            var refused = new List<string>();
            foreach ((string name, string script) in new (string, string)[]
                     {
                         ("empty", BotCriEmptyScript),
                         ("module-off", BotCriModuleOffScript),
                         ("create-plain", BotCriCreateScript("")),
                         ("create-outfit", BotCriCreateScript(BotCriOutfitName)),
                         ("create-refused", BotCriCreateRefusedScript),
                         ("identity", BotCriIdentityScript),
                         ("not-owner-identity", BotCriNotOwnerScript),
                         ("remove", BotCriRemoveScript),
                         ("change-owner", BotCriChangeOwnerScript),
                         ("lists", BotCriListsScript),
                     })
            {
                PhloxCompiler compiled = PhloxCompiler.Compile(script);
                if (compiled.HasErrors())
                    refused.Add(name + ": " + string.Join("; ", compiled.Errors));
            }

            Require(
                refused.Count == 0,
                "the recording's scripts do not compile: " + string.Join(" | ", refused));

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "empty",
                Script = BotCriEmptyScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                Wake = "none",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "module-off",
                Script = BotCriModuleOffScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                NpcModule = false,
                PrimOwner = BotCriOwner,
                Wake = "2000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "create-plain",
                Script = BotCriCreateScript(""),
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Creates = true,
                Wake = "2000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "create-outfit",
                Script = BotCriCreateScript(BotCriOutfitName),
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Seated = new[] { BotCriOwner },
                OutfitOwner = BotCriOwner,
                OutfitName = BotCriOutfitName,
                Creates = true,
                Wake = "2000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "create-refused",
                Script = BotCriCreateRefusedScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                Configure = BotCriCapConfig,
                PrimOwner = BotCriOwner,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Creates = true,
                Wake = "2000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "identity",
                Script = BotCriIdentityScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Wake = "none",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "not-owner-identity",
                Script = BotCriNotOwnerScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOther,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Wake = "none",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "remove-owner",
                Script = BotCriRemoveScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Wake = "1000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "remove-other",
                Script = BotCriRemoveScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOther,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Wake = "1000",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "change-owner",
                Script = BotCriChangeOwnerScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                },
                Wake = "none",
            });
            asset++;

            RunBotCriSection(sb, clock, yengine, new BotCriCase
            {
                Section = "lists",
                Script = BotCriListsScript,
                Asset = BotCriAsset(asset),
                Item = BotCriItem(asset),
                PrimOwner = BotCriOwner,
                Seeds = new[]
                {
                    new BotCriSeed(BotCriSeedA, BotCriFirstName, BotCriLastName, BotCriAt, BotCriOwner),
                    new BotCriSeed(BotCriSeedB, "Walk", "Bot", BotCriAtB, BotCriOwner),
                    new BotCriSeed(BotCriSeedC, "Other", "Bot", BotCriAtC, BotCriOther),
                },
                Wake = "none",
            });
            asset++;

            Require(asset == 12, "the set wrote " + (asset - 1) + " sections' assets, not eleven");
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>
    /// The engine clock's frozen value and whether it is frozen. The closure the
    /// run installs reads both, so each section can bring its load pipeline up on
    /// the moving clock and only then freeze at a fresh value — a lambda cannot
    /// capture a `ref` parameter, and the freeze has to be released and taken
    /// again per section rather than installed once for the run.
    /// </summary>
    private sealed class BotCriClock
    {
        /// <summary>The frozen now, in the engine's own milliseconds.</summary>
        public ulong Now;

        /// <summary>Whether the closure reads [`Now`] or the real clock.</summary>
        public bool Frozen;
    }

    /// <summary>One section's description: its script, its two keys, its stance and what it seeds.</summary>
    private sealed class BotCriCase
    {
        public string Section = "";
        public string Script = "";
        public UUID Asset = UUID.Zero;
        public UUID Item = UUID.Zero;
        public Action<IConfigSource> Configure = BotCriConfig;
        public bool NpcModule = true;
        public UUID PrimOwner = BotCriOwner;
        public UUID[] Seated = Array.Empty<UUID>();
        public BotCriSeed[] Seeds = Array.Empty<BotCriSeed>();
        public UUID OutfitOwner = UUID.Zero;
        public string OutfitName = "";
        public bool Creates = false;
        public string Wake = "none";
    }

    /// <summary>One bot the section seeds before the run, with the key it comes back under.</summary>
    private readonly struct BotCriSeed
    {
        public readonly UUID Key;
        public readonly string First;
        public readonly string Last;
        public readonly Vector3 At;
        public readonly UUID Owner;

        public BotCriSeed(UUID key, string first, string last, Vector3 at, UUID owner)
        {
            Key = key;
            First = first;
            Last = last;
            At = at;
            Owner = owner;
        }
    }

    /// <summary>
    /// One section, start to finish: the harness, the module stack, the seated
    /// owners, the seeds, the outfit save, the run and the lines. The module is
    /// closed in the `finally` for the reason Q515's run gives — `Initialise`
    /// starts the 500 ms navigation poll (191-195) and the harness's disposal
    /// does not reach it, so a section that throws would leave the timer firing
    /// against a scene the run has already left; `Close` is null-safe and
    /// idempotent (253-261).
    /// </summary>
    private static void RunBotCriSection(
        StringBuilder sb, BotCriClock clock, bool yengine, BotCriCase c)
    {
        using var h = new SchedulerHarness(c.Configure, withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Prim.OwnerID = c.PrimOwner;

        var bots = new BotManagerModule();
        try
        {
            if (c.NpcModule)
            {
                SceneHelpers.SetupSceneModules(h.Scene, h.Config,
                    new AvatarFactoryModule(), new UserManagementModule(), new AttachmentsModule(),
                    new NPCModule(), new BasicInventoryAccessModule(), bots, new ChatModule());
                Require(
                    h.Scene.RequestModuleInterface<INPCModule>() != null,
                    "the " + c.Section + " section registered the NPC module and it does not resolve");
            }
            else
            {
                SceneHelpers.SetupSceneModules(h.Scene, h.Config,
                    new UserManagementModule(), new AttachmentsModule(), bots, new ChatModule());
            }
            Require(
                h.Scene.RequestModuleInterface<IBotManager>() != null,
                "the " + c.Section + " section resolved no IBotManager");

            foreach (UUID id in c.Seated)
            {
                var presence = SceneHelpers.AddScenePresence(h.Scene, id);
                Require(
                    presence != null && !presence.IsChildAgent,
                    "the " + c.Section + " section seated " + id + " and it is not a root presence");
            }

            foreach (BotCriSeed seed in c.Seeds)
            {
                UUID respawned = bots.RespawnBot(
                    h.Scene, seed.Key, seed.First, seed.Last, seed.At, UUID.Zero, seed.Owner,
                    out string reason);
                Require(
                    respawned == seed.Key && reason == null,
                    "the " + c.Section + " section's seed did not come back under its key: "
                        + respawned + (reason is null ? "" : " " + reason));
                Require(
                    h.Scene.GetScenePresence(seed.Key) != null,
                    "the " + c.Section + " section's seed holds no presence");
            }

            if (!c.OutfitName.Equals("", StringComparison.Ordinal))
            {
                bots.SaveOutfitToDatabase(c.OutfitOwner, c.OutfitName, out string saved);
                Require(saved == null, "the " + c.Section + " section's outfit save refused: " + saved);
            }

            // The load pipeline on the moving clock first, then the freeze: the
            // order Base64's run and CodecBinding's drive both keep, and the one
            // a cold freeze breaks. Frozen from before its first load, this run's
            // first section never brought a script up at all — the harness's own
            // diagnose read `allScripts=0 interpreter=none runState=(no
            // interpreter)` — while both of those warm the pipeline with one idle
            // script on the real clock before they flip. The idle script says
            // nothing and the section's own lines are what the recording carries.
            clock.Frozen = false;
            UUID warm = h.RezScript("default { state_entry() { } }");
            Require(
                h.PumpUntil(() => h.RunStateOf(warm) == "Waiting", Cap),
                "the " + c.Section + " section's warm-up script never loaded: " + h.Diagnose(warm));
            clock.Now = (ulong)Environment.TickCount64;
            clock.Frozen = true;

            Line(sb, "section " + c.Section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "chat-throttle off");
            Line(sb, "bot-manager yes");
            Line(sb, "npc-module " + (c.NpcModule ? "yes" : "no"));
            Line(sb, "prim-owner " + h.Prim.OwnerID);
            Line(sb, "seated " + (c.Seated.Length == 0
                ? "none"
                : string.Join(",", c.Seated.Select(id => id.ToString()))));
            Line(sb, "seeds " + (c.Seeds.Length == 0
                ? "none"
                : string.Join(",", c.Seeds.Select(seed => seed.Key.ToString()))));

            UUID item = h.RezScript(c.Script, c.Asset, c.Item);
            UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
            Require(carried == c.Asset, $"the item's asset is {carried}, not this section's {c.Asset}");
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(c.Script))));
            Line(sb, "asset " + carried.ToString());
            Line(sb, "item " + item.ToString());
            Require(item == c.Item, "the rez answered " + item + ", not this section's item");

            var tap = new EventTap(h, item);
            int says = BotCriSays(c.Script);
            BotCriToFirstPause(h, tap, item, says, c.Section);
            string wake = BotCriWake(h, item);
            Require(
                wake == c.Wake,
                "the " + c.Section + " section's first pause is " + wake + " ms, not " + c.Wake);
            if (wake != "none")
                BotCriToWaiting(h, tap, item, clock, c.Section);
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(item);
            Require(
                h.RunStateOf(item) == "Waiting",
                "the " + c.Section + " script is " + h.RunStateOf(item) + ", not Waiting");
            Require(
                BotCriChannelSays(h) == says,
                "the " + c.Section + " script said " + BotCriChannelSays(h)
                    + " channel-0 lines, not " + says);

            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "wake " + wake);
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + status);
            Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
            Line(sb, "queue " + tap.Queue().Count);

            // The session's own state, which is the evidence a script's lines
            // cannot carry: a drawn key, the record's fields, and the presence
            // the remove door deletes.
            List<UUID> all = bots.GetAllBots();
            Line(sb, "session " + all.Count.ToString(CultureInfo.InvariantCulture));
            UUID created = c.Creates
                ? all.FirstOrDefault(id => !c.Seeds.Any(seed => seed.Key == id))
                : UUID.Zero;
            BotCriCreatedLines(sb, h, bots, c, created);
            foreach (BotCriSeed seed in c.Seeds)
                Line(sb, "seed-presence " + seed.Key + " "
                    + (h.Scene.GetScenePresence(seed.Key) != null ? "yes" : "no"));
            if (!c.OutfitName.Equals("", StringComparison.Ordinal))
            {
                List<string> names = bots.GetBotOutfitsByOwner(c.OutfitOwner) ?? new List<string>();
                names.Sort(StringComparer.Ordinal);
                Line(sb, "outfits " + c.OutfitOwner + " "
                    + (names.Count == 0 ? "none" : string.Join(",", names)));
                Line(sb, "outfit-key " + BotManagerModule.OutfitKey(c.OutfitOwner, c.OutfitName));
            }

            BotCriVerdict(sb, h, bots, c, created, all);
        }
        finally
        {
            bots.Close();
        }
    }

    /// <summary>
    /// The record of the bot the run created, or the six `none` lines for a
    /// section that created nothing. The reflection is the npc-oracle's
    /// (`tools/npc-oracle/Program.cs` 1506-1518): `BotData` is internal to the
    /// pin's assembly, so the map is read through the non-generic interface and
    /// a field that moved or was renamed stops the run rather than answering null.
    /// </summary>
    private static void BotCriCreatedLines(
        StringBuilder sb, SchedulerHarness h, BotManagerModule bots, BotCriCase c, UUID created)
    {
        Line(sb, "created " + (created == UUID.Zero ? "no" : "yes"));
        if (created == UUID.Zero)
        {
            Line(sb, "created-owner none");
            Line(sb, "created-script-item none");
            Line(sb, "created-path-scripts none");
            Line(sb, "created-presence none");
            Line(sb, "created-name none");
            Line(sb, "created-pos none");
            return;
        }

        object record = BotCriRecordOf(bots, created);
        Require(record != null, "the " + c.Section + " section's created bot holds no session record");
        Line(sb, "created-owner " + BotCriField(record, "OwnerID"));
        Line(sb, "created-script-item " + BotCriField(record, "ScriptItemID"));
        List<UUID> paths = (List<UUID>)BotCriField(record, "PathEventScripts");
        Line(sb, "created-path-scripts "
            + (paths is null ? "none" : paths.Count.ToString(CultureInfo.InvariantCulture)));
        Line(sb, "created-presence " + (h.Scene.GetScenePresence(created) != null ? "yes" : "no"));
        Line(sb, "created-name " + bots.GetBotName(created));
        Line(sb, "created-pos " + BotCriVec(bots.GetBotPosition(created, c.PrimOwner)));
    }

    /// <summary>
    /// What the section claims, asserted against the run before the recording
    /// takes it: the lines the script said by tag, the shouts on the debug
    /// channel and the session's own state. A section whose pin behavior moved
    /// stops here instead of recording a claim the engine did not make.
    /// </summary>
    private static void BotCriVerdict(
        StringBuilder sb, SchedulerHarness h, BotManagerModule bots, BotCriCase c,
        UUID created, List<UUID> all)
    {
        List<string> shouts = BotCriShouts(h);
        switch (c.Section)
        {
            case "empty":
                Require(BotCriSaid(h, "all") == "" && BotCriSaid(h, "my") == "",
                    "the empty session answered lists " + BotCriSaid(h, "all") + " and "
                        + BotCriSaid(h, "my"));
                Require(BotCriSaid(h, "is-bot-null") == "0" && BotCriSaid(h, "is-bot-absent") == "0",
                    "the empty session answers a bot for NULL_KEY or for an absent key");
                Require(
                    BotCriSaid(h, "owner-empty") == "" && BotCriSaid(h, "owner-null") == ""
                        && BotCriSaid(h, "owner-empty-len") == "0",
                    "the unparseable and the zero key did not both answer the empty string");
                Require(
                    BotCriSaid(h, "owner-absent") == UUID.Zero.ToString(),
                    "an id the session does not hold answered " + BotCriSaid(h, "owner-absent")
                        + ", not the all-zeros text");
                Require(
                    BotCriSaid(h, "pos-null") == "<+0,+0,+0>" && BotCriSaid(h, "pos-absent") == "<+0,+0,+0>",
                    "the zero vector is not spelled as the exact renderer writes it");
                Require(
                    BotCriSaid(h, "name-null") == "" && BotCriSaid(h, "name-absent") == "",
                    "the empty name is not empty");
                Require(all.Count == 0, "the empty section's session holds " + all.Count + " bots");
                break;

            case "module-off":
                Require(BotCriSaid(h, "created") == "zero",
                    "the module-off section's create answered " + BotCriSaid(h, "created"));
                Require(
                    shouts.Count == 1 && shouts[0] == BotCriModuleNameOff,
                    "the module-off section shouted " + string.Join(" | ", shouts));
                Require(all.Count == 0, "the module-off section's session holds " + all.Count + " bots");
                break;

            case "create-plain":
            case "create-outfit":
                Require(BotCriSaid(h, "created") == "nonzero",
                    "the " + c.Section + " section's create answered " + BotCriSaid(h, "created"));
                Require(shouts.Count == 0, "the " + c.Section + " section shouted "
                    + string.Join(" | ", shouts));
                Require(all.Count == 1 && all[0] == created,
                    "the " + c.Section + " section's session holds " + all.Count + " bots");
                Require(BotCriSaid(h, "is-bot") == "1", "the created bot is not a bot");
                Require(BotCriSaid(h, "owner") == c.PrimOwner.ToString(),
                    "the created bot's owner is " + BotCriSaid(h, "owner"));
                Require(BotCriSaid(h, "name") == BotCriFirstName + " " + BotCriLastName,
                    "the created bot is named " + BotCriSaid(h, "name"));
                Require(BotCriSaid(h, "pos") == "<+8421376p-16,+8470528p-16,+15728640p-19>",
                    "the created bot's position is " + BotCriSaid(h, "pos"));
                Require(BotCriSaid(h, "all-count") == "1" && BotCriSaid(h, "all-has") == "yes"
                    && BotCriSaid(h, "my-count") == "1" && BotCriSaid(h, "my-has") == "yes",
                    "the created bot's lists answered " + BotCriSaid(h, "all-count") + "/"
                        + BotCriSaid(h, "all-has") + " and " + BotCriSaid(h, "my-count") + "/"
                        + BotCriSaid(h, "my-has"));
                Require(
                    (UUID)BotCriField(BotCriRecordOf(bots, created), "OwnerID") == c.PrimOwner,
                    "the record's owner is not the prim's");
                Require(
                    (UUID)BotCriField(BotCriRecordOf(bots, created), "ScriptItemID") == c.Item,
                    "the record's script item is not the item the drive carried");
                Require(BotCriPathScripts(bots, created) == 1,
                    "the creating script is not registered for the path events");
                if (c.Section == "create-outfit")
                {
                    Require(
                        (bots.GetBotOutfitsByOwner(c.OutfitOwner) ?? new List<string>()).SequenceEqual(
                            new[] { BotCriOutfitName }),
                        "the outfit the section saved is not the one the store holds");
                }

                break;

            case "create-refused":
                Require(BotCriSaid(h, "created") == "zero",
                    "the capped create answered " + BotCriSaid(h, "created"));
                Require(
                    shouts.Count == 1 && shouts[0] == BotCriCapRefusal,
                    "the capped section shouted " + string.Join(" | ", shouts));
                Require(BotCriSaid(h, "is-bot-seed") == "1" && BotCriSaid(h, "all-count") == "1",
                    "the cap section's seed is not the one bot in the session");
                Require(all.Count == 1 && all[0] == BotCriSeedA,
                    "the capped create left a record behind: " + all.Count + " bots");
                break;

            case "identity":
                Require(BotCriSaid(h, "is-bot") == "1" && BotCriSaid(h, "is-bot-absent") == "0"
                    && BotCriSaid(h, "is-bot-null") == "0",
                    "botIsBot answered " + BotCriSaid(h, "is-bot") + "/" + BotCriSaid(h, "is-bot-absent")
                        + "/" + BotCriSaid(h, "is-bot-null"));
                Require(
                    BotCriSaid(h, "owner") == BotCriOwner.ToString()
                        && BotCriSaid(h, "owner-absent") == UUID.Zero.ToString()
                        && BotCriSaid(h, "owner-empty") == "",
                    "botGetOwner answered " + BotCriSaid(h, "owner") + "/"
                        + BotCriSaid(h, "owner-absent") + "/" + BotCriSaid(h, "owner-empty"));
                Require(
                    BotCriSaid(h, "name") == BotCriFirstName + " " + BotCriLastName
                        && BotCriSaid(h, "name-absent") == "" && BotCriSaid(h, "name-null") == "",
                    "botGetName answered " + BotCriSaid(h, "name"));
                Require(
                    BotCriSaid(h, "pos") == "<+8421376p-16,+8470528p-16,+15728640p-19>"
                        && BotCriSaid(h, "pos-absent") == "<+0,+0,+0>"
                        && BotCriSaid(h, "pos-null") == "<+0,+0,+0>",
                    "botGetPos answered " + BotCriSaid(h, "pos"));
                Require(shouts.Count == 0, "the identity section shouted " + string.Join(" | ", shouts));
                break;

            case "not-owner-identity":
                Require(BotCriSaid(h, "is-bot") == "1",
                    "the gated section's botIsBot answered " + BotCriSaid(h, "is-bot"));
                Require(BotCriSaid(h, "owner") == BotCriOwner.ToString(),
                    "the ungated owner read answered " + BotCriSaid(h, "owner")
                        + " from another owner's prim");
                Require(BotCriSaid(h, "name") == BotCriFirstName + " " + BotCriLastName,
                    "the ungated name read answered " + BotCriSaid(h, "name"));
                Require(BotCriSaid(h, "pos") == "<+0,+0,+0>",
                    "the gated position read answered " + BotCriSaid(h, "pos") + " to a caller with no permission");
                Require(BotCriSaid(h, "all-count") == "1" && BotCriSaid(h, "my-count") == "0",
                    "the lists answered " + BotCriSaid(h, "all-count") + "/" + BotCriSaid(h, "my-count"));
                break;

            case "remove-owner":
                Require(BotCriSaid(h, "before-is-bot") == "1"
                    && BotCriSaid(h, "before-name") == BotCriFirstName + " " + BotCriLastName,
                    "the remove-owner section's reads before the call are not the seed's");
                Require(
                    BotCriSaid(h, "after-is-bot") == "0" && BotCriSaid(h, "after-name") == ""
                        && BotCriSaid(h, "after-owner") == UUID.Zero.ToString()
                        && BotCriSaid(h, "after-pos") == "<+0,+0,+0>"
                        && BotCriSaid(h, "after-all") == "" && BotCriSaid(h, "after-my") == "",
                    "the admitted remove left " + BotCriSaid(h, "after-is-bot") + "/"
                        + BotCriSaid(h, "after-name") + "/" + BotCriSaid(h, "after-owner") + "/"
                        + BotCriSaid(h, "after-pos") + "/" + BotCriSaid(h, "after-all") + "/"
                        + BotCriSaid(h, "after-my"));
                Require(all.Count == 0, "the admitted remove left " + all.Count + " records");
                Require(
                    h.Scene.GetScenePresence(BotCriSeedA) == null,
                    "the admitted remove left the seed's presence");
                Require(shouts.Count == 0, "the admitted remove shouted " + string.Join(" | ", shouts));
                break;

            case "remove-other":
                Require(
                    BotCriSaid(h, "after-is-bot") == "1"
                        && BotCriSaid(h, "after-name") == BotCriFirstName + " " + BotCriLastName
                        && BotCriSaid(h, "after-owner") == BotCriOwner.ToString()
                        && BotCriSaid(h, "after-pos") == "<+0,+0,+0>"
                        && BotCriSaid(h, "after-all") == BotCriSeedA.ToString()
                        && BotCriSaid(h, "after-my") == "",
                    "the refused remove changed " + BotCriSaid(h, "after-is-bot") + "/"
                        + BotCriSaid(h, "after-name") + "/" + BotCriSaid(h, "after-owner") + "/"
                        + BotCriSaid(h, "after-pos") + "/" + BotCriSaid(h, "after-all") + "/"
                        + BotCriSaid(h, "after-my"));
                Require(all.Count == 1 && all[0] == BotCriSeedA,
                    "the refused remove took " + all.Count + " records");
                Require(
                    h.Scene.GetScenePresence(BotCriSeedA) != null,
                    "the refused remove deleted the seed's presence");
                Require(shouts.Count == 0, "the refused remove shouted " + string.Join(" | ", shouts));
                break;

            case "change-owner":
                Require(
                    shouts.Count == 1 && shouts[0] == BotCriNotImplemented,
                    "the change-owner section shouted " + string.Join(" | ", shouts));
                Require(
                    BotCriSaid(h, "before-owner") == BotCriOwner.ToString()
                        && BotCriSaid(h, "after-owner") == BotCriOwner.ToString()
                        && BotCriSaid(h, "after-is-bot") == "1"
                        && BotCriSaid(h, "after-my-count") == "1",
                    "the refused change moved the record: " + BotCriSaid(h, "before-owner") + "/"
                        + BotCriSaid(h, "after-owner") + "/" + BotCriSaid(h, "after-is-bot") + "/"
                        + BotCriSaid(h, "after-my-count"));
                Require(all.Count == 1, "the refused change left " + all.Count + " records");
                break;

            case "lists":
                Require(
                    BotCriSaid(h, "all") == string.Join(",", new[] { BotCriSeedA, BotCriSeedB, BotCriSeedC }),
                    "the region list answered " + BotCriSaid(h, "all"));
                Require(
                    BotCriSaid(h, "my") == string.Join(",", new[] { BotCriSeedA, BotCriSeedB }),
                    "the owner's list answered " + BotCriSaid(h, "my"));
                Require(BotCriSaid(h, "all-count") == "3" && BotCriSaid(h, "my-count") == "2",
                    "the counts answered " + BotCriSaid(h, "all-count") + "/" + BotCriSaid(h, "my-count"));
                Require(all.Count == 3, "the lists section's session holds " + all.Count + " bots");
                break;

            default:
                throw new InvalidOperationException("the section " + c.Section + " has no verdict");
        }
    }

    // ── The run's helpers ────────────────────────────────────────────────────

    /// <summary>
    /// Pump until the script parks in its first pause or settles with every line
    /// said. The frozen clock holds a sleeper, so a section whose run pauses —
    /// the create, the remove — stops here and the wake is read off it.
    /// </summary>
    private static void BotCriToFirstPause(SchedulerHarness h, EventTap tap, UUID item, int says, string what)
    {
        if (!tap.PumpUntil(() =>
            {
                string state = h.RunStateOf(item);
                return state == "Sleeping" || (state == "Waiting" && BotCriChannelSays(h) >= says);
            }, Cap))
        {
            throw new InvalidOperationException(
                "the " + what + " section never paused or settled: " + h.Diagnose(item)
                + DiagnoseLoader(h.Loader, item));
        }
    }

    /// <summary>
    /// Advance the frozen clock until the script settles, through however many
    /// pauses its rest carries — the notecard run's loop, which the sleeps set's
    /// comment explains: the frozen clock wakes a sleeper only when a pass finds
    /// its wake due, and `PumpUntil` returns without a pass while its condition
    /// already holds.
    /// </summary>
    private static void BotCriToWaiting(
        SchedulerHarness h, EventTap tap, UUID item, BotCriClock clock, string what)
    {
        for (int round = 0; round < 12; round++)
        {
            if (h.RunStateOf(item) == "Waiting") return;
            clock.Now += 1000;
            tap.Pass();
            if (!tap.PumpUntil(
                    () => h.RunStateOf(item) == "Waiting" || h.RunStateOf(item) == "Sleeping", Cap))
                throw new InvalidOperationException(
                    "the " + what + " section never settled: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        }

        throw new InvalidOperationException("the " + what + " section never settled: " + h.RunStateOf(item));
    }

    /// <summary>
    /// The pause the script is asleep on: the milliseconds from the frozen now to
    /// its `NextWakeup`, or `none` when it is not asleep. The sleeps set's
    /// reading, and exact because the clock is frozen.
    /// </summary>
    private static string BotCriWake(SchedulerHarness h, UUID item)
    {
        if (h.RunStateOf(item) != "Sleeping") return "none";
        var state = (RuntimeState)h.StateOf(item);
        return (state.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture);
    }

    /// <summary>The value one `tag=` said line carries, or null when the section said no such line.</summary>
    private static string BotCriSaid(SchedulerHarness h, string tag)
    {
        string prefix = tag + "=";
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel == 0 && message.StartsWith(prefix, StringComparison.Ordinal))
                return message.Substring(prefix.Length);
        }

        return null;
    }

    /// <summary>The DEBUG_CHANNEL lines the run's `ShoutError` calls made, in order.</summary>
    private static List<string> BotCriShouts(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == DebugChannel).Select(s => s.Message).ToList();

    /// <summary>
    /// The channel-0 lines the run said. A section's script says `says` of them
    /// and a refusal shouts on the debug channel beside them, so the count the
    /// pump waits for is this one and not the harness's whole list.
    /// </summary>
    private static int BotCriChannelSays(SchedulerHarness h)
        => h.SaidOn.Count(s => s.Channel == 0);

    /// <summary>A position in the recording's form, compared as text and not through the struct's equality.</summary>
    private static string BotCriVec(Vector3 value) =>
        BotCriNumber(value.X) + " " + BotCriNumber(value.Y) + " " + BotCriNumber(value.Z);

    private static string BotCriNumber(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>The pin's non-public instance field of the session.</summary>
    private static object BotCriPrivateField(object target, string name)
    {
        FieldInfo field = target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException($"the pin's {name} field moved or was renamed");
        return field.GetValue(target);
    }

    /// <summary>
    /// The `BotData` the pin's session holds for one bot, or null. `BotData` is
    /// internal to the pin's assembly, so the map is read through the
    /// non-generic interface.
    /// </summary>
    private static object BotCriRecordOf(BotManagerModule bots, UUID botId)
    {
        if (BotCriPrivateField(bots, "m_bots") is not System.Collections.IDictionary map)
            throw new InvalidOperationException("the pin's bot map moved or was renamed");
        return map.Contains(botId) ? map[botId] : null;
    }

    /// <summary>One public field of a `BotData`, read by name.</summary>
    private static object BotCriField(object data, string name)
    {
        if (data is null)
            throw new InvalidOperationException("the session holds no record for the bot");
        FieldInfo field = data.GetType().GetField(name);
        if (field is null)
            throw new InvalidOperationException($"the pin's BotData.{name} field moved or was renamed");
        return field.GetValue(data);
    }

    /// <summary>How many scripts the record registers for the path events (1782-1791).</summary>
    private static int BotCriPathScripts(BotManagerModule bots, UUID botId)
    {
        object field = BotCriField(BotCriRecordOf(bots, botId), "PathEventScripts");
        if (field is not List<UUID> paths)
            throw new InvalidOperationException("the pin's BotData.PathEventScripts field moved");
        return paths.Count;
    }
}