// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q617 (P5.14): estate manager delta observations from the pinned estate
// module, permissions gates and client-stack conversions. The row names
// these C# sites; every observation here runs the pin's own code.
//
// The delta cases run the pin's private HandleEstateAccessDeltaRequest
// (EstateManagementModule.cs 812-836) through its worker (ExecDeltaRequests,
// 838 onward) and the idle flush (866-907): the request queues, the worker
// gates and commits, and the flush sends what the pin sends — the alert at
// once (931, 1208, 1219) and the SendEstateList reply (886-889) with the
// live list at flush time. The client is a DispatchProxy recording
// IClientAPI; the estate data service is a DispatchProxy stub, because the
// flush's StoreEstateSettings (871) reaches Scene.EstateDataService, which
// throws "No IEstateDataService available." (Scene.cs 578-592) with nothing
// registered. The worker loop reads Scene.IsRunning; the test scene never
// starts its update loop, so the private field is set directly, and the
// completion signal is the module's own runnigDeltaExec flag (834, 901-906),
// polled after every case.
//
// Three worlds. An empty config is the permissions module's enforcement:
// `serverside_object_permissions` defaults true (PermissionsModule.cs 158),
// so the bypass flag Initialise assigns comes out false, as the Q616 gate
// rows already show. A `serverside_object_permissions=false` config is the
// bypass the field initialiser (81) names but Initialise replaces. The
// no-module world registers no permissions module at all, where
// Scene.Permissions finds no handler and answers true for everyone
// (Scene.Permissions.cs 867-880, 911-924, 926-938).
//
// The gate rows run Scene.Permissions.CanIssueEstateCommand — the same call
// the LLClientView case (11149, ownerCommand false, the silent drop) and the
// worker's owner-only gate (1206, ownerCommand true, the alert) make. The
// loop recheck (927-933) asks IsAdministrator and IsEstateManager, the same
// module handlers behind the outer gate, and cannot fail alone in any of the
// three modes (docs/found/Q617.md), so the rows record the two gate calls
// the pin actually makes at the delta's doors.
//
// The uuid260 and convert260 rows run the conversions the LLClientView case
// performs on the parameter fields (11150-11151: `Convert.ToInt16` and the
// `UUID(string)` constructor), and the param-bytes rows run the forms
// `SendEstateList` writes with: `Utils.StringToBytes` (6521, 6530-6553) and
// `UUID.GetBytes()` (6555-6560), on the assemblies the pin links
// (UtopiaSkye.OpenMetaverse 1.2.9).
//
// The estate-list and codex rows run the reply itself rather than its parts:
// the pin's own `LLClientView.SendEstateList` (6501-6567) on a real client
// view over a `TestLLUDPServer` that records what it is given to send — the
// harness the pin's own `EstateExperienceReplyTests.SendThroughClientView`
// builds, whose socket it never starts. The rows are the empty list, one id,
// the 63-id batch, the 64-id split and the 127-id three-batch loop on the
// manager code the flush passes (889), then the four codex bits and the two
// combinations that pick which of the four count blocks carries the id count.
// Each packet records the parameter blocks, the method bytes, the invoice,
// the agent, the throttle category and the reliable flag as the pin wrote
// them, so the reply's shape is measured on the pin's packet and not rebuilt
// here.
//
// The ban rows (Q618, P5.15) run the estate module's ban add (1067-1157)
// and ban remove (1159-1200) branches the same way, in the three worlds
// plus a fourth: `region_manager_is_god=true` makes the enforcing world's
// fold answer the manager an administrator (PermissionsModule.cs 164-165,
// 617-631), which is the one target read the ban add's first branch turns
// on. Each row seeds the estate — owner, the one manager, the ban list, the
// access list and the two stored deny bits — and records the alerts, the
// flush's sends (SendEstateList for the allow list, SendBannedUserList for
// the ban list, each with the arguments the flush passed, unfiltered), the
// stored lists, and the live ban and access lists after the flush. The
// handler's own rows stamp `Util.UnixTimeSinceEpoch()` (1132), which no
// recording pins, so the ban-list forms exclude the stamp. The `ban-list`
// packet rows run the pin's own `LLClientView.SendBannedUserList`
// (6621-6633) over the same recording client view: the zero-id drop, and
// the batch the filtered list feeds.
//
// The presence rows run the send-home leg on real presences: each case adds
// the target through `SceneHelpers.AddScenePresence` — the pin's own login
// harness — and bans it. The first case runs with no entity transfer module,
// so `Scene.TeleportClientHome` (3854-3866) answers its no-module sentence
// and false, and the handler kicks (1147) and closes (1148-1149); the
// recording client overrides the virtual `Kick` (590) and counts the
// `OnConnectionClosed` the real `Close` (1108-1113) fires. The later cases
// register a recording `IEntityTransferModule` stub and re-run the scene's
// public `SetModuleInterfaces` (1694-1708, the module assigned at 1704), so
// the handler's `TeleportClientHome` reaches a module whose `TeleportHome`
// the case answers: true records the queued teleport, false runs the kick
// and close, and a child agent — the raw `IsChildAgent` flag (1001) flipped
// after the login — is left (1141).
//
// The allow rows (Q619, P5.16a) run the estate module's user add (960-993)
// and user remove (995-1013) branches through the same handler, worker and
// flush, on the same seed harness the ban rows use — which Q619 renames
// `RunSeededDelta`, because the two branches share it whole and a method
// named for one would read as a mistake on the other's rows. Neither allow
// branch reads a permission of its own, so what the rows record is where the
// worker's recheck (927-933) stands the actor and what the branches commit:
// the cap's alert at 500 seeded ids and the 499-id add that commits the
// 500th, the zero-id skip (`EstateSettings.cs` 326-327), the duplicate the
// `!Contains` test (328-329) turns into a no-op that still queues, the ban
// rows `RemoveBan` (448-452) takes with the add and takes every one of, the
// miss `RemoveEstateUser` (333-336) answers silently, the reply bit (919) on
// each branch, both bits in one delta, and the allow-and-ban combination
// whose two branches undo each other in the pin's order (987 against 1134).
// A sixth scene carries the grid-god rows: `allow_grid_gods=true` (157)
// turns on `IsGridAdministrator`'s presence-and-account read (648-656), the
// scene has no presence for the actor, and the account arm is reached through
// a stub set on `Scene.m_UserAccountService` directly — the registry cannot
// be steered, because `SceneHelpers` adds its connector to the scene before
// this constructor runs and `RegisterModuleInterface` does not replace an
// interface already registered (`SceneBase.cs` 407-419).
//
// generate writes fixtures/estate-delta/{cases.txt,digest.txt,revision.txt};
// verify recomputes and compares. The culture is pinned to en-US, as the
// region-write oracle pins it.

using System.Globalization;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

public static class Program
{
    static readonly UUID RegionId = UUID.Parse("00000000-0000-0000-0000-000000000074");
    static readonly UUID OwnerId = UUID.Parse("00000000-0000-0000-0000-00000000002a");
    static readonly UUID ManagerId = UUID.Parse("00000000-0000-0000-0000-00000000002b");
    static readonly UUID StrangerId = UUID.Parse("00000000-0000-0000-0000-00000000002c");
    static readonly UUID AddedId = UUID.Parse("00000000-0000-0000-0000-00000000002d");
    static readonly UUID InvoiceId = UUID.Parse("00000000-0000-0000-0000-000000000077");

    // The reply rows' client: the agent and the circuit session the pin's
    // SendEstateList writes into AgentData (6518-6519), the circuit code the
    // harness gives it, and the estate id the flush passes (889).
    static readonly UUID ReplyAgentId = UUID.Parse("00000000-0000-0000-0000-00000000002e");
    static readonly UUID ReplySessionId = UUID.Parse("00000000-0000-0000-0000-00000000002f");
    const uint ReplyCircuitCode = 742261;
    const uint ReplyEstateId = 120;
    // The seeded words the reply rows' ids come from, the spelling the
    // full-list cases seed their managers with (0x100 upward).
    const int ReplyIdSeed = 0x100;
    const int ReplyBitIdSeed = 0x200;
    // The ban rows' seeds (0x300 upward) and the presence rows' targets:
    // one per case, so a closed presence never meets the next case's
    // lookup. Both clear of the fixed ids and the reply seeds.
    const int BanIdSeed = 0x300;
    static readonly UUID BanTargetA = UUID.Parse("00000000-0000-0000-0000-000000000030");
    static readonly UUID BanTargetB = UUID.Parse("00000000-0000-0000-0000-000000000031");
    static readonly UUID BanTargetC = UUID.Parse("00000000-0000-0000-0000-000000000032");
    static readonly UUID BanTargetD = UUID.Parse("00000000-0000-0000-0000-000000000033");
    // The allow rows' seed word (Q619, 0x400 upward) and the grid-god actor:
    // the one id the account stub answers a level for, clear of every fixed
    // id and of the 0x100, 0x200 and 0x300 runs.
    static readonly UUID GridGodId = UUID.Parse("00000000-0000-0000-0000-000000000034");
    const int AccessIdSeed = 0x400;
    // The group rows' seed word (Q620, 0x600 upward), clear of the 0x100, 0x200,
    // 0x300 and 0x400 runs — the last of which ends at 0x5f3, the 500th allow
    // seed. 62 leaves one slot under `Constants.EstateAccessLimits.AllowedGroups`
    // (Constants.cs 102, the literal 63) and 63 is the cap itself, so the two
    // cap seeds are the run's two ends and the boundary row's target is the word
    // past the 62-run, which keeps the committed list one uniform run.
    const int GroupIdSeed = 0x600;
    // The experience rows' three seed words (Q720), clear of the 0x100, 0x200,
    // 0x300, 0x400 and 0x600 runs - the last of which ends at 0x63e, the 63rd
    // group seed. The delta rows' runs are all three from the first, so a case
    // that seeds two lists with the same word seeds them with the same ids; the
    // reply rows give each of the three its own word, because one packet carries
    // all three runs and the replay must be able to tell them apart. 7 leaves one
    // slot under `Constants.EstateAccessLimits.AllowedExperiences` (Constants.cs
    // 105) and `.KeyExperiences` (106), both 8, so the two cap seeds are the run's
    // two ends and `seeded-experience-next` is the word past the 7-run.
    const int ExperienceIdSeed = 0x700;
    const int ExperienceBlockedSeed = 0x700;
    const int ExperienceKeySeed = 0x800;
    const int ExperienceAllowedSeed = 0x900;

    // The experience delta's bits (`EstateManagementModule.cs` 1407-1567). They
    // collide numerically with the access worker's own four pairs - 4 and 8 are
    // the allow list there and the key list here, 16 and 32 its group list and
    // this one's allowed list, 64 and 128 its ban list and this one's blocked -
    // and the two never meet, because `LLClientView.cs` 11147 and 11156 are two
    // method names over two handlers. Bits 1 and 2 are the all-estates modifier
    // (1369) and 1024 the no-reply bit (1368), as in the access rows.
    const int KeyAdd = 4;
    const int KeyRemove = 8;
    const int AllowedAdd = 16;
    const int AllowedRemove = 32;
    const int BlockedAdd = 64;
    const int BlockedRemove = 128;
    const int OtherEstatesBit = 1;
    const int NoReplyBit = 1024;

