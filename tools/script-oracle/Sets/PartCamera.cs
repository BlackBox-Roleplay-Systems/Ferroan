// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// part-camera.txt: Q480d's four part-camera write bindings (P4.G9.6d) —
// llSetCameraEyeOffset, llSetCameraAtOffset, llSetLinkCamera and
// llForceMouselook (LSLSystemAPI.cs 3627-3635, 3681-3689 and 3691-3694 at
// Pin10 7dbaf74dd6) — recorded against the pin. Seven sections, one harness
// each:
//
// - host: a root and a child, the script in the root. The three host forms
//   write the root's three fields and leave the child's alone, so the
//   recording carries the root's and the child's eye, at and mouselook after
//   the run.
// - child: the same two prims and the same script with the host moved to the
//   child. Every line above reads the parts the scene holds, so the pair tells
//   the host form apart from the root form: a write that followed the group's
//   root instead of `m_host` swaps the two sections' answers.
// - selectors: a root and two children, the script in the root. The two
//   set-shaped constants whose selections the final state can still show —
//   LINK_SET reaching all three parts, LINK_ALL_CHILDREN taking the two
//   children and leaving the root at LINK_SET's value — and the two numbers
//   that select nothing (one past the prim count, one an unknown negative)
//   leaving every part where LINK_ALL_CHILDREN put it.
// - selectors-child-host: the same three prims with the script in the first
//   child, which is the host whose own number LINK_ALL_OTHERS must skip:
//   LINK_THIS on the host, LINK_ALL_OTHERS on the other two, LINK_ROOT on the
//   root and a positive link number on the second child.
// - set-reach: the same three prims with the script in the root again and the
//   two set-shaped constants the other way round — LINK_ALL_CHILDREN first and
//   LINK_SET last. The order is the proof. `selectors` runs LINK_SET first so
//   that LINK_ALL_CHILDREN's own reach stays visible in the root's after-line,
//   and that leaves LINK_SET's value on the two children overwritten before the
//   read, so a Ferroan whose LINK_SET arm resolved to GetLinkParts'
//   `case 0: case LINK_ROOT:` and answered the root alone would reproduce every
//   line `selectors` records. Here LINK_SET writes last, so the pair it writes
//   is the last thing on all three parts and the children's after-lines carry
//   it: a root-only answer leaves the two children at LINK_ALL_CHILDREN's pair
//   and a children-only one leaves the root at zero.
// - non-finite: the two offsets written with a NaN and with both infinities,
//   one of the three in a field an after-line carries: the root's eye the NaN,
//   the root's at the positive infinity and the child's eye the negative
//   infinity, the last through the link form because the two direct setters
//   write only the host and so leave the root two fields for three values.
//   The pin's setters assign the vector and test nothing (SceneObjectPart.cs
//   5504-5512), so the bits are the recording's and not a clamp's.
// - changed: a lone prim whose script carries a `changed()` handler, says its
//   six case lines inside `state_entry`, writes its own scale last as the
//   control, and is rezzed the way the harness rezzes (OnRezScript with
//   StateSource 0, RegionStart — SchedulerHarness.cs 311-319). The row is what
//   the four camera writes raise and do not raise: the pin's
//   `TriggerScriptChangedEvent` runs only from a setter that marks the group
//   (SceneObjectPart.cs 4751-4756), and the three camera setters and
//   `SetForceMouselook` (5504-5517) are not among them, so the queue this run
//   leaves carries the start's own change (1024, CHANGED_REGION_START) and the
//   control scale write's (8, Changed.SCALE, posted at 1273) and no camera
//   write's. Without the control the recording would prove only that this
//   harness delivers no changed events at all.
//
// No said line carries a value, and that is the row's shape rather than a gap
// in the tool: no LSL function reads `m_cameraEyeOffset`, `m_cameraAtOffset`
// or `m_forceMouselook` back — the pin's only readers are the sit response
// (ScenePresence.cs 3530-3533, 3556-3558) and the part's own columns
// (PGSQLSimulationData.cs 1901-1912) — so every value the recording carries is
// a scene-side line read off the parts the scene holds, the way the colour and
// the scale sets read theirs. Each said line is the case name the script says
// before the call the cases file names, in case order, on channel 0;
// `part-camera-cases.txt` carries the section, the name, the call and the
// text, one row per case of every section.
//
// The recording carries no queue line: the changed section's witness is the
// delivered masks, which name the event, and a queue count would add the
// engine's own posting to a row whose subject is what the row's writes post.
// The Rust compare in
// crates/ferroan-scene/src/frame/tests/part_camera_replay.rs replays the seven
// sections on the Ferroan frame through the region-start path and reads the
// three fields back through the frame, because the frame is where a test can
// see them.
//
// The link numbers are the literals of the constants the pin's compiler
// declares (DefaultConstants.cs 290-295 at Pin10 7dbaf74dd6): LINK_SET and
// ALL_SIDES are -1, LINK_ALL_OTHERS -2, LINK_ALL_CHILDREN -3, LINK_THIS -4
// and LINK_ROOT 1, with 0 the root's twin in GetLinkParts' `case 0: case
// LINK_ROOT:` (LSLSystemAPI.cs 7068-7069). The script spells them as literals
// because Ferroan's own LSL front end carries no constant table for them, and
// the recording and the replay run the one source.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PartCameraSet : RecordingSet
    {
        public override string Name => "part-camera";

        public override string Record(string revision, bool yengine) => RunPartCamera(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("part-camera.lsl", PartCameraHostScript),
                ("part-camera-selectors.lsl", PartCameraSelectorsScript),
                ("part-camera-selectors-child.lsl", PartCameraSelectorsChildScript),
                ("part-camera-set-reach.lsl", PartCameraSetReachScript),
                ("part-camera-non-finite.lsl", PartCameraNonFiniteScript),
                ("part-camera-changed.lsl", PartCameraChangedScript),
                ("part-camera-cases.txt", SectionedPartCameraCasesText()),
            };
    }

    // ── The pinned names ─────────────────────────────────────────────────────

    // Every section is a fresh harness and `RezScriptInto` gives each item a
    // random asset id (SchedulerHarness.cs 313-314), so the loader's bytecode
    // cache — keyed on the asset id — cannot hand one section another's
    // compiled script; the names below only tell the prims apart inside one
    // harness, as the colour and the scale sets' do.
    private const string PartCameraRootName = "PartCameraRoot";
    private const string PartCameraFirstName = "PartCameraChild";
    private const string PartCameraSecondName = "PartCameraGrandchild";
    private const string PartCameraLoneName = "PartCamera";

    // NaN and the two infinities are made at run time: LSL source carries no
    // literal for any of the three, and the pin's compiler cannot be handed one
    // for the infinities either — a float literal that saturates to an infinity
    // is written as `Infinity`/`-Infinity` text the assembler's lexer reads as
    // an ID and a `-I` token error, which refuses the whole script (TB309,
    // `GenVisitor.cs` 87-95 at Pin10). Each value here is therefore an
    // expression the engine evaluates, and what the setters store is what it
    // computed.
    private const string PartCameraNan = "llSqrt(-1.0)";
    private const string PartCameraPosInf = "llPow(0.0,-1.0)";
    private const string PartCameraNegInf = "llPow(0.0,-1.0) * -1.0";

    // ── The cases ────────────────────────────────────────────────────────────

    // The host section's four cases, run on the root and again on the child.
    // The three writes each carry a value no other case writes, so the
    // recording's after-lines name the case that left them.
    private static readonly (string Name, string Write)[] PartCameraHostCases =
    {
        ("eye_offset", "llSetCameraEyeOffset(<1.5,2.5,3.5>);"),
        ("at_offset", "llSetCameraAtOffset(<4.5,5.5,6.5>);"),
        ("mouselook", "llForceMouselook(1);"),
        ("entry_done", ""),
    };

    // The selector section's four cases: the two set-shaped constants and the
    // two numbers that select nothing.
    private static readonly (string Name, string Write)[] PartCameraSelectorsCases =
    {
        ("link_set", "llSetLinkCamera(-1, <1.0,2.0,3.0>, <4.0,5.0,6.0>);"),
        ("link_all_children", "llSetLinkCamera(-3, <7.0,8.0,9.0>, <10.0,11.0,12.0>);"),
        ("link_past_the_count", "llSetLinkCamera(9, <90.0,90.0,90.0>, <91.0,91.0,91.0>);"),
        ("link_unknown_negative", "llSetLinkCamera(-9, <80.0,80.0,80.0>, <81.0,81.0,81.0>);"),
    };

    // The child-host selector section's four cases.
    private static readonly (string Name, string Write)[] PartCameraSelectorsChildCases =
    {
        ("link_this", "llSetLinkCamera(-4, <1.0,2.0,3.0>, <4.0,5.0,6.0>);"),
        ("link_all_others", "llSetLinkCamera(-2, <7.0,8.0,9.0>, <10.0,11.0,12.0>);"),
        ("link_root", "llSetLinkCamera(1, <13.0,14.0,15.0>, <16.0,17.0,18.0>);"),
        ("link_second_child", "llSetLinkCamera(3, <19.0,20.0,21.0>, <22.0,23.0,24.0>);"),
    };

    // The set-reach section's two cases: the same two set-shaped constants
    // `selectors` writes, in the opposite order, with a pair neither of them
    // uses so that the pair on an after-line names the case that left it and no
    // other section in the recording writes. LINK_ALL_CHILDREN goes first and
    // LINK_SET last, which is the whole point of the section: the first case
    // leaves the two children holding a pair of their own, and the second
    // writes every part, so the children's after-lines carry LINK_SET's pair
    // and not the pair they arrived with. A root-only LINK_SET leaves them at
    // the first pair, a children-only one leaves the root at zero, and a
    // resolution that took only part of the group leaves the part it missed at
    // the first pair, or at zero when the part it missed was the root. The
    // header records why `selectors` cannot carry this.
    private static readonly (string Name, string Write)[] PartCameraSetReachCases =
    {
        ("link_all_children_first", "llSetLinkCamera(-3, <41.0,42.0,43.0>, <44.0,45.0,46.0>);"),
        ("link_set_last", "llSetLinkCamera(-1, <51.0,52.0,53.0>, <54.0,55.0,56.0>);"),
    };

    // The child's link number in the two-prim group the non-finite section
    // builds. `GetLinkParts`' default arm (LSLSystemAPI.cs 7072-7077) takes a
    // number while it is greater than 1 and at most `PrimCount`, which is 2
    // there, and the section's own `Require` fails the run if the group's order
    // differs, so the number the script writes and the number the after-line
    // reads are one prim.
    private const int PartCameraChildLink = 2;

    // The non-finite section's three cases, each one leaving its value where an
    // after-line carries it. The first two write the host's own fields; the
    // third goes through `llSetLinkCamera` to reach the child, whose eye
    // otherwise stays at zero and carries no non-finite value at all. A section
    // that put all three in the root would leave the NaN overwritten by the
    // negative infinity before the read, and the recording would then witness no
    // NaN anywhere while this row's claims said one lands in the part.
    // `llSetLinkCamera` assigns both fields of every part `GetLinkParts`
    // selects (3684-3688) and tests neither, so the child takes the negative
    // infinity in its eye and the finite <3,4,5> in its at.
    private static readonly (string Name, string Write)[] PartCameraNonFiniteCases =
    {
        ("eye_nan", "llSetCameraEyeOffset(<" + PartCameraNan + ",1.0,2.0>);"),
        ("at_positive_infinity", "llSetCameraAtOffset(<1.0," + PartCameraPosInf + ",2.0>);"),
        ("child_eye_negative_infinity",
            "llSetLinkCamera(" + PartCameraChildLink + ", <" + PartCameraNegInf
            + ",1.0,2.0>, <3.0,4.0,5.0>);"),
    };

    // The changed section's six cases: the four writes, the control and the
    // line that ends the entry. The control is `llSetScale`, the one write
    // whose setter posts a changed event the pin's own worked example records
    // (Changed.SCALE, 8, at SceneObjectPart.cs 1273).
    private static readonly (string Name, string Write)[] PartCameraChangedCases =
    {
        ("eye_offset", "llSetCameraEyeOffset(<1.5,2.5,3.5>);"),
        ("at_offset", "llSetCameraAtOffset(<4.5,5.5,6.5>);"),
        ("mouselook", "llForceMouselook(1);"),
        ("mouselook_off", "llForceMouselook(0);"),
        ("control_scale", "llSetScale(<2.0,2.0,2.0>);"),
        ("entry_done", ""),
    };

    private static string SectionedPartCameraCasesText()
    {
        var sb = new StringBuilder();
        void All(string section, (string Name, string Write)[] cases)
        {
            foreach (var (name, write) in cases)
                sb.Append(section).Append('\t').Append(name).Append('\t')
                    .Append(write).Append('\t').Append(name).Append('\n');
        }
        All("host", PartCameraHostCases);
        All("child", PartCameraHostCases);
        All("selectors", PartCameraSelectorsCases);
        All("selectors-child-host", PartCameraSelectorsChildCases);
        All("set-reach", PartCameraSetReachCases);
        All("non-finite", PartCameraNonFiniteCases);
        All("changed", PartCameraChangedCases);
        return sb.ToString();
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    /// <summary>
    /// One case-per-statement script: the name said, then the call the cases
    /// file names. The two host sections run this one source on two hosts.
    /// </summary>
    private static string SayThenWrite((string Name, string Write)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, write) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append("\");\n");
            if (write.Length != 0)
            {
                sb.Append("        ").Append(write).Append('\n');
            }
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string PartCameraHostScript => SayThenWrite(PartCameraHostCases);

    private static string PartCameraSelectorsScript => SayThenWrite(PartCameraSelectorsCases);

    private static string PartCameraSelectorsChildScript => SayThenWrite(PartCameraSelectorsChildCases);

    private static string PartCameraSetReachScript => SayThenWrite(PartCameraSetReachCases);

    private static string PartCameraNonFiniteScript => SayThenWrite(PartCameraNonFiniteCases);

    /// <summary>
    /// The changed section's script: the same case lines inside `state_entry`,
    /// and the `changed()` handler the pin posts to only when the state carries
    /// one (PhloxExecutionScheduler.cs 563-583). The handler says the mask it
    /// was posted with, so a camera write that marked the group would add a
    /// line here and the control's would not.
    /// </summary>
    private static string PartCameraChangedScript
    {
        get
        {
            var sb = new StringBuilder();
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, write) in PartCameraChangedCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append("\");\n");
                if (write.Length != 0)
                {
                    sb.Append("        ").Append(write).Append('\n');
                }
            }
            sb.Append("    }\n    changed(integer mask)\n    {\n")
                .Append("        llSay(0, \"changed \" + (string)mask);\n")
                .Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// One part's three camera fields, read off the part the scene holds: the
    /// eye, the at and the flag, in that order.
    /// </summary>
    private static (Vector3 Eye, Vector3 At, bool Mouselook) ReadPartCamera(SceneObjectPart part) =>
        (part.GetCameraEyeOffset(), part.GetCameraAtOffset(), part.GetForceMouselook());

    private static void PartCameraSectionHeader(
        StringBuilder sb, SchedulerHarness h, string section, string script)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
    }

    private static string RunPartCamera(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── host and child: the same script on the two hosts ──
        foreach (var (section, hostRoot) in new[] { ("host", true), ("child", false) })
        {
            using var h = PartCameraHarness(yengine);
            var (root, child) = AddPair(h);
            SceneObjectPart host = hostRoot ? root.RootPart : child;
            string script = PartCameraHostScript;
            Require(h.Scene.GetSceneObjectPart(host.LocalId) != null,
                "the scene does not resolve the host part");
            var rootBefore = ReadPartCamera(root.RootPart);
            var childBefore = ReadPartCamera(child);
            PartCameraSectionHeader(sb, h, section, script);
            WritePartCameraValues(sb, "root-before", rootBefore);
            WritePartCameraValues(sb, "child-before", childBefore);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, host, script, PartCameraHostCases.Length);
            WritePartCameraSaid(sb, said);
            WritePartCameraValues(sb, "root-after", ReadPartCamera(root.RootPart));
            WritePartCameraValues(sb, "child-after", ReadPartCamera(child));
        }

        // ── selectors: the root host, three prims ──
        {
            using var h = PartCameraHarness(yengine);
            var (root, first, second) = AddTriple(h);
            RequireLinkNumbers(root, first, second);
            string script = PartCameraSelectorsScript;
            var rootBefore = ReadPartCamera(root.RootPart);
            var firstBefore = ReadPartCamera(first);
            var secondBefore = ReadPartCamera(second);
            PartCameraSectionHeader(sb, h, "selectors", script);
            WritePartCameraValues(sb, "root-before", rootBefore);
            WritePartCameraValues(sb, "child-before", firstBefore);
            WritePartCameraValues(sb, "grandchild-before", secondBefore);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, root.RootPart, script, PartCameraSelectorsCases.Length);
            WritePartCameraSaid(sb, said);
            WritePartCameraValues(sb, "root-after", ReadPartCamera(root.RootPart));
            WritePartCameraValues(sb, "child-after", ReadPartCamera(first));
            WritePartCameraValues(sb, "grandchild-after", ReadPartCamera(second));
        }

        // ── selectors-child-host: the first child hosts, three prims ──
        {
            using var h = PartCameraHarness(yengine);
            var (root, first, second) = AddTriple(h);
            RequireLinkNumbers(root, first, second);
            string script = PartCameraSelectorsChildScript;
            var rootBefore = ReadPartCamera(root.RootPart);
            var firstBefore = ReadPartCamera(first);
            var secondBefore = ReadPartCamera(second);
            PartCameraSectionHeader(sb, h, "selectors-child-host", script);
            WritePartCameraValues(sb, "root-before", rootBefore);
            WritePartCameraValues(sb, "child-before", firstBefore);
            WritePartCameraValues(sb, "grandchild-before", secondBefore);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, first, script, PartCameraSelectorsChildCases.Length);
            WritePartCameraSaid(sb, said);
            WritePartCameraValues(sb, "root-after", ReadPartCamera(root.RootPart));
            WritePartCameraValues(sb, "child-after", ReadPartCamera(first));
            WritePartCameraValues(sb, "grandchild-after", ReadPartCamera(second));
        }

        // ── set-reach: LINK_SET last, over the same three prims ──
        {
            using var h = PartCameraHarness(yengine);
            var (root, first, second) = AddTriple(h);
            RequireLinkNumbers(root, first, second);
            string script = PartCameraSetReachScript;
            var rootBefore = ReadPartCamera(root.RootPart);
            var firstBefore = ReadPartCamera(first);
            var secondBefore = ReadPartCamera(second);
            PartCameraSectionHeader(sb, h, "set-reach", script);
            WritePartCameraValues(sb, "root-before", rootBefore);
            WritePartCameraValues(sb, "child-before", firstBefore);
            WritePartCameraValues(sb, "grandchild-before", secondBefore);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, root.RootPart, script, PartCameraSetReachCases.Length);
            WritePartCameraSaid(sb, said);
            WritePartCameraValues(sb, "root-after", ReadPartCamera(root.RootPart));
            WritePartCameraValues(sb, "child-after", ReadPartCamera(first));
            WritePartCameraValues(sb, "grandchild-after", ReadPartCamera(second));
        }

        // ── non-finite: the root and its one child of a two-prim linkset ──
        {
            using var h = PartCameraHarness(yengine);
            var (root, child) = AddPair(h);
            Require(child.LinkNum == PartCameraChildLink,
                $"the child's link number is {child.LinkNum}, not {PartCameraChildLink}");
            Require(root.PrimCount == 2, $"the group holds {root.PrimCount} parts, not 2");
            string script = PartCameraNonFiniteScript;
            var rootBefore = ReadPartCamera(root.RootPart);
            var childBefore = ReadPartCamera(child);
            PartCameraSectionHeader(sb, h, "non-finite", script);
            WritePartCameraValues(sb, "root-before", rootBefore);
            WritePartCameraValues(sb, "child-before", childBefore);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, root.RootPart, script, PartCameraNonFiniteCases.Length);
            WritePartCameraSaid(sb, said);
            WritePartCameraValues(sb, "root-after", ReadPartCamera(root.RootPart));
            WritePartCameraValues(sb, "child-after", ReadPartCamera(child));
        }

        // ── changed: a lone prim, the handler and the control ──
        {
            using var h = PartCameraHarness(yengine);
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero,
                                           Quaternion.Identity, Vector3.Zero)
            {
                Name = PartCameraLoneName,
                UUID = Source,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = new Vector3(12.5f, 40.0f, 23.0f);
            string script = PartCameraChangedScript;
            PartCameraSectionHeader(sb, h, "changed", script);
            List<(int Channel, string Message)> said =
                RunPartCameraSection(h, part, script, PartCameraChangedCases.Length);
            WritePartCameraSaid(sb, said);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the seven sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness PartCameraHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// A root and one child, linked through the region's own path as the colour
    /// and the scale runs' are, with the child resolved after the link (the same
    /// check, for the same reason: `OnRezScript` resolves the script's host
    /// through this very lookup, so a child the scene no longer resolves would
    /// rez into a null host).
    /// </summary>
    private static (SceneObjectGroup Root, SceneObjectPart Child) AddPair(SchedulerHarness h)
    {
        var root = SceneHelpers.AddSceneObject(h.Scene, PartCameraRootName, Owner);
        var childGroup = SceneHelpers.AddSceneObject(h.Scene, PartCameraFirstName, Owner);
        var child = childGroup.RootPart;
        root.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        return (root, child);
    }

    /// <summary>The same three prims as <see cref="AddPair"/>, with a second child.</summary>
    private static (SceneObjectGroup Root, SceneObjectPart First, SceneObjectPart Second) AddTriple(
        SchedulerHarness h)
    {
        var (root, first) = AddPair(h);
        var secondGroup = SceneHelpers.AddSceneObject(h.Scene, PartCameraSecondName, Owner);
        var second = secondGroup.RootPart;
        root.LinkToGroup(secondGroup);
        Require(h.Scene.GetSceneObjectPart(second.LocalId) != null,
            "the scene does not resolve the second child after linking");
        return (root, first, second);
    }

    /// <summary>
    /// The three link numbers the sections' cases assume: the root is 1 and the
    /// two children 2 and 3 in the order they were linked. A group whose order
    /// differs would answer a different part, so the run fails here rather than
    /// recording a selector's proof against the wrong prim.
    /// </summary>
    private static void RequireLinkNumbers(
        SceneObjectGroup root, SceneObjectPart first, SceneObjectPart second)
    {
        Require(root.RootPart.LinkNum == 1, $"the root's link number is {root.RootPart.LinkNum}");
        Require(first.LinkNum == 2, $"the first child's link number is {first.LinkNum}");
        Require(second.LinkNum == 3, $"the second child's link number is {second.LinkNum}");
        Require(root.PrimCount == 3, $"the group holds {root.PrimCount} parts, not 3");
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="host"/>, pump
    /// until it said every case and waits, and return the lines. The run fails
    /// loudly unless the script settled on every case.
    /// </summary>
    private static List<(int Channel, string Message)> RunPartCameraSection(
        SchedulerHarness h, SceneObjectPart host, string script, int cases)
    {
        UUID item = h.RezScriptInto(host, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= cases && h.RunStateOf(item) == "Waiting", Cap))
        {
            throw new InvalidOperationException(
                "the part-camera script did not say every case: " + h.Diagnose(item)
                + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        }
        // A fixed window after it, so a line that comes later is recorded too —
        // the changed section's two delivered masks arrive here.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
        {
            throw new InvalidOperationException("the part-camera script is " + h.RunStateOf(item));
        }
        return h.SaidOn.ToList();
    }

    /// <summary>
    /// One part's three camera fields as the recording carries them:
    /// `GetCameraEyeOffset`, `GetCameraAtOffset` and `GetForceMouselook`
    /// (SceneObjectPart.cs 5519-5531), the pin's own getters and the only
    /// readers a script cannot reach. These are the lines the row's values ride
    /// on.
    /// </summary>
    private static void WritePartCameraValues(
        StringBuilder sb,
        string what,
        (Vector3 Eye, Vector3 At, bool Mouselook) values)
    {
        Line(sb, what + " eye " + V(values.Eye));
        Line(sb, what + " at " + V(values.At));
        Line(sb, what + " mouselook " + (values.Mouselook ? "true" : "false"));
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WritePartCameraSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
            {
                throw new InvalidOperationException("the part-camera script said on channel " + channel);
            }
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}