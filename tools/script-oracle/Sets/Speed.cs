// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// speed.txt: Q533's recording (P4.G18.4) — osSetSpeed, osSetOwnerSpeed and
// osSetPrimFloatOnWater against the pinned Phlox engine, thirteen sections,
// one harness each. The row's oracle is "each call and the backend command it
// sends": the calls run from real scripts, and what each section holds is
// every state the call's backend wrote or left standing — the presence's
// `SpeedModifier` (ScenePresence.cs 1149-1153, the plain field the two speed
// bodies write) read back after the run for every avatar the section seated,
// and for the float-on-water call the part's flag bits and its `PhysActor`
// around the run, because that call's backend command — `SetFloatOnWater`
// (SceneObjectPart.cs 3791-3797) into the actor's set-only no-op virtual
// (PhysicsActor.cs 541) — stores the flag nowhere (P3.88, Q575; the jolt
// recording `fixtures/jolt-record/float-on-water.txt` proves the setter is a
// no-op with a real actor, and this harness measures which of the two branches
// the part holds: `actor root none` is the null guard's skip, and
// `actor root <type>` is the actor the part holds, the setter running on it
// and storing nothing whatever the type is).
//
// The gate stances, in section order:
//
// - speed-default and owner-default: the shipped stance, no `[OSSL]` key, so
//   the ceiling is its own default VeryLow (OsslGate.cs 93-107) and the two
//   Moderate bodies are refused — each kill's shout carries the pin's threat
//   text ("{function} permission denied.  Allowed threat level is VeryLow but
//   function threat level is Moderate", OsslGate.cs 210-211, the two spaces
//   and all), and the speed lines beside it hold every seated avatar's
//   default: the refused call wrote nothing.
// - allow-speed-line: `Allow_osSetSpeed = true` under the same shipped
//   ceiling. The line is the gate's per-function control (OsslGate.cs
//   146-149), so osSetSpeed runs — the section's one landed write, `speed`
//   2.5 on the avatar it named — and the script then dies at osSetOwnerSpeed,
//   which has no line of its own and is still refused: a binding that read the
//   wrong function's line, or one line for the pair, fails here.
// - the four threat sections (speed-targets, owner-cap, owner-passthrough,
//   owner-absent) run `OSFunctionThreatLevel = Moderate`, the ceiling the two
//   Moderate bodies need.
// - water-disabled: the master switch off (`AllowOSFunctions = false`), the
//   VeryLow call's kill before the write — the part's bits and actor stand as
//   they stood. The water sections' own stance is the shipped one: VeryLow is
//   at the default ceiling, so the call runs everywhere else.
//
// The speed sections and what each proves, every one of them a read of the
// field the backend command wrote:
//
// - speed-targets: the call's own argument rules in one run — the seated
//   avatar A takes 2.5 and then 8.0, so the final 8 is the uncapped store of
//   the last call (osSetSpeed has no cap: LSLSystemAPI.cs 12663-12669, where
//   the sibling's 4 cap is absent), B takes -1.5 (a negative passes), the
//   text "not a key" is the `UUID.TryParse` refusal's silent return (12666)
//   and the absent avatar is the `GetScenePresence` null's (12667-12668).
//   B and the part's owner hold their defaults, so a call that wrote the
//   wrong presence — or every presence — fails on those two lines.
// - owner-cap: `osSetOwnerSpeed(8.0)` stores 4 on the part's owner — the cap
//   at 12675, a strict `>`. An implementation that capped osSetSpeed too
//   fails speed-targets' 8, and one that capped nothing fails this 4; the
//   pair tells the two calls apart.
// - owner-passthrough: `osSetOwnerSpeed(-1.25)` stores -1.25 — the cap is the
//   only transform, and it does not touch what is under it.
// - owner-absent: the same script as owner-cap on a part whose owner the
//   region does not hold: the `avatar != null` guard's nothing (12677), the
//   script goes on, and the owner's speed line reads `none` — the presence the
//   scene does not hold, measured and not assumed.
//
// The water sections: water-1 on a physical root (the flag conversion's true
// case, `floatYN == 1`, SceneObjectPart.cs 3796), water-zero, water-two and
// water-neg on a plain root — 2 and -1 are the false cases the strict `== 1`
// makes, exactly as 0 is, and a port testing `!= 0` (the volume-detect rule,
// not this call's) would store them where the pin stores nothing; with the
// flag stored nowhere that divergence is invisible in the recording itself,
// and Ferroan's own replay carries the converted bit the forward logged (`on`
// true for 1, false for 0, 2 and -1). water-child puts the script in a
// linkset child of a physical root: the body's `m_host?.ParentGroup?.RootPart`
// (12692) routes the command to the root whatever part the script runs on,
// and the section measures both parts around it. Every water section reads the
// flag bits and the actor type of the parts before and after: nothing the call
// can leave on a part, and the script going on past it (the VeryLow gate
// allows, the body answers nothing and throws nothing).
//
// The ten scripts are the inputs: speed-targets.lsl, speed-owner.lsl (the cap
// script, serving owner-cap and owner-absent — the same source under the two
// harness states), speed-owner-negative.lsl, speed-kill-agent.lsl and
// speed-kill-owner.lsl (the two shipped-stance kills), speed-allow-line.lsl,
// and water-on.lsl (serving water-1, water-child and water-disabled),
// water-off.lsl, water-two.lsl and water-neg.lsl. Each section's `script`
// line ties it to its file by hash. The four kill sections rez with their own
// fixed asset, which the stop's shout names, and the replay carries the same
// key on its own item, so the shouts compare as bytes.
//
// Every harness attaches the pin's Jolt module the way the ossl-info sections
// do — a real JoltScene with the backend null, before the parts are added,
// the faithful order — so a physical part's `PhysActor` is the inert answer
// the recording measures, and no native loads. The seated avatars go in
// before the attach, the one order the parts' do not need: a presence created
// under an attached physics scene holds a character actor whose origin the
// presence's position getter reads over the stored position, and the seated
// rig would not read back (the first block's comment cites it). The Rust
// compare is
// crates/ferroan-scene/src/frame/tests/speed_replay.rs, which replays every
// section on the Ferroan frame through the region-start path and reads the
// speeds, the flags, the actors' counterparts and the float-on-water forward
// back through the frame.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SpeedSet : RecordingSet
    {
        public override string Name => "speed";

        public override string Record(string revision, bool yengine) => RunSpeed(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("speed-targets.lsl", SpeedTargetsScript),
                ("speed-owner.lsl", SpeedOwnerScript),
                ("speed-owner-negative.lsl", SpeedOwnerNegativeScript),
                ("speed-kill-agent.lsl", SpeedKillAgentScript),
                ("speed-kill-owner.lsl", SpeedKillOwnerScript),
                ("speed-allow-line.lsl", SpeedAllowLineScript),
                ("water-on.lsl", WaterOnScript),
                ("water-off.lsl", WaterOffScript),
                ("water-two.lsl", WaterTwoScript),
                ("water-neg.lsl", WaterNegScript),
            };
    }

    // The recording's fixed ids, none of them used by another set (the rule
    // for ids a recording names): the script's part, the two avatars the
    // targeted call names, the absent avatar's id, the part's owner, the
    // owner-absent section's unseated owner, and the four kill assets the
    // stop's shout carries.
    private static readonly UUID SpeedPart = new("00000000-0000-0000-0000-000005330001");
    private static readonly UUID AvatarA = new("00000000-0000-0000-0000-000005330002");
    private static readonly UUID AvatarB = new("00000000-0000-0000-0000-000005330003");
    private static readonly UUID AbsentAvatar = new("00000000-0000-0000-0000-000005330004");
    private static readonly UUID SpeedOwner = new("00000000-0000-0000-0000-000005330005");
    private static readonly UUID UnseatedOwner = new("00000000-0000-0000-0000-000005330006");
    private static readonly UUID SpeedKillAgentAsset = new("00000000-0000-0000-0000-000005330101");
    private static readonly UUID SpeedKillOwnerAsset = new("00000000-0000-0000-0000-000005330102");
    private static readonly UUID SpeedAllowLineAsset = new("00000000-0000-0000-0000-000005330103");
    private static readonly UUID WaterDisabledAsset = new("00000000-0000-0000-0000-000005330104");

    // The seated avatars' positions, recorded on each section's avatar lines.
    private static readonly Vector3 AvatarAAt = new(12.5f, 46f, 23f);
    private static readonly Vector3 AvatarBAt = new(12.5f, 54f, 23f);
    private static readonly Vector3 SpeedOwnerAt = new(12.5f, 62f, 23f);

    // The gate stances, as the recording's ossl lines carry them and the
    // harness is built with them: an empty array is the shipped stance, no
    // [OSSL] key at all.
    private static readonly string[] StanceShipped = Array.Empty<string>();
    private static readonly string[] StanceThreatModerate = new[] { "OSFunctionThreatLevel = Moderate" };
    private static readonly string[] StanceAllowSpeedLine = new[] { "Allow_osSetSpeed = true" };
    private static readonly string[] StanceSwitchOff = new[] { "AllowOSFunctions = false" };

    private static int m_speedScriptSeq;

    // ── The scripts ─────────────────────────────────────────────────────────

    // The targeted call's argument rules in one run: A takes 2.5 and then 8.0
    // (the uncapped store of the last call), B takes -1.5, the unparseable
    // text and the absent avatar are the two silent returns, and the says tie
    // the run's ends together.
    private static string SpeedTargetsScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q533 (P4.G18.4): the targeted call's argument rules. A takes 2.5\n");
            sb.Append("// and then 8.0 - osSetSpeed has no cap, so the last write stands as\n");
            sb.Append("// the number it is; B takes -1.5; the unparseable text and the absent\n");
            sb.Append("// id are the two silent returns. The speeds are read off the\n");
            sb.Append("// presences after the run.\n");
            sb.Append("string AVATAR_A = \"").Append(AvatarA).Append("\";\n");
            sb.Append("string AVATAR_B = \"").Append(AvatarB).Append("\";\n");
            sb.Append("string ABSENT = \"").Append(AbsentAvatar).Append("\";\n");
            sb.Append("\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"before\");\n");
            sb.Append("        osSetSpeed(AVATAR_A, 2.5);\n");
            sb.Append("        osSetSpeed(AVATAR_B, -1.5);\n");
            sb.Append("        osSetSpeed(\"not a key\", 3.5);\n");
            sb.Append("        osSetSpeed(ABSENT, 4.5);\n");
            sb.Append("        osSetSpeed(AVATAR_A, 8.0);\n");
            sb.Append("        llSay(0, \"after\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The owner call's cap: 8.0 in, the 4 the strict `>` stores out. The same
    // source serves owner-absent, where the part's owner is not a presence and
    // the guard's nothing is what runs.
    private const string SpeedOwnerScript =
        "// Q533 (P4.G18.4): the owner call's cap - osSetOwnerSpeed(8.0) stores 4 on\n"
        + "// the script's part's owner (LSLSystemAPI.cs 12675). The owner-absent section\n"
        + "// runs this same source with an owner the region does not hold.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetOwnerSpeed(8.0);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The owner call's passthrough: -1.25 is under the cap's strict `>` and
    // lands as it is.
    private const string SpeedOwnerNegativeScript =
        "// Q533 (P4.G18.4): the owner call's passthrough - the cap is the only\n"
        + "// transform and it does not touch what is under it.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetOwnerSpeed(-1.25);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The two shipped-stance kills: the Moderate call each section refuses,
    // with the marker say before it and "after" never said.
    private static string SpeedKillAgentScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q533 (P4.G18.4): the shipped-stance kill of osSetSpeed - the\n");
            sb.Append("// Moderate threat test refuses under the default VeryLow ceiling,\n");
            sb.Append("// the stop's shout carries the gate's text and the asset, and\n");
            sb.Append("// \"after\" is never said.\n");
            sb.Append("string AVATAR_A = \"").Append(AvatarA).Append("\";\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"before\");\n");
            sb.Append("        osSetSpeed(AVATAR_A, 2.5);\n");
            sb.Append("        llSay(0, \"after\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    private const string SpeedKillOwnerScript =
        "// Q533 (P4.G18.4): the shipped-stance kill of osSetOwnerSpeed - the\n"
        + "// Moderate threat test refuses under the default VeryLow ceiling.\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetOwnerSpeed(2.5);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The per-function Allow line's section: osSetSpeed runs under the line
    // (the write lands, 2.5 on the avatar it named) and the script then dies at
    // osSetOwnerSpeed, which has no line of its own - the two functions' gate
    // keys stay apart.
    private static string SpeedAllowLineScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("// Q533 (P4.G18.4): Allow_osSetSpeed = true under the shipped ceiling.\n");
            sb.Append("// osSetSpeed runs - the section's one landed write - and the script then\n");
            sb.Append("// dies at osSetOwnerSpeed, which has no line of its own: the gate's\n");
            sb.Append("// per-function keys stay apart.\n");
            sb.Append("string AVATAR_A = \"").Append(AvatarA).Append("\";\n");
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"before\");\n");
            sb.Append("        osSetSpeed(AVATAR_A, 2.5);\n");
            sb.Append("        llSay(0, \"mid\");\n");
            sb.Append("        osSetOwnerSpeed(2.5);\n");
            sb.Append("        llSay(0, \"after\");\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The four float-on-water scripts: the call's own integer, 1 the strict
    // `== 1`'s true case and 0, 2 and -1 its false cases. water-on.lsl serves
    // the physical root, the linkset child and the switch-off kill - the same
    // source under the three harness states, as ossl-info's volume-1 script
    // serves its sections.
    private static string WaterScript(int value, string note)
        => "// Q533 (P4.G18.4): osSetPrimFloatOnWater(" + value + ") - " + note + "\n"
        + "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osSetPrimFloatOnWater(" + value + ");\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private static string WaterOnScript => WaterScript(
        1, "the conversion's true case; the flag is\n// stored nowhere, and the section reads the part's bits and actor around it.");

    private static string WaterOffScript => WaterScript(0, "a false case of the strict `== 1`.");

    private static string WaterTwoScript => WaterScript(
        2, "a false case the strict `== 1` makes, where\n// a `!= 0` test would say true.");

    private static string WaterNegScript => WaterScript(-1, "a false case the strict `== 1` makes.");

    // ── The gate configurations, the stance lines' other half: the keys the
    // harness is built with, one action per stance.
    private static void ConfigureNone(IConfigSource cfg) { }

    private static void ConfigureThreatModerate(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "Moderate");

    private static void ConfigureAllowSpeedLine(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("Allow_osSetSpeed", "true");

    private static void ConfigureSwitchOff(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");

    // ── The run ─────────────────────────────────────────────────────────────

    private static string RunSpeed(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── speed-default: the shipped stance. The first harness also carries
        // the recording's engine and physics lines.
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            // The avatars seat before the Jolt module attaches: a presence
            // created under an attached physics scene holds a character
            // actor, and ScenePresence.AbsolutePosition's getter reads the
            // actor's position over m_pos (ScenePresence.cs 784-800) — with
            // the null backend the inert actor stands at the origin and the
            // seated position never reads back. Seated first, the presence
            // holds no actor and the getter answers the m_pos the setter
            // stored; the attach gives no existing presence an actor (the
            // setter is a plain sceneGraph assignment, Scene.cs 817-823),
            // and nothing the speed sections run reads an avatar's actor —
            // the parts' actors, what the water sections measure, are
            // created by their flag after the attach, as before.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "physics JoltScene");
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedKill(
                sb, h, "speed-default", SpeedKillAgentScript, part, StanceShipped,
                new[] { AvatarA, AvatarB, SpeedOwner }, SpeedKillAgentAsset);
        }

        // ── owner-default: the same stance on the sibling call, its own kill
        // text naming the function.
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedKill(
                sb, h, "owner-default", SpeedKillOwnerScript, part, StanceShipped,
                new[] { AvatarA, AvatarB, SpeedOwner }, SpeedKillOwnerAsset);
        }

        // ── allow-speed-line: the function's Allow line answers ALL for
        // osSetSpeed (OsslGate.cs 146-149), so that call runs and the write
        // lands, and osSetOwnerSpeed - no line of its own - is still refused.
        using (var h = SpeedHarness(yengine, ConfigureAllowSpeedLine))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedKill(
                sb, h, "allow-speed-line", SpeedAllowLineScript, part, StanceAllowSpeedLine,
                new[] { AvatarA, AvatarB, SpeedOwner }, SpeedAllowLineAsset);
        }

        // ── speed-targets: the Moderate ceiling lets the call run; the section
        // holds the argument rules' reads.
        using (var h = SpeedHarness(yengine, ConfigureThreatModerate))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedFinish(
                sb, h, "speed-targets", SpeedTargetsScript, part, StanceThreatModerate, 2,
                new[] { AvatarA, AvatarB, SpeedOwner });
        }

        // ── owner-cap: the strict `>` stores 4 for 8.0.
        using (var h = SpeedHarness(yengine, ConfigureThreatModerate))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedFinish(
                sb, h, "owner-cap", SpeedOwnerScript, part, StanceThreatModerate, 2,
                new[] { AvatarA, AvatarB, SpeedOwner });
        }

        // ── owner-passthrough: -1.25 is under the cap and lands as it is.
        using (var h = SpeedHarness(yengine, ConfigureThreatModerate))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteSpeedFinish(
                sb, h, "owner-passthrough", SpeedOwnerNegativeScript, part, StanceThreatModerate, 2,
                new[] { AvatarA, AvatarB, SpeedOwner });
        }

        // ── owner-absent: the same source as owner-cap on a part whose owner
        // the region does not hold - the `avatar != null` guard's nothing.
        using (var h = SpeedHarness(yengine, ConfigureThreatModerate))
        {
            // Seated before the attach, as the first block's comment records.
            SeatSpeedAvatars(h, seatOwner: false);
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, UnseatedOwner, PrimFlags.None);
            WriteSpeedFinish(
                sb, h, "owner-absent", SpeedOwnerScript, part, StanceThreatModerate, 2,
                new[] { AvatarA, AvatarB, UnseatedOwner });
        }

        // ── water-1: the conversion's true case on a physical root. The flags
        // and the actor are read around the run: nothing the call can leave on
        // the part, and the actor the part holds before and after.
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.Physics);
            WriteWaterFinish(sb, h, "water-1", WaterOnScript, part, part, null, StanceShipped, false, UUID.Zero);
        }

        // ── water-zero, water-two, water-neg: the false cases on a plain root.
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteWaterFinish(sb, h, "water-zero", WaterOffScript, part, part, null, StanceShipped, false, UUID.Zero);
        }
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteWaterFinish(sb, h, "water-two", WaterTwoScript, part, part, null, StanceShipped, false, UUID.Zero);
        }
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.None);
            WriteWaterFinish(sb, h, "water-neg", WaterNegScript, part, part, null, StanceShipped, false, UUID.Zero);
        }

        // ── water-child: the script in a linkset child of a physical root. The
        // body routes to the group's RootPart, and both parts are read around
        // the run.
        using (var h = SpeedHarness(yengine, ConfigureNone))
        {
            AttachSpeedJolt(h);
            var (root, rootPart, child) = AddSpeedLinkset(h);
            rootPart.AddFlag(PrimFlags.Physics);
            WriteWaterFinish(sb, h, "water-child", WaterOnScript, child, rootPart, child, StanceShipped, false, UUID.Zero);
        }

        // ── water-disabled: the master switch off. The VeryLow call's kill
        // before the write - the part's bits and actor stand as they stood.
        using (var h = SpeedHarness(yengine, ConfigureSwitchOff))
        {
            AttachSpeedJolt(h);
            var (_, part) = AddSpeedPart(h, SpeedPart, SpeedOwner, PrimFlags.Physics);
            WriteWaterFinish(sb, h, "water-disabled", WaterOnScript, part, part, null, StanceSwitchOff, true, WaterDisabledAsset);
        }

        return sb.ToString();
    }

    // ── The harness and the rig ─────────────────────────────────────────────

    /// <summary>
    /// A harness for the speed sections: the ChatModule that records every
    /// llSay and every DEBUG_CHANNEL shout, as the ossl-info sections', and the
    /// section's [OSSL] lines, when it names any. The engine name is required
    /// to be the recording's.
    /// </summary>
    private static SchedulerHarness SpeedHarness(bool yengine, Action<IConfigSource>? configure)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            configure?.Invoke(cfg);
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        Require(h.Engine.Name == "InWorldz.Phlox", "the engine is " + h.Engine.Name);
        return h;
    }

    /// <summary>
    /// The pin's own Jolt module attached to the harness scene, as the
    /// ossl-info sections attach it: a real JoltScene with the backend null, so
    /// no native loads and AddPrimShape answers PhysicsActor.Null inertly
    /// (JoltScene.cs 1257-1262) - the actor a physical part holds is the one
    /// the water sections measure.
    /// </summary>
    private static void AttachSpeedJolt(SchedulerHarness h)
    {
        var jolt = new OpenSim.Region.PhysicsModules.Jolt.JoltScene();
        var backend = new OpenSim.Region.PhysicsModules.Jolt.Backend.JoltPhysicsBackend();
        var baseType = typeof(OpenSim.Region.PhysicsModules.SharedBase.PhysicsScene);
        baseType.GetProperty("EngineType")!.GetSetMethod(true)!.Invoke(jolt, new object[] { jolt.Name });
        baseType.GetProperty("EngineName")!.GetSetMethod(true)!
            .Invoke(jolt, new object[] { backend.Name + " " + backend.Version });
        h.Scene.PhysicsScene = jolt;
    }

    /// <summary>
    /// One owned part for a section, added after the Jolt scene is attached
    /// (the faithful order) and flagged as the section names, the flags landing
    /// after the add as the ossl-info sections' do - the scene never sees the
    /// part as physical at add time.
    /// </summary>
    private static (SceneObjectGroup Group, SceneObjectPart Part) AddSpeedPart(
        SchedulerHarness h, UUID uuid, UUID owner, PrimFlags flags)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = uuid,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        if (flags != PrimFlags.None)
        {
            part.AddFlag(flags);
        }
        return (group, part);
    }

    /// <summary>
    /// A root and a child, linked, the scene resolving the child (the
    /// ossl-info linkset's Require: OnRezScript resolves the script's host
    /// through this lookup).
    /// </summary>
    private static (SceneObjectGroup Root, SceneObjectPart RootPart, SceneObjectPart Child) AddSpeedLinkset(
        SchedulerHarness h)
    {
        var root = SceneHelpers.AddSceneObject(h.Scene, "SpeedRoot", Owner);
        var childGroup = SceneHelpers.AddSceneObject(h.Scene, "SpeedChild", Owner);
        var child = childGroup.RootPart;
        root.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        return (root, root.RootPart, child);
    }

    /// <summary>
    /// Seat the recording's avatars: A and B always, the part's owner when the
    /// section seats it. The positions are the recorded ones. Callers seat
    /// before <see cref="AttachSpeedJolt"/>: a presence created under an
    /// attached physics scene holds a character actor whose origin position
    /// the presence's getter reads over the stored one, and the seated
    /// position would never read back (the first block's comment carries the
    /// full citation).
    /// </summary>
    private static void SeatSpeedAvatars(SchedulerHarness h, bool seatOwner = true)
    {
        Viewer(h, AvatarA, AvatarAAt);
        Viewer(h, AvatarB, AvatarBAt);
        if (seatOwner)
        {
            Viewer(h, SpeedOwner, SpeedOwnerAt);
        }
    }

    /// <summary>
    /// Rez <paramref name="script"/> into <paramref name="part"/> with the
    /// fixed <paramref name="asset"/> the kill's shout names - the harness's
    /// RezScriptInto with the asset RezScript takes, the kill sections of
    /// ossl.txt and ossl-info.txt carrying one. A finishing section's asset is
    /// random: no line of its recording names one.
    /// </summary>
    private static UUID RezSpeed(SchedulerHarness h, SceneObjectPart part, string script, UUID asset)
    {
        var item = TaskInventoryHelpers.AddScript(
            h.Scene.AssetService, part, UUID.Random(),
            asset.Equals(UUID.Zero) ? UUID.Random() : asset,
            "speedscript" + (++m_speedScriptSeq), script);
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the engine has no OnRezScript");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, item.ItemID, script, 0, false, h.Engine.Name, 0 });
        return item.ItemID;
    }

    /// <summary>One part's three flag bits, as the recording's flags lines carry them.</summary>
    private static string SpeedFlagText(SceneObjectPart part)
        => "physics=" + ((part.Flags & PrimFlags.Physics) != 0 ? 1 : 0)
         + " phantom=" + ((part.Flags & PrimFlags.Phantom) != 0 ? 1 : 0)
         + " volume=" + (part.VolumeDetectActive ? 1 : 0);

    /// <summary>
    /// The part's actor as the recording's actor lines carry it: the runtime
    /// type's name, or `none` for the null the `pa != null` guard tests - the
    /// measured fact of which branch of SetFloatOnWater the part holds.
    /// </summary>
    private static string SpeedActorText(SceneObjectPart part)
        => part.PhysActor is null ? "none" : part.PhysActor.GetType().Name;

    /// <summary>
    /// One presence's SpeedModifier as the recording's speed lines carry it:
    /// the field's text under the harness's float round-trip, or `none` for the
    /// presence the scene does not hold - the owner-absent section's measured
    /// fact.
    /// </summary>
    private static string SpeedOf(SchedulerHarness h, UUID id)
    {
        var sp = h.Scene.GetScenePresence(id);
        return sp is null ? "none" : F(sp.SpeedModifier);
    }

    /// <summary>The section's stance lines, empty for the shipped one.</summary>
    private static void WriteStance(StringBuilder sb, string[] stance)
    {
        foreach (var line in stance)
        {
            Line(sb, "ossl " + line);
        }
    }

    // ── The three section shapes ────────────────────────────────────────────

    /// <summary>
    /// One finishing speed section: the rez, the pump to the says and the
    /// wait, the assertions that fix the shape, and the lines - the stance, the
    /// script hash, the part and the seated avatars, the says in order, the
    /// speed read of every id named, the state and the queue.
    /// </summary>
    private static void WriteSpeedFinish(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        string script,
        SceneObjectPart part,
        string[] stance,
        int markerSays,
        UUID[] speedIds)
    {
        UUID item = RezSpeed(h, part, script, UUID.Zero);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= markerSays && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                $"the {name} section's script did not say every line: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting", $"the {name} section's script is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == markerSays,
            $"the {name} section said {h.SaidOn.Count} lines, not {markerSays}");

        Line(sb, "section " + name);
        WriteStance(sb, stance);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        WritePartAndAvatars(sb, h, part, speedIds);
        foreach (var (channel, message) in h.SaidOn)
        {
            Require(channel == 0, $"the {name} section said on channel {channel}");
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        WriteSpeeds(sb, h, speedIds);
        Line(sb, "run-state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// One killing speed section: the rez with the fixed asset the shout names,
    /// the pump to the kill, the status and run-queue assertions, the says -
    /// the markers and the one shout - and the speed reads showing the refused
    /// call wrote nothing.
    /// </summary>
    private static void WriteSpeedKill(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        string script,
        SceneObjectPart part,
        string[] stance,
        UUID[] speedIds,
        UUID asset)
    {
        UUID item = RezSpeed(h, part, script, asset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException(
                $"the {name} section's script was not stopped by the gate: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        Require(status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
            $"the {name} section's script's status is " + status);
        Require(!h.IsOnRunQueue(item), $"the {name} section's script is still on the run queue");
        Require(h.SaidOn.Count(s => s.Channel == DebugChannel) == 1,
            $"the {name} section's stop shouted " +
            h.SaidOn.Count(s => s.Channel == DebugChannel) + " times, not one");

        Line(sb, "section " + name);
        WriteStance(sb, stance);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        WritePartAndAvatars(sb, h, part, speedIds);
        foreach (var (channel, message) in h.SaidOn)
        {
            Require(channel == 0 || channel == DebugChannel,
                $"the {name} section said on channel {channel}");
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        WriteSpeeds(sb, h, speedIds);
        Line(sb, "status " + status);
        Line(sb, "on-run-queue false");
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// One water section: the flags and the actor read before, the rez, the
    /// pump to the says and the wait or to the kill, and the same reads after -
    /// the measured fact that nothing the call can leave on a part stands
    /// changed, whatever the gate's verdict. <paramref name="scriptPart"/> is
    /// the part the script runs on and <paramref name="rootPart"/> the part the
    /// command routes to; the linkset section names the child as well.
    /// </summary>
    private static void WriteWaterFinish(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        string script,
        SceneObjectPart scriptPart,
        SceneObjectPart rootPart,
        SceneObjectPart? childPart,
        string[] stance,
        bool expectStop,
        UUID asset)
    {
        string rootFlagsBefore = SpeedFlagText(rootPart);
        string rootActorBefore = SpeedActorText(rootPart);
        string? childFlagsBefore = childPart is null ? null : SpeedFlagText(childPart);
        string? childActorBefore = childPart is null ? null : SpeedActorText(childPart);

        UUID item = RezSpeed(h, scriptPart, script, asset);
        var tap = new EventTap(h, item);
        if (expectStop)
        {
            if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
                throw new InvalidOperationException(
                    $"the {name} section's script was not stopped by the gate: " + h.Diagnose(item));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(item);
            Require(status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                $"the {name} section's script's status is " + status);
            Require(!h.IsOnRunQueue(item), $"the {name} section's script is still on the run queue");
            Require(h.SaidOn.Count(s => s.Channel == DebugChannel) == 1,
                $"the {name} section's stop shouted " +
                h.SaidOn.Count(s => s.Channel == DebugChannel) + " times, not one");
        }
        else
        {
            if (!tap.PumpUntil(() => h.SaidOn.Count >= 2 && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    $"the {name} section's script did not say every line: " + h.Diagnose(item));
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            Require(h.RunStateOf(item) == "Waiting",
                $"the {name} section's script is " + h.RunStateOf(item));
            Require(h.SaidOn.Count == 2, $"the {name} section said {h.SaidOn.Count} lines, not two");
        }

        Line(sb, "section " + name);
        WriteStance(sb, stance);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        if (expectStop)
        {
            Line(sb, "asset " + asset);
        }
        Line(sb, "flags root before " + rootFlagsBefore);
        Line(sb, "actor root before " + rootActorBefore);
        if (childPart is not null)
        {
            Line(sb, "flags child before " + childFlagsBefore);
            Line(sb, "actor child before " + childActorBefore);
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            Require(channel == 0 || (expectStop && channel == DebugChannel),
                $"the {name} section said on channel {channel}");
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "flags root after " + SpeedFlagText(rootPart));
        Line(sb, "actor root after " + SpeedActorText(rootPart));
        if (childPart is not null)
        {
            Line(sb, "flags child after " + SpeedFlagText(childPart));
            Line(sb, "actor child after " + SpeedActorText(childPart));
        }
        if (expectStop)
        {
            Line(sb, "status " + h.StatusOf(item));
            Line(sb, "on-run-queue false");
        }
        else
        {
            Line(sb, "run-state " + h.RunStateOf(item));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>The part and the seated avatars' identity lines.</summary>
    private static void WritePartAndAvatars(StringBuilder sb, SchedulerHarness h, SceneObjectPart part, UUID[] speedIds)
    {
        Line(sb, "part " + part.UUID + " owner " + part.OwnerID + " at " + V(part.AbsolutePosition));
        foreach (UUID id in speedIds)
        {
            var sp = h.Scene.GetScenePresence(id);
            Line(sb, "avatar " + id + (sp is null ? " none" : " at " + V(sp.AbsolutePosition)));
        }
    }

    /// <summary>The speed reads, one line per id, in the recorded order.</summary>
    private static void WriteSpeeds(StringBuilder sb, SchedulerHarness h, UUID[] speedIds)
    {
        foreach (UUID id in speedIds)
        {
            Line(sb, "speed " + id + " " + SpeedOf(h, id));
        }
    }
}