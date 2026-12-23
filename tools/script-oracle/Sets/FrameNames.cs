// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// frame-names.txt: P4.G9.10a (queue Q484a) "The three names the frame can
// answer" — `llKey2Name`, `llGetUsername` and `llGetDisplayName`, recorded
// against a real Phlox engine on the Tranquillity pin.
//
// The row's oracle is what the brief asks for: a present avatar, an absent one
// and an object key, with a child presence and a malformed key covered beside
// them. Three sections, one harness and one scene each, and every section says
// all three names so no function is recorded where another is merely implied:
//
//   present one root avatar in the region and the prim the script runs in.
//           The five keys a section can address are here — the resident's, the
//           script's own part, the zero key, a text that is not a UUID and a
//           key in no scene at all — because 4307, 4882 and 4896 all answer
//           the empty string for the first two of those and 4310-4317, 4883-4884
//           and 4897 answer it for the rest, and the three bodies do not agree
//           with each other on the part leg: `llKey2Name` answers a part's name
//           where the other two answer the empty string, which is the one
//           difference between them the frame can show without an account
//           service. The resident is named through the pinned circuit data the
//           way Q495's seated section names its sitter, so `ScenePresence.Name`
//           (`ScenePresence.cs` 1200-1202) is "Nora Present" and not the
//           helper's default.
//   child   the same prim with a CHILD agent in the region instead. None of the
//           three bodies tests `IsChildAgent` — only Q484b's
//           `llRequestUsername` does, at 4910 — so all three answer the child's
//           name, which is what the body's own remarks at 4875-4877 claim ("an
//           avatar the region holds, root or child, else \"\"") and what
//           `SceneGraph.GetScenePresence`'s read of the region-wide presence map
//           (`SceneGraph.cs` 995-1013) delivers. The presence is added through
//           `SceneHelpers.AddChildScenePresence`, which sets `acd.child` and
//           stops short of `CompleteMovement`, so `IsChildAgent` is still the
//           constructor's true (`ScenePresence.cs` 1185); the run asserts that
//           rather than recording it, so a harness that started completing the
//           movement fails here instead of moving a byte.
//   object  a two-prim linkset and no avatars, the script in the root. Both
//           parts answer `llKey2Name` and neither answers the other two names:
//           `SceneGraph.GetSceneObjectPart` resolves through the scene-wide part
//           map and answers a part whose parent group is neither null nor
//           deleted (`SceneGraph.cs` 1316-1335), root or child alike, while the
//           presence leg of all three bodies finds nothing.
//
// The recording's lines are Q495's vocabulary and no other: `pin`, `section`,
// `engine`, `script` (the SHA-256 of that section's own LSL source), `prim`
// (the part the script ran in and its group's position), one `said` per case —
// channel 0 and the message's UTF-8 bytes in hex — and `queue`, the events the
// run left. Nothing here computes an answer: every said line is what the pinned
// engine said, and the Rust replay
// (`crates/ferroan-scene/src/frame/tests/frame_names_replay.rs`) compares them
// byte for byte without deriving any of them.
//
// What the recording cannot carry is recorded beside it, not here. The pin's
// `llGetDisplayName` answers the region's `IDisplayNameModule` where it has one
// (`LSLSystemAPI.cs` 4885-4886) and the presence's name where it does not, and
// no harness in this tool registers one: the module is a three-line supply over
// `UserManagementModule.GetUserData(avatar).ViewerDisplayName`
// (`DisplayNameModule.cs` 92-102) that the region registers only when
// `[ClientStack.LindenCaps] Cap_SetDisplayName` reads `localhost` (34-36). So
// all three sections record the module-absent branch, which is the branch
// Ferroan answers, and the divergence is
// `docs/decisions/D-Q484a-the-display-name-answer-is-the-presence-name.md`.
// The two requests and `llName2Key`, which reach the account service, are
// Q484b's and are not recorded here.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class FrameNamesSet : RecordingSet
    {
        public override string Name => "frame-names";

        public override string Record(string revision, bool yengine) =>
            RunFrameNames(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("frame-names.lsl", FramePresentScript),
                ("frame-names-child.lsl", FrameChildScript),
                ("frame-names-object.lsl", FrameObjectScript),
                ("frame-names-cases.txt", FrameSectionedCasesText()),
            };
    }

    // ── The pinned ids ───────────────────────────────────────────────────────
    //
    // The 484 block, nothing else in the tool using it: the three resident and
    // part keys the sections place, and the stranger key the present section
    // addresses and no scene ever holds. The owner is the one every harness
    // shares (`Program.Owner`), and the zero key is a literal because no scene
    // holds it either.

    private static readonly UUID FramePresentId = new("00000000-0000-0000-0000-000048400001");
    private static readonly UUID FrameChildId = new("00000000-0000-0000-0000-000048400002");
    private static readonly UUID FramePrimId = new("00000000-0000-0000-0000-000048400003");
    private static readonly UUID FrameObjectRootId = new("00000000-0000-0000-0000-000048400004");
    private static readonly UUID FrameObjectChildId = new("00000000-0000-0000-0000-000048400005");
    private static readonly UUID FrameStrangerId = new("00000000-0000-0000-0000-000048400006");

    /// <summary>The zero key's text, `UUID.Zero.ToString()`, as a literal.</summary>
    private const string FrameZeroKey = "00000000-0000-0000-0000-000000000000";

    /// <summary>The two residents' names, `ScenePresence.Name`'s "firstname
    /// lastname" format (`ScenePresence.cs` 1200-1202).</summary>
    private const string FramePresentFirst = "Nora";
    private const string FramePresentLast = "Present";
    private const string FrameChildFirst = "Cal";
    private const string FrameChildLast = "Child";

    private const string FramePrimName = "NamesPrim";
    private const string FrameObjectRootName = "NamesObjectRoot";
    private const string FrameObjectChildName = "NamesObjectChild";

    private static readonly Vector3 FramePrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 FrameObjectRootAt = new(30f, 40f, 23f);
    private static readonly Vector3 FrameObjectChildOffset = new(2f, 0f, 0f);

    // ── The case tables ──────────────────────────────────────────────────────
    //
    // One table per section, every entry the expression the case says. The
    // script and the case file are both built from it, so the two cannot drift.

    private static readonly (string Name, string Write, string Expr)[] FramePresentCases =
    {
        ("key2name_avatar", "", $"llKey2Name((key)\"{FramePresentId}\")"),
        ("username_avatar", "", $"llGetUsername((key)\"{FramePresentId}\")"),
        ("displayname_avatar", "", $"llGetDisplayName((key)\"{FramePresentId}\")"),
        ("key2name_self", "", "llKey2Name(llGetKey())"),
        ("username_self", "", "llGetUsername(llGetKey())"),
        ("displayname_self", "", "llGetDisplayName(llGetKey())"),
        ("key2name_zero", "", $"llKey2Name((key)\"{FrameZeroKey}\")"),
        ("username_zero", "", $"llGetUsername((key)\"{FrameZeroKey}\")"),
        ("displayname_zero", "", $"llGetDisplayName((key)\"{FrameZeroKey}\")"),
        ("key2name_malformed", "", "llKey2Name((key)\"not-a-key\")"),
        ("username_malformed", "", "llGetUsername((key)\"not-a-key\")"),
        ("displayname_malformed", "", "llGetDisplayName((key)\"not-a-key\")"),
        ("key2name_stranger", "", $"llKey2Name((key)\"{FrameStrangerId}\")"),
        ("username_stranger", "", $"llGetUsername((key)\"{FrameStrangerId}\")"),
        ("displayname_stranger", "", $"llGetDisplayName((key)\"{FrameStrangerId}\")"),
    };

    private static readonly (string Name, string Write, string Expr)[] FrameChildCases =
    {
        ("key2name_child", "", $"llKey2Name((key)\"{FrameChildId}\")"),
        ("username_child", "", $"llGetUsername((key)\"{FrameChildId}\")"),
        ("displayname_child", "", $"llGetDisplayName((key)\"{FrameChildId}\")"),
        ("key2name_self", "", "llKey2Name(llGetKey())"),
        ("username_self", "", "llGetUsername(llGetKey())"),
        ("displayname_self", "", "llGetDisplayName(llGetKey())"),
    };

    private static readonly (string Name, string Write, string Expr)[] FrameObjectCases =
    {
        ("key2name_root", "", $"llKey2Name((key)\"{FrameObjectRootId}\")"),
        ("username_root", "", $"llGetUsername((key)\"{FrameObjectRootId}\")"),
        ("displayname_root", "", $"llGetDisplayName((key)\"{FrameObjectRootId}\")"),
        ("key2name_childpart", "", $"llKey2Name((key)\"{FrameObjectChildId}\")"),
        ("username_childpart", "", $"llGetUsername((key)\"{FrameObjectChildId}\")"),
        ("displayname_childpart", "", $"llGetDisplayName((key)\"{FrameObjectChildId}\")"),
    };

    // ── The scripts and the case file ────────────────────────────────────────

    private static string FrameScript((string Name, string Write, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, write, expr) in cases)
        {
            if (write.Length != 0)
                sb.Append("        ").Append(write).Append('\n');
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private static string FramePresentScript => FrameScript(FramePresentCases);
    private static string FrameChildScript => FrameScript(FrameChildCases);
    private static string FrameObjectScript => FrameScript(FrameObjectCases);

    private static string FrameSectionedCasesText()
    {
        var sb = new StringBuilder();
        void All(string section, (string Name, string Write, string Expr)[] cases)
        {
            foreach (var (name, write, expr) in cases)
                sb.Append(section).Append('\t').Append(name).Append('\t')
                    .Append(write).Append('\t').Append(expr).Append('\n');
        }
        All("present", FramePresentCases);
        All("child", FrameChildCases);
        All("object", FrameObjectCases);
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunFrameNames(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── present: one root avatar and the script's own prim ──
        using (var h = FrameHarness(yengine))
        {
            var part = AddFramePrim(h, FramePrimName, FramePrimId, FramePrimAt);
            var resident = AddFrameAvatar(h, FramePresentId, FramePresentFirst, FramePresentLast);
            Require(
                h.Scene.GetSceneObjectPart(part.LocalId) != null,
                "the scene does not resolve the prim at local id " + part.LocalId);
            Require(
                h.Scene.GetScenePresence(FramePresentId) != null,
                "the scene does not resolve the resident " + FramePresentId);
            Require(
                !resident.IsChildAgent,
                "the resident is a child agent, so the present section records a child");
            Require(
                resident.Name == FramePresentFirst + " " + FramePresentLast,
                "the resident is named '" + resident.Name + "', not "
                    + FramePresentFirst + " " + FramePresentLast);
            Require(
                h.Scene.GetScenePresence(FrameStrangerId) == null,
                "the stranger key " + FrameStrangerId + " resolves in a scene that never placed it");
            FrameWriteSection(
                sb, h, "present", FramePresentScript, part,
                () => RunFrameScript(h, part, FramePresentScript, FramePresentCases.Length));
        }

        // ── child: the same prim with a child agent instead ──
        using (var h = FrameHarness(yengine))
        {
            var part = AddFramePrim(h, FramePrimName, FramePrimId, FramePrimAt);
            var child = AddFrameChildAvatar(h, FrameChildId, FrameChildFirst, FrameChildLast);
            Require(child.IsChildAgent, "the child presence is a root agent");
            Require(
                h.Scene.GetScenePresence(FrameChildId) != null,
                "the scene does not resolve the child " + FrameChildId);
            Require(
                h.Scene.GetScenePresence(FramePresentId) == null,
                "the child section holds the present section's resident, so the "
                    + "child's name is not the only presence the leg can answer");
            Require(
                child.Name == FrameChildFirst + " " + FrameChildLast,
                "the child presence is named '" + child.Name + "', not "
                    + FrameChildFirst + " " + FrameChildLast);
            FrameWriteSection(
                sb, h, "child", FrameChildScript, part,
                () => RunFrameScript(h, part, FrameChildScript, FrameChildCases.Length));
        }

        // ── object: a two-prim linkset and no avatars ──
        using (var h = FrameHarness(yengine))
        {
            var (root, childPart) = AddFrameLinkset(h);
            Require(
                childPart.ParentGroup == root.ParentGroup,
                "the object section's two prims are not in one group");
            Require(
                h.Scene.GetScenePresence(FramePresentId) == null
                    && h.Scene.GetScenePresence(FrameChildId) == null,
                "the object section holds a presence, so its two names are not the part's");
            FrameWriteSection(
                sb, h, "object", FrameObjectScript, root,
                () => RunFrameScript(h, root, FrameObjectScript, FrameObjectCases.Length));
        }

        return sb.ToString();
    }

    /// <summary>A harness for one section: the chat throttle's config and the
    /// ChatModule that records every llSay.</summary>
    private static SchedulerHarness FrameHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.AddConfig("Chat"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>One prim in the scene with a pinned name and key, at the
    /// position the section places it at. Owned by the shared owner, as every
    /// part in this tool is.</summary>
    private static SceneObjectPart AddFramePrim(
        SchedulerHarness h, string name, UUID uuid, Vector3 at)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require(
            part.Name == name,
            "the prim's stored name is '" + part.Name + "', not " + name);
        return part;
    }

    /// <summary>The two-prim linkset the object section runs in: the root and
    /// the child, linked, at 1 and 2, the child at an offset from the root, and
    /// no avatar in the scene.</summary>
    private static (SceneObjectPart Root, SceneObjectPart Child) AddFrameLinkset(SchedulerHarness h)
    {
        var root = AddFramePrim(h, FrameObjectRootName, FrameObjectRootId, FrameObjectRootAt);
        var child = AddFramePrim(
            h, FrameObjectChildName, FrameObjectChildId, FrameObjectRootAt + FrameObjectChildOffset);
        root.ParentGroup.LinkToGroup(child.ParentGroup);
        Require(
            child.ParentGroup == root.ParentGroup && root.ParentGroup.PrimCount == 2,
            "the linkset is not two prims in one group: " + root.ParentGroup.PrimCount);
        Require(
            root.LinkNum == 1 && child.LinkNum == 2,
            "the link numbers are not 1 and 2: root " + root.LinkNum + ", child " + child.LinkNum);
        Require(
            h.Scene.GetSceneObjectPart(child.UUID) != null,
            "the scene does not resolve the child part by its key");
        Require(
            h.Scene.GetSceneObjectPart(root.UUID) != null,
            "the scene does not resolve the root part by its key");
        return (root, child);
    }

    /// <summary>One root agent in the scene from a pinned key and two pinned
    /// words, the way Q495's seated section names its sitter: the circuit data
    /// carries the name and `ScenePresence`'s constructor formats it
    /// (`ScenePresence.cs` 1200-1202), then `CompleteMovement` makes it root
    /// (`SceneHelpers.cs` 557-558).</summary>
    private static ScenePresence AddFrameAvatar(
        SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddScenePresence(h.Scene, data);
        presence.AbsolutePosition = FramePrimAt + new Vector3(2f, 0f, 0f);
        Require(
            presence.UUID == id,
            "the resident is " + presence.UUID + ", not the pinned " + id);
        return presence;
    }

    /// <summary>One CHILD agent in the scene: the same pinned circuit data with
    /// `acd.child` set, introduced without `CompleteMovement`, so the presence
    /// keeps the constructor's `IsChildAgent` (`ScenePresence.cs` 1185) that
    /// `SceneHelpers.AddChildScenePresence` leaves (`SceneHelpers.cs` 591-598).
    /// This is the shape the row's child section records, and none of the three
    /// bodies tests the flag.</summary>
    private static ScenePresence AddFrameChildAvatar(
        SchedulerHarness h, UUID id, string first, string last)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddChildScenePresence(h.Scene, data);
        presence.AbsolutePosition = FramePrimAt + new Vector3(2f, 0f, 0f);
        Require(
            presence.UUID == id,
            "the child is " + presence.UUID + ", not the pinned " + id);
        return presence;
    }

    /// <summary>One section's header, its prim line, its said lines and its
    /// queue. <paramref name="run"/> does the section's own run.</summary>
    private static void FrameWriteSection(
        StringBuilder sb, SchedulerHarness h, string section, string script, SceneObjectPart part,
        Func<(List<(int Channel, string Message)> Said, int Queue)> run)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "prim " + part.UUID + " at " + V(part.ParentGroup.AbsolutePosition));
        var result = run();
        foreach (var (channel, message) in result.Said)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the frame-names script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + result.Queue);
    }

    /// <summary>One section's run: rez <paramref name="script"/> into
    /// <paramref name="part"/>, pump until it said every case and waits, and
    /// return the lines and the queue.</summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunFrameScript(
        SchedulerHarness h, SceneObjectPart part, string script, int count)
    {
        Require(
            h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part at local id " + part.LocalId);
        UUID item = h.RezScriptInto(part, script);
        var entry = part.Inventory.GetInventoryItem(item);
        Require(entry != null, "the rezzed item is not in the part's inventory");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the frame-names script did not say every case: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException(
                "the frame-names script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != count)
            throw new InvalidOperationException(
                $"the frame-names run said {h.SaidOn.Count} lines, not {count}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }
}