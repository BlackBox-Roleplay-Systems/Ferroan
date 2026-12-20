// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// save-appearance.txt: Q515's recording (P4.G14.5, "Save appearance" —
// osAgentSaveAppearance and osOwnerSaveAppearance, both forms each), nine
// sections, one harness each.
//
// # What the pin does, and what this records
//
// At Pin10 7dbaf74dd6 the four calls are the Phlox host layer's, not
// OpenSimulator's: `LSLSystemAPI.cs` 12194-12210 and 13255-13270. Neither
// writes a notecard into the prim. The second argument is an **outfit name**,
// the body calls `IBotManager.SaveOutfitToDatabase`
// (`BotManager.cs` 1594-1625), which copies the owner's `AvatarAppearance`
// into the module's two in-memory maps under `OutfitKey(owner, name)`
// (323-327, the lowercase hex of MD5 over `owner + ":" + name.ToLowerInvariant()`
// parsed as a UUID), and the call answers that key's text. The prim's inventory
// and the asset service are not touched, so there is no notecard text to record
// and no `PackForNotecard` or `GetFormattedXml` byte to pin; `docs/found/Q515.md`
// records the row's sentence against the pin. The pin's own test agrees:
// `Tests/InWorldz.Phlox.Tests/OsslMiscRowTests.cs` 98-113 rez's a script that
// says `saved=` + the answer for a random key and asserts the all-zeros key and
// one DEBUG_CHANNEL shout holding "no such agent".
//
// The sections, and what each tells apart:
//
// - agent-default: the shipped stance, no `[OSSL]` key at all, so the gate's
//   threat maximum is its own default `VeryLow` (OsslGate.cs 93-107) and the
//   call's `OsslCheck(TlVeryHigh, "osAgentSaveAppearance")` (LSLSystemAPI.cs
//   12200) is refused and the script stops. The script says "before" first so
//   the recording carries a line that did run beside the stop.
// - owner-default: the same stance against the owner pair, whose body opens
//   `OsslCheck(TlHigh, ...)` (13265). The two refusals name different threat
//   levels, so an implementation that gave both calls one level fails here.
// - agent-shipped-line / owner-shipped-line: the shipped `Allow_` lines
//   themselves (`osslDefaultEnable.ini` 202 and 190, both
//   `ESTATE_MANAGER,ESTATE_OWNER` — the owner line through `${OSSL|osslParcelO}`,
//   empty at 62, so the same two roles). A role list never compares threat
//   levels (OsslGate.cs 207-211), and the harness's prim owner and the estate
//   owner are random UUIDs (SchedulerHarness.cs 118, SceneHelpers.cs 158) that
//   are neither, so the call falls through to the bare
//   `{function} permission denied` (OsslGate.cs 241). Ferroan's gate ships
//   `NoWorld` (D229), which grants no role token, so the refusal is the one both
//   sides record; the estate-allowed half waits for the Phase 5 estate data
//   behind `OsslWorld`, as docs/found/Q544.md and GridInfo.cs 40-49 record.
// - agent-allow-false: `Allow_osAgentSaveAppearance = false` at `VeryLow`,
//   which refuses with the region's own text — `osAgentSaveAppearance disabled
//   in region configuration` (OsslGate.cs 213-215) — whatever the threat level.
// - owner-switch-off: the master switch off (`AllowOSFunctions = false`) with
//   the threat level high enough for the call otherwise: the pin's `Check`
//   tests the switch before the per-function test (OsslGate.cs 121-128) and the
//   call dies with the bare `Check()`'s text, "OSSL Permission Error: All unsafe
//   OSSL funtions disabled", the upstream typo and all (115-119).
// - agent-full: `OSFunctionThreatLevel = VeryHigh` lets both pairs through, the
//   pin's own `IBotManager` registered on the scene, and two avatars seated as
//   root presences. One script answers eight calls, and every line names a case
//   a wrong implementation would answer differently:
//   `absent` is a key no presence holds, so the shout and the all-zeros key
//   (12203-12204); `zero` is `NULL_KEY`, refused by the body's own
//   `agentId == UUID.Zero` test (12201-12202) with no shout; `saved`,
//   `saved-huds0` and `saved-huds1` are the same avatar and the same name under
//   the two-argument form, `includeHuds` 0 and `includeHuds` 1, and all three
//   answer the one key, because the integer is accepted and not applied
//   (12197-12198) — an implementation that filtered the HUD attachments out on
//   `includeHuds` 0, as upstream's `PackForNotecard(NoHuds)` does
//   (`AvatarAppearance.cs` 923-926), answers a different key or refuses;
//   `upper` is the same avatar under an upper-case name and answers the **same**
//   key, because the fold is `ToLowerInvariant` over the hashed text (326): the
//   two names are one entry, and the entry's name is the one the last write gave
//   it — here `again`'s "outfit", not `upper`'s "OUTFIT". An implementation that
//   keyed on the raw name answers a second key and leaves two entries. `other`
//   is a second seated avatar under the same name, whose key differs because the
//   key is scoped to the argument's owner and not to the prim's; `again` repeats
//   `saved`, and the pin's dictionary write replaces the entry under the one key
//   (1612-1622) rather than adding a second. The set also asserts the store's own
//   contents and the stored name through `GetBotOutfitsByOwner` (IBotManager.cs
//   216), so a call that answered a key without writing anything, or that kept
//   the first name it saw under a key, fails here.
// - owner-full: the same stance, the module registered, and the prim's owner set
//   to a fixed UUID and seated as a root presence. `m_host.OwnerID` (13267) is
//   then that UUID, so the three lines — the one-argument form, the
//   two-argument form with `includeHuds` 0, and an upper-case name — answer keys
//   the recording can hold as literals, and the three are **one** key for the
//   fold's reason, so the store holds a single entry whose name is the last
//   write's, "OUTFIT" here and not the agent section's "outfit". The harness's
//   own prim owner is a random UUID per run (SchedulerHarness.cs 118), which no
//   digest could carry, so the section replaces it; the gate sections above need
//   the replacement too, for the same reason, and a random owner is refused by
//   the role line exactly as a fixed one that is not the estate owner is.
// - owner-nopresence: the same fixed prim owner, the module registered, and the
//   owner **not** seated. `SaveOutfitToDatabase`'s own presence test
//   (1602-1607) answers `reason = "Owner not in region"`, so the body shouts
//   `osOwnerSaveAppearance: Owner not in region` (13268) and returns the
//   all-zeros key. This is the reachable half of the reason the agent pair can
//   never reach: its body tested the same presence first (12203-12204). The
//   section's script makes three calls and reaches its `done` line, so the
//   recording carries **three** of those shouts and nothing stored: a refusal
//   that also stopped the script would carry one and no `done`.
//
// # The lines
//
// Every section writes the run's lines in this order — `section`, `engine`, the
// `ossl` stance lines, `bot-manager`, `prim-owner`, `seated`, `script` (the
// source's SHA-256), `asset` (the key the section rezzed with, one per section
// and not one per set, for the loader's bytecode cache), every `said` line with
// its channel and its bytes, `state`, `status`, `on-run-queue`, `queue`, then
// one `outfits` line per owner the section asked about.
//
// - `ossl (shipped)` is the no-key stance; otherwise one line per key the
//   section set.
// - `bot-manager yes|no` — whether the section registered the pin's
//   `BotManager` on the scene, which is the `NpcMgr()` answer the body reads.
// - `prim-owner <uuid>` — the owner the section set on the harness's prim, the
//   `m_host.OwnerID` the owner pair saves under. A literal, not the harness's
//   own random one.
// - `seated <uuid>[,<uuid>...]` — the avatars the section seated as root
//   presences, in the order it seated them, or `none`. The replay seats the same
//   ids so the two sides' presence tests read the same set.
// - `said <channel> <hex>` — every line the run said, channel in decimal and the
//   message as lowercase hex, the DEBUG_CHANNEL refusals and the `ShoutError`
//   lines included. The key answers ride here: `saved=<36 characters>`.
// - `outfits <uuid> <names|none>` — the names `GetBotOutfitsByOwner` answers for
//   that owner, sorted, because the pin's dictionary order is not defined
//   (BotManager.cs 1693-1702) and `none` is the empty list. This is the write's
//   own evidence: the key alone could come from a call that stored nothing.
//
// The scripts are save-appearance-gated.lsl and
// save-appearance-owner-gated.lsl (the six refusing sections),
// save-appearance-agent.lsl (the one agent section) and
// save-appearance-owner.lsl (the two owner sections).
//
// The pin's `NpcMgr() == null` answer is not a section. `NpcMgr()` is
// `World?.RequestModuleInterface<IBotManager>()` (`LSLSystemAPI.cs` 14323) and
// `BotManager` is an optional module, so a Tranquillity region that never loaded
// it answers the all-zeros key with no shout for every call (12205-12206,
// 13266). Ferroan's frame holds its bot session unconditionally, so it answers
// the key on that path and the recording would hold a section no Ferroan run can
// match; `docs/found/Q515.md` records the divergence and the replay's own test
// pins what Ferroan does instead.
//
// `crates/ferroan-scene/src/frame/tests/save_appearance_replay.rs` replays every
// section on the Ferroan frame through the region-start path, comparing the said
// lines, the shouts and the store the frame's bot session holds.

