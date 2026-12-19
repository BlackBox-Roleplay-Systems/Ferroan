// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// controls.txt: Q475's P4.G9.1 recording — the region half of llTakeControls,
// llReleaseControls and llGetPermissionsKey beside the control-event fan-out
// (`SendControlsToScripts`), eight sections on one Phlox engine, one harness
// each. The row's pass names the cases — a take with and without the grant,
// the pass-on takes, the control events for a held key and a released key,
// and the release — and the sections carry them:
//
// - no-grant: the zero granter and the empty mask. The take is the pin's
//   refusal — the ShoutError line on DEBUG_CHANNEL (LSLSystemAPI.cs
//   3425-3429) — the key read answers the zero key (3406-3411), and nothing
//   registers.
// - grant-no-presence: the take-controls bit with the granter named on the
//   item but no presence in the scene. The gate passes and
//   `World.GetScenePresence` answers null, so the take is the pin's silent
//   return (3430-3432): no shout, no registration, and the grant line stays
//   what the rig wrote. A presence-blind registration would show a `take-reg`
//   line here.
// - ignore-only: the (pass_on 0, accept 0) take leg (6474-6478) — the word
//   registers as ignore alone, the event word stays zero. Both fires below
//   post nothing: `localHeld` and `localChange` are both zero against a zero
//   event word (6725-6731), so a fan-out that posted for any registration
//   would say here.
// - taken: the wiki's default take, (pass_on 0, accept 1) (6481-6485) — the
//   ignore and the event word both carry the take word. The rig fires
//   `SendControlsToScripts` with AGENT_CONTROL_AT_POS and then with zero:
//   the held edge posts held 1 changed 1, the released edge posts held 0
//   changed 1 (6717-6735), and `LastCommands` rides the mapped word between
//   them.
// - pass-on: the (pass_on 1, accept 1) leg (6487-6490) — the whole ignore
//   word clears, the event word carries the take. The fires post the same
//   held and released edges as `taken`; the ignore word is what tells the
//   two sections apart.
// - pass-on-remove: the (pass_on 1, accept 0) re-take over a live take
//   (6495-6503) — the registration is removed and its bits come out of the
//   ignore word. The fires post nothing: the dictionary is empty, so the
//   fan-out's own `Count <= 0` return (6683-6685) ends the call.
// - yaw: the take word is AGENT_CONTROL_YAW_POS (1 << 8), which the fan-out's
//   yaw leg maps onto `CONTROL_ROT_LEFT` (6711-6718) — the bit is outside
//   both masks the mapping rides (`flags & NORM_MASK`, `(flags & NUDGE) >> 19`),
//   so without the yaw leg the mapped word is zero and the fire posts nothing.
//   The held edge posts held 256 changed 256 and the released edge held 0
//   changed 256, tying the yaw mapping through the engine's own post and the
//   script's handler, not only through the port's unit test.
// - release: the take, then `llReleaseControls` inside the same
//   `state_entry` — `EndPermissions` (3472-3501) drops the Control record,
//   unregisters through `ControlsHolder`, ends the grant bit and zeroes the
//   granter with it (`PermsChange`, 3201-3222). The key read after the
//   release answers the zero key, the final grant carries zero and 0, and the
//   fire posts nothing: the registration is gone.
//
// The recording's lines, per section: `engine`, the section's script hash,
// the `grant` the rig wrote on the rezzed item (granter and mask), the
// section's fixed `item` and `asset` ids, the `presence` line when the rig
// added a viewer for the granter, the take-phase and final-phase state the
// presence holds — `take-reg`/`final-reg` per registration (the item key, the
// event word and the ignore word the pin's `ScriptControllers` stores,
// 61-67), `take-ign`/`final-ign` for `IgnoredControls` (305) and
// `take-last`/`final-last` for `LastCommands` (306) — the `fire` lines in
// order, each with the raw word the rig passed and whether the run expects
// the fire to post (`posts` or `silent`), `final-grant` for the item's grant
// after the run, then every channel-0 say as a `said` line and every
// DEBUG_CHANNEL shout as an `error` line in emission order, as the animation
// set's are. The state phases sit where the run reads them: the take phase
// after `state_entry` settled and before any fire, the final phase after the
// last fire. A section with no presence holds no `reg`, `ign` or `last`
// lines — there is no presence to read — and its fires are empty, because
// the pin's fan-out lives on the granter's presence.
//
// The rig drives the fan-out the way the pin's own test does: a reflection
// invoke of the private `SendControlsToScripts` on the granter's
// `ScenePresence` (the in-pin precedent is `VehicleCrossingStateTests.cs`
// 233, which invokes it with the raw word `1u` and waits for the script's
// say). The pump is the harness's own `PumpUntil` — this set records what
// the script said and the state it left, no event order, and the tap's
// running-event check is the race that threw Q557's generate runs.
//
// The ids are the recording's fixed ones, none of them used by another set:
// the granter every granted section hangs its grant off, and each section's
// own item and asset pair — the loader's bytecode cache is a file keyed on
// the asset id under a folder every harness of this assembly shares, and the
// registration keys on the item id the recording names, so every section
// carries its own pair (the README's rule for the sections of one set). The
// harness's own prim carries a random UUID, so no part line is recorded; the
// registration's object id is not part of any answer the sections compare.
//
// The grants the rig writes are property writes on the rezzed item, the way
// the pin's own rig writes them (`ApiCallRig.Grant`,
// `AnimationAttachRulesTests.cs` 59-64 — `TaskInventoryItem.cs` 123-124's
// public `PermsGranter`/`PermsMask`), before the engine's first pump runs
// `state_entry`, so the take gate reads the grant the section ran under. The
// say and shout counts each section must hold are asserted at record time,
// as the animation set's are, because Ferroan's replay compares the lines
// byte for byte and holds the counts as its expectation.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ControlsRecordingSet : RecordingSet
    {
        public override string Name => "controls";

        public override string Record(string revision, bool yengine) => RunControls(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("controls-take.lsl", TakeSource),
                ("controls-ignore.lsl", IgnoreSource),
                ("controls-passon.lsl", PassOnSource),
                ("controls-retake.lsl", RetakeSource),
                ("controls-yaw.lsl", YawSource),
                ("controls-release.lsl", ReleaseSource),
            };
    }

    // The recording's fixed ids: the granter every granted section hangs its
    // grant off — the key the fan-out's posts name and the key reads answer —
    // and each section's own item and asset pair, derived from the section's
    // ordinal so the pair is unique within the set (the bytecode-cache rule).
    private static UUID CtlId(long low)
        => new("00000000-0000-0000-0000-" + low.ToString("x12", CultureInfo.InvariantCulture));

    private static readonly UUID CtlGranter = CtlId(0x4750_0021);
    private static readonly Vector3 CtlGranterAt = new(12.5f, 62f, 23f);

    // The fire words, the pin's `AgentManager.ControlFlags`: forward (1 << 0),
    // zero, and yaw-pos (1 << 8) — the word the yaw leg maps onto
    // `CONTROL_ROT_LEFT`.
    private const uint FireForward = 1u;
    private const uint FireZero = 0u;
    private const uint FireYawPos = 256u;

    // The six script sources. The take's three arguments are the section's
    // leg; the handler is every section's, saying the agent key and the held
    // and changed words the fan-out posted.
    private const string TakeSource =
        "// Q475 (P4.G9.1): the controls recording script, take shape. The\n"
        + "// section's grant state moves the answers: the key read answers the\n"
        + "// granter the rig wrote or the zero key, and the take registers,\n"
        + "// refuses or returns silently. The rig fires SendControlsToScripts\n"
        + "// between the take and the read-out, and the handler says every\n"
        + "// control event the fan-out posts.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000001, TRUE, FALSE);\n"
        + "        llSay(0, \"after-take\");\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    private const string IgnoreSource =
        "// Q475 (P4.G9.1): the controls recording script, the (pass_on 0,\n"
        + "// accept 0) leg: the word registers as ignore alone and the event\n"
        + "// word stays zero, so neither fire posts.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000001, FALSE, FALSE);\n"
        + "        llSay(0, \"after-take\");\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    private const string PassOnSource =
        "// Q475 (P4.G9.1): the controls recording script, the (pass_on 1,\n"
        + "// accept 1) leg: the whole ignore word clears and the event word\n"
        + "// carries the take, so the fires post as they do under a plain\n"
        + "// take and the ignore word is what tells the sections apart.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000001, TRUE, TRUE);\n"
        + "        llSay(0, \"after-take\");\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    private const string RetakeSource =
        "// Q475 (P4.G9.1): the controls recording script, the re-take: a plain\n"
        + "// take over a live registration with (pass_on 1, accept 0), the\n"
        + "// removal leg — the registration goes and its bits come out of the\n"
        + "// ignore word, so the fires post nothing.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000001, TRUE, FALSE);\n"
        + "        llTakeControls(0x00000001, FALSE, TRUE);\n"
        + "        llSay(0, \"after-take\");\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    private const string YawSource =
        "// Q475 (P4.G9.1): the controls recording script, the yaw word. The\n"
        + "// take is AGENT_CONTROL_YAW_POS (1 << 8), which the fan-out's yaw leg\n"
        + "// maps onto CONTROL_ROT_LEFT; the bit is outside both masks the\n"
        + "// mapping rides, so a port without the yaw leg maps the fire to zero\n"
        + "// and posts nothing.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000100, TRUE, FALSE);\n"
        + "        llSay(0, \"after-take\");\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    private const string ReleaseSource =
        "// Q475 (P4.G9.1): the controls recording script, the release. The take\n"
        + "// registers, llReleaseControls ends it inside the same state_entry —\n"
        + "// the Control record goes, the registration goes, the grant bit ends\n"
        + "// and the granter zeroes with it — and the key read after answers\n"
        + "// the zero key. The fire after the release posts nothing.\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        llSay(0, \"key0 \" + (string)llGetPermissionsKey());\n"
        + "        llTakeControls(0x00000001, TRUE, FALSE);\n"
        + "        llReleaseControls();\n"
        + "        llSay(0, \"after-release\");\n"
        + "        llSay(0, \"key1 \" + (string)llGetPermissionsKey());\n"
        + "    }\n"
        + "    control(key id, integer held, integer chg)\n"
        + "    {\n"
        + "        llSay(0, \"control \" + (string)id + \" \" + (string)held + \" \" + (string)chg);\n"
        + "    }\n"
        + "}\n";

    // One section: the name the recording carries, the granter written on the
    // item, whether the rig adds the granter's presence, the mask, the script
    // source, the say the run pumps to, the fires with the post each expects,
    // and the two counts the run must hold — channel-0 says and
    // DEBUG_CHANNEL shouts.
    private sealed class ControlsSection
    {
        public ControlsSection(
            string name,
            UUID granter,
            bool presence,
            int mask,
            string source,
            string marker,
            (uint Word, bool Posts)[] fires,
            int said,
            int errors)
        {
            Name = name;
            Granter = granter;
            Presence = presence;
            Mask = mask;
            Source = source;
            Marker = marker;
            Fires = fires;
            Said = said;
            Errors = errors;
        }

        public string Name { get; }
        public UUID Granter { get; }
        public bool Presence { get; }
        public int Mask { get; }
        public string Source { get; }
        public string Marker { get; }
        public (uint Word, bool Posts)[] Fires { get; }
        public int Said { get; }
        public int Errors { get; }
    }

    // The eight sections in recording order. The counts: every section says
    // its key read and its marker (the release section's marker is
    // "after-release" and it adds the second key read), and the four
    // sections whose event word the fires match add one say per firing fire —
    // the held edge and the released edge. The one shout is the no-grant
    // section's refusal.
    private static ControlsSection[] ControlsSections() => new[]
    {
        new ControlsSection(
            "no-grant",
            UUID.Zero,
            false,
            0,
            TakeSource,
            "after-take",
            Array.Empty<(uint, bool)>(),
            2,
            1),
        new ControlsSection(
            "grant-no-presence",
            CtlGranter,
            false,
            SlConst.PERMISSION_TAKE_CONTROLS,
            TakeSource,
            "after-take",
            Array.Empty<(uint, bool)>(),
            2,
            0),
        new ControlsSection(
            "ignore-only",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            IgnoreSource,
            "after-take",
            new[] { (FireForward, false), (FireZero, false) },
            2,
            0),
        new ControlsSection(
            "taken",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            TakeSource,
            "after-take",
            new[] { (FireForward, true), (FireZero, true) },
            4,
            0),
        new ControlsSection(
            "pass-on",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            PassOnSource,
            "after-take",
            new[] { (FireForward, true), (FireZero, true) },
            4,
            0),
        new ControlsSection(
            "pass-on-remove",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            RetakeSource,
            "after-take",
            new[] { (FireForward, false), (FireZero, false) },
            2,
            0),
        new ControlsSection(
            "yaw",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            YawSource,
            "after-take",
            new[] { (FireYawPos, true), (FireZero, true) },
            4,
            0),
        new ControlsSection(
            "release",
            CtlGranter,
            true,
            SlConst.PERMISSION_TAKE_CONTROLS,
            ReleaseSource,
            "after-release",
            new[] { (FireForward, false) },
            3,
            0),
    };

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The eight sections, one harness each: the section's script rezzed into
    /// the harness prim under the section's fixed item and asset pair, the
    /// grant written on the rezzed item before the first pump, the granter's
    /// presence added when the section has one, pumped to the section's
    /// marker, the presence's state read, the fires driven through the
    /// private fan-out the way the pin's own test drives it, the state read
    /// again, and the counts asserted. The run fails loudly unless the script
    /// settled, said its counts and posted what the section's fires expect.
    /// </summary>
    private static string RunControls(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        int index = 0;
        foreach (ControlsSection section in ControlsSections())
        {
            index++;
            UUID item = CtlId(0x4750_0100 + index);
            UUID asset = CtlId(0x4750_0200 + index);
            using var h = ControlsHarness(yengine);
            // The rez under the section's own fixed pair: the bytecode cache
            // keys on the asset id and the registration on the item id, and
            // both land in the recording.
            UUID itemId = h.RezScript(section.Source, asset, item);
            Require(itemId == item, "the rez did not answer the section's item id");
            var self = h.Prim.Inventory.GetInventoryItem(item);
            Require(self != null, "the rezzed item is not the prim's");
            // The grant the section runs under, written the way the pin's own
            // rig writes it (ApiCallRig.Grant, AnimationAttachRulesTests.cs
            // 59-64): the two public properties, before the engine's first
            // pump runs state_entry — OnRezScript posts the load, it does not
            // run it (PhloxEngine.cs 826-837).
            self.PermsGranter = section.Granter;
            self.PermsMask = section.Mask;
            ScenePresence sp = null;
            if (section.Presence)
            {
                Viewer(h, section.Granter, CtlGranterAt);
                sp = h.Scene.GetScenePresence(section.Granter);
                Require(sp != null, "the granter is not in the scene after the run");
            }

            if (!h.PumpUntil(
                    () => h.SaidOn.Any(s => s.Channel == 0 && s.Message == section.Marker)
                        && h.RunStateOf(item) == "Waiting",
                    Cap))
                throw new InvalidOperationException(
                    $"the {section.Name} script did not say {section.Marker}: "
                    + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
            // A fixed window after it, so a line that comes later is recorded
            // too, as the animation set's is.
            h.PumpFor(TimeSpan.FromMilliseconds(200));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException($"the {section.Name} script is {h.RunStateOf(item)}");

            // The take-phase snapshot: the registrations, the ignore union and
            // the last commands the take left, read where the run takes them.
            var takeRegs = sp is null ? new List<(UUID, uint, uint)>() : Registrations(sp);
            uint takeIgn = sp is null ? 0 : ToWord(CtlPrivateField(sp, "IgnoredControls"));
            uint takeLast = sp is null ? 0 : ToWord(CtlPrivateField(sp, "LastCommands"));

            foreach (var (word, posts) in section.Fires)
            {
                int before = h.SaidOn.Count(s => s.Channel == 0);
                SendControlsToScripts(sp, word);
                if (posts)
                {
                    if (!h.PumpUntil(() => h.SaidOn.Count(s => s.Channel == 0) > before, Cap))
                        throw new InvalidOperationException(
                            $"the {section.Name} fire {word} posted no event: " + h.Diagnose(item));
                }
                else
                {
                    // The silent fire's window: a post that came would land
                    // inside it, and the count assert below holds the total.
                    h.PumpFor(TimeSpan.FromMilliseconds(250));
                }
            }

            var finalRegs = sp is null ? new List<(UUID, uint, uint)>() : Registrations(sp);
            uint finalIgn = sp is null ? 0 : ToWord(CtlPrivateField(sp, "IgnoredControls"));
            uint finalLast = sp is null ? 0 : ToWord(CtlPrivateField(sp, "LastCommands"));
            var after = h.Prim.Inventory.GetInventoryItem(item);
            Require(after != null, "the rezzed item left the prim's inventory");

            int said = h.SaidOn.Count(s => s.Channel == 0);
            if (said != section.Said)
                throw new InvalidOperationException(
                    $"the {section.Name} run said {said} channel-0 lines, not {section.Said}");
            int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
            if (errors != section.Errors)
                throw new InvalidOperationException(
                    $"the {section.Name} run shouted {errors} times, not {section.Errors}");

            Line(sb, "section " + section.Name);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(section.Source))));
            Line(sb, "grant " + section.Granter + " " + section.Mask);
            Line(sb, "item " + item + " asset " + asset);
            if (section.Presence)
                Line(sb, "presence " + section.Granter + " at " + V(CtlGranterAt));
            foreach (var (key, evt, ign) in takeRegs)
                Line(sb, "take-reg " + key + " " + evt + " " + ign);
            if (sp != null)
            {
                Line(sb, "take-ign " + takeIgn);
                Line(sb, "take-last " + takeLast);
            }
            foreach (var (word, posts) in section.Fires)
                Line(sb, "fire " + word + (posts ? " posts" : " silent"));
            foreach (var (key, evt, ign) in finalRegs)
                Line(sb, "final-reg " + key + " " + evt + " " + ign);
            if (sp != null)
            {
                Line(sb, "final-ign " + finalIgn);
                Line(sb, "final-last " + finalLast);
            }
            Line(sb, "final-grant " + after.PermsGranter + " " + after.PermsMask);
            foreach (var (channel, message) in h.SaidOn)
            {
                if (channel == 0)
                    Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
                else if (channel == DebugChannel)
                    Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(message)));
                else
                    throw new InvalidOperationException(
                        $"the {section.Name} script said on channel {channel}");
            }
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the controls sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay and every
    /// DEBUG_CHANNEL shout, as the animation sections'.
    /// </summary>
    private static SchedulerHarness ControlsHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    // The pin's fan-out entry, private on ScenePresence: the in-pin precedent
    // is VehicleCrossingStateTests.cs 233, which invokes it with the raw word
    // and waits for the script's say. The reflection reaches the method on
    // every run; the invoke passes the uint the pin's own callers pass.
    private static readonly MethodInfo SendControlsToScriptsMethod = typeof(ScenePresence)
        .GetMethod("SendControlsToScripts", BindingFlags.NonPublic | BindingFlags.Instance)!;

    private static void SendControlsToScripts(ScenePresence sp, uint word)
    {
        Require(sp != null, "the section has no presence to fire the fan-out at");
        SendControlsToScriptsMethod.Invoke(sp, new object[] { word });
    }

    /// <summary>
    /// The presence's registrations as `reg` lines read them: the private
    /// `scriptedcontrols` dictionary (304) keyed by the item, each
    /// `ScriptControllers` struct's (61-67) event and ignore words. The
    /// dictionary is the pin's `Dictionary<UUID, ScriptControllers>` and that
    /// struct is internal to the framework assembly, so the entries come
    /// through the boxed pairs' public `Key`/`Value` fields and the words
    /// through the struct's fields by name, not a cast. The pin locks the
    /// dictionary on every read (5238, 5368); the rig reads between pumps and
    /// takes the same lock.
    /// </summary>
    private static List<(UUID Item, uint Event, uint Ignore)> Registrations(ScenePresence sp)
    {
        var rows = new List<(UUID, uint, uint)>();
        object dict = CtlPrivateField(sp, "scriptedcontrols");
        // The dictionary's own public `Keys` and `Item` members, on the closed
        // runtime type: the keys enumerate as the item UUIDs and the indexer
        // answers each value as the boxed `ScriptControllers`, so no cast to
        // the pin's internal struct or to its enumerator's pair shape is
        // needed anywhere in the read.
        Type dictType = dict.GetType();
        PropertyInfo keys = dictType.GetProperty(
            "Keys", BindingFlags.Public | BindingFlags.Instance)!;
        PropertyInfo item = dictType.GetProperty(
            "Item", BindingFlags.Public | BindingFlags.Instance)!;
        lock (dict)
        {
            foreach (object key in (IEnumerable)keys.GetValue(dict)!)
            {
                // The indexer's value getter takes the target and the index
                // arguments apart — `GetValue(dict, new object[] { key })`,
                // not the array as the target.
                object sc = item.GetValue(dict, new object[] { key })!;
                rows.Add((
                    (UUID)key,
                    ToWord(CtlPrivateField(sc, "eventControls")),
                    ToWord(CtlPrivateField(sc, "ignoreControls"))));
            }
        }
        return rows;
    }

    private static object CtlPrivateField(object owner, string name)
    {
        // The reads fail loudly rather than as a null dereference: a field
        // this rig names that the pin's type does not declare, or one that
        // reads null, names the owner's runtime type and the field.
        FieldInfo field = owner
            .GetType()
            .GetField(name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)!;
        if (field is null)
            throw new InvalidOperationException(
                $"{owner.GetType().FullName} declares no field {name}");
        object value = field.GetValue(owner);
        if (value is null)
            throw new InvalidOperationException(
                $"{owner.GetType().FullName}.{name} reads null");
        return value;
    }

    // A `ScriptControlled` word, boxed by the reflection reads, as the uint
    // the recording carries. The enum's underlying type is uint (46).
    private static uint ToWord(object boxed)
        => Convert.ToUInt32(boxed, CultureInfo.InvariantCulture);
}