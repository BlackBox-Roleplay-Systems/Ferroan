// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q484b (P4.G9.10b): the two requests and the name→key lookup, recorded from a
// real Phlox engine on the Tranquillity pin.
//
// The three bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: `llRequestUsername` 4900-4931,
// `llRequestDisplayName` 4889-4892 (the one-line delegation to the former) and
// `llName2Key` 5169-5192.
//
// A request draws its query key from `UUID.Random()` (`NewDataserverQuery`
// 846-851), so no case can carry one: every request script stores the key in
// `gQ`, says whether the call answered a key or the zero key, and — when the
// case is one the pin raises an event for — carries a `dataserver` handler that
// compares `query_id == gQ` and says the answer's text. That is the shape
// `simulator-data`'s scripts carry for the same reason, and the two lines a
// request case produces, the key's line and then the event's, are the order the
// pin's sleeping script delivers them in.
//
// One script per case, rezzed into one prim per section and pumped to `Waiting`
// before the next, so the recording's order is the case order and not the order
// two cases' 100 ms sleeps happened to expire in. Five sections, five harnesses:
//
//   region   one root resident, "Nora Present", and the script's own prim. The
//            presence leg of both requests (4910-4913), the zero key and the
//            malformed id (4902), a stranger key with no account behind it
//            (4917-4925, the owed silence), and `llName2Key`'s in-region scan
//            (5177-5186) over a dot, a run of spaces, a mixed case, a name with
//            a third part and a name with no second part.
//   child    the same prim with a child agent instead of a root. `llRequestUsername`
//            is the one body in Q484's six that tests `IsChildAgent` (4910), so
//            a child's key answers the key with no event — the account leg finds
//            nothing in this section — and `llName2Key`'s scan skips the child
//            (5181) and answers the zero key for a name the region holds.
//   account  accounts seeded at the pin the way the email set seeds one, and no
//            avatar in the region. The account leg of both requests (4916,
//            4927) and `llName2Key`'s fallback (5189-5191), including the
//            `"Resident"` default at 5175 proved by an account whose last name
//            is Resident.
//   primwide two scripts in one prim, one asking and one only listening: the
//            answer reaches every script of the asker's prim and not the asker
//            alone (`PostDataserverEvent` 19538-19546 over `PhloxEngine.cs`
//            2137-2163), which is the delivery the row's prim-wide clause names.
//   nonascii a resident with non-ASCII name parts, and the invariant-culture
//            compare over both the request's answer and the scan's match.
//
// What the recording cannot carry is recorded beside it, not here: a name made
// only of spaces and dots splits to an empty array at 5173 and 5174's `parts[0]`
// raises `IndexOutOfRangeException`, which stops the script, and this set's run
// requires every script to reach `Waiting`. The bug is
// `docs/tranquillity-bugs/tb408-llname2key-separator-only-name.md`; Ferroan's answer
// to it is a refusal that stops the script the same way.
//
// The lines read: `pin`, then `engine`, one `script <name> <sha256>` per script
// the set rezzes, and per section `section`, `engine`, `prim <uuid> at <x> <y>
// <z>`, one `said 0 <hex>` per line the scripts said (the message's UTF-8 bytes
// in lowercase hex, so an empty answer is the case name, a `20` space byte and
// nothing after), and `queue`.