    public static int Main(string[] args)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: EstateDeltaOracle generate|verify <fixtures/estate-delta> --revision <sha>");
            return 2;
        }
        string action = args[0];
        string directory = Path.GetFullPath(args[1]);
        string revision = args.Length >= 4 && args[2] == "--revision" ? args[3] : "unknown";
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        var cases = new List<string>
        {
            "# Q617 estate-delta oracle: the pinned estate module's manager delta,",
            "# the permissions gates, the client-stack conversions and the reply",
            "# bytes. en-US culture pinned.",
            $"# pin {revision}",
            $"# roles: owner={OwnerId} manager={ManagerId} stranger={StrangerId} added={AddedId} invoice={InvoiceId} zero={UUID.Zero} reply={ReplyAgentId} reply-session={ReplySessionId} ban-a={BanTargetA} ban-b={BanTargetB} ban-c={BanTargetC} ban-d={BanTargetD} gridgod={GridGodId}",
            "# estate-list ids: `base=<12 hex digits>,count=<n>` names the n ids",
            "# 00000000-0000-0000-0000-<base plus i>, i from 0 - the seeded manager",
            "# words, so a row names a 127-id batch without writing 127 uuids.",
            "# ban rows: seed_bans=none|stranger|stranger-twice|500 seeds the",
            "#   estate's ban list - `none` empty, `stranger` one row the stranger",
            "#   id, `stranger-twice` two rows for that one id, which only",
            "#   `RemoveBan`'s copy-and-remove-every-match loop (448-452) takes both",
            "#   of, `500` the ids 000000000300 upward - every seeded row carries",
            "#   banner=owner, stamp=1000, hosts 0.0.0.0, the shape the store's load",
            "#   writes; `seed_access=none|stranger|499|500` the access list; the",
            "#   deny bits the stored DenyAnonymous/DenyMinors, the two DoDeny factors",
            "#   true (the scene never runs RegionLoaded, 118-124). A result's `bans=`",
            "#   carries the live ban list - four rows or fewer as the raw",
            "#   <banned>by<banner>/<host>/<mask> entries, above four as base=/count=",
            "#   over the ids after the zero-id drop - and `users=` the access list.",
            "#   The handler's own rows stamp the wall clock (1132), which no",
            "#   recording pins, so the forms exclude the stamp.",
            "# access rows (Q619): the same seed fields and the same five result",
            "#   fields, without the two deny bits - neither allow branch reads them.",
            "#   `user=seeded-next` is the word after the 499-id access seed's run",
            "#   (000000000400 plus 499), so that row's add commits the 500th and the",
            "#   list stays the uniform run `users=`'s base names; it carries the",
            "#   reply bit clear because the flush's reply would then write 500 uuids",
            "#   on one line. `users=` takes the estate-list base=/count= form above",
            "#   four ids and the raw uuids at four or fewer. `actor=gridgod` is the",
            "#   id the grid-god world's account stub answers level 200 for - the one",
            "#   actor that reaches the worker's recheck (927-933) through",
            "#   `IsGridAdministrator`'s account arm (654-656).",
            "# group rows (Q620): the seed field is `seed_groups=none|stranger|62|63` -",
            "#   `none` empty, `stranger` the one id the stranger carries, `62` and `63`",
            "#   the runs 000000000600 upward, one slot short of",
            "#   `Constants.EstateAccessLimits.AllowedGroups` (Constants.cs 102) and at it.",
            "#   Neither group branch reads the ban or the access list, so those are reset",
            "#   to empty and not recorded. `user=seeded-group-next` is the word past the",
            "#   62-id run, so that row's add commits the 63rd and the list stays the",
            "#   uniform run `groups=`'s base names. A result carries `alerts=[…]`,",
            "#   `lists=[…]` - one `SendEstateList` per entry of `sendGroups` (848), at",
            "#   `Constants.EstateAccessCodex.AllowedGroups` 2, the ids raw as the delta",
            "#   and access rows carry them - `stored=[groups=…]` (what the flush's",
            "#   `StoreEstateSettings` (871) would write), and `groups=` (the live list",
            "#   after the flush), the last two in the base=/count= form above four ids.",
            "#   The reply is the row's own witness and not a convention: 1043 and 1063",
            "#   write `sendGroups` unconditionally, so a `bits=` carrying 1024 with a",
            "#   group bit still answers with the code-2 list, where the access rows' 1028",
            "#   and 1032 answer with `lists=[]`.",
            "# fan-out rows (Q719): bits 1 and 2 are the do-other-estates modifiers —",
            "#   tested together at 920, carried by no arm of their own — so each row",
            "#   pairs one of them with the allow-add arm (4) and seeds the owner's other",
            "#   estates into the walk (939, 945-949). `estates=none|two|three|full|mixed`",
            "#   names the seeds: `none` nothing past this estate the walk skips",
            "#   (942-943), `two` and `three` ids 1, 2 and 1, 2, 3 the owner holds, `full`",
            "#   id 1 at the 500-id access cap the walk skips silently (978-979) beside id",
            "#   2 under it, `mixed` id 1 the case's manager is seeded into and id 2 the",
            "#   manager is not — the pair the item's proof reads. A result's `stored=[…]`",
            "#   carries every estate the flush changed, this estate's included, in id",
            "#   order: `estate=<id>` is the key `changed` carries (982 for the walk's, 988",
            "#   for this estate's) and the four lists are the flush's StoreEstateSettings",
            "#   (871) columns, the ban stamp excluded as the access and ban rows exclude",
            "#   it. The this estate's own cap (961) gates the whole fan-out, so a row that",
            "#   fills it stores this estate's alert and walks nothing.",
            "# experience rows (Q720): the estate module's second delta worker -",
            "#   execExpDeltaRequests (1312-1571), not the access worker's - over the",
            "#   estate's three Experience lists. The seed fields are `seed_allowed=`,",
            "#   `seed_key=` and `seed_blocked=`, each `none|stranger|7|8`: the two cap",
            "#   seeds are the ends of `Constants.EstateAccessLimits.AllowedExperiences`",
            "#   and `.KeyExperiences` (Constants.cs 105-106), both 8, and the blocked",
            "#   list reuses the allowed cap (EstateSettings.cs 526-529). The runs are",
            "#   the ids 000000000700 upward. `estates=` names the owner's other estates",
            "#   the `doOtherEstates` walk answers from, in Q719's words and carrying the",
            "#   Experience lists: `none`, `two`, `seeded`, `full` and `mixed`. A result's",
            "#   `alerts=` carries the recheck's sentence (1380) and the three add",
            "#   branches' full-list ones (1414, 1467, 1523) - the key branch's names the",
            "#   allowed list, which docs/tranquillity-bugs records as TB459 - `lists=` the",
            "#   flush's `SendEstateExperienceLists` entries (1344-1345), one per",
            "#   requesting client and carrying all three lists at once, `stored=[...]`",
            "#   every estate the flush's StoreEstateSettings (1339) changed, this",
            "#   estate's included, in id order, and the three live lists after the flush.",
            "# experience-list rows (Q720): `SendEstateExperiences`",
            "#   (LLClientView.cs 6567-6619) on the same recording client view as the",
            "#   estate-list rows, over the empty estate, one list, the three lists the",
            "#   pin's own EstateExperienceReplyTests seeds, and the three at their caps.",
            "#   Each case line names its three runs as `base=<12 hex>,count=<n>` under",
            "#   `blocked=`, `key=` and `allowed=` - the three seeds 000000000700,",
            "#   000000000800 and 000000000900, which never overlap - and one line per",
            "#   packet records the estate-list rows' fields, so the reply's order",
            "#   (blocked, trusted, allowed; the counts at blocks 2, 3 and 4; the estate",
            "#   id at block 0 and the literal \"0\" at block 1) is read off the pin's",
            "#   packet and not rebuilt here.",
        };
        World enforce, bypass, nomodule, god, gridgod, presence;
        try
        {
            enforce = new World("enforce");
            bypass = new World("bypass");
            nomodule = new World("nomodule");
            god = new World("enforce-god");
            gridgod = new World("enforce-grid-god");
            presence = new World("enforce");
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"estate-delta: the fixture scene failed: {error}");
            return 1;
        }
        DeltaCases(cases, enforce, bypass, nomodule);
        GateCases(cases, enforce, bypass, nomodule);
        Convert260Cases(cases);
        Uuid260Cases(cases);
        ParamBytesCases(cases);
        EstateListCases(cases);
        BanDeltaCases(cases, enforce, bypass, nomodule);
        GodWorldCases(cases, god);
        BanListCases(cases);
        PresenceCases(cases, presence);
        // The rows go on the end, Q619's before Q620's, so the fixture grows by
        // an append and every line the Q617, Q618 and Q619 rows wrote keeps its
        // text and its place among the observations.
        AccessDeltaCases(cases, enforce, bypass, nomodule);
        GridGodAccessCases(cases, gridgod);
        GroupDeltaCases(cases, enforce, bypass, nomodule);
        FanOutCases(cases, enforce);
        // Q720's rows go on after Q719's, on the same reason the comment above
        // states: the fixture grows by an append and every line the Q617 to Q719
        // rows wrote keeps its text and its place among the observations.
        ExperienceListCases(cases);
        ExperienceDeltaCases(cases, enforce, bypass, nomodule);

        string text = string.Join("\n", cases) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
            .ToLowerInvariant();
        Directory.CreateDirectory(directory);
        string casesPath = Path.Combine(directory, "cases.txt");
        string digestPath = Path.Combine(directory, "digest.txt");
        if (action == "generate")
        {
            File.WriteAllText(casesPath, text, new UTF8Encoding(false));
            File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
            File.WriteAllText(
                Path.Combine(directory, "revision.txt"), revision + "\n", new UTF8Encoding(false));
            Console.WriteLine($"estate-delta: {cases.Count} lines, digest {digest}");
            return 0;
        }
        if (!File.Exists(casesPath) || !File.Exists(digestPath))
        {
            Console.Error.WriteLine($"estate-delta: fixture missing under {directory}");
            return 1;
        }
        string stored = File.ReadAllText(casesPath);
        string storedDigest = File.ReadAllText(digestPath).Trim();
        if (!stored.Equals(text, StringComparison.Ordinal) || storedDigest != digest)
        {
            Console.Error.WriteLine($"estate-delta: fixture differs, expected {digest}");
            string[] expectedLines = text.Split('\n');
            string[] storedLines = stored.Split('\n');
            for (int index = 0; index < Math.Max(expectedLines.Length, storedLines.Length); index++)
            {
                string expectedLine = index < expectedLines.Length ? expectedLines[index] : "<missing>";
                string storedLine = index < storedLines.Length ? storedLines[index] : "<missing>";
                if (!string.Equals(expectedLine, storedLine, StringComparison.Ordinal))
                {
                    Console.Error.WriteLine($"  line {index + 1}:");
                    Console.Error.WriteLine($"    expected: {expectedLine}");
                    Console.Error.WriteLine($"    stored:   {storedLine}");
                    break;
                }
            }
            return 1;
        }
        Console.WriteLine($"estate-delta: {digest} verified");
        return 0;
    }

    /// One region, the real estate module under test and — for two of the
    /// three worlds — the real permissions module behind the gates. The
    /// estate module registers before any case runs; the scene's clients are
    /// none, so every send lands on the recording proxies the cases pass.
    sealed class World
    {
        public Scene Scene { get; }
        public EstateManagementModule Estate { get; }
        public List<string> Alerts { get; } = new();
        public List<string> Lists { get; } = new();
        public List<string> Stored { get; } = new();
        public List<string> StoredLists { get; } = new();
        // The allowed-groups column of the same StoreEstateSettings calls
        // (Q620), kept apart from StoredLists on purpose: that field is the
        // ban and access rows' recorded result and every line it wrote stays
        // as it was, so the group rows read a list of their own and no access
        // or ban row gains a word.
        public List<string> StoredGroups { get; } = new();
        // The per-estate stored rows of the fan-out cases (Q719), kept apart
        // from the three above on the same reason: a fan-out case's flush
        // stores every estate the walk changed, this estate's included, and no
        // Q617-Q620 row sets bits 1 or 2, so no row those items wrote gains a
        // word.
        public List<string> StoredEstates { get; } = new();
        // The owner's other estates the walk answers from (Q719): the id to the
        // EstateSettings the pin's LoadEstateSettings (949) returns for it. The
        // walk dereferences what it loads (951) with no null test, so no case
        // seeds an absent id.
        public Dictionary<int, EstateSettings> OtherEstates { get; } = new();
        // The `SendEstateExperienceLists` entries of the experience rows (Q720),
        // kept apart from Lists on the same reason as StoredExperiences is from
        // Stored below: the second worker never calls SendEstateList or
        // SendBannedUserList, so no Q617-Q620 row gains a word here either.
        public List<string> ExperienceLists { get; } = new();
        // The three Experience columns of the same StoreEstateSettings calls
        // (Q720), one line per estate the flush stored, in the id-then-lists
        // order FanOutStoreText uses. Q719's own form is left alone so no row it
        // wrote changes, and the experience rows read this one.
        public List<string> StoredExperiences { get; } = new();

        readonly FieldInfo mIsRunning;
        readonly FieldInfo runningDeltaExec;
        readonly MethodInfo handler;
        // The second worker's own pairing (Q720): `handleEstateExperienceDelta-
        // Request` (1281-1298) and `runnigExpDeltaExec` (1269). The worker's tail
        // clears `runnigDeltaExec` instead (1569-1570, TB460), so the poll below
        // reads this flag and not the one above.
        readonly MethodInfo experienceHandler;
        readonly FieldInfo runningExpDeltaExec;

        public World(string mode)
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("DeltaFixture", RegionId, 1000, 1000);
            Scene.RegionInfo.EstateSettings.EstateOwner = OwnerId;
            Scene.RegionInfo.EstateSettings.AddEstateManager(ManagerId);

            // The flush's StoreEstateSettings (871) reaches
            // Scene.EstateDataService, which throws with nothing registered.
            var service = RecorderProxy.For<IEstateDataService>((method, args) =>
            {
                switch (method.Name)
                {
                    case "StoreEstateSettings":
                        Stored.Add($"managers={IdList(((EstateSettings)args[0]).EstateManagers)}");
                        StoredLists.Add(
                            $"bans={BanListText(((EstateSettings)args[0]).EstateBans)} " +
                            $"users={AccessListText(((EstateSettings)args[0]).EstateAccess)}");
                        StoredGroups.Add($"groups={AccessListText(((EstateSettings)args[0]).EstateGroups)}");
                        StoredEstates.Add(FanOutStoreText((EstateSettings)args[0]));
                        StoredExperiences.Add(ExperienceStoreText((EstateSettings)args[0]));
                        return null;
                    case "GetEstatesByOwner":
                        // The walk (939) asks for the owner's estates and skips
                        // this one by id (942-943), so the answer carries this
                        // estate's id beside the seeds; an empty seed answers the
                        // walk nothing past the skip, the shape every Q617-Q620
                        // row ran under.
                        return new List<int> { (int)Scene.RegionInfo.EstateSettings.EstateID }
                            .Concat(OtherEstates.Keys).ToList();
                    case "LoadEstateSettings":
                        // 945-949: the walk loads what `changed` does not hold.
                        // An id that is not seeded answers null and the pin
                        // dereferences it at 951, so no case seeds an absent id.
                        return OtherEstates.TryGetValue((int)args[0], out EstateSettings seeded)
                            ? seeded
                            : null;
                    default:
                        return DefaultValue(method);
                }
            });
            Scene.RegisterModuleInterface<IEstateDataService>(service);

            // The grid-god world's account service (Q619). `IsGridAdministrator`'s
            // account arm (PermissionsModule.cs 654-656) reads
            // `Scene.UserAccountService`, which lazily asks
            // `RequestModuleInterface<IUserAccountService>()` and caches the
            // answer in the protected field (`Scene.cs` 344, 731-738). The
            // registry cannot be steered from here: `SceneHelpers` builds a
            // `LocalUserAccountServicesConnector` over the Null storage provider
            // (SceneHelpers.cs 73, 90, 291-301, the provider at 297) and adds it
            // to the scene (193), whose `AddRegion` registers the inner service
            // for the interface (`LocalUserAccountServiceConnector.cs` 121-130,
            // line 128) before this constructor's body runs — and
            // `RegisterModuleInterface` returns without replacing an interface
            // already registered (`SceneBase.cs` 407-419, whose own comment asks
            // "is this the best behaviour?"). So the field is set directly, the
            // way the worker's `m_isRunning` and the module's `runnigDeltaExec`
            // are below. The stub answers level 200 for the grid-god id and null
            // for everyone else, which is what makes the owner, the manager and
            // the stranger fall through to `IsEstateManager` (674-680) and the
            // refusal, and what makes the grid god's own row a route of its own.
            if (mode == "enforce-grid-god")
            {
                var accounts = RecorderProxy.For<IUserAccountService>((method, args) =>
                    method.Name != "GetUserAccount" || args.Length != 2 || args[1] is not UUID id
                        ? DefaultValue(method)
                        : id == GridGodId
                            ? new UserAccount(id) { ScopeID = (UUID)args[0], UserLevel = 200 }
                            : null);
                FieldInfo accountField = typeof(Scene).GetField(
                    "m_UserAccountService", BindingFlags.NonPublic | BindingFlags.Instance)
                    ?? throw new InvalidOperationException("Scene.m_UserAccountService is gone");
                accountField.SetValue(Scene, accounts);
                if (!ReferenceEquals(Scene.UserAccountService, accounts))
                    throw new InvalidOperationException("the account stub did not take");
            }

            if (mode != "nomodule")
            {
                var permissions = new DefaultPermissionsModule();
                permissions.Initialise(Config(mode));
                permissions.AddRegion(Scene);
                if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                    throw new InvalidOperationException("DefaultPermissionsModule did not register");
            }

            var estate = new EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                throw new InvalidOperationException("EstateManagementModule did not register");
            Estate = estate;

            // The worker loop reads Scene.IsRunning (859, 863); the test
            // scene never starts its update loop, so the field is set here.
            mIsRunning = typeof(Scene).GetField("m_isRunning", BindingFlags.NonPublic | BindingFlags.Instance)
                ?? throw new InvalidOperationException("Scene.m_isRunning is gone");
            mIsRunning.SetValue(Scene, true);
            handler = typeof(EstateManagementModule)
                .GetMethod("HandleEstateAccessDeltaRequest", BindingFlags.NonPublic | BindingFlags.Instance)
                ?? throw new InvalidOperationException("HandleEstateAccessDeltaRequest is gone");
            runningDeltaExec = typeof(EstateManagementModule)
                .GetField("runnigDeltaExec", BindingFlags.NonPublic | BindingFlags.Instance)
                ?? throw new InvalidOperationException("runnigDeltaExec is gone");
            experienceHandler = typeof(EstateManagementModule)
                .GetMethod("handleEstateExperienceDeltaRequest",
                    BindingFlags.NonPublic | BindingFlags.Instance)
                ?? throw new InvalidOperationException(
                    "handleEstateExperienceDeltaRequest is gone");
            runningExpDeltaExec = typeof(EstateManagementModule)
                .GetField("runnigExpDeltaExec", BindingFlags.NonPublic | BindingFlags.Instance)
                ?? throw new InvalidOperationException("runnigExpDeltaExec is gone");
        }

        /// The permissions module's config: the empty source is enforcement
        /// (`serverside_object_permissions` defaults true, 158), the false
        /// value is the bypass the console reaches (483), the god key is
        /// enforcement with the estate manager an administrator (164-165,
        /// read under the `Permissions` section the other keys come from), and
        /// the grid-gods key is enforcement with a grid administrator read
        /// that consults the presence or the account service (157, 648-656).
        /// The last leaves `force_grid_gods_only` false, so `region_owner_is_god`
        /// and `region_manager_is_god` stay at their defaults and the owner and
        /// the manager reach the gate through `IsEstateManager` (674-680) and
        /// not through the administrator fold — which is what keeps the grid
        /// god's own row a different route (Q619).
        static IniConfigSource Config(string mode)
        {
            var source = new IniConfigSource();
            if (mode == "bypass")
                source.AddConfig("Permissions").Set("serverside_object_permissions", "false");
            if (mode == "enforce-god")
                source.AddConfig("Permissions").Set("region_manager_is_god", "true");
            if (mode == "enforce-grid-god")
                source.AddConfig("Permissions").Set("allow_grid_gods", "true");
            return source;
        }

        /// The recording client: the agent the worker's gates ask, the active
        /// flag the worker checks before it processes (911-912), and the
        /// sends the delta's doors make — the alert (931, 1071, 1078, 1152,
        /// 1194, 1208, 1219) and the flush's list replies: `SendEstateList`
        /// (881, 889) with the arguments the flush passed, and
        /// `SendBannedUserList` (882) with its raw ban array. The proxy
        /// records arguments only: the packet's shape and the ban list's
        /// zero-id drop belong to `LLClientView` and the `estate-list` and
        /// `ban-list` rows measure them on the pin's own methods.
        public IClientAPI Client(UUID agent) => RecorderProxy.For<IClientAPI>((method, args) =>
        {
            switch (method.Name)
            {
                case "get_AgentId":
                    return agent;
                case "get_IsActive":
                    return true;
                case "SendAlertMessage":
                    Alerts.Add((string)args[0]);
                    return null;
                case "SendEstateList":
                    Lists.Add($"invoice={args[0]} code={args[1]} ids={IdList((UUID[])args[2])} estate={args[3]}");
                    return null;
                case "SendBannedUserList":
                    Lists.Add($"invoice={args[0]} bans={BanListText((EstateBan[])args[1])} estate={args[2]}");
                    return null;
                case "SendEstateExperiences":
                    // `SendEstateExperienceLists` (1305-1310) hands the reply over
                    // in the module's own argument order - allowed, key, blocked -
                    // and the row records it in the wire's order, blocked, key,
                    // allowed, because that is the order the packet carries
                    // (LLClientView.cs 6577, 6596-6614). The three lists are the
                    // arguments and not the packet: the shape belongs to the
                    // `experience-list` rows, which run the pin's own method.
                    ExperienceLists.Add(
                        $"invoice={args[0]} estate={args[4]} "
                        + $"blocked={AccessListText((UUID[])args[3])} "
                        + $"key={AccessListText((UUID[])args[2])} "
                        + $"allowed={AccessListText((UUID[])args[1])}");
                    return null;
                default:
                    return DefaultValue(method);
            }
        });

        /// One delta case: reset the estate and the recording, run the
        /// LLClientView case's outer gate (11149), call the pin's handler,
        /// and read the result after the worker's flush finished. The gate
        /// failure is the silent drop and never reaches the handler; so do
        /// the owner drop (816-817) and the refusals inside the worker
        /// (927-933, 1206-1210, 1214-1221), which the recording shows.
        public string RunDelta(string name, UUID actor, int bits, UUID user, int seed)
        {
            Scene.RegionInfo.EstateSettings.EstateManagers = new[] { ManagerId };
            for (int index = 0; index < seed; index++)
                Scene.RegionInfo.EstateSettings.AddEstateManager(Seeded(index));
            Alerts.Clear();
            Lists.Clear();
            Stored.Clear();
            StoredLists.Clear();

            if (!Scene.Permissions.CanIssueEstateCommand(actor, false))
                return "gate=false";

            var client = Client(actor);
            handler.Invoke(Estate, new object[] { client, InvoiceId, bits, user });
            WaitDelta(name);

            return $"alerts=[{string.Join("|", Alerts)}] lists=[{string.Join("|", Lists)}] " +
                   $"stored=[{string.Join("|", Stored)}] " +
                   $"managers={IdList(Scene.RegionInfo.EstateSettings.EstateManagers)}";
        }

        /// One seeded delta case: reset the estate to the seeded shape —
        /// owner, the one manager, the ban list, the access list, the two
        /// stored deny bits, and the two DoDeny factors back at their
        /// initialisers (307-308; the scene never runs the estate module's
        /// RegionLoaded (118-124), so the factors stay true and the
        /// DenyAnonymous getter (156-159) answers the stored bit alone) —
        /// clear the recordings, run the outer gate and the handler, and read
        /// the result after the worker's flush finished.
        ///
        /// Q618 wrote this for the ban branches and Q619's allow rows reuse
        /// it under its new name: the two branches share the harness, the
        /// estate's seed and the result's five fields, and neither reads
        /// anything the other does not reset. The deny bits are the ban
        /// branches' and the allow rows pass false for both, which is the
        /// shape the estate starts in.
        public string RunSeededDelta(string name, UUID actor, int bits, UUID user,
            UUID[] seedBans, UUID[] seedAccess, bool denyAnonymous, bool denyMinors)
        {
            var estate = Scene.RegionInfo.EstateSettings;
            estate.EstateOwner = OwnerId;
            estate.EstateManagers = new[] { ManagerId };
            estate.EstateBans = seedBans.Select(SeededBan).ToArray();
            estate.EstateAccess = seedAccess;
            estate.DenyAnonymous = denyAnonymous;
            estate.DenyMinors = denyMinors;
            estate.DoDenyAnonymous = true;
            estate.DoDenyMinors = true;
            Alerts.Clear();
            Lists.Clear();
            Stored.Clear();
            StoredLists.Clear();

            if (!Scene.Permissions.CanIssueEstateCommand(actor, false))
                return "gate=false";

            var client = Client(actor);
            handler.Invoke(Estate, new object[] { client, InvoiceId, bits, user });
            WaitDelta(name);

            return $"alerts=[{string.Join("|", Alerts)}] lists=[{string.Join("|", Lists)}] " +
                   $"stored=[{string.Join("|", StoredLists)}] " +
                   $"bans={BanListText(estate.EstateBans)} users={AccessListText(estate.EstateAccess)}";
        }

        /// One group delta case (Q620): the estate reset to the seeded shape the
        /// group branches read — owner, the one manager, the allowed-groups list
        /// — with the ban, the access and the two deny fields back where the
        /// group branches do not read them. Neither branch touches those, so
        /// recording them would say the branch did; the reset is still here
        /// because a case must not inherit the last case's ban or access list.
        /// Clear the recordings, run the outer gate and the handler, and read the
        /// result after the worker's flush finished.
        ///
        /// The result's four fields are the group rows' own: `alerts` (1022),
        /// `lists` — the flush's `sendGroups` entries (848, sent 891-895), one
        /// `SendEstateList` per changed estate at `Constants.EstateAccessCodex-
        /// .AllowedGroups` 2 — `stored` (the same flush's `StoreEstateSettings`
        /// at 871, the groups column) and `groups` (the live list after the
        /// flush, in `AccessListText`'s form). No `bans=`, no `users=`, no deny
        /// bits and no `managers=`: the group branches read none of them.
        public string RunGroupDelta(string name, UUID actor, int bits, UUID user, UUID[] seedGroups)
        {
            var estate = Scene.RegionInfo.EstateSettings;
            estate.EstateOwner = OwnerId;
            estate.EstateManagers = new[] { ManagerId };
            estate.EstateGroups = seedGroups;
            estate.EstateBans = new EstateBan[0];
            estate.EstateAccess = new UUID[0];
            estate.DenyAnonymous = false;
            estate.DenyMinors = false;
            estate.DoDenyAnonymous = true;
            estate.DoDenyMinors = true;
            Alerts.Clear();
            Lists.Clear();
            Stored.Clear();
            StoredLists.Clear();
            StoredGroups.Clear();

            if (!Scene.Permissions.CanIssueEstateCommand(actor, false))
                return "gate=false";

            var client = Client(actor);
            handler.Invoke(Estate, new object[] { client, InvoiceId, bits, user });
            WaitDelta(name);

            return $"alerts=[{string.Join("|", Alerts)}] lists=[{string.Join("|", Lists)}] " +
                   $"stored=[{string.Join("|", StoredGroups)}] " +
                   $"groups={AccessListText(estate.EstateGroups)}";
        }

        /// One experience delta case (Q720): the estate reset to the seeded shape
        /// the six Experience branches read - owner, the one manager, the three
        /// lists - with the ban, the access, the groups and the two deny fields
        /// back where those branches do not read them, so no case inherits the
        /// last case's lists. The owner's other estates are seeded into the walk
        /// for a row carrying one of the two modifier bits (1369, 1384-1405). Clear
        /// every recording, run the outer gate (LLClientView.cs 11157) and the
        /// pin's handler (1281-1299), and read the result after the second
        /// worker's flush finished.
        ///
        /// The result's fields are the experience rows' own: `alerts` (1380, 1414,
        /// 1467, 1523), `lists` - the flush's `sendExperienceLists` entries
        /// (1319, 1435), one `SendEstateExperienceLists` per requesting client
        /// carrying all three lists at once (1305-1310) - `stored`, every estate
        /// the flush's `StoreEstateSettings` (1339) changed, in id order, and the
        /// three live lists after the flush. No `bans=`, no `users=`, no
        /// `groups=`, no `managers=` and no deny bits: the six branches read none
        /// of them.
        public string RunExperienceDelta(string name, UUID actor, int bits, UUID user,
            UUID[] seedAllowed, UUID[] seedKey, UUID[] seedBlocked, string estates)
        {
            var estate = Scene.RegionInfo.EstateSettings;
            estate.EstateOwner = OwnerId;
            estate.EstateManagers = new[] { ManagerId };
            estate.AllowedExperiences = seedAllowed;
            estate.KeyExperiences = seedKey;
            estate.BlockedExperiences = seedBlocked;
            estate.EstateBans = new EstateBan[0];
            estate.EstateAccess = new UUID[0];
            estate.EstateGroups = new UUID[0];
            estate.DenyAnonymous = false;
            estate.DenyMinors = false;
            estate.DoDenyAnonymous = true;
            estate.DoDenyMinors = true;
            OtherEstates.Clear();
            foreach ((int id, UUID owner, UUID[] managers, UUID[] allowed, UUID[] key, bool full)
                in ExperienceEstates(estates))
            {
                OtherEstates[id] = new EstateSettings
                {
                    EstateID = (uint)id,
                    EstateOwner = owner,
                    EstateManagers = managers,
                    AllowedExperiences = allowed,
                    KeyExperiences = full ? SeedExperiences("8") : key,
                    BlockedExperiences = new UUID[0],
                    EstateAccess = new UUID[0],
                    EstateGroups = new UUID[0],
                    EstateBans = new EstateBan[0],
                    DenyAnonymous = false,
                    DenyMinors = false,
                };
            }
            Alerts.Clear();
            Lists.Clear();
            ExperienceLists.Clear();
            Stored.Clear();
            StoredLists.Clear();
            StoredGroups.Clear();
            StoredExperiences.Clear();

            if (!Scene.Permissions.CanIssueEstateCommand(actor, false))
                return "gate=false";

            var client = Client(actor);
            experienceHandler.Invoke(Estate, new object[] { client, InvoiceId, bits, user });
            WaitExpDelta(name);

            return $"alerts=[{string.Join("|", Alerts)}] "
                + $"lists=[{string.Join("|", ExperienceLists)}] "
                + $"stored=[{string.Join("|", StoredInIdOrder(StoredExperiences))}] "
                + $"allowed={AccessListText(estate.AllowedExperiences)} "
                + $"key={AccessListText(estate.KeyExperiences)} "
                + $"blocked={AccessListText(estate.BlockedExperiences)}";
        }

        /// One fan-out case (Q719): the this estate reset to the seeded shape the
        /// allow branch reads, the owner's other estates seeded into the walk,
        /// every recording cleared, the outer gate and the handler run, and the
        /// result read after the flush finished. The row's `stored=[…]` carries
        /// every estate the flush changed — this estate's and each walked
        /// estate's — in id order, so the two-estate comparison the item's
        /// evidence asks for is one row, and `users=` is the this estate's live
        /// access list after the flush.
        public string RunFanOutDelta(string name, UUID actor, int bits, UUID user,
            UUID[] seedAccess, (int Id, UUID Owner, UUID[] Managers, UUID[] Access, bool Full)[] estates)
        {
            var estate = Scene.RegionInfo.EstateSettings;
            estate.EstateOwner = OwnerId;
            estate.EstateManagers = new[] { ManagerId };
            estate.EstateBans = new EstateBan[0];
            estate.EstateAccess = seedAccess;
            estate.EstateGroups = new UUID[0];
            estate.DenyAnonymous = false;
            estate.DenyMinors = false;
            estate.DoDenyAnonymous = true;
            estate.DoDenyMinors = true;
            OtherEstates.Clear();
            foreach ((int id, UUID owner, UUID[] managers, UUID[] access, bool full) in estates)
            {
                OtherEstates[id] = new EstateSettings
                {
                    EstateID = (uint)id,
                    EstateOwner = owner,
                    EstateManagers = managers,
                    EstateAccess = full ? SeedAccess("500") : access,
                    EstateGroups = new UUID[0],
                    EstateBans = new EstateBan[0],
                    DenyAnonymous = false,
                    DenyMinors = false,
                };
            }
            Alerts.Clear();
            Lists.Clear();
            Stored.Clear();
            StoredLists.Clear();
            StoredGroups.Clear();
            StoredEstates.Clear();

            if (!Scene.Permissions.CanIssueEstateCommand(actor, false))
                return "gate=false";

            var client = Client(actor);
            handler.Invoke(Estate, new object[] { client, InvoiceId, bits, user });
            WaitDelta(name);

            // The flush stores changed.Values, whose order is the pin's
            // dictionary's and not a behaviour; the row reads the estates in id
            // order so the comparison is the rows themselves and not their
            // place among them.
            var stored = StoredEstates
                .OrderBy(line => int.Parse(
                    line.Substring("estate=".Length, line.IndexOf(' ') - "estate=".Length),
                    CultureInfo.InvariantCulture))
                .ToList();
            return $"alerts=[{string.Join("|", Alerts)}] lists=[{string.Join("|", Lists)}] " +
                   $"stored=[{string.Join("|", stored)}] " +
                   $"users={AccessListText(estate.EstateAccess)}";
        }

        /// The send-home leg's reading beside the ban result (Q618): the
        /// target's recording client and the transfer stub's calls after the
        /// delta ran. The client's recordings clear before the delta, so the
        /// login harness's own sends never leak into the row.
        public string RunPresenceDelta(string name, UUID actor, int bits, UUID user,
            RecordingClient target, TransferStub transfer, UUID[] seedBans,
            UUID[] seedAccess, bool denyAnonymous, bool denyMinors)
        {
            target.Kicks.Clear();
            lock (target.TeleportFailedReasons)
                target.TeleportFailedReasons.Clear();
            target.CloseCalls = 0;
            string result = RunSeededDelta(name, actor, bits, user, seedBans, seedAccess,
                denyAnonymous, denyMinors);
            if (result == "gate=false")
                return result;
            ScenePresence presence = Scene.GetScenePresence(user);
            string homes = transfer is null
                ? "no-module"
                : $"[{string.Join("|", transfer.Calls)}]";
            return result +
                   $" teleport-home={homes} kicks=[{string.Join("|", target.Kicks)}] " +
                   $"teleport-failed=[{string.Join("|", target.TeleportFailedReasons)}] " +
                   $"closed={target.CloseCalls} " +
                   $"lifecycle={(presence is null ? "absent" : presence.LifecycleState.ToString())}";
        }

        /// The worker's completion signal: it flushes after its 500 ms idle
        /// TryTake (861) and clears runnigDeltaExec on the way out (901-906).
        /// The flag is set inside the handler call (828-835), so polling it
        /// is the completion signal; a case that never queued (the owner
        /// drop, a gate failure) finds it clear at once.
        void WaitDelta(string name)
        {
            var deadline = DateTime.UtcNow.AddSeconds(20);
            while ((bool)runningDeltaExec.GetValue(Estate) && DateTime.UtcNow < deadline)
                Thread.Sleep(10);
            if ((bool)runningDeltaExec.GetValue(Estate))
                throw new TimeoutException($"delta {name} never finished");
        }

        /// The second worker's completion signal (Q720): `execExpDeltaRequests`
        /// flushes after its 500 ms idle `TryTake` (1330-1332) and clears
        /// `runnigExpDeltaExec` on the way out (1350-1356). The flag is set inside
        /// the handler call (1291-1298), so polling it is the completion signal; a
        /// case that never queued - a gate failure - finds it clear at once. The
        /// flag is the experience worker's own and not `runnigDeltaExec`, which
        /// the worker's tail clears by mistake (1569-1570) and which no row of
        /// this set may read.
        void WaitExpDelta(string name)
        {
            var deadline = DateTime.UtcNow.AddSeconds(20);
            while ((bool)runningExpDeltaExec.GetValue(Estate) && DateTime.UtcNow < deadline)
                Thread.Sleep(10);
            if ((bool)runningExpDeltaExec.GetValue(Estate))
                throw new TimeoutException($"experience delta {name} never finished");
        }
    }

    /// The recording entity transfer stub (Q618): `TeleportHome` records the
    /// target it was asked about and answers the case's flag; every other
    /// member takes the proxy default. The constructor registers it and
    /// re-runs the scene's public `SetModuleInterfaces` (`Scene.cs`
    /// 1694-1708, the module assigned at 1704), the assignment the handler's
    /// `TeleportClientHome` (3854-3866) reads.
    sealed class TransferStub
    {
        public List<UUID> Calls { get; } = new();
        public bool Answer { get; set; } = true;

        public TransferStub(Scene scene)
        {
            IEntityTransferModule module = RecorderProxy.For<IEntityTransferModule>(
                (method, args) =>
                {
                    if (method.Name == "TeleportHome")
                    {
                        Calls.Add((UUID)args[0]);
                        return Answer;
                    }
                    return DefaultValue(method);
                });
            scene.RegisterModuleInterface(module);
            scene.SetModuleInterfaces();
        }
    }

    /// The presence rows' client (Q618): the pin's `TestClient` with the
    /// virtual `Kick` (590) recorded, the `OnConnectionClosed` event the
    /// real `Close` (1108-1113) fires counted, and `TeleportFailedReasons`
    /// (721-728) the inherited `SendTeleportFailed` feeds.
    sealed class RecordingClient : TestClient
    {
        public List<string> Kicks { get; } = new();
        public int CloseCalls { get; set; }

        public RecordingClient(AgentCircuitData data, Scene scene)
            : base(data, scene)
        {
            OnConnectionClosed += _ => CloseCalls++;
        }

        public override void Kick(string message)
        {
            Kicks.Add(message);
            base.Kick(message);
        }
    }

    /// A real `LLClientView` over a `TestLLUDPServer` that records what it is
    /// given to send, built as the pin's own `EstateExperienceReplyTests`
    /// builds it: the server's socket is never started, `SendPacket` only
    /// records, and `CategoriesSent` lines up with `PacketsSent` by index. The
    /// agent and the session are the fixture's, so the recorded `AgentData` is
    /// deterministic; only `TransactionID` is the pin's `UUID.Random()` (6517),
    /// which no observation can pin and the Rust side leaves random too.
    sealed class ReplyClient
    {
        public TestLLUDPServer Server { get; }
        public LLClientView Client { get; }

        readonly List<EstateOwnerMessagePacket> packets = new();

        public ReplyClient()
        {
            var scene = new SceneHelpers().SetupScene("EstateListFixture", RegionId, 1000, 1000);
            Server = new TestLLUDPServer(
                IPAddress.Loopback, 0, 0, new IniConfigSource(), scene.AuthenticateHandler);
            var udpClient = new LLUDPClient(
                Server,
                Server.ThrottleRates,
                Server.Throttle,
                ReplyCircuitCode,
                ReplyAgentId,
                new IPEndPoint(IPAddress.Loopback, 999),
                0,
                0);
            Client = new LLClientView(
                scene,
                Server,
                udpClient,
                new AuthenticateResponse { Authorised = true, LoginInfo = new Login() },
                ReplyAgentId,
                ReplySessionId,
                ReplyCircuitCode);
        }

        /// One call: clear the recording, run the pin's method, and return the
        /// packets it handed the server in order. A send that is not an estate
        /// owner message fails the run rather than disappearing from it.
        public List<EstateOwnerMessagePacket> Send(UUID invoice, int code, UUID[] ids, uint estateId)
        {
            packets.Clear();
            Server.PacketsSent.Clear();
            Server.CategoriesSent.Clear();
            Client.SendEstateList(invoice, code, ids, estateId);
            packets.AddRange(Server.PacketsSent.OfType<EstateOwnerMessagePacket>());
            if (packets.Count != Server.PacketsSent.Count)
            {
                throw new InvalidOperationException(
                    $"SendEstateList handed the server {Server.PacketsSent.Count} packets, "
                    + $"{packets.Count} of them estate owner messages");
            }
            return packets;
        }

        /// One `SendBannedUserList` call (6621-6633): the pin's own zero-id
        /// drop and batch, recorded the way `Send` records `SendEstateList`'s.
        public List<EstateOwnerMessagePacket> SendBanned(UUID invoice, EstateBan[] bans, uint estateId)
        {
            packets.Clear();
            Server.PacketsSent.Clear();
            Server.CategoriesSent.Clear();
            Client.SendBannedUserList(invoice, bans, estateId);
            packets.AddRange(Server.PacketsSent.OfType<EstateOwnerMessagePacket>());
            if (packets.Count != Server.PacketsSent.Count)
            {
                throw new InvalidOperationException(
                    $"SendBannedUserList handed the server {Server.PacketsSent.Count} packets, "
                    + $"{packets.Count} of them estate owner messages");
            }
            return packets;
        }

        /// One `SendEstateExperiences` call (6567-6619, Q720): the three lists in
        /// the module's own argument order - allowed, key, blocked - recorded the
        /// way `Send` records `SendEstateList`'s.
        public List<EstateOwnerMessagePacket> SendExperiences(
            UUID invoice, UUID[] allowed, UUID[] key, UUID[] blocked, uint estateId)
        {
            packets.Clear();
            Server.PacketsSent.Clear();
            Server.CategoriesSent.Clear();
            Client.SendEstateExperiences(invoice, allowed, key, blocked, estateId);
            packets.AddRange(Server.PacketsSent.OfType<EstateOwnerMessagePacket>());
            if (packets.Count != Server.PacketsSent.Count)
            {
                throw new InvalidOperationException(
                    $"SendEstateExperiences handed the server {Server.PacketsSent.Count} packets, "
                    + $"{packets.Count} of them estate owner messages");
            }
            return packets;
        }

        /// The throttle category the packet at `index` went out on (6563).
        public ThrottleOutPacketType Category(int index) => Server.CategoriesSent[index];
    }

    /// The manager add and remove cases (bits 256 and 512, 1212-1261), the
    /// gates' drops, the full list (1214-1221) and the two conversions the
    /// case runs on the fields, in the three worlds.
    static void DeltaCases(List<string> cases, World enforce, World bypass, World nomodule)
    {
        (string World, World Run)[] worlds =
        {
            ("enforce", enforce), ("bypass", bypass), ("nomodule", nomodule),
        };
        foreach ((string world, World run) in worlds)
        {
            cases.Add($"delta {world} owner-adds-new actor=owner bits=256 user=added seed=0 -> {run.RunDelta("owner-adds-new", OwnerId, 256, AddedId, 0)}");
            cases.Add($"delta {world} owner-removes-manager actor=owner bits=512 user=manager seed=0 -> {run.RunDelta("owner-removes-manager", OwnerId, 512, ManagerId, 0)}");
            cases.Add($"delta {world} owner-adds-zero actor=owner bits=256 user=zero seed=0 -> {run.RunDelta("owner-adds-zero", OwnerId, 256, UUID.Zero, 0)}");
            cases.Add($"delta {world} owner-adds-duplicate actor=owner bits=256 user=manager seed=0 -> {run.RunDelta("owner-adds-duplicate", OwnerId, 256, ManagerId, 0)}");
            cases.Add($"delta {world} owner-removes-absent actor=owner bits=512 user=added seed=0 -> {run.RunDelta("owner-removes-absent", OwnerId, 512, AddedId, 0)}");
            cases.Add($"delta {world} owner-both-bits actor=owner bits=768 user=added seed=0 -> {run.RunDelta("owner-both-bits", OwnerId, 768, AddedId, 0)}");
            cases.Add($"delta {world} owner-both-bits-existing actor=owner bits=768 user=manager seed=0 -> {run.RunDelta("owner-both-bits-existing", OwnerId, 768, ManagerId, 0)}");
            cases.Add($"delta {world} owner-no-reply-bit actor=owner bits=1280 user=added seed=0 -> {run.RunDelta("owner-no-reply-bit", OwnerId, 1280, AddedId, 0)}");
            cases.Add($"delta {world} owner-targets-owner actor=owner bits=256 user=owner seed=0 -> {run.RunDelta("owner-targets-owner", OwnerId, 256, OwnerId, 0)}");
            cases.Add($"delta {world} full-list-adds actor=owner bits=256 user=added seed=19 -> {run.RunDelta("full-list-adds", OwnerId, 256, AddedId, 19)}");
            cases.Add($"delta {world} full-list-both-bits actor=owner bits=768 user=manager seed=19 -> {run.RunDelta("full-list-both-bits", OwnerId, 768, ManagerId, 19)}");
        }
        // The actor gates in every world. In the enforcing world the outer
        // gate (11149) drops the stranger and nil before the handler, and
        // the manager passes it but fails the owner-only gate (1206-1210).
        // In bypass the worker's recheck reaches IsGridAdministrator, which
        // returns the bypass value for anyone (641-643), so the stranger
        // commits; nil still dies at the recheck, because IsAdministrator
        // and IsEstateManager each reject the zero id before any bypass
        // (617-619, 674-676) — the divergence docs/found/Q617.md records.
        // The no-module world has no handler for either, and its defaults
        // answer true for everyone, nil included.
        foreach ((string world, World run) in worlds)
        {
            cases.Add($"delta {world} manager-adds actor=manager bits=256 user=added seed=0 -> {run.RunDelta("manager-adds", ManagerId, 256, AddedId, 0)}");
            cases.Add($"delta {world} manager-removes actor=manager bits=512 user=manager seed=0 -> {run.RunDelta("manager-removes", ManagerId, 512, ManagerId, 0)}");
            cases.Add($"delta {world} stranger-adds actor=stranger bits=256 user=added seed=0 -> {run.RunDelta("stranger-adds", StrangerId, 256, AddedId, 0)}");
            cases.Add($"delta {world} nil-adds actor=nil bits=256 user=added seed=0 -> {run.RunDelta("nil-adds", UUID.Zero, 256, AddedId, 0)}");
        }
    }

    /// The two gate calls at the delta's doors, in the three worlds: the
    /// outer gate (`LLClientView.cs` 11149, ownerCommand false) and the
    /// owner-only gate (`EstateManagementModule.cs` 1206, ownerCommand
    /// true). Each world's rows ask in the seeded estate state: the delta
    /// cases leave whatever list their last commit produced, the outer gate
    /// reads the manager list through IsEstateManager (CanIssueEstateCommand,
    /// PermissionsModule.cs 1548-1560), and the Rust replay rebuilds every
    /// gate from the seeded pair, so the reset makes the recording state
    /// what the replay reconstructs. The answers are the same either way
    /// today: the owner-only gate reads only IsEstateOwner, and the manager
    /// rows' membership does not change. The regenerated rows are
    /// byte-identical to the committed fixture.
    static void GateCases(List<string> cases, World enforce, World bypass, World nomodule)
    {
        (string World, World Run)[] worlds =
        {
            ("enforce", enforce), ("bypass", bypass), ("nomodule", nomodule),
        };
        (string Name, UUID Actor)[] actors =
        {
            ("owner", OwnerId), ("manager", ManagerId), ("stranger", StrangerId), ("nil", UUID.Zero),
        };
        foreach ((string world, World run) in worlds)
        {
            run.Scene.RegionInfo.EstateSettings.EstateOwner = OwnerId;
            run.Scene.RegionInfo.EstateSettings.EstateManagers = new[] { ManagerId };
            foreach ((string name, UUID actor) in actors)
            {
                bool outer = run.Scene.Permissions.CanIssueEstateCommand(actor, false);
                bool ownerOnly = run.Scene.Permissions.CanIssueEstateCommand(actor, true);
                cases.Add($"gate {world} {name} outer -> {outer}");
                cases.Add($"gate {world} {name} owner-only -> {ownerOnly}");
            }
        }
    }

    /// The case's parameter 1 (`LLClientView.cs` 11150): `Convert.ToInt16`
    /// on the field. The rows are the conversions the Rust side's i16 rule
    /// mirrors, the manager bits included.
    static void Convert260Cases(List<string> cases)
    {
        foreach (string text in new[]
        {
            "0", "256", "512", "768", "1024", "1280", "-1", "32767", "-32768",
            "32768", "40000", "abc", "", "256.5", " 256 ", "5-",
        })
        {
            string outcome;
            try
            {
                outcome = Convert.ToInt16(text).ToString(CultureInfo.InvariantCulture);
            }
            catch (Exception)
            {
                outcome = "throws";
            }
            cases.Add($"convert260 int16 '{text}' -> {outcome}");
        }
    }

    /// The case's parameter 2 (`LLClientView.cs` 11151): the `UUID(string)`
    /// constructor. Leading ASCII spaces skip, the hyphenated 36 and the
    /// flat 32 spellings build, a tail is ignored, and everything else
    /// throws — the spellings the Rust constructor table replays.
    static void Uuid260Cases(List<string> cases)
    {
        (string Label, string Text)[] rows =
        {
            ("hyphenated", "00000000-0000-0000-0000-00000000002b"),
            ("flat", "0000000000000000000000000000002b"),
            ("leading-spaces", "  00000000-0000-0000-0000-00000000002b"),
            ("tail-ignored", "00000000-0000-0000-0000-00000000002bextra"),
            ("empty", ""),
            ("short-hyphenated", "00000000-0000-0000-0000-00000000002"),
            ("interior-space", "00000000 0000-0000-0000-00000000002b"),
            ("tab", "00000000-0000-0000-0000\t00000000002b"),
            ("braces", "{00000000-0000-0000-0000-00000000002b}"),
            ("urn", "urn:uuid:00000000-0000-0000-0000-00000000002b"),
            // The NUL prefix, spelled without an escape: C#'s `\0` reading
            // beside the digits that follow is exactly the corruption the
            // flat spelling must not carry.
            ("leading-nul", ((char)0).ToString() + "0000000000000000000000000000002b"),
            ("misplaced-dash", "000000000000-0000-0000-0000-00000000002b"),
            ("thirty-three-flat", "0000000000000000000000000000002b3"),
        };
        foreach ((string label, string text) in rows)
        {
            string outcome;
            try
            {
                outcome = new UUID(text).ToString();
            }
            catch (Exception)
            {
                outcome = "throws";
            }
            cases.Add($"uuid260 {label} '{Escape(text)}' -> {outcome}");
        }
    }

    /// The reply's bytes (`LLClientView.SendEstateList`): `Utils.StringToBytes`
    /// on the texts the method and the count parameters carry (6521,
    /// 6530-6553) — the one-argument form appends one NUL terminator to the
    /// non-empty text and leaves the empty field empty, the rule the probe
    /// measured on the assembly and these rows record — and `UUID.GetBytes()`
    /// (6555-6560), the raw 16 bytes the id blocks carry, on the fixed ids
    /// and the shapes the Rust builder's byte order claim rests on.
    static void ParamBytesCases(List<string> cases)
    {
        foreach (string text in new[] { "", "setaccess", "0", "8", "120", "63", "1024", "-1" })
            cases.Add($"param-bytes string '{text}' -> {Convert.ToHexString(Utils.StringToBytes(text))}");
        foreach (string text in new[]
        {
            "00000000-0000-0000-0000-00000000002a",
            "00000000-0000-0000-0000-00000000002b",
            "0000000000000000000000000000002d",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "00000000-0000-0000-0000-000000000000",
            "0e57a7e0-0000-4000-8000-000000000001",
        })
            cases.Add($"param-bytes uuid '{text}' -> {Convert.ToHexString(new UUID(text).GetBytes())}");
    }

    /// The reply's own shape, run on the pin's method rather than rebuilt
    /// from its parts: the four codex values the flush passes (881, 889, 894)
    /// read off the assembly, then the five list shapes on the manager code
    /// and the four bits with the two combinations. Each row is one
    /// `SendEstateList` call and the packets the pin handed the server for it.
    static void EstateListCases(List<string> cases)
    {
        int allow = (int)Constants.EstateAccessCodex.AllowedAccess;
        int groups = (int)Constants.EstateAccessCodex.AllowedGroups;
        int bans = (int)Constants.EstateAccessCodex.EstateBans;
        int managers = (int)Constants.EstateAccessCodex.EstateManagers;
        foreach ((string name, int code) in new[]
        {
            ("AllowedAccess", allow),
            ("AllowedGroups", groups),
            ("EstateBans", bans),
            ("EstateManagers", managers),
        })
        {
            cases.Add($"codex {name} -> {code}");
        }

        var reply = new ReplyClient();
        // The shapes: the empty list the `do` runs once for (6507-6564), one
        // id, the 63 the batch takes whole, the 64 that splits into 63 and 1,
        // and the 127 that runs the loop three times.
        foreach ((string shape, int count) in new[]
        {
            ("empty", 0),
            ("one", 1),
            ("batch63", 63),
            ("split64", 64),
            ("loop127", 127),
        })
        {
            EstateListRows(cases, reply, shape, managers, ReplyIdSeed, count);
        }
        // The bits: which of the four count blocks carries the id count and
        // which three carry "0" (6533-6553), on their own and in the two
        // combinations a reply can carry more than one of.
        foreach ((string shape, int code) in new[]
        {
            ("allow-bit", allow),
            ("groups-bit", groups),
            ("bans-bit", bans),
            ("managers-bit", managers),
            ("allow-and-managers", allow | managers),
            ("all-four-bits", allow | groups | bans | managers),
        })
        {
            EstateListRows(cases, reply, shape, code, ReplyBitIdSeed, 1);
        }
    }

    /// One shape: seed the ids from the word the row names, run the pin's
    /// method, and record the row's inputs and every packet it produced. The
    /// packet's fields are the ones the Rust reply builder writes — the agent
    /// and the echoed invoice, the method bytes, the throttle category and the
    /// reliable flag the circuit copies — and the parameter blocks in order,
    /// as hex, the six-block header first and the id blocks after it.
    static void EstateListRows(
        List<string> cases,
        ReplyClient reply,
        string shape,
        int code,
        int seed,
        int count)
    {
        var ids = new UUID[count];
        for (int index = 0; index < count; index++)
            ids[index] = UUID.Parse($"00000000-0000-0000-0000-{(seed + index):x12}");
        List<EstateOwnerMessagePacket> packets = reply.Send(InvoiceId, code, ids, ReplyEstateId);
        cases.Add(
            $"estate-list {shape} code={code} estate={ReplyEstateId} " +
            $"ids=base={seed:x12},count={count} -> packets={packets.Count}");
        for (int index = 0; index < packets.Count; index++)
        {
            EstateOwnerMessagePacket packet = packets[index];
            cases.Add(
                $"estate-list {shape} packet={index} agent={packet.AgentData.AgentID} " +
                $"invoice={packet.MethodData.Invoice} " +
                $"method={Convert.ToHexString(packet.MethodData.Method)} " +
                $"category={reply.Category(index)} reliable={packet.Header.Reliable} " +
                $"blocks={packet.ParamList.Length} " +
                $"params={string.Join(",", packet.ParamList.Select(block => Convert.ToHexString(block.Parameter)))}");
        }
    }

    /// The `setexperience` reply's shapes (Q720): the empty estate, one list and
    /// the three lists the pin's own `EstateExperienceReplyTests` seeds, and the
    /// three at their caps - 8, 8 and 8, the 29 blocks the pin allocates (6582)
    /// and the shape its own test asserts stays inside the MTU in one packet.
    /// There is no batching row and cannot be one: `SendEstateExperiences` never
    /// splits, unlike `SendEstateList`'s 63-id `do`/`while` (6507-6564), and the
    /// viewer replaces all three lists from this one reply (6578-6579).
    static void ExperienceListCases(List<string> cases)
    {
        var reply = new ReplyClient();
        foreach ((string shape, int blocked, int key, int allowed) in new[]
        {
            ("empty", 0, 0, 0),
            ("blocked-only", 2, 0, 0),
            ("key-and-allowed", 0, 1, 3),
            ("all-three", 2, 1, 3),
            ("all-three-full", 8, 8, 8),
        })
        {
            ExperienceListRows(cases, reply, shape, blocked, key, allowed);
        }
    }

    /// One shape: seed the three runs from their own words, run the pin's method
    /// and record the row's inputs and every packet it produced. The record is
    /// `EstateListRows`'s field for field, so the replay reads both the same way.
    static void ExperienceListRows(
        List<string> cases,
        ReplyClient reply,
        string shape,
        int blocked,
        int key,
        int allowed)
    {
        UUID[] blockedIds = ExperienceIds(ExperienceBlockedSeed, blocked);
        UUID[] keyIds = ExperienceIds(ExperienceKeySeed, key);
        UUID[] allowedIds = ExperienceIds(ExperienceAllowedSeed, allowed);
        List<EstateOwnerMessagePacket> packets = reply.SendExperiences(
            InvoiceId, allowedIds, keyIds, blockedIds, ReplyEstateId);
        cases.Add(
            $"experience-list {shape} estate={ReplyEstateId} "
            + $"blocked={ExperienceRunText(ExperienceBlockedSeed, blocked)} "
            + $"key={ExperienceRunText(ExperienceKeySeed, key)} "
            + $"allowed={ExperienceRunText(ExperienceAllowedSeed, allowed)} "
            + $"-> packets={packets.Count}");
        for (int index = 0; index < packets.Count; index++)
        {
            EstateOwnerMessagePacket packet = packets[index];
            cases.Add(
                $"experience-list {shape} packet={index} agent={packet.AgentData.AgentID} "
                + $"invoice={packet.MethodData.Invoice} "
                + $"method={Convert.ToHexString(packet.MethodData.Method)} "
                + $"category={reply.Category(index)} reliable={packet.Header.Reliable} "
                + $"blocks={packet.ParamList.Length} "
                + $"params={string.Join(",", packet.ParamList.Select(block => Convert.ToHexString(block.Parameter)))}");
        }
    }

    /// The ban cases (Q618): the add branch (1067-1157) and the remove
    /// branch (1159-1200) in the three worlds, one row per shape the two
    /// branches carry. The table's fields are the row's seed fields: the
    /// estate each case resets to, in the order `RunSeededDelta` reads them.
    /// The rows the worlds answer differently are the interesting ones —
    /// the administrator read at 1068 (enforce commits the manager target,
    /// bypass and no-module refuse everyone), the recheck at 927-933 (the
    /// stranger's ban dies at the outer gate in enforce and commits in the
    /// other two, the divergence docs/found/Q617.md records) and the nil
    /// target (refused nowhere by the administrator read's own nil rule at
    /// 617-619 in the two module worlds, refused by the no-module world's
    /// default true).
    static void BanDeltaCases(List<string> cases, World enforce, World bypass, World nomodule)
    {
        (string Name, string Actor, int Bits, string User, string SeedBans, string SeedAccess,
            bool DenyAnonymous, bool DenyMinors)[] table =
        {
            ("owner-adds-new", "owner", 64, "stranger", "none", "none", false, false),
            ("owner-adds-duplicate", "owner", 64, "stranger", "stranger", "none", false, false),
            ("owner-adds-full", "owner", 64, "added", "500", "none", false, false),
            ("owner-adds-staff-target", "owner", 64, "manager", "none", "none", false, false),
            ("owner-removes-existing", "owner", 128, "stranger", "stranger", "none", false, false),
            ("owner-removes-absent", "owner", 128, "added", "none", "none", false, false),
            ("owner-adds-with-access", "owner", 64, "stranger", "none", "stranger", false, false),
            ("owner-deny-anonymous-no-access", "owner", 64, "stranger", "none", "none", true, false),
            ("owner-deny-anonymous-with-access", "owner", 64, "stranger", "none", "stranger", true, false),
            ("owner-deny-minors-no-access", "owner", 64, "stranger", "none", "none", false, true),
            ("owner-adds-no-reply", "owner", 1088, "added", "none", "none", false, false),
            ("owner-removes-no-reply", "owner", 1152, "stranger", "none", "none", false, false),
            ("owner-both-bits", "owner", 192, "added", "none", "none", false, false),
            ("manager-adds-ban", "manager", 64, "added", "none", "none", false, false),
            ("ban-and-manager-add", "owner", 320, "added", "none", "none", false, false),
            ("manager-ban-and-manager-add", "manager", 320, "added", "none", "none", false, false),
            ("ban-and-manager-duplicate", "owner", 320, "stranger", "stranger", "none", false, false),
            ("manager-ban-and-manager-duplicate", "manager", 320, "stranger", "stranger", "none", false, false),
            ("owner-adds-nil", "owner", 64, "zero", "none", "none", false, false),
            ("owner-removes-nil", "owner", 128, "zero", "none", "none", false, false),
            ("stranger-adds-ban", "stranger", 64, "added", "none", "none", false, false),
        };
        (string World, World Run)[] worlds =
        {
            ("enforce", enforce), ("bypass", bypass), ("nomodule", nomodule),
        };
        foreach ((string world, World run) in worlds)
        {
            foreach ((string name, string actor, int bits, string user, string seedBans,
                string seedAccess, bool denyAnonymous, bool denyMinors) in table)
            {
                cases.Add(BanRow(world, name, actor, bits, user, seedBans, seedAccess,
                    denyAnonymous, denyMinors,
                    run.RunSeededDelta(name, Actor(actor), bits, Target(user),
                        SeedBans(seedBans), SeedAccess(seedAccess), denyAnonymous, denyMinors)));
            }
        }
    }

    /// The god world's two rows: `region_manager_is_god=true` makes the
    /// enforcing fold answer the estate manager an administrator, so the
    /// ban add's first branch refuses the manager target (1068-1072), while
    /// the stranger control commits — the fold's own manager arm
    /// (`PermissionsModule.cs` 626-629), not the cap or the duplicate.
    static void GodWorldCases(List<string> cases, World god)
    {
        cases.Add(BanRow("enforce-god", "owner-adds-manager-god", "owner", 64, "manager",
            "none", "none", false, false,
            god.RunSeededDelta("owner-adds-manager-god", OwnerId, 64, ManagerId,
                SeedBans("none"), SeedAccess("none"), false, false)));
        cases.Add(BanRow("enforce-god", "owner-adds-stranger-control", "owner", 64, "stranger",
            "none", "none", false, false,
            god.RunSeededDelta("owner-adds-stranger-control", OwnerId, 64, StrangerId,
                SeedBans("none"), SeedAccess("none"), false, false)));
    }

    /// The allow cases (Q619): the add branch (960-993) and the remove
    /// branch (995-1013) in the three gate worlds, through the same handler,
    /// worker, flush and seed harness the ban rows use. Neither branch reads
    /// a permission of its own — that is the difference from the ban add's
    /// administrator read at 1068 — so the table's interest is where the
    /// worker's recheck (927-933) stands the actor and what the two branches
    /// commit: the cap and its alert, the zero-id skip (`EstateSettings.cs`
    /// 326-327) and the duplicate the `!Contains` test (328-329) turns into a
    /// no-op that still queues, the ban rows `RemoveBan` (448-452) takes with
    /// the add and takes every one of, the miss `RemoveEstateUser` (333-336)
    /// answers silently, the reply bit (919) on each branch, both bits in one
    /// delta, and the allow-and-ban combination whose two branches undo each
    /// other in the pin's order (987 against 1134).
    ///
    /// No row sets bits 1 or 2: the other-estates fan-out (920, 935-957) is
    /// Q719's, and the estate data stub answers `GetEstatesByOwner` with an
    /// empty list, so the fan-out has nothing to walk even when asked.
    static void AccessDeltaCases(
        List<string> cases,
        World enforce,
        World bypass,
        World nomodule)
    {
        (string Name, string Actor, int Bits, string User, string SeedBans, string SeedAccess)[] table =
        {
            ("owner-adds-new", "owner", 4, "added", "none", "none"),
            ("owner-adds-duplicate", "owner", 4, "stranger", "none", "stranger"),
            ("owner-adds-zero", "owner", 4, "zero", "none", "none"),
            ("owner-adds-staff-target", "owner", 4, "manager", "none", "none"),
            ("owner-adds-full", "owner", 4, "added", "none", "500"),
            ("owner-adds-at-boundary-no-reply", "owner", 1028, "seeded-next", "none", "499"),
            ("owner-adds-takes-the-ban", "owner", 4, "stranger", "stranger", "none"),
            ("owner-adds-takes-every-ban", "owner", 4, "stranger", "stranger-twice", "none"),
            ("owner-removes-existing", "owner", 8, "stranger", "none", "stranger"),
            ("owner-removes-absent", "owner", 8, "added", "none", "none"),
            ("owner-removes-nil", "owner", 8, "zero", "none", "none"),
            ("owner-adds-no-reply", "owner", 1028, "added", "none", "none"),
            ("owner-removes-no-reply", "owner", 1032, "stranger", "none", "stranger"),
            ("owner-both-allow-bits", "owner", 12, "added", "none", "none"),
            ("owner-both-allow-bits-on-seeded", "owner", 12, "stranger", "none", "stranger"),
            ("access-and-ban-add", "owner", 68, "added", "none", "none"),
            ("access-and-ban-add-over-a-ban", "owner", 68, "stranger", "stranger", "none"),
            ("manager-adds-access", "manager", 4, "added", "none", "none"),
            ("manager-removes-access", "manager", 8, "stranger", "none", "stranger"),
            ("stranger-adds-access", "stranger", 4, "added", "none", "none"),
            ("nil-actor-adds-access", "nil", 4, "added", "none", "none"),
            ("nil-actor-removes-access", "nil", 8, "stranger", "none", "stranger"),
        };
        (string World, World Run)[] worlds =
        {
            ("enforce", enforce), ("bypass", bypass), ("nomodule", nomodule),
        };
        foreach ((string world, World run) in worlds)
        {
            foreach ((string name, string actor, int bits, string user, string seedBans,
                string seedAccess) in table)
            {
                cases.Add(AccessRow(world, name, actor, bits, user, seedBans, seedAccess,
                    run.RunSeededDelta(name, Actor(actor), bits, Target(user),
                        SeedBans(seedBans), SeedAccess(seedAccess), false, false)));
            }
        }
    }

    /// The grid-god world's rows (Q619): `allow_grid_gods=true` (157) turns on
    /// `IsGridAdministrator`'s presence-and-account read (648-656), and the
    /// scene has no presence for the actor, so the account arm (654-656) is
    /// the one the grid-god id reaches through — a route the other worlds
    /// cannot take, the bypass answering its stored value at 643 and the
    /// enforcing world's fold never consulting an account at all. The world
    /// leaves `region_owner_is_god` and `region_manager_is_god` at their
    /// defaults (164-165), so the owner and the manager rows record the
    /// `IsEstateManager` route (674-680) beside it and the stranger row
    /// records the refusal the world's own administrator read does not give
    /// it: the stub answers null for every id but the grid god's.
    static void GridGodAccessCases(List<string> cases, World gridgod)
    {
        (string Name, string Actor, int Bits, string User, string SeedBans, string SeedAccess)[] table =
        {
            ("grid-god-adds-access", "gridgod", 4, "added", "none", "none"),
            ("grid-god-removes-access", "gridgod", 8, "stranger", "none", "stranger"),
            ("grid-god-adds-full", "gridgod", 4, "added", "none", "500"),
            ("owner-adds-in-gridgod", "owner", 4, "added", "none", "none"),
            ("manager-adds-in-gridgod", "manager", 4, "added", "none", "none"),
            ("stranger-adds-in-gridgod", "stranger", 4, "added", "none", "none"),
        };
        foreach ((string name, string actor, int bits, string user, string seedBans,
            string seedAccess) in table)
        {
            cases.Add(AccessRow("enforce-grid-god", name, actor, bits, user, seedBans, seedAccess,
                gridgod.RunSeededDelta(name, Actor(actor), bits, Target(user),
                    SeedBans(seedBans), SeedAccess(seedAccess), false, false)));
        }
    }

    /// The group delta's rows (Q620): bits 16 and 32, the estate module's group
    /// add and group remove branches (1015-1045, 1047-1064) against the same
    /// three worlds the access rows use. The table's interest is where the two
    /// branches differ from the allow and ban branches beside them: the cap and
    /// its alert (1017-1024, `Constants.EstateAccessLimits.AllowedGroups` 63),
    /// the zero-id and duplicate skips `AddEstateGroup` makes for itself
    /// (`EstateSettings.cs` 343-350) and which still queue the reply, the miss
    /// `RemoveEstateGroup` (352-355) answers silently, the remove side's lack of
    /// any cap, both bits in one delta in the pin's own order (1015 before
    /// 1047), and the reply bit (919) — which these two branches do not read, so
    /// 1024 alongside 16 or 32 still answers with the code-2 list where the
    /// access rows' 1028 and 1032 answer with `lists=[]`. Those two are the row's
    /// own closing case, and the reason `EstateGroupsDelta` carries no
    /// `need_reply`.
    ///
    /// No row sets bits 1 or 2: the other-estates fan-out (920, 1027-1038,
    /// 1049-1058) is Q719's, and the estate data stub answers `GetEstatesByOwner`
    /// with an empty list, so the fan-out has nothing to walk even when asked.
    /// No row uses the god or the grid-god world: neither branch reads a
    /// permission of the target's — unlike the ban add's administrator read at
    /// 1068 — so what those two worlds change, who counts as an administrator,
    /// changes nothing here. The owner-only gate is still worth a row (272 with
    /// the manager actor): it refuses the manager bits and its `continue` (1206-
    /// 1210) leaves the group branch's reply queued, which is the shape the
    /// comment at 1202-1205 promises and no access row recorded.
    static void GroupDeltaCases(
        List<string> cases,
        World enforce,
        World bypass,
        World nomodule)
    {
        (string Name, string Actor, int Bits, string User, string SeedGroups)[] table =
        {
            ("owner-adds-new", "owner", 16, "added", "none"),
            ("owner-adds-duplicate", "owner", 16, "stranger", "stranger"),
            ("owner-adds-zero", "owner", 16, "zero", "none"),
            ("owner-adds-staff-target", "owner", 16, "manager", "none"),
            ("owner-adds-full", "owner", 16, "added", "63"),
            ("owner-adds-at-boundary", "owner", 16, "seeded-group-next", "62"),
            ("owner-removes-existing", "owner", 32, "stranger", "stranger"),
            ("owner-removes-absent", "owner", 32, "added", "none"),
            ("owner-removes-nil", "owner", 32, "zero", "none"),
            ("owner-removes-at-cap", "owner", 32, "seeded-group-first", "63"),
            ("owner-adds-no-reply", "owner", 1040, "added", "none"),
            ("owner-removes-no-reply", "owner", 1056, "stranger", "stranger"),
            ("owner-adds-full-no-reply", "owner", 1040, "added", "63"),
            ("owner-both-group-bits", "owner", 48, "added", "none"),
            ("owner-both-group-bits-on-seeded", "owner", 48, "stranger", "stranger"),
            ("group-and-ban-add", "owner", 80, "added", "none"),
            ("group-and-manager-add", "owner", 272, "added", "none"),
            ("manager-adds-group", "manager", 16, "added", "none"),
            ("manager-removes-group", "manager", 32, "stranger", "stranger"),
            ("manager-adds-group-and-manager", "manager", 272, "added", "none"),
            ("stranger-adds-group", "stranger", 16, "added", "none"),
            ("nil-actor-adds-group", "nil", 16, "added", "none"),
            ("nil-actor-removes-group", "nil", 32, "stranger", "stranger"),
        };
        (string World, World Run)[] worlds =
        {
            ("enforce", enforce), ("bypass", bypass), ("nomodule", nomodule),
        };
        foreach ((string world, World run) in worlds)
        {
            foreach ((string name, string actor, int bits, string user, string seedGroups) in table)
            {
                cases.Add(GroupRow(world, name, actor, bits, user, seedGroups,
                    run.RunGroupDelta(name, Actor(actor), bits, Target(user),
                        SeedGroups(seedGroups))));
            }
        }
    }

    /// The ban list's packet rows: the pin's `SendBannedUserList` on the
    /// real client view — the empty list, one id, the zero-id drop beside
    /// two ids recorded raw, and the 67 raw rows with a zero at each end
    /// whose filter provably runs before the batch split. Each row records
    /// the ids in `BanListText`'s form and every packet, the estate-list
    /// rows' fields.
    static void BanListCases(List<string> cases)
    {
        var reply = new ReplyClient();
        BanListRows(cases, reply, "empty", new EstateBan[0]);
        BanListRows(cases, reply, "one", new[] { SeededBan(SeededBanId(0)) });
        BanListRows(cases, reply, "zero-drop", new[]
        {
            SeededBan(UUID.Zero),
            SeededBan(SeededBanId(0)),
            SeededBan(UUID.Zero),
            SeededBan(SeededBanId(1)),
        });
        var many = new List<EstateBan>();
        for (int index = 0; index < 30; index++)
            many.Add(SeededBan(SeededBanId(index)));
        many.Add(SeededBan(UUID.Zero));
        for (int index = 30; index < 65; index++)
            many.Add(SeededBan(SeededBanId(index)));
        many.Add(SeededBan(UUID.Zero));
        BanListRows(cases, reply, "split65", many.ToArray());
    }

    /// One shape: run the pin's method, and record the row's inputs and
    /// every packet it produced, the estate-list rows' fields.
    static void BanListRows(
        List<string> cases,
        ReplyClient reply,
        string shape,
        EstateBan[] bans)
    {
        List<EstateOwnerMessagePacket> packets = reply.SendBanned(InvoiceId, bans, ReplyEstateId);
        cases.Add(
            $"ban-list {shape} estate={ReplyEstateId} bans={BanListText(bans)} " +
            $"-> packets={packets.Count}");
        for (int index = 0; index < packets.Count; index++)
        {
            EstateOwnerMessagePacket packet = packets[index];
            cases.Add(
                $"ban-list {shape} packet={index} agent={packet.AgentData.AgentID} " +
                $"invoice={packet.MethodData.Invoice} " +
                $"method={Convert.ToHexString(packet.MethodData.Method)} " +
                $"category={reply.Category(index)} reliable={packet.Header.Reliable} " +
                $"blocks={packet.ParamList.Length} " +
                $"params={string.Join(",", packet.ParamList.Select(block => Convert.ToHexString(block.Parameter)))}");
        }
    }

    /// The fan-out cases (Q719): the do-other-estates bits (1 and 2, tested
    /// together at 920 and carried by no arm of their own) beside the allow-add
    /// arm, the owner's other estates seeded into the walk, and the flush's
    /// stored rows for every estate the walk changed. The carrier is the allow
    /// add (4) — the same add, cap and ban-row removal the Q619 rows run for
    /// this estate — because the fan-out loops sit inside each arm and the bits
    /// change none of them. `estates=` names the seeds the walk answers; a row's
    /// `stored=[…]` carries each changed estate's row in id order.
    static void FanOutCases(List<string> cases, World enforce)
    {
        (string Name, string Actor, int Bits, string User, string SeedAccess, string Estates)[] table =
        {
            ("both-bits-clear", "owner", 4, "added", "none", "two"),
            ("bit-one-alone", "owner", 5, "added", "none", "two"),
            ("bit-two-alone", "owner", 6, "added", "none", "two"),
            ("one-estate-owner", "owner", 5, "added", "none", "none"),
            ("several-estates", "owner", 5, "added", "none", "three"),
            ("one-estates-full", "owner", 5, "added", "none", "full"),
            ("manager-of-one-estates", "manager", 5, "added", "none", "mixed"),
        };
        foreach ((string name, string actor, int bits, string user, string seedAccess,
            string estates) in table)
        {
            cases.Add(FanOutRow("enforce", name, actor, bits, user, seedAccess, estates,
                enforce.RunFanOutDelta(name, Actor(actor), bits, Target(user),
                    SeedAccess(seedAccess), FanOutEstates(estates))));
        }
    }

    /// The send-home leg on real presences (Q618), in the enforcing world's
    /// scene: the target added through the pin's own login harness
    /// (`SceneHelpers.AddScenePresence`, the root-agent form) and banned.
    /// The first case runs with no entity transfer module on the scene — the
    /// shape the pin's standalone build reaches only before the module
    /// registers, and the shape `Scene.TeleportClientHome` (3854-3866)
    /// answers its own sentence and false — so the handler kicks and closes.
    /// The stub's cases then answer `TeleportHome` through the registered
    /// module: true leaves the agent seated and sent, false runs the kick
    /// and close, and the child case flips the presence's raw `IsChildAgent`
    /// flag (1001) after the login, which the handler reads before the door
    /// (1140-1141) and leaves.
    static void PresenceCases(List<string> cases, World world)
    {
        var acdA = SceneHelpers.GenerateAgentData(BanTargetA);
        var clientA = new RecordingClient(acdA, world.Scene);
        SceneHelpers.AddScenePresence(world.Scene, clientA, acdA);
        cases.Add(BanRow("presence", "no-module-root", "owner", 64, "target-a",
            "none", "none", false, false,
            world.RunPresenceDelta("no-module-root", OwnerId, 64, BanTargetA, clientA, null,
                SeedBans("none"), SeedAccess("none"), false, false)));

        var transfer = new TransferStub(world.Scene);

        var acdB = SceneHelpers.GenerateAgentData(BanTargetB);
        var clientB = new RecordingClient(acdB, world.Scene);
        SceneHelpers.AddScenePresence(world.Scene, clientB, acdB);
        transfer.Calls.Clear();
        cases.Add(BanRow("presence", "root-tp-ok", "owner", 64, "target-b",
            "none", "none", false, false,
            world.RunPresenceDelta("root-tp-ok", OwnerId, 64, BanTargetB, clientB, transfer,
                SeedBans("none"), SeedAccess("none"), false, false)));

        transfer.Answer = false;
        var acdC = SceneHelpers.GenerateAgentData(BanTargetC);
        var clientC = new RecordingClient(acdC, world.Scene);
        SceneHelpers.AddScenePresence(world.Scene, clientC, acdC);
        transfer.Calls.Clear();
        cases.Add(BanRow("presence", "root-tp-failed", "owner", 64, "target-c",
            "none", "none", false, false,
            world.RunPresenceDelta("root-tp-failed", OwnerId, 64, BanTargetC, clientC, transfer,
                SeedBans("none"), SeedAccess("none"), false, false)));
        transfer.Answer = true;

        var acdD = SceneHelpers.GenerateAgentData(BanTargetD);
        var clientD = new RecordingClient(acdD, world.Scene);
        ScenePresence spD = SceneHelpers.AddScenePresence(world.Scene, clientD, acdD);
        spD.IsChildAgent = true;
        transfer.Calls.Clear();
        cases.Add(BanRow("presence", "child-left", "owner", 64, "target-d",
            "none", "none", false, false,
            world.RunPresenceDelta("child-left", OwnerId, 64, BanTargetD, clientD, transfer,
                SeedBans("none"), SeedAccess("none"), false, false)));
    }

    /// A seeded manager id for the full-list cases: the fixed ids never
    /// collide with the seeds (0x100..0x112 in the low word).
    /// The experience rows (Q720): the estate module's second delta worker's six
    /// branches - the key add and remove (1407, 1440), the allowed add and remove
    /// (1460, 1493) and the blocked add and remove (1516, 1549) - in the three
    /// permission worlds, with the owner's other estates seeded for the rows that
    /// carry one of the two modifier bits.
    ///
    /// The rows the brief asks for are all here: the six directions, the cap on
    /// each of the three lists and the cap's shared `sentAllowedFull` flag (1323,
    /// tested 1411, 1464 and 1520 - one alert for a delta carrying two full-add
    /// bits), no write when nothing changed, the three lists sent back in the
    /// flush's one reply, a stranger's refusal with the estate unchanged, the nil
    /// actor's recheck refusal in bypass, the owner targeting the owner (the
    /// handler at 1281-1299 has no counterpart of the access handler's 816-817),
    /// the same id on the allowed and the blocked list at once, and the change on
    /// all estates of the owner where the flag asks for it.
    static void ExperienceDeltaCases(
        List<string> cases, World enforce, World bypass, World nomodule)
    {
        (string World, string Name, string Actor, int Bits, string User,
            string SeedAllowed, string SeedKey, string SeedBlocked, string Estates)[] table =
        {
            // The six directions, one row each.
            ("enforce", "owner-adds-key", "owner", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("enforce", "owner-removes-key", "owner", KeyRemove, "stranger",
                "none", "stranger", "none", "none"),
            ("enforce", "owner-adds-allowed", "owner", AllowedAdd, "added",
                "none", "none", "none", "none"),
            ("enforce", "owner-removes-allowed", "owner", AllowedRemove, "stranger",
                "stranger", "none", "none", "none"),
            ("enforce", "owner-adds-blocked", "owner", BlockedAdd, "added",
                "none", "none", "none", "none"),
            ("enforce", "owner-removes-blocked", "owner", BlockedRemove, "stranger",
                "none", "none", "stranger", "none"),
            // The add's two skips and the remove's silent miss.
            ("enforce", "owner-adds-zero", "owner", KeyAdd, "zero",
                "none", "none", "none", "none"),
            ("enforce", "owner-adds-duplicate", "owner", AllowedAdd, "stranger",
                "stranger", "none", "none", "none"),
            ("enforce", "owner-removes-absent", "owner", AllowedRemove, "added",
                "none", "none", "none", "none"),
            ("enforce", "owner-removes-nil", "owner", BlockedRemove, "zero",
                "none", "none", "none", "none"),
            // One id on two lists: the pin cross-references neither, so the id
            // lands on the allowed list and the reply carries it in both runs and
            // in both counts (6592-6594).
            ("enforce", "owner-adds-on-both-lists", "owner", AllowedAdd, "stranger",
                "none", "none", "stranger", "none"),
            // Two bits in one delta, the pin's branch order (1407 then 1460): one
            // reply carrying both lists as they now stand.
            ("enforce", "owner-key-and-allowed-bits", "owner", KeyAdd | AllowedAdd, "added",
                "none", "none", "none", "none"),
            // The same list's add and remove in one delta: the add commits and the
            // remove takes it again, so the list ends empty and the reply says so.
            ("enforce", "owner-add-then-remove-key", "owner", KeyAdd | KeyRemove, "added",
                "none", "none", "none", "none"),
            // The reply bit's own leg (1368): the lists change and the row stores
            // and the flush queues nothing.
            ("enforce", "owner-no-reply-bit", "owner", KeyAdd | NoReplyBit, "added",
                "none", "none", "none", "none"),
            ("enforce", "owner-removes-no-reply-bit", "owner", KeyRemove | NoReplyBit, "stranger",
                "none", "stranger", "none", "none"),
            // The cap's three sides: each add branch tests its own list's count
            // (1409, 1462, 1518) before it adds.
            ("enforce", "owner-key-full", "owner", KeyAdd, "added",
                "none", "8", "none", "none"),
            ("enforce", "owner-allowed-full", "owner", AllowedAdd, "added",
                "8", "none", "none", "none"),
            ("enforce", "owner-blocked-full", "owner", BlockedAdd, "added",
                "none", "none", "8", "none"),
            ("enforce", "owner-key-and-allowed-full", "owner", KeyAdd | AllowedAdd, "added",
                "8", "8", "none", "none"),
            ("enforce", "owner-key-and-blocked-full", "owner", KeyAdd | BlockedAdd, "added",
                "none", "8", "8", "none"),
            // The cap's boundary and the remove's lack of one: the key list at the
            // 7-run takes the 8th, and the key list at the cap answers with the
            // still-uniform 7-run and raises nothing.
            ("enforce", "owner-key-at-boundary", "owner", KeyAdd, "seeded-experience-next",
                "none", "7", "none", "none"),
            ("enforce", "owner-key-removes-at-cap", "owner", KeyRemove, "seeded-experience-first",
                "none", "8", "none", "none"),
            ("enforce", "owner-blocked-at-boundary", "owner", BlockedAdd, "seeded-experience-next",
                "none", "none", "7", "none"),
            // No owner drop: the owner's own id is added to the key list.
            ("enforce", "owner-targets-owner", "owner", KeyAdd, "owner",
                "none", "none", "none", "none"),
            // The four actors, the stranger's and nil's rows in each world.
            ("enforce", "manager-adds-key", "manager", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("enforce", "stranger-adds-key", "stranger", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("enforce", "nil-actor-adds-key", "nil", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("bypass", "stranger-adds-key", "stranger", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("bypass", "nil-actor-adds-key", "nil", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("bypass", "owner-adds-key", "owner", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("nomodule", "stranger-adds-key", "stranger", KeyAdd, "added",
                "none", "none", "none", "none"),
            ("nomodule", "nil-actor-adds-key", "nil", KeyAdd, "added",
                "none", "none", "none", "none"),
            // The all-estates flag (1369) and the walk's own three answers: the
            // eligibility recheck (1400, 1423), the walked estate's cap (1425-
            // 1426) and the per-estate `changed` (1428).
            ("enforce", "owner-fanout-adds-key", "owner", KeyAdd | OtherEstatesBit, "added",
                "none", "none", "none", "two"),
            // The 7-run on the trusted list, so the remove takes a word here and
            // on each of the two walked estates, and `seeded-experience-first` is
            // the first of that run.
            ("enforce", "owner-fanout-removes-key", "owner", KeyRemove | OtherEstatesBit,
                "seeded-experience-first", "none", "7", "none", "seeded"),
            ("enforce", "owner-fanout-other-estate-full", "owner", KeyAdd | OtherEstatesBit,
                "added", "none", "none", "none", "full"),
            ("enforce", "manager-fanout-one-estate", "manager", KeyAdd | OtherEstatesBit,
                "added", "none", "none", "none", "mixed"),
            ("enforce", "owner-fanout-adds-allowed", "owner", AllowedAdd | OtherEstatesBit,
                "added", "none", "none", "none", "two"),
            ("enforce", "owner-fanout-no-reply-bit", "owner", KeyAdd | OtherEstatesBit | NoReplyBit,
                "added", "none", "none", "none", "two"),
        };
        foreach ((string world, string name, string actor, int bits, string user,
            string seedAllowed, string seedKey, string seedBlocked, string estates) in table)
        {
            World run = world switch
            {
                "enforce" => enforce,
                "bypass" => bypass,
                "nomodule" => nomodule,
                _ => throw new InvalidOperationException($"unknown world '{world}'"),
            };
            string result = run.RunExperienceDelta(
                name, Actor(actor), bits, Target(user),
                SeedExperiences(seedAllowed), SeedExperiences(seedKey),
                SeedExperiences(seedBlocked), estates);
            cases.Add(ExperienceRow(
                world, name, actor, bits, user,
                seedAllowed, seedKey, seedBlocked, estates, result));
        }
    }

    /// One experience row (Q720): the world and case names, the actor, the bits,
    /// the target, the three seed fields and the seeded other estates, and the
    /// result the second worker's flush left.
    static string ExperienceRow(
        string world,
        string name,
        string actor,
        int bits,
        string user,
        string seedAllowed,
        string seedKey,
        string seedBlocked,
        string estates,
        string result) =>
        $"experience {world} {name} actor={actor} bits={bits} user={user} " +
        $"seed_allowed={seedAllowed} seed_key={seedKey} seed_blocked={seedBlocked} " +
        $"estates={estates} -> {result}";

    static UUID Seeded(int index) => UUID.Parse($"00000000-0000-0000-0000-{(0x100 + index):x12}");

    /// A seeded ban id for the 500-row seed and the ban-list packet rows:
    /// the estate-list base/count convention's spelling (0x300 upward).
    static UUID SeededBanId(int index) => UUID.Parse($"00000000-0000-0000-0000-{(BanIdSeed + index):x12}");

    /// A seeded allow-list id for the cap rows (Q619): the same base/count
    /// convention's spelling, from 0x400 upward, so a 499-id seed plus
    /// `SeededAccessId(499)` commits the 500th and the run stays uniform.
    static UUID SeededAccessId(int index) => UUID.Parse($"00000000-0000-0000-0000-{(AccessIdSeed + index):x12}");

    /// A seeded allowed-groups id for the cap rows (Q620): the same base/count
    /// convention's spelling, from 0x600 upward. 62 leaves one slot under the
    /// cap and `SeededGroupId(62)` — the word `seeded-group-next` names — is the
    /// add that commits the 63rd, so the boundary row's committed list is the
    /// uniform run `AccessListText`'s base names rather than a run with a
    /// stranger's id at the front of it.
    static UUID SeededGroupId(int index) => UUID.Parse($"00000000-0000-0000-0000-{(GroupIdSeed + index):x12}");

    /// A seeded Experience id for the delta rows (Q720): the same base/count
    /// convention's spelling, from 0x700 upward, so 7 leaves one slot under the
    /// cap and `SeededExperience(7)` - the word `seeded-experience-next` names -
    /// is the add that commits the eighth.
    static UUID SeededExperience(int index) => SeededExperienceId(ExperienceIdSeed, index);

    /// A seeded Experience id for the reply rows (Q720), from whichever of the
    /// three words the run belongs to, so one packet's three runs never overlap
    /// and the replay rebuilds each from its base and count alone.
    static UUID SeededExperienceId(int seed, int index) =>
        UUID.Parse($"00000000-0000-0000-0000-{(seed + index):x12}");

    /// One Experience run's recorded form: the estate-list `base=`/`count=`
    /// convention at any length, including none, because the reply carries all
    /// three lists every time and an empty one is a zero count and no id blocks
    /// (6578-6579, 6592-6594).
    static string ExperienceRunText(int seed, int count) => $"base={seed:x12},count={count}";

    /// The ids one Experience run of the reply rows carries: `count` words from
    /// the run's own seed.
    static UUID[] ExperienceIds(int seed, int count) =>
        Enumerable.Range(0, count).Select(index => SeededExperienceId(seed, index)).ToArray();

    /// A seeded ban row: the store's load shape — the host columns the pin's
    /// read hardcodes (`SQLiteEstateData.cs` 291-292), the owner as banner,
    /// a fixed stamp the rows never record.
    static EstateBan SeededBan(UUID id) => new()
    {
        BannedUserID = id,
        EstateID = 1,
        BannedHostAddress = "0.0.0.0",
        BannedHostIPMask = "0.0.0.0",
        BanningUserID = OwnerId,
        BanTime = 1000,
    };

    /// The ban list's recorded form: four rows or fewer as the raw rows —
    /// `<banned>by<banner>@<host>/<mask>`, zeros and all, which is what the
    /// flush passed and what `SendBannedUserList`'s drop works on — and
    /// above four as the estate-list base/count convention over the ids the
    /// viewer receives: the zero-id drop (6624-6631) applied first, so the
    /// base names a uniform run the replay can rebuild (the seeds are
    /// uniform, ids from 0x300 upward, banner the owner, hosts 0.0.0.0).
    /// The stamp the handler's own rows carry (1132) is the wall clock and
    /// no recording pins it, so the form excludes it.
    static string BanListText(EstateBan[] bans)
    {
        if (bans.Length == 0)
            return "";
        if (bans.Length > 4)
        {
            var kept = bans.Where(ban => !ban.BannedUserID.IsZero()).ToArray();
            if (kept.Length == 0)
                return "";
            return $"base={kept[0].BannedUserID.ToString().Replace("-", "")[20..]},count={kept.Length}";
        }
        return string.Join(",", bans.Select(ban =>
            $"{ban.BannedUserID}by{ban.BanningUserID}@{ban.BannedHostAddress}/{ban.BannedHostIPMask}"));
    }

    /// The allow list's recorded form (Q619): `BanListText`'s convention
    /// applied to bare ids, because the allow list carries none — four ids or
    /// fewer as the raw comma-separated uuids, above four as the estate-list
    /// `base=<12 hex digits>,count=<n>` run over the ids the viewer receives.
    /// The base names the first id and the count names the run's length, so
    /// the form only rebuilds when the list is the uniform run it claims; the
    /// seeds are (`SeedAccess`'s 499 and 500 from 0x400 upward) and the one
    /// word a committed add appends continues the run (`seeded-next` is
    /// `SeededAccessId(499)`), which is why the cap rows record in this form
    /// and no other row of the table does.
    static string AccessListText(UUID[] ids) =>
        ids.Length <= 4 ? IdList(ids)
        : $"base={ids[0].ToString().Replace("-", "")[20..]},count={ids.Length}";

    /// The estate's seeded ban list. `stranger-twice` is the allow rows'
    /// (Q619): two rows for one id, which only `RemoveBan`'s copy-and-remove-
    /// every-match loop (448-452) takes both of, so the row witnesses that
    /// the add at 987 clears every row and not the first.
    static UUID[] SeedBans(string which) => which switch
    {
        "none" => new UUID[0],
        "stranger" => new[] { StrangerId },
        "stranger-twice" => new[] { StrangerId, StrangerId },
        "500" => Enumerable.Range(0, 500).Select(SeededBanId).ToArray(),
        _ => throw new InvalidOperationException($"unknown ban seed '{which}'"),
    };

    /// The estate's seeded allow list. The two cap seeds (Q619) are the
    /// uniform runs `AccessListText`'s base/count form names: 499 leaves one
    /// slot, so the add commits, and 500 is already at `Constants.EstateAccess-
    /// Limits.AllowedAccess` (101, `MaxEstateAccessIds` 37), so the add is
    /// refused with the alert.
    static UUID[] SeedAccess(string which) => which switch
    {
        "none" => new UUID[0],
        "stranger" => new[] { StrangerId },
        "499" => Enumerable.Range(0, 499).Select(SeededAccessId).ToArray(),
        "500" => Enumerable.Range(0, 500).Select(SeededAccessId).ToArray(),
        _ => throw new InvalidOperationException($"unknown access seed '{which}'"),
    };

    /// The estate's seeded allowed-groups list (Q620). The two cap seeds are the
    /// uniform runs `AccessListText`'s base/count form names, and they are the
    /// cap's two ends: 62 leaves one slot under
    /// `Constants.EstateAccessLimits.AllowedGroups` (Constants.cs 102, the
    /// literal 63), so the add commits and the list reaches 63, and 63 is the
    /// cap, so the add is refused with the alert. `AddEstateGroup`'s own
    /// `Count < 63` test (EstateSettings.cs 343-350) is what refuses, and the
    /// worker's `EstateGroupsCount() >= 63` (1017) is what refuses first and
    /// alerts — the same number read twice, which is why the boundary and the
    /// cap rows are two rows and not one.
    static UUID[] SeedGroups(string which) => which switch
    {
        "none" => new UUID[0],
        "stranger" => new[] { StrangerId },
        "62" => Enumerable.Range(0, 62).Select(SeededGroupId).ToArray(),
        "63" => Enumerable.Range(0, 63).Select(SeededGroupId).ToArray(),
        _ => throw new InvalidOperationException($"unknown group seed '{which}'"),
    };

    /// The estate's seeded Experience list for one of the three lists (Q720). The
    /// two cap seeds are the uniform runs `AccessListText`'s base/count form names
    /// and the cap's two ends: 7 leaves one slot under
    /// `Constants.EstateAccessLimits.AllowedExperiences` (Constants.cs 105) and
    /// `.KeyExperiences` (106), both 8, so the add commits and the list reaches 8,
    /// and 8 is the cap, so the add is refused with the alert. The blocked list has
    /// no constant of its own and reuses the allowed cap (`EstateSettings.cs`
    /// 526-529), so the same two words cap it.
    static UUID[] SeedExperiences(string which) => which switch
    {
        "none" => new UUID[0],
        "stranger" => new[] { StrangerId },
        "7" => Enumerable.Range(0, 7).Select(SeededExperience).ToArray(),
        "8" => Enumerable.Range(0, 8).Select(SeededExperience).ToArray(),
        _ => throw new InvalidOperationException($"unknown experience seed '{which}'"),
    };

    /// The owner's other estates an experience fan-out case seeds (Q720), in Q719's
    /// words and carrying the three Experience lists instead of the access one:
    /// `none` nothing past the this estate the walk skips (1387-1388), `two` ids 1
    /// and 2 the owner holds with all three lists empty, `seeded` the same two with
    /// the key list at the 7-run, so a remove takes one word and an add commits the
    /// eighth, `full` id 1 at the 8-id key cap the walk skips silently (1425-1426)
    /// beside id 2 under it, and `mixed` id 1 the case's manager is seeded into and
    /// id 2 the manager is not - the pair the walk's own eligibility recheck
    /// (1400, 1423) reads.
    static (int, UUID, UUID[], UUID[], UUID[], bool)[] ExperienceEstates(string word) => word switch
    {
        "none" => Array.Empty<(int, UUID, UUID[], UUID[], UUID[], bool)>(),
        "two" => new (int, UUID, UUID[], UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], new UUID[0], false),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], new UUID[0], false),
        },
        "seeded" => new (int, UUID, UUID[], UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], SeedExperiences("7"), false),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], SeedExperiences("7"), false),
        },
        "full" => new (int, UUID, UUID[], UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], SeedExperiences("8"), true),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], new UUID[0], false),
        },
        "mixed" => new (int, UUID, UUID[], UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], new UUID[0], false),
            (2, OwnerId, new[] { StrangerId }, new UUID[0], new UUID[0], false),
        },
        _ => throw new InvalidOperationException(
            $"estate-delta: unknown experience estate seed {word}"),
    };

    /// The delta's actor. `gridgod` is the allow rows' (Q619): the id the
    /// grid-god world's account stub answers level 200 for, so it reaches the
    /// worker's recheck (927-933) through `IsGridAdministrator`'s account arm
    /// (654-656) and not through the owner or manager arms (622, 625).
    static UUID Actor(string name) => name switch
    {
        "owner" => OwnerId,
        "manager" => ManagerId,
        "stranger" => StrangerId,
        "nil" => UUID.Zero,
        "gridgod" => GridGodId,
        _ => throw new InvalidOperationException($"unknown actor '{name}'"),
    };

    /// The delta's target. `seeded-next` is the allow rows' (Q619): the word
    /// the 499-id access seed's run ends at, so the add commits the 500th and
    /// the list stays the uniform run `AccessListText`'s base names. The two
    /// group words (Q620) are the same trick at the group cap:
    /// `seeded-group-next` is the word past the 62-id run, so that add commits
    /// the 63rd, and `seeded-group-first` is the run's first id, which the
    /// remove at the cap takes and leaves the still-uniform 62-id run
    /// `AccessListText` names from `SeededGroupId(1)`. The two experience words
    /// (Q720) are the same trick at the 8-id cap: `seeded-experience-next` is
    /// the word past the 7-id run, so that add commits the eighth, and
    /// `seeded-experience-first` is the run's first id, which the remove at the
    /// cap takes. `owner` is Q720's own and no sibling has it: the access
    /// worker drops a delta naming the estate owner at 816-817 and the
    /// experience worker's handler (1281-1299) has no counterpart of it, so a
    /// row that names the owner as its target measures that the drop is absent.
    static UUID Target(string name) => name switch
    {
        "stranger" => StrangerId,
        "owner" => OwnerId,
        "added" => AddedId,
        "manager" => ManagerId,
        "zero" => UUID.Zero,
        "seeded-next" => SeededAccessId(499),
        "seeded-group-next" => SeededGroupId(62),
        "seeded-group-first" => SeededGroupId(0),
        "seeded-experience-next" => SeededExperience(7),
        "seeded-experience-first" => SeededExperience(0),
        _ => throw new InvalidOperationException($"unknown target '{name}'"),
    };

    /// One ban row: the world and case names, the seed fields the estate was
    /// reset to, and the result the flush left.
    static string BanRow(
        string world,
        string name,
        string actor,
        int bits,
        string user,
        string seedBans,
        string seedAccess,
        bool denyAnonymous,
        bool denyMinors,
        string result) =>
        $"bans {world} {name} actor={actor} bits={bits} user={user} " +
        $"seed_bans={seedBans} seed_access={seedAccess} " +
        $"deny_anonymous={denyAnonymous.ToString().ToLowerInvariant()} " +
        $"deny_minors={denyMinors.ToString().ToLowerInvariant()} -> {result}";

    /// One allow row (Q619): the world and case names, the seed fields the
    /// estate was reset to, and the result the flush left. The two deny bits
    /// the ban rows carry are not here — neither allow branch reads them, and
    /// `RunSeededDelta` takes false for both on these rows, the shape the
    /// estate starts in (`EstateSettings.cs` 155, 235).
    static string AccessRow(
        string world,
        string name,
        string actor,
        int bits,
        string user,
        string seedBans,
        string seedAccess,
        string result) =>
        $"access {world} {name} actor={actor} bits={bits} user={user} " +
        $"seed_bans={seedBans} seed_access={seedAccess} -> {result}";

    /// One group row (Q620): the world and case names, the one seed field the
    /// estate's allowed-groups list was reset to, and the result the flush left.
    /// The ban and access rows' two seed fields and the two deny bits are not
    /// here — neither group branch reads any of them, and `RunGroupDelta` puts
    /// every one back at its field initialiser (`EstateSettings.cs` 155 and 235
    /// for the two stored deny bits, 307-308 for the two `DoDeny*` factors, 274
    /// for the groups list), so a case never inherits the last case's estate.
    static string GroupRow(
        string world,
        string name,
        string actor,
        int bits,
        string user,
        string seedGroups,
        string result) =>
        $"group {world} {name} actor={actor} bits={bits} user={user} " +
        $"seed_groups={seedGroups} -> {result}";

    /// One fan-out row (Q719): the world and case names, the carrier arm's bits
    /// and target, the this estate's access seed, the word naming the owner's
    /// other estates the walk answers, and the result the flush left.
    static string FanOutRow(
        string world,
        string name,
        string actor,
        int bits,
        string user,
        string seedAccess,
        string estates,
        string result) =>
        $"fanout {world} {name} actor={actor} bits={bits} user={user} " +
        $"seed_access={seedAccess} estates={estates} -> {result}";

    /// One estate's stored row for the fan-out cases (Q719): the estate's own id
    /// — the key `changed` carries (982 for the walk's, 988 for this estate's) —
    /// beside the four lists the flush's StoreEstateSettings (871) writes. The
    /// ban stamp is the wall clock (1114 for the walk's row, 1130 for this
    /// estate's) and no recording pins it, so BanListText excludes it here as it
    /// does for the access and ban rows.
    static string FanOutStoreText(EstateSettings estate) =>
        $"estate={estate.EstateID} " +
        $"users={AccessListText(estate.EstateAccess)} " +
        $"groups={AccessListText(estate.EstateGroups)} " +
        $"bans={BanListText(estate.EstateBans)} " +
        $"managers={IdList(estate.EstateManagers)}";

    /// The owner's other estates a fan-out case seeds (Q719): `none` nothing
    /// past the this estate the walk skips (942-943), `two` and `three` that many
    /// estates the owner holds (ids 1 and 2, and 1, 2 and 3), `full` one estate
    /// at the 500-id access cap the walk skips silently (978-979) beside one
    /// under it, and `mixed` one estate the case's manager is seeded into and one
    /// the manager is not — the pair the item's proof reads.
    static (int, UUID, UUID[], UUID[], bool)[] FanOutEstates(string word) => word switch
    {
        "none" => Array.Empty<(int, UUID, UUID[], UUID[], bool)>(),
        "two" => new (int, UUID, UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], false),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], false),
        },
        "three" => new (int, UUID, UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], false),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], false),
            (3, OwnerId, new[] { ManagerId }, new UUID[0], false),
        },
        "full" => new (int, UUID, UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], true),
            (2, OwnerId, new[] { ManagerId }, new UUID[0], false),
        },
        "mixed" => new (int, UUID, UUID[], UUID[], bool)[]
        {
            (1, OwnerId, new[] { ManagerId }, new UUID[0], false),
            (2, OwnerId, new[] { StrangerId }, new UUID[0], false),
        },
        _ => throw new InvalidOperationException($"estate-delta: unknown fan-out seed {word}"),
    };

    /// One estate's stored row for the experience rows (Q720): the estate id and
    /// the three Experience columns, in the id-then-lists order
    /// `FanOutStoreText` uses. Q719's own form is left alone so no row it wrote
    /// changes, and the experience rows read this one.
    static string ExperienceStoreText(EstateSettings estate) =>
        $"estate={(int)estate.EstateID} "
        + $"allowed={AccessListText(estate.AllowedExperiences)} "
        + $"key={AccessListText(estate.KeyExperiences)} "
        + $"blocked={AccessListText(estate.BlockedExperiences)}";

    /// The stored rows in estate-id order, the reading Q719's fan-out rows use:
    /// the flush stores `changed.Values` (1338-1340), whose order is the pin's
    /// dictionary's and not a behaviour, so a row reads the estates and not their
    /// place among them.
    static List<string> StoredInIdOrder(List<string> stored) => stored
        .OrderBy(line => int.Parse(
            line.Substring("estate=".Length, line.IndexOf(' ') - "estate=".Length),
            CultureInfo.InvariantCulture))
        .ToList();

    static string IdList(UUID[] ids) => string.Join(",", ids.Select(id => id.ToString()));

    static object DefaultValue(MethodInfo method) =>
        method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;

    /// The fixture stays line-oriented and printable: the escapes are the
    /// ones the Rust side's rows carry as literals.
    static string Escape(string text)
    {
        var builder = new StringBuilder();
        foreach (char c in text)
        {
            switch (c)
            {
                case '\\': builder.Append("\\\\"); break;
                case '\'': builder.Append("\\'"); break;
                case (char)0: builder.Append("\\0"); break;
                case '\t': builder.Append("\\t"); break;
                default:
                    if (c < ' ' || c == '\x7f')
                        builder.Append($"\\x{(int)c:x2}");
                    else
                        builder.Append(c);
                    break;
            }
        }
        return builder.ToString();
    }
}

/// The DispatchProxy shape the other oracles' recorders carry: one handler
/// per proxy, the method's own `MethodInfo` so the default branch can answer
/// value types.
public class RecorderProxy : DispatchProxy
{
    public Func<MethodInfo, object[], object> Handler;

    public static T For<T>(Func<MethodInfo, object[], object> handler) where T : class
    {
        T proxy = Create<T, RecorderProxy>();
        ((RecorderProxy)(object)proxy).Handler = handler;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => Handler(method, args);
}