using BotManagerModule = OpenSim.Region.OptionalModules.World.NPC.BotManager;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SaveAppearanceSet : RecordingSet
    {
        public override string Name => "save-appearance";

        public override string Record(string revision, bool yengine) => RunSaveAppearance(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("save-appearance-gated.lsl", SaveAppearanceGatedScript),
                ("save-appearance-owner-gated.lsl", SaveAppearanceOwnerGatedScript),
                ("save-appearance-agent.lsl", SaveAppearanceAgentScript),
                ("save-appearance-owner.lsl", SaveAppearanceOwnerScript),
            };
    }

    // ── The ids the recording names ──────────────────────────────────────────

    // The key each section rezzes with, for the loader's bytecode cache's reason
    // (Q546's `CreationAssetPrefix`, Q537's `MakeNotecardAssetPrefix`): the cache
    // is a file keyed on the asset id under a folder every harness of this
    // assembly shares, and two sections on one key would have the second start
    // the first's compiled script.
    private const string SaveAppearanceAssetPrefix = "00000000-0000-0000-0000-00000515";

    private static UUID SaveAppearanceAsset(int section) =>
        new(SaveAppearanceAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // The owner the sections set on the harness's prim, and the three avatars
    // they seat or leave out. All four are ids no other set uses.
    private const string SaveAppearanceOwnerText = "00000000-0000-0000-0000-000005150b01";
    private const string SaveAppearanceAvatarText = "00000000-0000-0000-0000-000005150a01";
    private const string SaveAppearanceOtherText = "00000000-0000-0000-0000-000005150a02";
    private const string SaveAppearanceAbsentText = "00000000-0000-0000-0000-000005150a03";

    private static readonly UUID SaveAppearanceOwner = new(SaveAppearanceOwnerText);
    private static readonly UUID SaveAppearanceAvatar = new(SaveAppearanceAvatarText);
    private static readonly UUID SaveAppearanceOther = new(SaveAppearanceOtherText);
    private static readonly UUID SaveAppearanceAbsent = new(SaveAppearanceAbsentText);

    // ── The scripts ──────────────────────────────────────────────────────────

    // The refusing sections' scripts: "before" is said first so the recording
    // carries a line that did run beside the stop, and "done" is what a refusal
    // must never reach.
    private const string SaveAppearanceGatedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"saved=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAbsentText + "\", \"outfit\"));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    private const string SaveAppearanceOwnerGatedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"owner=\" + (string)osOwnerSaveAppearance(\"outfit\"));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    // The agent pair's eight calls, one line each. `NULL_KEY` is LSL's own
    // literal for the all-zeros key, so the body's zero test is reachable from a
    // script; an unparseable text is not, the first argument being declared
    // `key` (Defaults.cs 6859), and Ferroan's defensive branch for it is covered
    // by the replay's own unit case instead.
    private const string SaveAppearanceAgentScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"start\");\n"
        + "        llSay(0, \"absent=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAbsentText + "\", \"outfit\"));\n"
        + "        llSay(0, \"zero=\" + (string)osAgentSaveAppearance(NULL_KEY, \"outfit\"));\n"
        + "        llSay(0, \"saved=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAvatarText + "\", \"outfit\"));\n"
        + "        llSay(0, \"saved-huds0=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAvatarText + "\", \"outfit\", 0));\n"
        + "        llSay(0, \"saved-huds1=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAvatarText + "\", \"outfit\", 1));\n"
        + "        llSay(0, \"upper=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAvatarText + "\", \"OUTFIT\"));\n"
        + "        llSay(0, \"other=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceOtherText + "\", \"outfit\"));\n"
        + "        llSay(0, \"again=\" + (string)osAgentSaveAppearance(\"" + SaveAppearanceAvatarText + "\", \"outfit\"));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    private const string SaveAppearanceOwnerScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"start\");\n"
        + "        llSay(0, \"owner=\" + (string)osOwnerSaveAppearance(\"outfit\"));\n"
        + "        llSay(0, \"owner-huds0=\" + (string)osOwnerSaveAppearance(\"outfit\", 0));\n"
        + "        llSay(0, \"upper=\" + (string)osOwnerSaveAppearance(\"OUTFIT\"));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n"
        + "}\n";

    // ── The stances ──────────────────────────────────────────────────────────

    // `IConfig.Set` answers nothing, so a two-key stance is two statements
    // (MakeNotecard.cs `AllowTrue`).
    private static void VeryHighThreat(IConfigSource cfg) =>
        cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "VeryHigh");

    private static void AgentAllowFalse(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "VeryLow");
        ossl.Set("Allow_osAgentSaveAppearance", "false");
    }

    // The shipped lines themselves: `Allow_osAgentSaveAppearance`
    // (osslDefaultEnable.ini 202) and `Allow_osOwnerSaveAppearance` (190, which
    // the region-shipped fixture config carries resolved at its 465).
    private static void AgentShippedLine(IConfigSource cfg) =>
        cfg.AddConfig("OSSL").Set("Allow_osAgentSaveAppearance", "ESTATE_MANAGER,ESTATE_OWNER");

    private static void OwnerShippedLine(IConfigSource cfg) =>
        cfg.AddConfig("OSSL").Set("Allow_osOwnerSaveAppearance", "ESTATE_MANAGER,ESTATE_OWNER");

    private static void OwnerSwitchOff(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "VeryHigh");
        ossl.Set("AllowOSFunctions", "false");
    }

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunSaveAppearance(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        RunSaveAppearanceSection(
            sb, yengine, "agent-default", null, new[] { "(shipped)" },
            SaveAppearanceGatedScript, SaveAppearanceAsset(1), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "owner-default", null, new[] { "(shipped)" },
            SaveAppearanceOwnerGatedScript, SaveAppearanceAsset(2), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "agent-shipped-line", AgentShippedLine,
            new[] { "Allow_osAgentSaveAppearance = ESTATE_MANAGER,ESTATE_OWNER" },
            SaveAppearanceGatedScript, SaveAppearanceAsset(3), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "owner-shipped-line", OwnerShippedLine,
            new[] { "Allow_osOwnerSaveAppearance = ESTATE_MANAGER,ESTATE_OWNER" },
            SaveAppearanceOwnerGatedScript, SaveAppearanceAsset(4), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "agent-allow-false", AgentAllowFalse,
            new[] { "OSFunctionThreatLevel = VeryLow", "Allow_osAgentSaveAppearance = false" },
            SaveAppearanceGatedScript, SaveAppearanceAsset(5), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "owner-switch-off", OwnerSwitchOff,
            new[] { "OSFunctionThreatLevel = VeryHigh", "AllowOSFunctions = false" },
            SaveAppearanceOwnerGatedScript, SaveAppearanceAsset(6), expectStop: true,
            botManager: false, seated: Array.Empty<UUID>(), outfits: Array.Empty<UUID>());
        RunSaveAppearanceSection(
            sb, yengine, "agent-full", VeryHighThreat, new[] { "OSFunctionThreatLevel = VeryHigh" },
            SaveAppearanceAgentScript, SaveAppearanceAsset(7), expectStop: false,
            botManager: true,
            seated: new[] { SaveAppearanceAvatar, SaveAppearanceOther },
            outfits: new[] { SaveAppearanceAvatar, SaveAppearanceOther });
        RunSaveAppearanceSection(
            sb, yengine, "owner-full", VeryHighThreat, new[] { "OSFunctionThreatLevel = VeryHigh" },
            SaveAppearanceOwnerScript, SaveAppearanceAsset(8), expectStop: false,
            botManager: true,
            seated: new[] { SaveAppearanceOwner },
            outfits: new[] { SaveAppearanceOwner });
        RunSaveAppearanceSection(
            sb, yengine, "owner-nopresence", VeryHighThreat, new[] { "OSFunctionThreatLevel = VeryHigh" },
            SaveAppearanceOwnerScript, SaveAppearanceAsset(9), expectStop: false,
            botManager: true,
            seated: Array.Empty<UUID>(),
            outfits: new[] { SaveAppearanceOwner });
        return sb.ToString();
    }

    /// <summary>
    /// One section: a harness with the section's `[OSSL]` keys, the fixed prim
    /// owner, the avatars seated, the pin's bot module registered when the
    /// section asks for one, the script rezzed on the section's own asset key,
    /// and the run's lines.
    /// </summary>
    private static void RunSaveAppearanceSection(
        StringBuilder sb,
        bool yengine,
        string section,
        Action<IConfigSource> configure,
        string[] osslLines,
        string script,
        UUID asset,
        bool expectStop,
        bool botManager,
        UUID[] seated,
        UUID[] outfits)
    {
        using var h = new SchedulerHarness(configure, withYEngine: yengine);
        RequireEngines(h, yengine);

        // The harness's own prim owner is `UUID.Random()` per run
        // (SchedulerHarness.cs 118), which no digest could carry, so every
        // section replaces it with the fixed id above before anything reads it.
        // The refusing sections need no owner in particular: the estate role line
        // refuses a random UUID exactly as it refuses one that is not the estate
        // owner, and the estate owner is itself random (SceneHelpers.cs 158).
        h.Prim.OwnerID = SaveAppearanceOwner;

        BotManagerModule module = null;
        try
        {
            if (botManager)
            {
                module = RegisterBotManager(h, section);
            }
            else
            {
                Require(
                    h.Scene.RequestModuleInterface<OpenSim.Region.Framework.Interfaces.IBotManager>() == null,
                    "the no-module section resolves an IBotManager");
            }

            foreach (UUID id in seated)
            {
                var presence = SceneHelpers.AddScenePresence(h.Scene, id);
                Require(
                    presence != null && !presence.IsChildAgent,
                    "the section seated " + id + " and it is not a root presence");
            }

            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            foreach (string line in osslLines)
                Line(sb, "ossl " + line);
            Line(sb, "bot-manager " + (module != null ? "yes" : "no"));
            Line(sb, "prim-owner " + h.Prim.OwnerID);
            Line(sb, "seated " + (seated.Length == 0
                ? "none"
                : string.Join(",", seated.Select(id => id.ToString()))));

            UUID item = h.RezScript(script, asset);
            var tap = new EventTap(h, item);
            bool settled = expectStop
                ? tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap)
                : tap.PumpUntil(() => h.SaidOn.Count >= 1 && h.RunStateOf(item) == "Waiting", Cap);
            Require(
                settled,
                expectStop
                    ? "the script was not stopped by the gate: " + h.Diagnose(item)
                    : "the save-appearance script did not settle: " + h.Diagnose(item));
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(item);
            if (expectStop)
            {
                Require(
                    status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                    "the stopped script's status is " + status);
                Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
                Require(
                    !h.SaidOn.Any(s => s.Channel == 0 && s.Message == "done"),
                    "the refused section reached its done line");
            }
            else
            {
                Require(
                    h.RunStateOf(item) == "Waiting",
                    "the save-appearance script is " + h.RunStateOf(item) + ", not Waiting");
            }

            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
            UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
            Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
            Line(sb, "asset " + carried.ToString());
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + status);
            Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
            Line(sb, "queue " + tap.Queue().Count);

            // The store's own contents, which are the write's evidence: the key the
            // script answered could come from a call that stored nothing.
            foreach (UUID owner in outfits)
            {
                Require(module != null, "the section asks about an outfit store it never registered");
                List<string> names = module.GetBotOutfitsByOwner(owner) ?? new List<string>();
                names.Sort(StringComparer.Ordinal);
                Line(sb, "outfits " + owner + " " + (names.Count == 0 ? "none" : string.Join(",", names)));
            }

        }
        finally
        {
            // The poll is stopped here and not in `RegisterBotManager`, because
            // `Close` (BotManager.cs 253-261) only stops and disposes that timer
            // and leaves the outfit maps alone — but the store is read above and
            // the switch below reads it again, so closing any earlier would close
            // it before the recording took its contents. `RegionLoaded` is
            // deliberately not called: it resolves `INPCModule`, finds none in the
            // harness and sets `m_enabled = false` (206-215), which turns
            // `AddRegion`'s own guard (199-204) off. `SaveOutfitToDatabase`
            // (1594-1625) needs neither the NPC module nor persistence.
            //
            // The `finally` and not the body is where it runs because the body is
            // a run of `Require`s that throw (`Program.cs` 238-241) after
            // `Initialise` has started that poll — a 500 ms `System.Timers.Timer`
            // on a thread-pool thread (195), which outlives the harness's
            // disposal by way of the `using var` above and fires against a dead
            // scene into every later section of the same generate run. `Close` is
            // null-safe and idempotent, so the success path closes here and a
            // section that throws closes on the way out; the switch below runs
            // after this and holds no module the finally could miss.
            module?.Close();
        }

        if (expectStop)
            return;

        // The answers the section's script made, checked against the pin's own
        // key function so a recording that carries a wrong key stops the run here
        // instead of teaching the replay a wrong literal.
        switch (section)
        {
            case "agent-full":
                Require(
                    SaveAppearanceSaid(h, "absent") == UUID.Zero.ToString(),
                    "the absent agent answered " + SaveAppearanceSaid(h, "absent"));
                Require(
                    SaveAppearanceSaid(h, "zero") == UUID.Zero.ToString(),
                    "NULL_KEY answered " + SaveAppearanceSaid(h, "zero"));
                Require(
                    SaveAppearanceSaid(h, "saved") == BotManagerModule.OutfitKey(SaveAppearanceAvatar, "outfit").ToString(),
                    "the saved outfit answered " + SaveAppearanceSaid(h, "saved") + ", not the pin's key for it");
                Require(
                    SaveAppearanceSaid(h, "saved-huds0") == SaveAppearanceSaid(h, "saved"),
                    "includeHuds 0 answered a different key than the two-argument form");
                Require(
                    SaveAppearanceSaid(h, "saved-huds1") == SaveAppearanceSaid(h, "saved"),
                    "includeHuds 1 answered a different key than the two-argument form");
                Require(
                    SaveAppearanceSaid(h, "upper") == BotManagerModule.OutfitKey(SaveAppearanceAvatar, "OUTFIT").ToString(),
                    "the upper-case name answered " + SaveAppearanceSaid(h, "upper"));
                // `OutfitKey` folds the name with `ToLowerInvariant` before it
                // hashes (326), so an upper-case name is the **same** key as the
                // lower-case one and the store's one entry for the two takes the
                // name the last write gave it. An implementation that keyed on the
                // raw name answers a second key here and leaves two entries, so
                // both halves of that are asserted: the answer and the store.
                Require(
                    SaveAppearanceSaid(h, "upper") == SaveAppearanceSaid(h, "saved"),
                    "the upper-case name answered a different key than the lower-case one, so the fold is not applied");
                Require(
                    SaveAppearanceSaid(h, "other") == BotManagerModule.OutfitKey(SaveAppearanceOther, "outfit").ToString(),
                    "the second avatar answered " + SaveAppearanceSaid(h, "other"));
                Require(
                    SaveAppearanceSaid(h, "other") != SaveAppearanceSaid(h, "saved"),
                    "the second avatar answered the first's key, so the key is not scoped to the owner");
                Require(
                    SaveAppearanceSaid(h, "again") == SaveAppearanceSaid(h, "saved"),
                    "the repeat answered a different key");
                Require(
                    SaveAppearanceShouts(h).Count == 1
                        && SaveAppearanceShouts(h)[0].Contains("no such agent in this region"),
                    "the agent section shouted " + SaveAppearanceShouts(h).Count + " times, not the one absent-agent shout");
                Require(
                    module.GetBotOutfitsByOwner(SaveAppearanceAvatar).Count == 1,
                    "the avatar's store holds " + module.GetBotOutfitsByOwner(SaveAppearanceAvatar).Count + " names, not the one the fold leaves");
                // The entry's own name is the one the script's last write gave it:
                // `again` saves "outfit" after `upper` saved "OUTFIT" under the one
                // key (1612-1622), so the stored name is "outfit" and not "OUTFIT".
                Require(
                    (module.GetBotOutfitsByOwner(SaveAppearanceAvatar) ?? new List<string>())
                        .SequenceEqual(new[] { "outfit" }),
                    "the avatar's store holds " + string.Join(",", module.GetBotOutfitsByOwner(SaveAppearanceAvatar) ?? new List<string>())
                        + ", not the name the script's last write gave it");
                Require(
                    module.GetBotOutfitsByOwner(SaveAppearanceAbsent).Count == 0,
                    "the absent agent left an outfit behind");
                break;
            case "owner-full":
                Require(
                    SaveAppearanceSaid(h, "owner") == BotManagerModule.OutfitKey(SaveAppearanceOwner, "outfit").ToString(),
                    "the owner's outfit answered " + SaveAppearanceSaid(h, "owner"));
                Require(
                    SaveAppearanceSaid(h, "owner-huds0") == SaveAppearanceSaid(h, "owner"),
                    "includeHuds 0 answered a different key than the one-argument form");
                Require(
                    SaveAppearanceSaid(h, "upper") == BotManagerModule.OutfitKey(SaveAppearanceOwner, "OUTFIT").ToString(),
                    "the upper-case name answered " + SaveAppearanceSaid(h, "upper"));
                Require(
                    SaveAppearanceShouts(h).Count == 0,
                    "the seated owner's section shouted " + SaveAppearanceShouts(h).Count + " times");
                Require(
                    SaveAppearanceSaid(h, "upper") == SaveAppearanceSaid(h, "owner"),
                    "the upper-case name answered a different key than the one-argument form, so the fold is not applied");
                Require(
                    module.GetBotOutfitsByOwner(SaveAppearanceOwner).Count == 1,
                    "the owner's store holds " + module.GetBotOutfitsByOwner(SaveAppearanceOwner).Count + " names, not the one the fold leaves");
                // Here the script's last write under the one key is the upper-case
                // name, so the entry holds "OUTFIT" and not "outfit" — the reverse
                // of the agent section's, which is what tells the two apart from an
                // implementation that kept the first name it saw.
                Require(
                    (module.GetBotOutfitsByOwner(SaveAppearanceOwner) ?? new List<string>())
                        .SequenceEqual(new[] { "OUTFIT" }),
                    "the owner's store holds " + string.Join(",", module.GetBotOutfitsByOwner(SaveAppearanceOwner) ?? new List<string>())
                        + ", not the name the script's last write gave it");
                break;
            case "owner-nopresence":
                Require(
                    SaveAppearanceSaid(h, "owner") == UUID.Zero.ToString(),
                    "the unseated owner answered " + SaveAppearanceSaid(h, "owner"));
                Require(
                    SaveAppearanceSaid(h, "owner-huds0") == UUID.Zero.ToString(),
                    "the unseated owner's second call answered " + SaveAppearanceSaid(h, "owner-huds0"));
                // Three calls and three refusals: the owner is absent for all of
                // them, so the write's own presence test answers each one and
                // `ShoutError` runs each time (13268). A refusal that also stopped
                // the script would carry one line and no `done`, and one that
                // answered a different reason would carry another text.
                Require(
                    SaveAppearanceShouts(h).Count == 3
                        && SaveAppearanceShouts(h)
                            .All(s => s.Contains("osOwnerSaveAppearance: Owner not in region")),
                    "the unseated owner's section shouted " + string.Join(" | ", SaveAppearanceShouts(h)));
                Require(
                    module.GetBotOutfitsByOwner(SaveAppearanceOwner).Count == 0,
                    "the unseated owner left an outfit behind");
                break;
        }
    }

    /// <summary>
    /// The pin's `BotManager` on the section's scene: `Initialise` over a private
    /// config carrying the `[NPC]` section that enables it (184-197 — with no
    /// section at all `m_enabled` is false and `AddRegion` registers nothing),
    /// then `AddRegion`, which is what puts the scene in `m_scenes` and registers
    /// `IBotManager` (199-204). `RegionLoaded` never runs: it would ask for an
    /// `INPCModule` the test scene has none of and disable the module again
    /// (206-215). The navigation poll `Initialise` starts (193-195) is stopped by
    /// `Close` (253-261), which the section's `finally` calls once the store has
    /// been read and before the harness disposes, and which this method's own
    /// `catch` calls when one of its `Require`s throws after `Initialise` has
    /// started the poll — the harness's own `Dispose` does not reach the module,
    /// so without those two a 500 ms timer would outlive every section that
    /// registered one, firing against a scene the run has already left.
    /// </summary>
    private static BotManagerModule RegisterBotManager(SchedulerHarness h, string section)
    {
        var config = new IniConfigSource();
        config.AddConfig("NPC");
        var module = new BotManagerModule();
        try
        {
            module.Initialise(config);
            module.AddRegion(h.Scene);
            Require(
                h.Scene.RequestModuleInterface<OpenSim.Region.Framework.Interfaces.IBotManager>() != null,
                "the scene does not resolve the IBotManager the module registered");
            Require(
                h.Scene.RequestModuleInterface<OpenSim.Region.Framework.Interfaces.IBotManager>()
                    .GetAllBots().Count == 0,
                "the " + section + " section's module holds bots before the run");
        }
        catch
        {
            // `Initialise` has started the navigation poll by the time either
            // `Require` below can throw, and the caller holds no module to close
            // on that path, so the poll is stopped here and the throw rides on.
            module.Close();
            throw;
        }
        return module;
    }

    /// <summary>
    /// The value one `tag=` said line carries, or null when the section said no
    /// such line. The keys are answers, not the line's whole text, so the
    /// recording's `said` lines stay the raw run and the assertions read them
    /// back by tag.
    /// </summary>
    private static string SaveAppearanceSaid(SchedulerHarness h, string tag)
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
    private static List<string> SaveAppearanceShouts(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == DebugChannel).Select(s => s.Message).ToList();
}