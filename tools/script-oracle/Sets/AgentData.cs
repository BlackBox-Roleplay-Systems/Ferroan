// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q485 (P4.G9.11): llRequestAgentData and llRequestUserKey, recorded from a
// real Phlox engine on the Tranquillity pin.
//
// The two bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: `llRequestAgentData` 16763-16833
// with the helpers it reads — `IsOnlineToThisScript` 5002-5029, `BornOf`
// 4937-4942, `AccountTypeOf` 4945-4946 and `PayInfo` 5031-5035 — and
// `llRequestUserKey` 21008-21055 with `USER_KEY_REQUEST_DELAY` 21006.
//
// Both draw their query key from `UUID.Random()` (`NewDataserverQuery`
// 846-851), so no case can carry one: every case script stores the key in
// `gQ`, says whether the call answered a key or the zero key, and — when the
// case is one the pin raises an event for — carries a `dataserver` handler
// that compares `query_id == gQ` and says the answer's text. The shape is
// Q484b's `name-requests` scripts and the reason is the same: the two lines a
// request case produces, the key's line and then the event's, are the order
// the pin's sleeping script delivers them in.
//
// Six sections, six harnesses:
//
//   region   one root resident, "Nora Present", and the script's own prim, no
//            account seeded. DATA_ONLINE's local leg for a resident ("1",
//            5005) and a stranger's ("0"), DATA_NAME's presence leg first
//            (16792-16796) for both, the account leg behind the stranger's
//            codes — NAME's "" (16797-16803), BornOf's epoch date for an
//            agent with no account (4937-4942), AccountTypeOf's ""
//            (4945-4946) and PayInfo's "0" (5031-5035) — DATA_RATING's
//            constant "0,0,0,0,0,0" (16813-16815), the three sim codes and
//            an unknown code whose answers are the default arm's ""
//            (16819-16821), the malformed id (16770-16774), and
//            `llRequestUserKey` about the resident in the region: the
//            here-scan (21045-21051) finds it and the event's data is the zero
//            key, the account leg answering null (21033).
//   child    the same prim with a child agent instead of a root. DATA_ONLINE's
//            local leg tests the child flag (5005), so a child answers "0";
//            DATA_NAME's presence leg (16792) has no child check, so the child
//            answers its name.
//   account  two accounts seeded with the cells the answers read — `Created`,
//            `UserTitle` and `UserFlags` on the service-layer `UserAccount`
//            (`Source/OpenSim.Services.Interfaces/IUserAccountService.cs` 97,
//            91 and 90) — and no avatar in the region. DATA_NAME's account leg
//            (16797-16803), DATA_BORN's date (4937-4942: 1000000000 is
//            2001-09-09 in UTC), DATA_ACCOUNT_TYPE's title (4945-4946),
//            DATA_PAYINFO's two bits (5031-5035: flags 0b1100 shifted right
//            twice and masked with the two payment-info flags is "3"),
//            DATA_ONLINE's "0" for a key with no presence, and the
//            `llRequestUserKey` shapes: the exact name, the dotted name the
//            normalization at 21016-21017 turns into it, a third part dropped
//            (21018-21019), the "Resident" default last name (21019), an
//            unknown name's Zero (21033), and the empty name's
//            return-without-query (21011).
//   privacy  one harness and the three seams the pin's own privacy test
//            installs (`Tests/InWorldz.Phlox.Tests/DataOnlinePrivacyTests.cs`,
//            MPL-2.0, not copied — Ferroan's own implementations of the same
//            seams, below): a presence service reporting chosen keys as root
//            agents in another region, a friends module whose -1 row is an
//            offer the other side has not answered, and a profiles module
//            whose preference answers `Visible` false for the hidden keys. Six
//            DATA_ONLINE cases over remote keys. The pin answers "1" for the
//            owner (5007), a friend of the owner (5011-5012) and a stranger
//            with the setting clear (5021-5022), and "0" for the hidden
//            stranger, the unanswered offer and the offline friend. Ferroan
//            tells online status only for a local root agent and "0" for every
//            remote key — a strict subset of the pin's answers, never more;
//            the recording carries the pin's truth, the replay asserts the
//            subset case by case, and the divergence is
//            docs/found/Q485.md.
//   primwide two scripts in one prim, one asking the resident's DATA_NAME and
//            one only listening: the answer reaches every script of the
//            asker's prim and not the asker alone, the delivery the row's
//            prim-wide clause names. Three lines: the listener's event, the
//            asker's key and the asker's event, in the order Q484b's primwide
//            recorded.
//   rig      the pin's sleep and cache times, which no said line carries. Six
//            idle scripts are rezzed one at a time, each pumped to `Waiting`
//            and measured with the engine clock frozen the way
//            `Tests/InWorldz.Phlox.Tests/UserKeyRequestDelayTests.cs` 53-68
//            freezes it: 100 ms for a request that goes to the lookup (16832's
//            `ScriptSleep(100)` and 21052's `USER_KEY_REQUEST_DELAY`), none
//            for the empty name (21011) and for the name the here-scan finds
//            (21052). The three `cache` lines read the pin's
//            `UserAccountCache` expiration constants by reflection
//            (`Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/UserAccountCache.cs`
//            37-39); the 300000 ms sweep the two `ExpiringCacheOS` fields are
//            built with (44-45) is a field initializer, not a constant, and is
//            cited here and in docs/found/Q485.md instead. Ferroan caches
//            neither of these two lookups at all; the recorded values are the
//            tripwire that says so.
//
// The constant table differs between the two engines: `DATA_ACCOUNT_TYPE`
// (11001, the body's private const at `LSLSystemAPI.cs` 4934 and the pin
// compiler's `DefaultConstants.cs` 282) is not in the engine's `builtins.txt`
// (715-723), so the two account-type cases pass the literal `11001` and every
// other code its named constant — the literal compiles in both engines.
//
// What the recording cannot carry is recorded beside it, not here: the pin's
// unbounded `ThreadPool.QueueUserWorkItem` (16780) and `Task.Run` (21022)
// against Ferroan's per-script and per-region bounds and their limit ids, and
// the drops a reset, a removal or a region stop make — all witnessed by the
// Ferroan replay, not by these lines. The pin stubs' thread captures
// (`TheLookupsRunOffTheSchedulerThread`) are plumbing, not answers, and stay
// out of the recording.
//
// The lines read: `pin`, then `engine`, one `script <name> <sha256>` per script
// the set rezzes, and per section `section`, `engine`, `prim <uuid> at <x> <y>
// <z>`, one `said 0 <hex>` per line the scripts said (the message's UTF-8 bytes
// in lowercase hex, so an empty answer is the case name, a `20` space byte and
// nothing after), and `queue`. The rig section carries no prim, said lines or
// queue: `sleep <case> <ms>` per measured sleep and `cache <const> <value>` per
// read constant.