using OpenSim.Services.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class NameRequestsSet : RecordingSet
    {
        public override string Name => "name-requests";

        public override string Record(string revision, bool yengine) =>
            RunNameRequests(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("name-requests.lsl", NameRequestsLsl()),
                ("name-requests-cases.txt", NameRequestsCasesText()),
            };
    }

    // ── The pinned ids and words ────────────────────────────────────────────

    private static readonly UUID NameResidentId =
        UUID.Parse("00000000-0000-0000-0000-000048400011");
    private static readonly UUID NameChildId =
        UUID.Parse("00000000-0000-0000-0000-000048400012");
    private static readonly UUID NamePrimId =
        UUID.Parse("00000000-0000-0000-0000-000048400013");
    private static readonly UUID NameStrangerId =
        UUID.Parse("00000000-0000-0000-0000-000048400014");
    private static readonly UUID NameNonAsciiId =
        UUID.Parse("00000000-0000-0000-0000-000048400015");
    private static readonly UUID NameAccountKey =
        UUID.Parse("00000000-0000-0000-0000-000048400016");
    private static readonly UUID NameResidentAccountKey =
        UUID.Parse("00000000-0000-0000-0000-000048400017");

    private const string NameZeroKey = "00000000-0000-0000-0000-000000000000";

    private const string NameResidentFirst = "Nora";
    private const string NameResidentLast = "Present";
    private const string NameChildFirst = "Cal";
    private const string NameChildLast = "Child";
    private const string NameNonAsciiFirst = "Ærø";
    private const string NameNonAsciiLast = "Lund";
    private const string NameAccountFirst = "Ade";
    private const string NameAccountLast = "Account";
    private const string NameResidentAccountFirst = "Lane";
    private const string NameResidentDefaultLast = "Resident";

    private const string NamePrimName = "NameRequestsPrim";
    private static readonly Vector3 NamePrimAt = new(12.5f, 40f, 23f);

    // ── The cases ───────────────────────────────────────────────────────────

    /// <summary>One case: the section it runs in, the script's name, whether the
    /// script asks through a request (and so carries a query key and, when
    /// <see cref="ExpectsEvent"/> is set, a `dataserver` handler) or calls
    /// `llName2Key` (and so answers a value), and the LSL expression.</summary>
    private sealed record NameCase(
        string Section, string Name, bool Request, bool ExpectsEvent, string Expr);

    private static NameCase NameRequest(string section, string name, bool expectsEvent, string expr)
        => new(section, name, true, expectsEvent, expr);

    private static NameCase NameLookup(string section, string name, string expr)
        => new(section, name, false, false, expr);

    private static readonly NameCase[] NameRequestCases =
    {
        // region: the presence leg, the two refusals and the stranger's silence.
        NameRequest("region", "username_avatar", true, $"llRequestUsername((key)\"{NameResidentId}\")"),
        NameRequest("region", "displayname_avatar", true, $"llRequestDisplayName((key)\"{NameResidentId}\")"),
        NameRequest("region", "username_zero", false, $"llRequestUsername((key)\"{NameZeroKey}\")"),
        NameRequest("region", "username_malformed", false, "llRequestUsername((key)\"not-a-key\")"),
        NameRequest("region", "username_stranger", false, $"llRequestUsername((key)\"{NameStrangerId}\")"),
        // child: 4910's `!sp.IsChildAgent`, and the scan's own skip at 5181.
        NameRequest("child", "username_child", false, $"llRequestUsername((key)\"{NameChildId}\")"),
        NameLookup("child", "name2key_child", $"llName2Key(\"{NameChildFirst} {NameChildLast}\")"),
        // region: the in-region scan, its split and its default.
        NameLookup("region", "name2key_avatar", "llName2Key(\"Nora Present\")"),
        NameLookup("region", "name2key_case", "llName2Key(\"nora pReSeNt\")"),
        NameLookup("region", "name2key_dot", "llName2Key(\"Nora.Present\")"),
        NameLookup("region", "name2key_spaces", "llName2Key(\"  Nora   Present  \")"),
        NameLookup("region", "name2key_remainder", "llName2Key(\"Nora Present Extra\")"),
        NameLookup("region", "name2key_default_last", "llName2Key(\"Nora\")"),
        NameLookup("region", "name2key_unknown", "llName2Key(\"Zed Unknown\")"),
        // account: the seeded accounts, and no avatar in the region.
        NameRequest("account", "username_account", true, $"llRequestUsername((key)\"{NameAccountKey}\")"),
        NameRequest("account", "displayname_account", true, $"llRequestDisplayName((key)\"{NameAccountKey}\")"),
        NameLookup("account", "name2key_account", $"llName2Key(\"{NameAccountFirst} {NameAccountLast}\")"),
        NameLookup("account", "name2key_default_resident", $"llName2Key(\"{NameResidentAccountFirst}\")"),
        NameLookup("account", "name2key_account_unknown", "llName2Key(\"Nobody Here\")"),
        // nonascii: the invariant-culture compare over two name parts.
        NameRequest("nonascii", "username_nonascii", true, $"llRequestUsername((key)\"{NameNonAsciiId}\")"),
        NameLookup("nonascii", "name2key_nonascii", $"llName2Key(\"{NameNonAsciiFirst} {NameNonAsciiLast}\")"),
        NameLookup("nonascii", "name2key_nonascii_case", "llName2Key(\"ærø LUND\")"),
    };

    private const string NamePrimwideAsk = "primwide_ask";
    private const string NamePrimwideListen = "primwide_listen";

    private static NameCase[] NameCasesIn(string section) =>
        NameRequestCases.Where(c => c.Section == section).ToArray();

    /// <summary>One request script: the query it stored, whether the call
    /// answered a key, and — when the case is one the pin raises an event for —
    /// the handler that says the answer.</summary>
    private static string NameRequestScript(string name, string expr, bool expectsEvent)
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

    /// <summary>One `llName2Key` script: the key it got, printed. The zero key
    /// prints as itself, so the recording reads a refusal as its own bytes.</summary>
    private static string NameLookupScript(string name, string expr)
    {
        var sb = new StringBuilder();
        sb.Append("default {\n");
        sb.Append("    state_entry() {\n");
        sb.Append("        llSay(0, \"" + name + " \" + " + expr + ");\n");
        sb.Append("    }\n");
        sb.Append("}\n");
        return sb.ToString();
    }

    private static string NameScript(NameCase call)
        => call.Request
            ? NameRequestScript(call.Name, call.Expr, call.ExpectsEvent)
            : NameLookupScript(call.Name, call.Expr);

    /// <summary>The asking script of the `primwide` section: the resident's
    /// name, which both scripts of the prim hear.</summary>
    private static string NamePrimwideAskScript()
        => NameRequestScript(NamePrimwideAsk, $"llRequestUsername((key)\"{NameResidentId}\")", true);

    /// <summary>The listening script of the `primwide` section: no call of its
    /// own, so every line it says came from the other script's query.</summary>
    private static string NamePrimwideListener()
    {
        var sb = new StringBuilder();
        sb.Append("default {\n");
        sb.Append("    dataserver(key query_id, string data) {\n");
        sb.Append("        llSay(0, \"" + NamePrimwideListen + " ds \" + data);\n");
        sb.Append("    }\n");
        sb.Append("}\n");
        return sb.ToString();
    }

    /// <summary>Every script the set rezzes, in the order the sections run them:
    /// the region cases, the child's, the account's and the non-ASCII section's
    /// cases, then the primwide pair.</summary>
    private static (string Name, string Source)[] NameRequestsScriptList()
    {
        var list = new List<(string Name, string Source)>();
        foreach (string section in new[] { "region", "child", "account", "nonascii" })
        {
            foreach (NameCase call in NameCasesIn(section))
                list.Add((call.Name, NameScript(call)));
        }
        list.Add((NamePrimwideAsk, NamePrimwideAskScript()));
        list.Add((NamePrimwideListen, NamePrimwideListener()));
        return list.ToArray();
    }

    /// <summary>name-requests.lsl: every script, each behind a
    /// "// == &lt;name> ==" marker line.</summary>
    private static string NameRequestsLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in NameRequestsScriptList())
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>name-requests-cases.txt: one tab-separated line per script the
    /// set rezzes, `name, kind, section, expr, expects`, built from the same
    /// table the scripts are, so the two cannot drift.</summary>
    private static string NameRequestsCasesText()
    {
        var sb = new StringBuilder();
        foreach (NameCase call in NameRequestCases)
        {
            Line(sb, call.Name + "\t" + (call.Request ? "request" : "name2key") + "\t" + call.Section
                + "\t" + call.Expr + "\t" + (call.ExpectsEvent ? "event" : "silent"));
        }
        Line(sb, NamePrimwideAsk + "\trequest\tprimwide\tprimwide\tevent");
        Line(sb, NamePrimwideListen + "\tlisten\tprimwide\tprimwide\tevent");
        return sb.ToString();
    }

    /// <summary>
    /// Q484b's recording: five sections, five harnesses, each asserting the
    /// behaviour the row names before it records what the engine said.
    /// </summary>
    private static string RunNameRequests(string revision, bool yengine)
    {
        Section region = RunNameRegion(yengine);
        Section child = RunNameChild(yengine);
        Section account = RunNameAccount(yengine);
        Section primwide = RunNamePrimwide(yengine);
        Section nonascii = RunNameNonAscii(yengine);
        Section[] sections = { region, child, account, primwide, nonascii };
        string engine = sections[0].Engine;
        foreach (Section section in sections)
            Require(section.Engine == engine, "the name-requests sections ran on different engines");
        Require(engine == "InWorldz.Phlox", "the name-requests run engine is " + engine);

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + engine);
        foreach (var (name, source) in NameRequestsScriptList())
            Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (Section section in sections)
            sb.Append(section.Body);
        return sb.ToString();
    }

    // ── The harness and the scene ───────────────────────────────────────────

    /// <summary>The harness `frame-names` runs on: the chat module wired, so an
    /// `llSay` is heard, and the engine the section asks for.</summary>
    private static SchedulerHarness NameHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.AddConfig("Chat"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The section's prim, rezzed the way `frame-names` rezzes its
    /// own: one part, one group, owned by the shared owner.</summary>
    private static SceneObjectPart NameAddPrim(SchedulerHarness h)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = NamePrimName,
            UUID = NamePrimId,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = NamePrimAt;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the prim at local id " + part.LocalId);
        return part;
    }

    /// <summary>One root agent in the scene from a pinned key and two pinned
    /// words, the shape `frame-names`'s present section uses.</summary>
    private static ScenePresence NameAddAvatar(SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddScenePresence(h.Scene, data);
        presence.AbsolutePosition = NamePrimAt + new Vector3(2f, 0f, 0f);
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
    /// leaves. Q484a's record names this row as the first of the six bodies that
    /// reads the flag.</summary>
    private static ScenePresence NameAddChildAvatar(SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddChildScenePresence(h.Scene, data);
        presence.AbsolutePosition = NamePrimAt + new Vector3(2f, 0f, 0f);
        Require(presence.UUID == id, "the child is " + presence.UUID + ", not the pinned " + id);
        Require(h.Scene.GetScenePresence(id) != null, "the scene does not resolve the child " + id);
        Require(presence.IsChildAgent, "the child presence is a root agent");
        Require(presence.Name == first + " " + last,
            "the child is named '" + presence.Name + "', not " + first + " " + last);
        return presence;
    }

    /// <summary>An account seeded at the pin the way the email set seeds one,
    /// and the service's own answer for it read back — the two name parts and
    /// the email — before anything is recorded against it.</summary>
    private static void NameSeedAccount(SchedulerHarness h, UUID id, string first, string last)
    {
        string email = first.ToLowerInvariant() + "@name-requests.invalid";
        var stored = new UserAccount(h.Scene.RegionInfo.ScopeID, id, first, last, email);
        UserAccountHelpers.CreateUserWithInventory(h.Scene, stored, "pw");
        var answer = h.Scene.UserAccountService?.GetUserAccount(h.Scene.RegionInfo.ScopeID, id);
        Require(answer != null, "the seeded account " + id + " does not answer GetUserAccount");
        Require(answer.Email == email,
            "the seeded account reads back as '" + answer.Email + "', not " + email);
        Require(answer.FirstName == first && answer.LastName == last,
            "the seeded account reads back as '" + answer.FirstName + " " + answer.LastName
                + "', not " + first + " " + last);
    }

    // ── The runs ────────────────────────────────────────────────────────────

    /// <summary>Rez one script into the prim, pump until it said every line it
    /// must say and waits, check the count exactly, return the lines and the
    /// queue it left, and clear the transcript so the next case of the section
    /// starts at zero. The count is one per case and one more for a request the
    /// pin raises an event for.</summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunNameCase(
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
                "the name-requests case " + what + " did not say every line: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting",
            "the name-requests case " + what + " is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == count,
            "the name-requests case " + what + " said " + h.SaidOn.Count + " lines, not " + count);
        var said = h.SaidOn.ToList();
        h.ClearSaid(item);
        return (said, tap.Queue().Count);
    }

    /// <summary>How many lines a request case produces: one for the key's line,
    /// and one more when the pin raises an event for it.</summary>
    private static int NameCaseLines(NameCase call) => call.ExpectsEvent ? 2 : 1;

    /// <summary>Run a section's cases in order, one script each, into one prim,
    /// and collect every line the section said.</summary>
    private static Section RunNameSection(SchedulerHarness h, SceneObjectPart part, string section,
        IEnumerable<NameCase> cases)
    {
        var said = new List<(int Channel, string Message)>();
        int queue = 0;
        foreach (NameCase call in cases)
        {
            var result = RunNameCase(h, part, call.Name, NameScript(call), NameCaseLines(call));
            said.AddRange(result.Said);
            queue += result.Queue;
        }
        return NameWriteSection(h, part, section, said, queue);
    }

    /// <summary>One section's lines: its header, its prim, its transcript and
    /// its queue.</summary>
    private static Section NameWriteSection(SchedulerHarness h, SceneObjectPart part, string section,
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
                    "the name-requests script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + queue);
        return new Section(h.Engine.Name, sb.ToString());
    }

    private static Section RunNameRegion(bool yengine)
    {
        using var h = NameHarness(yengine);
        var part = NameAddPrim(h);
        NameAddAvatar(h, NameResidentId, NameResidentFirst, NameResidentLast);
        Require(h.Scene.GetScenePresence(NameStrangerId) == null,
            "the stranger key resolves in a scene that never placed it");
        Require(h.Scene.GetScenePresence(NameChildId) == null,
            "the child key resolves in a scene that placed no child");
        return RunNameSection(h, part, "region", NameCasesIn("region"));
    }

    private static Section RunNameChild(bool yengine)
    {
        using var h = NameHarness(yengine);
        var part = NameAddPrim(h);
        NameAddChildAvatar(h, NameChildId, NameChildFirst, NameChildLast);
        Require(h.Scene.GetScenePresence(NameResidentId) == null,
            "the child section holds the region section's resident, so the child's "
                + "key is not the only presence the leg can answer");
        return RunNameSection(h, part, "child", NameCasesIn("child"));
    }

    private static Section RunNameAccount(bool yengine)
    {
        using var h = NameHarness(yengine);
        var part = NameAddPrim(h);
        NameSeedAccount(h, NameAccountKey, NameAccountFirst, NameAccountLast);
        NameSeedAccount(h, NameResidentAccountKey, NameResidentAccountFirst, NameResidentDefaultLast);
        Require(h.Scene.GetScenePresence(NameAccountKey) == null,
            "the account's key is also a presence, so the account leg is not the one recording");
        return RunNameSection(h, part, "account", NameCasesIn("account"));
    }

    /// <summary>The prim-wide section: both scripts rezzed into one prim before
    /// either runs, so the answer the asker draws is delivered to the prim and
    /// the listener hears it too. Three lines — the asker's key, the asker's
    /// event and the listener's event — and no more.</summary>
    private static Section RunNamePrimwide(bool yengine)
    {
        using var h = NameHarness(yengine);
        var part = NameAddPrim(h);
        NameAddAvatar(h, NameResidentId, NameResidentFirst, NameResidentLast);
        UUID listener = h.RezScriptInto(part, NamePrimwideListener());
        Require(listener != UUID.Zero, "the listening script has no item");
        Require(part.Inventory.GetInventoryItem(listener) != null,
            "the listening item is not in the part's inventory");
        var tap = new EventTap(h, listener);
        // Both scripts are in the prim, so the asker's three lines are the
        // section's whole transcript: pump on the listener's tap, which runs the
        // same scheduler, and count what the prim said.
        UUID asker = h.RezScriptInto(part, NamePrimwideAskScript());
        Require(asker != UUID.Zero, "the asking script has no item");
        if (!tap.PumpUntil(() => h.SaidOn.Count >= 3, Cap))
            throw new InvalidOperationException(
                "the primwide section did not say every line: " + h.Diagnose(asker)
                    + DiagnoseLoader(h.Loader, asker));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.SaidOn.Count == 3,
            "the primwide section said " + h.SaidOn.Count + " lines, not 3");
        Require(h.RunStateOf(asker) == "Waiting", "the asking script is " + h.RunStateOf(asker));
        return NameWriteSection(h, part, "primwide", h.SaidOn.ToList(), tap.Queue().Count);
    }

    private static Section RunNameNonAscii(bool yengine)
    {
        using var h = NameHarness(yengine);
        var part = NameAddPrim(h);
        NameAddAvatar(h, NameNonAsciiId, NameNonAsciiFirst, NameNonAsciiLast);
        return RunNameSection(h, part, "nonascii", NameCasesIn("nonascii"));
    }
}