using OpenSim.Region.Framework.Interfaces;
using OpenSim.Services.Interfaces;
using FriendInfo = OpenSim.Services.Interfaces.FriendInfo;
using PresenceInfo = OpenSim.Services.Interfaces.PresenceInfo;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AgentDataSet : RecordingSet
    {
        public override string Name => "agent-data";

        public override string Record(string revision, bool yengine) =>
            RunAgentData(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("agent-data.lsl", AgentDataLsl()),
                ("agent-data-cases.txt", AgentDataCasesText()),
            };
    }

    // ── The pinned ids and words ────────────────────────────────────────────

    private static readonly UUID AgentResidentId =
        UUID.Parse("00000000-0000-0000-0000-000048500011");
    private static readonly UUID AgentPrimId =
        UUID.Parse("00000000-0000-0000-0000-000048500012");
    private static readonly UUID AgentStrangerId =
        UUID.Parse("00000000-0000-0000-0000-000048500013");
    private static readonly UUID AgentAccountKey =
        UUID.Parse("00000000-0000-0000-0000-000048500014");
    private static readonly UUID AgentChildId =
        UUID.Parse("00000000-0000-0000-0000-000048500015");
    private static readonly UUID AgentLaneKey =
        UUID.Parse("00000000-0000-0000-0000-000048500016");
    private static readonly UUID AgentFriendKey =
        UUID.Parse("00000000-0000-0000-0000-000048500017");
    private static readonly UUID AgentOfflineKey =
        UUID.Parse("00000000-0000-0000-0000-000048500018");
    private static readonly UUID AgentOfferKey =
        UUID.Parse("00000000-0000-0000-0000-000048500019");

    private const string AgentResidentFirst = "Nora";
    private const string AgentResidentLast = "Present";
    private const string AgentChildFirst = "Cal";
    private const string AgentChildLast = "Child";
    private const string AgentAccountFirst = "Ade";
    private const string AgentAccountLast = "Account";
    private const string AgentLaneFirst = "Lane";
    private const string AgentLaneLast = "Resident";

    private const string AgentPrimName = "AgentDataPrim";
    private static readonly Vector3 AgentPrimAt = new(30.5f, 40f, 23f);

    /// <summary>The seeded account's cells: 1000000000 seconds is 2001-09-09
    /// in UTC (4937-4942), the title is what `AccountTypeOf` answers (4945-
    /// 4946), and 0b1100 is both payment-info bits set at 2 and 3, so
    /// `(flags >> 2) & (ON_FILE | USED)` is "3" (5031-5035).</summary>
    private const int AgentAccountCreated = 1_000_000_000;
    private const string AgentAccountTitle = "Manager";
    private const int AgentAccountFlags = 0b1100;

    /// <summary>The second account's cells: the read-back requires them to
    /// round-trip, and its empty title is the case `StoreUserAccount` skips
    /// writing and `MakeUserAccount` answers "" for.</summary>
    private const int AgentLaneCreated = 1_500_000_000;
    private const string AgentLaneTitle = "";
    private const int AgentLaneFlags = 0;

    // ── The cases ───────────────────────────────────────────────────────────

    /// <summary>One case: the section it runs in, the script's name, the shape
    /// of the call (`agentdata` or `userkey`), whether the pin raises an event
    /// for it, and the LSL expression.</summary>
    private sealed record AgentDataCase(
        string Section, string Name, string Kind, bool ExpectsEvent, string Expr);

    private static AgentDataCase AgentData(string section, string name, bool expectsEvent, string expr)
        => new(section, name, "agentdata", expectsEvent, expr);

    private static AgentDataCase AgentUser(string section, string name, bool expectsEvent, string expr)
        => new(section, name, "userkey", expectsEvent, expr);

    private static readonly AgentDataCase[] AgentDataCases =
    {
        // region: the presence legs, the constant answers, the default arm's "",
        // the malformed id and the here-scan'd name.
        AgentData("region", "online_resident", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_ONLINE)"),
        AgentData("region", "online_stranger", true, $"llRequestAgentData((key)\"{AgentStrangerId}\", DATA_ONLINE)"),
        AgentData("region", "name_resident", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_NAME)"),
        AgentData("region", "name_stranger", true, $"llRequestAgentData((key)\"{AgentStrangerId}\", DATA_NAME)"),
        AgentData("region", "rating_resident", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_RATING)"),
        AgentData("region", "born_stranger", true, $"llRequestAgentData((key)\"{AgentStrangerId}\", DATA_BORN)"),
        AgentData("region", "type_stranger", true, $"llRequestAgentData((key)\"{AgentStrangerId}\", 11001)"),
        AgentData("region", "payinfo_stranger", true, $"llRequestAgentData((key)\"{AgentStrangerId}\", DATA_PAYINFO)"),
        AgentData("region", "simpos_region", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_SIM_POS)"),
        AgentData("region", "simstatus_region", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_SIM_STATUS)"),
        AgentData("region", "simrating_region", true, $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_SIM_RATING)"),
        AgentData("region", "unknown_code_region", true, $"llRequestAgentData((key)\"{AgentResidentId}\", 999999)"),
        AgentData("region", "malformed_region", true, "llRequestAgentData((key)\"not-a-key\", DATA_NAME)"),
        AgentUser("region", "userkey_here", true, "llRequestUserKey(\"Nora Present\")"),
        // child: the online leg's child check and the name leg's lack of one.
        AgentData("child", "online_child", true, $"llRequestAgentData((key)\"{AgentChildId}\", DATA_ONLINE)"),
        AgentData("child", "name_child", true, $"llRequestAgentData((key)\"{AgentChildId}\", DATA_NAME)"),
        // account: the seeded cells, the name lookup's shapes and the empty name.
        AgentData("account", "name_account", true, $"llRequestAgentData((key)\"{AgentAccountKey}\", DATA_NAME)"),
        AgentData("account", "born_account", true, $"llRequestAgentData((key)\"{AgentAccountKey}\", DATA_BORN)"),
        AgentData("account", "type_account", true, $"llRequestAgentData((key)\"{AgentAccountKey}\", 11001)"),
        AgentData("account", "payinfo_account", true, $"llRequestAgentData((key)\"{AgentAccountKey}\", DATA_PAYINFO)"),
        AgentData("account", "online_account", true, $"llRequestAgentData((key)\"{AgentAccountKey}\", DATA_ONLINE)"),
        AgentUser("account", "userkey_account", true, "llRequestUserKey(\"Ade Account\")"),
        AgentUser("account", "userkey_dot", true, "llRequestUserKey(\"Ade.Account\")"),
        AgentUser("account", "userkey_third", true, "llRequestUserKey(\"Ade Extra Account\")"),
        AgentUser("account", "userkey_default_last", true, "llRequestUserKey(\"Lane\")"),
        AgentUser("account", "userkey_unknown", true, "llRequestUserKey(\"Zed Unknown\")"),
        AgentUser("account", "userkey_empty", false, "llRequestUserKey(\"\")"),
    };

    private static AgentDataCase[] AgentDataCasesIn(string section) =>
        AgentDataCases.Where(c => c.Section == section).ToArray();

    /// <summary>One privacy case: the script's name, the remote key it asks
    /// about, and the arrangement of the three stubs the section installs once
    /// and resets between cases.</summary>
    private sealed record AgentPrivacyCase(
        string Name,
        UUID Who,
        Action<AgentStubPresence, AgentStubFriends, AgentStubProfiles> Arrange);

    /// <summary>The six DATA_ONLINE cases, each one the pin's own privacy test
    /// answers and at which line of `IsOnlineToThisScript` the answer is set.
    /// Built at call time, not in a static table, because the owner key is
    /// `Owner`'s and the table's other keys are not its own.</summary>
    private static AgentPrivacyCase[] AgentPrivacyCases() => new[]
    {
        // The owner online elsewhere: "1" whatever its setting — the owner
        // branch at 5007 runs before the preference at 5021.
        new AgentPrivacyCase("online_owner_remote_hidden", Owner,
            (p, f, pr) => { p.OnlineElsewhere.Add(Owner); pr.Hidden.Add(Owner); }),
        // A friend of the owner online elsewhere: "1" with the setting ticked —
        // the friends branch at 5011-5012 runs before the preference at 5021.
        new AgentPrivacyCase("online_friend_remote_hidden", AgentFriendKey,
            (p, f, pr) => { p.OnlineElsewhere.Add(AgentFriendKey); pr.Hidden.Add(AgentFriendKey); f.Add(AgentFriendKey, Owner); }),
        // A stranger online elsewhere with the setting clear: "1" (5021-5022).
        new AgentPrivacyCase("online_stranger_remote_clear", AgentStrangerId,
            (p, f, pr) => p.OnlineElsewhere.Add(AgentStrangerId)),
        // A stranger online elsewhere with the setting ticked: "0".
        new AgentPrivacyCase("online_stranger_remote_hidden", AgentStrangerId,
            (p, f, pr) => { p.OnlineElsewhere.Add(AgentStrangerId); pr.Hidden.Add(AgentStrangerId); }),
        // An offer the other side has not answered is not a friendship, so the
        // preference decides: "0" with the setting ticked.
        new AgentPrivacyCase("online_offer_unanswered_remote_hidden", AgentOfferKey,
            (p, f, pr) => { p.OnlineElsewhere.Add(AgentOfferKey); pr.Hidden.Add(AgentOfferKey); f.Add(AgentOfferKey, Owner, theirFlags: -1); }),
        // A friend of the owner who is offline: "0" — `IsOnline` fails at 5006
        // before the friends branch is reached.
        new AgentPrivacyCase("online_friend_offline", AgentOfflineKey,
            (p, f, pr) => f.Add(AgentOfflineKey, Owner)),
    };

    private static string AgentPrivacyExpr(UUID who) =>
        $"llRequestAgentData((key)\"{who}\", DATA_ONLINE)";

    private const string AgentPrimwideAsk = "primwide_ask";
    private const string AgentPrimwideListen = "primwide_listen";

    /// <summary>The rig's idle script: the pin's own
    /// (UserKeyRequestDelayTests.cs 56), with the trailing newline the lsl
    /// file's marker rule needs.</summary>
    private const string AgentIdleName = "idle";
    private const string AgentIdleScript = "default { state_entry() { } }\n";

    /// <summary>One request script: the query it stored, whether the call
    /// answered a key, and — when the case is one the pin raises an event for —
    /// the handler that says the answer.</summary>
    private static string AgentRequestScript(string name, string expr, bool expectsEvent)
    {
        var sb = new StringBuilder();
        sb.Append("key gQ = NULL_KEY;\n");
        sb.Append("default {\n");
        sb.Append("    state_entry() {\n");
        sb.Append("        gQ = " + expr + ";\n");
        sb.Append("        if (gQ != NULL_KEY) llSay(0, \"" + name + " key\");\n");
        sb.Append("        else llSay(0, \"" + name + " null\");\n");
        sb.Append("    }\n");
        if (expectsEvent)
        {
            sb.Append("    dataserver(key query_id, string data) {\n");
            sb.Append("        if (query_id == gQ) llSay(0, \"" + name + " ds \" + data);\n");
            sb.Append("    }\n");
        }
        sb.Append("}\n");
        return sb.ToString();
    }

    /// <summary>The asking script of the `primwide` section: the resident's
    /// name, which both scripts of the prim hear.</summary>
    private static string AgentPrimwideAskScript()
        => AgentRequestScript(AgentPrimwideAsk,
            $"llRequestAgentData((key)\"{AgentResidentId}\", DATA_NAME)", true);

    /// <summary>The listening script of the `primwide` section: no call of its
    /// own, so every line it says came from the other script's query.</summary>
    private static string AgentPrimwideListener()
    {
        var sb = new StringBuilder();
        sb.Append("default {\n");
        sb.Append("    dataserver(key query_id, string data) {\n");
        sb.Append("        llSay(0, \"" + AgentPrimwideListen + " ds \" + data);\n");
        sb.Append("    }\n");
        sb.Append("}\n");
        return sb.ToString();
    }

    /// <summary>Every script the set rezzes, in the order the sections run
    /// them: the region, child and account cases, the privacy cases, the
    /// primwide pair, then the rig's idle script.</summary>
    private static (string Name, string Source)[] AgentDataScriptList()
    {
        var list = new List<(string Name, string Source)>();
        foreach (string section in new[] { "region", "child", "account" })
        {
            foreach (AgentDataCase call in AgentDataCasesIn(section))
                list.Add((call.Name, AgentRequestScript(call.Name, call.Expr, call.ExpectsEvent)));
        }
        foreach (AgentPrivacyCase privacy in AgentPrivacyCases())
            list.Add((privacy.Name, AgentRequestScript(privacy.Name, AgentPrivacyExpr(privacy.Who), true)));
        list.Add((AgentPrimwideAsk, AgentPrimwideAskScript()));
        list.Add((AgentPrimwideListen, AgentPrimwideListener()));
        list.Add((AgentIdleName, AgentIdleScript));
        return list.ToArray();
    }

    /// <summary>agent-data.lsl: every script, each behind a
    /// "// == &lt;name> ==" marker line.</summary>
    private static string AgentDataLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in AgentDataScriptList())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>agent-data-cases.txt: one tab-separated line per script the
    /// set rezzes that the replay drives, `name, kind, section, expr, expects`,
    /// built from the same tables the scripts are, so the two cannot drift. The
    /// rig's idle script is not a case: it carries no said line.</summary>
    private static string AgentDataCasesText()
    {
        var sb = new StringBuilder();
        foreach (AgentDataCase call in AgentDataCases)
        {
            Line(sb, call.Name + "\t" + call.Kind + "\t" + call.Section
                + "\t" + call.Expr + "\t" + (call.ExpectsEvent ? "event" : "silent"));
        }
        foreach (AgentPrivacyCase privacy in AgentPrivacyCases())
            Line(sb, privacy.Name + "\tagentdata\tprivacy\t" + AgentPrivacyExpr(privacy.Who) + "\tevent");
        Line(sb, AgentPrimwideAsk + "\tagentdata\tprimwide\tprimwide\tevent");
        Line(sb, AgentPrimwideListen + "\tlisten\tprimwide\tprimwide\tevent");
        return sb.ToString();
    }

    /// <summary>
    /// Q485's recording: six sections, six harnesses, each asserting the
    /// behaviour the row names before it records what the engine said.
    /// </summary>
    private static string RunAgentData(string revision, bool yengine)
    {
        Section region = RunAgentRegion(yengine);
        Section child = RunAgentChild(yengine);
        Section account = RunAgentAccount(yengine);
        Section privacy = RunAgentPrivacy(yengine);
        Section primwide = RunAgentPrimwide(yengine);
        Section rig = RunAgentRig(yengine);
        Section[] sections = { region, child, account, privacy, primwide, rig };
        string engine = sections[0].Engine;
        foreach (Section section in sections)
            Require(section.Engine == engine, "the agent-data sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the agent-data run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        foreach (var (name, source) in AgentDataScriptList())
            Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (Section section in sections)
            sb.Append(section.Body);
        return sb.ToString();
    }

    // ── The harness and the scene ───────────────────────────────────────────

    /// <summary>The harness the sections run on: the chat module wired, so an
    /// `llSay` is heard, and the engine the section asks for.</summary>
    private static SchedulerHarness AgentHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.AddConfig("Chat"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The section's prim, rezzed the way Q484b's rezzes its own: one
    /// part, one group, owned by the shared owner.</summary>
    private static SceneObjectPart AgentAddPrim(SchedulerHarness h)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = AgentPrimName,
            UUID = AgentPrimId,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = AgentPrimAt;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the prim at local id " + part.LocalId);
        return part;
    }

    /// <summary>One root agent in the scene from a pinned key and two pinned
    /// words, the shape Q484b's adds.</summary>
    private static ScenePresence AgentAddAvatar(SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddScenePresence(h.Scene, data);
        presence.AbsolutePosition = AgentPrimAt + new Vector3(2f, 0f, 0f);
        Require(presence.UUID == id, "the resident is " + presence.UUID + ", not the pinned " + id);
        Require(h.Scene.GetScenePresence(id) != null, "the scene does not resolve the resident " + id);
        Require(!presence.IsChildAgent, "the resident is a child agent");
        Require(presence.Name == first + " " + last,
            "the resident is named '" + presence.Name + "', not " + first + " " + last);
        return presence;
    }

    /// <summary>One CHILD agent in the scene: the same pinned circuit data with
    /// `acd.child` set, introduced without `CompleteMovement`, so the presence
    /// keeps the constructor's `IsChildAgent` that `SceneHelpers.AddChildScenePresence`
    /// leaves.</summary>
    private static ScenePresence AgentAddChildAvatar(SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddChildScenePresence(h.Scene, data);
        presence.AbsolutePosition = AgentPrimAt + new Vector3(2f, 0f, 0f);
        Require(presence.UUID == id, "the child is " + presence.UUID + ", not the pinned " + id);
        Require(h.Scene.GetScenePresence(id) != null, "the scene does not resolve the child " + id);
        Require(presence.IsChildAgent, "the child presence is a root agent");
        Require(presence.Name == first + " " + last,
            "the child is named '" + presence.Name + "', not " + first + " " + last);
        return presence;
    }

    /// <summary>An account seeded at the pin with the cells its answers read,
    /// and the service's own answer for it read back — the two name parts, the
    /// email, and the three cells the recording's account legs answer — before
    /// anything is recorded against it.</summary>
    private static void AgentSeedAccount(SchedulerHarness h, UUID id, string first, string last,
        int created, string title, int flags)
    {
        string email = first.ToLowerInvariant() + "@agent-data.invalid";
        var stored = new UserAccount(h.Scene.RegionInfo.ScopeID, id, first, last, email)
        {
            Created = created,
            UserTitle = title,
            UserFlags = flags,
        };
        UserAccountHelpers.CreateUserWithInventory(h.Scene, stored, "pw");
        var answer = h.Scene.UserAccountService?.GetUserAccount(h.Scene.RegionInfo.ScopeID, id);
        Require(answer != null, "the seeded account " + id + " does not answer GetUserAccount");
        Require(answer.Email == email,
            "the seeded account reads back as '" + answer.Email + "', not " + email);
        Require(answer.FirstName == first && answer.LastName == last,
            "the seeded account reads back as '" + answer.FirstName + " " + answer.LastName
                + "', not " + first + " " + last);
        Require(answer.Created == created,
            "the seeded account reads back Created " + answer.Created + ", not " + created);
        Require(answer.UserTitle == title,
            "the seeded account reads back UserTitle '" + answer.UserTitle + "', not '" + title + "'");
        Require(answer.UserFlags == flags,
            "the seeded account reads back UserFlags " + answer.UserFlags + ", not " + flags);
    }

    // ── The runs ────────────────────────────────────────────────────────────

    /// <summary>Rez one script into the prim, pump until it said every line it
    /// must say and waits, check the count exactly, return the lines and the
    /// queue it left, and clear the transcript so the next case of the section
    /// starts at zero. The count is one per case and one more for a request the
    /// pin raises an event for.</summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunAgentCase(
        SchedulerHarness h, SceneObjectPart part, string what, string script, int count)
    {
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part at local id " + part.LocalId);
        UUID item = h.RezScriptInto(part, script);
        Require(item != UUID.Zero, "the rezzed script " + what + " has no item");
        var entry = part.Inventory.GetInventoryItem(item);
        Require(entry != null, "the rezzed item of " + what + " is not in the part's inventory");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the agent-data case " + what + " did not say every line: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting",
            "the agent-data case " + what + " is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == count,
            "the agent-data case " + what + " said " + h.SaidOn.Count + " lines, not " + count);
        var said = h.SaidOn.ToList();
        h.ClearSaid(item);
        return (said, tap.Queue().Count);
    }

    /// <summary>How many lines a case produces: one for the key's line, and one
    /// more when the pin raises an event for it.</summary>
    private static int AgentCaseLines(AgentDataCase call) => call.ExpectsEvent ? 2 : 1;

    /// <summary>Run a section's cases in order, one script each, into one prim,
    /// and collect every line the section said.</summary>
    private static Section RunAgentSection(SchedulerHarness h, SceneObjectPart part, string section,
        IEnumerable<AgentDataCase> cases)
    {
        var said = new List<(int Channel, string Message)>();
        int queue = 0;
        foreach (AgentDataCase call in cases)
        {
            var result = RunAgentCase(h, part, call.Name,
                AgentRequestScript(call.Name, call.Expr, call.ExpectsEvent), AgentCaseLines(call));
            said.AddRange(result.Said);
            queue += result.Queue;
        }
        return AgentWriteSection(h, part, section, said, queue);
    }

    /// <summary>One section's lines: its header, its prim, its transcript and
    /// its queue.</summary>
    private static Section AgentWriteSection(SchedulerHarness h, SceneObjectPart part, string section,
        List<(int Channel, string Message)> said, int queue)
    {
        var sb = new StringBuilder();
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "prim " + part.UUID + " at " + V(part.ParentGroup.AbsolutePosition));
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the agent-data script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + queue);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunAgentRegion(bool yengine)
    {
        using var h = AgentHarness(yengine);
        var part = AgentAddPrim(h);
        AgentAddAvatar(h, AgentResidentId, AgentResidentFirst, AgentResidentLast);
        Require(h.Scene.GetScenePresence(AgentStrangerId) == null,
            "the stranger key resolves in a scene that never placed it");
        Require(h.Scene.GetScenePresence(AgentChildId) == null,
            "the child key resolves in a scene that placed no child");
        return RunAgentSection(h, part, "region", AgentDataCasesIn("region"));
    }

    private static Section RunAgentChild(bool yengine)
    {
        using var h = AgentHarness(yengine);
        var part = AgentAddPrim(h);
        AgentAddChildAvatar(h, AgentChildId, AgentChildFirst, AgentChildLast);
        Require(h.Scene.GetScenePresence(AgentResidentId) == null,
            "the child section holds the region section's resident, so the child's "
                + "key is not the only presence the legs can answer");
        return RunAgentSection(h, part, "child", AgentDataCasesIn("child"));
    }

    private static Section RunAgentAccount(bool yengine)
    {
        using var h = AgentHarness(yengine);
        var part = AgentAddPrim(h);
        AgentSeedAccount(h, AgentAccountKey, AgentAccountFirst, AgentAccountLast,
            AgentAccountCreated, AgentAccountTitle, AgentAccountFlags);
        AgentSeedAccount(h, AgentLaneKey, AgentLaneFirst, AgentLaneLast,
            AgentLaneCreated, AgentLaneTitle, AgentLaneFlags);
        Require(h.Scene.GetScenePresence(AgentAccountKey) == null,
            "the account's key is also a presence, so the account leg is not the one recording");
        Require(h.Scene.GetScenePresence(AgentLaneKey) == null,
            "the default-last account's key is also a presence, so the name lookup is not the one recording");
        return RunAgentSection(h, part, "account", AgentDataCasesIn("account"));
    }

    /// <summary>The privacy section: one harness, the three stubs installed
    /// once, and every case's stub state reset before its arrangement runs. No
    /// resident is in the scene, so every asked key is remote and the answer
    /// is the one `IsOnlineToThisScript`'s remote legs set.</summary>
    private static Section RunAgentPrivacy(bool yengine)
    {
        using var h = AgentHarness(yengine);
        var part = AgentAddPrim(h);
        Require(h.Scene.GetScenePresence(AgentResidentId) == null,
            "the privacy section holds a resident, so no asked key is remote");
        AgentStubPresence presence = AgentStubPresence.Install(h);
        var friends = new AgentStubFriends();
        var profiles = new AgentStubProfiles();
        h.Scene.RegisterModuleInterface<IFriendsModule>(friends);
        h.Scene.RegisterModuleInterface<IProfileModule>(profiles);
        var said = new List<(int Channel, string Message)>();
        int queue = 0;
        foreach (AgentPrivacyCase privacy in AgentPrivacyCases())
        {
            presence.OnlineElsewhere.Clear();
            profiles.Hidden.Clear();
            friends.Reset();
            privacy.Arrange(presence, friends, profiles);
            var result = RunAgentCase(h, part, privacy.Name,
                AgentRequestScript(privacy.Name, AgentPrivacyExpr(privacy.Who), true), 2);
            said.AddRange(result.Said);
            queue += result.Queue;
        }
        return AgentWriteSection(h, part, "privacy", said, queue);
    }

    /// <summary>The prim-wide section: both scripts rezzed into one prim before
    /// either runs, so the answer the asker draws is delivered to the prim and
    /// the listener hears it too. Three lines — the listener's event, the
    /// asker's key and the asker's event — and no more, in the order the pin
    /// delivers them: the asker sleeps 100 ms (16832) and the listener's event
    /// is queued while it sleeps.</summary>
    private static Section RunAgentPrimwide(bool yengine)
    {
        using var h = AgentHarness(yengine);
        var part = AgentAddPrim(h);
        AgentAddAvatar(h, AgentResidentId, AgentResidentFirst, AgentResidentLast);
        UUID listener = h.RezScriptInto(part, AgentPrimwideListener());
        Require(listener != UUID.Zero, "the listening script has no item");
        Require(part.Inventory.GetInventoryItem(listener) != null,
            "the listening item is not in the part's inventory");
        var tap = new EventTap(h, listener);
        // Both scripts are in the prim, so the asker's three lines are the
        // section's whole transcript: pump on the listener's tap, which runs the
        // same scheduler, and count what the prim said.
        UUID asker = h.RezScriptInto(part, AgentPrimwideAskScript());
        Require(asker != UUID.Zero, "the asking script has no item");
        if (!tap.PumpUntil(() => h.SaidOn.Count >= 3, Cap))
            throw new InvalidOperationException(
                "the primwide section did not say every line: " + h.Diagnose(asker)
                    + DiagnoseLoader(h.Loader, asker));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.SaidOn.Count == 3,
            "the primwide section said " + h.SaidOn.Count + " lines, not 3");
        Require(h.RunStateOf(asker) == "Waiting", "the asking script is " + h.RunStateOf(asker));
        return AgentWriteSection(h, part, "primwide", h.SaidOn.ToList(), tap.Queue().Count);
    }

    // ── The rig: the sleep and the cache times ──────────────────────────────

    /// <summary>The rig's clock-seam state: the source the rig installs reads
    /// these two, so a measurement freezes the clock at `AgentClockNow` and the
    /// read off `NextWakeup` is exact. The seam is process-wide, hence the
    /// install and the null both inside the rig section — the other sections
    /// run on the real clock, which is what lets the primwide asker's 100 ms
    /// sleep expire while the section pumps.</summary>
    private static ulong AgentClockNow;
    private static bool AgentClockFrozen;

    /// <summary>The sleep in ms one call sets on a loaded, idle script (0:
    /// none): the script is rezzed and pumped to `Waiting` on the real clock,
    /// then the clock is frozen at the reading and the call runs on the script's
    /// own API object from this thread, the way the pin's
    /// UserKeyRequestDelayTests.cs 53-68 measures its own.</summary>
    private static int AgentSleepOf(SchedulerHarness h, Action<LSLSystemAPI> ask)
    {
        UUID item = h.RezScript(AgentIdleScript);
        Require(item != UUID.Zero, "the rig script has no item");
        Require(h.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap),
            "the rig script never loaded: " + h.RunStateOf(item) + DiagnoseLoader(h.Loader, item));
        RuntimeState st = (RuntimeState)h.StateOf(item);
        Require(st != null, "the rig script has no interpreter state");
        LSLSystemAPI api = h.ApiFor(item);
        Require(api != null, "the rig script has no loaded API");
        AgentClockNow = (ulong)Environment.TickCount64;
        AgentClockFrozen = true;
        try
        {
            st.RunState = RuntimeState.Status.Waiting;
            st.NextWakeup = 0;
            ask(api);
            return st.RunState == RuntimeState.Status.Sleeping
                ? (int)((long)st.NextWakeup - (long)AgentClockNow)
                : 0;
        }
        finally
        {
            AgentClockFrozen = false;
        }
    }

    /// <summary>One measured sleep: the value the pin sets, asserted before it
    /// is recorded, so the rig section cannot record a wrong sleep as if it
    /// were the pin's.</summary>
    private static int AgentMeasuredSleep(SchedulerHarness h, string what, int want,
        Action<LSLSystemAPI> ask)
    {
        int got = AgentSleepOf(h, ask);
        Require(got == want,
            "the rig case " + what + " slept " + got + " ms, not " + want);
        return got;
    }

    /// <summary>One of the pin's `UserAccountCache` expiration constants, read
    /// by reflection: the oracle does not reference CoreModules, and the
    /// constants are private, so the type is found among the loaded assemblies
    /// (the account service SceneHelpers starts loads it) or loaded by name,
    /// and the field read as a raw constant. The 300000 ms sweep the two
    /// `ExpiringCacheOS` fields are built with (44-45) is a field initializer
    /// and not readable this way; it is cited in the file header instead.</summary>
    private static object AgentCacheConst(string name)
    {
        const string cacheType =
            "OpenSim.Region.CoreModules.ServiceConnectorsOut.UserAccounts.UserAccountCache";
        Type cache = null;
        foreach (Assembly asm in AppDomain.CurrentDomain.GetAssemblies())
        {
            cache = asm.GetType(cacheType);
            if (cache != null) break;
        }
        if (cache == null)
            cache = Assembly.Load("OpenSim.Region.CoreModules").GetType(cacheType);
        Require(cache != null, "the pin's UserAccountCache type is not loadable");
        FieldInfo field = cache.GetField(name, BindingFlags.NonPublic | BindingFlags.Static);
        Require(field != null, "UserAccountCache has no const " + name);
        return field.GetRawConstantValue();
    }

    private static Section RunAgentRig(bool yengine)
    {
        using var h = AgentHarness(yengine);
        AgentAddAvatar(h, AgentResidentId, AgentResidentFirst, AgentResidentLast);
        var sb = new StringBuilder();
        Line(sb, "section rig");
        Line(sb, "engine " + h.Engine.Name);
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(
            () => AgentClockFrozen ? AgentClockNow : (ulong)Environment.TickCount64);
        try
        {
            // The six sleeps: 100 for a request that goes to the lookup
            // (16832's ScriptSleep and 21052's USER_KEY_REQUEST_DELAY at
            // 21006), none for the empty name (21011) and for the name the
            // here-scan finds (21052). The codes are DATA_ONLINE 1, DATA_NAME 2
            // and DATA_BORN 3 (SlConst.cs 69, 68 and 67).
            Line(sb, "sleep userkey_absent " + AgentMeasuredSleep(h, "userkey_absent", 100,
                api => api.llRequestUserKey("Absent Person")));
            Line(sb, "sleep userkey_here " + AgentMeasuredSleep(h, "userkey_here", 0,
                api => api.llRequestUserKey(AgentResidentFirst + " " + AgentResidentLast)));
            Line(sb, "sleep userkey_empty " + AgentMeasuredSleep(h, "userkey_empty", 0,
                api => api.llRequestUserKey("")));
            Line(sb, "sleep agentdata_absent " + AgentMeasuredSleep(h, "agentdata_absent", 100,
                api => api.llRequestAgentData(AgentStrangerId.ToString(), 3)));
            Line(sb, "sleep agentdata_malformed " + AgentMeasuredSleep(h, "agentdata_malformed", 100,
                api => api.llRequestAgentData("not-a-key", 2)));
            Line(sb, "sleep agentdata_local " + AgentMeasuredSleep(h, "agentdata_local", 100,
                api => api.llRequestAgentData(AgentResidentId.ToString(), 1)));
            // The three cache times, read off the pin's own constants.
            Line(sb, "cache CACHE_ALIEN_EXPIRATION_SECONDS "
                + AgentCacheConst("CACHE_ALIEN_EXPIRATION_SECONDS"));
            Line(sb, "cache CACHE_EXPIRATION_SECONDS "
                + AgentCacheConst("CACHE_EXPIRATION_SECONDS"));
            Line(sb, "cache CACHE_NULL_EXPIRATION_SECONDS "
                + AgentCacheConst("CACHE_NULL_EXPIRATION_SECONDS"));
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
        return new Section(h.Engine.Name, sb.ToString());
    }

    // ── The privacy stubs ───────────────────────────────────────────────────

    // The three seams the pin's own privacy test installs
    // (Tests/InWorldz.Phlox.Tests/DataOnlinePrivacyTests.cs, MPL-2.0, not
    // copied): Ferroan's own implementations of the same three, answering what
    // that test's stubs answer. The pin's stubs also capture the thread each
    // lookup ran on (`TheLookupsRunOffTheSchedulerThread`); that capture is
    // plumbing, not an answer, and stays out of the recording.

    /// <summary>A presence service reporting the keys in `OnlineElsewhere` as
    /// root agents in another region: `IsOnline`'s leg at 4992-4993 reads the
    /// array for any entry whose `RegionID` is not the zero key.</summary>
    private class AgentStubPresence : DispatchProxy
    {
        public readonly HashSet<UUID> OnlineElsewhere = new();

        // DispatchProxy.Create's `new()` constraint needs a constructor a
        // caller outside the class can reach, which a private nested class's
        // implicit one is not, and Create generates a subclass, so the class
        // is not sealed.
        public AgentStubPresence()
        {
        }

        public static AgentStubPresence Install(SchedulerHarness h)
        {
            IPresenceService proxy = Create<IPresenceService, AgentStubPresence>();
            FieldInfo field = typeof(Scene).GetField(
                "m_PresenceService", BindingFlags.NonPublic | BindingFlags.Instance);
            Require(field != null, "the scene has no m_PresenceService field to replace");
            field.SetValue(h.Scene, proxy);
            return (AgentStubPresence)(object)proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args)
        {
            if (method.Name == nameof(IPresenceService.GetAgents))
            {
                var asked = new List<PresenceInfo>();
                foreach (string id in (string[])args[0])
                    if (UUID.TryParse(id, out UUID agent) && OnlineElsewhere.Contains(agent))
                        asked.Add(new PresenceInfo { UserID = id, RegionID = UUID.Random() });
                return asked.ToArray();
            }
            if (method.Name == nameof(IPresenceService.GetAgent)) return null;
            return method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;
        }
    }

    /// <summary>Friends as the friends service holds them: each user's list of
    /// (friend, their flags), a -1 row being an offer the other side has not
    /// answered — the flag `IsFriendInService`'s leg at 5011-5012 reads.</summary>
    private sealed class AgentStubFriends : IFriendsModule
    {
        private readonly Dictionary<UUID, List<(UUID friend, int theirFlags)>> m_lists = new();

        /// <summary>A friendship between a and b; theirFlags -1 on a's row is
        /// an offer b has not answered, which leaves b's row unwritten.</summary>
        public void Add(UUID a, UUID b, int theirFlags = 1)
        {
            lock (m_lists)
            {
                if (!m_lists.TryGetValue(a, out var la)) m_lists[a] = la = new();
                la.Add((b, theirFlags));
                if (theirFlags == -1) return;
                if (!m_lists.TryGetValue(b, out var lb)) m_lists[b] = lb = new();
                lb.Add((a, 1));
            }
        }

        /// <summary>The section runner's per-case clear; the pin's stub is
        /// built per test and has none.</summary>
        public void Reset()
        {
            lock (m_lists) m_lists.Clear();
        }

        public bool IsFriendInService(UUID userID, UUID friendID)
        {
            lock (m_lists)
                return m_lists.TryGetValue(userID, out var l)
                    && l.Exists(f => f.friend == friendID && f.theirFlags != -1);
        }

        // The cache-only members, inert: the avatars asked about are not on
        // this simulator.
        public bool AreFriendsCached(UUID userID) => false;
        public FriendInfo[] GetFriendsFromCache(UUID userID) => Array.Empty<FriendInfo>();
        public void AddFriendship(IClientAPI client, UUID friendID) { }
        public void RemoveFriendship(IClientAPI client, UUID exFriendID) { }
        public int GetRightsGrantedByFriend(UUID userID, UUID friendID) => 0;
        public void GrantRights(IClientAPI remoteClient, UUID friendID, int perms) { }
        public void IsNowRoot(ScenePresence sp) { }
        public bool SendFriendsOnlineIfNeeded(IClientAPI client) => false;
        public bool IsFriendOnline(UUID userID, UUID friendID) => false;
        public void CacheFriendsOnline(UUID userID, List<UUID> friendsOnline, bool online) { }
        public void CacheFriendOnline(UUID userID, UUID friendOnline, bool online) { }
        public List<UUID> GetCachedFriendsOnline(UUID userID) => new();
        public bool IsFriend(UUID userID, UUID friendID) => false;
    }

    /// <summary>User preferences as the profiles service holds them: `Visible`
    /// false for the keys in `Hidden`, which is the directory-visibility box
    /// the preference leg at 5021-5022 reads.</summary>
    private sealed class AgentStubProfiles : IProfileModule
    {
        public readonly HashSet<UUID> Hidden = new();

        public UserPreferences GetUserPreferences(UUID userID) =>
            new() { UserId = userID, Visible = !Hidden.Contains(userID) };

        public void RequestAvatarProperties(IClientAPI remoteClient, UUID avatarID) { }
    }
}