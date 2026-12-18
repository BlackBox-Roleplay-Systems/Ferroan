// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// texture.txt: the P4.G12.6 Textures and texture animation row's recording
// (Q500), the ten functions Q432d's texture-animation set did not bind —
// llSetTexture, llScaleTexture, llOffsetTexture, llRotateTexture, llGetTexture,
// llGetTextureOffset, llGetTextureScale, llGetTextureRot, llSetTextureAnim and
// llSetLinkTexture — recorded on the pin's Phlox engine at Pin10
// 7dbaf74dd6 (LSLSystemAPI.cs 9522-9656, SetTexture 7213-7251, ScaleTexture
// 7442-7471, OffsetTexture 7474-7503, RotateTexture 7506-7529,
// ConditionalTextureNameOrUUID 9552-9562, KeyOrName 7132-7146, SetPrimTextureAnim
// 7532-7548, AddTextureAnimation SceneObjectPart.cs 2186-2207, GetLinkParts
// 7050-7080). Q432d's `texture-animation` set records the link-form animation
// (llSetLinkTextureAnim) and the shared blob's every mode; this set records the
// non-link form's own-prim target and the row's texture-parameter surface.
//
// The recording reads in six sections, one per fact that must stay separately
// observable, and the case names and expressions ride in each section's
// `-cases.txt` list exactly as the gltf and texture-animation sets' do:
//
// - privacy: a solo prim, full-perm, carrying a texture item named `tex` at the
//   pinned asset id. The script sets a face by that name, by a key the prim's
//   inventory does not hold, and by a name it does not hold, then reads each
//   face back with llGetTexture. The first answers the inventory name, the
//   second the key (ConditionalTextureNameOrUUID reveals it on a full-perm
//   object), the third NULL_KEY (KeyOrName resolves neither, SetTexture writes
//   nothing, and the face stays empty).
// - noperm: the same three cases on an object that is not full-perm. The name
//   still answers (an inventory item is named whatever the permissions), the
//   key now answers NULL_KEY (AssetKeyIfFullPerm hides it), and the missing
//   name still answers NULL_KEY. The pair tells the privacy rule apart from an
//   implementation that always reveals or always hides the key.
// - faces: a solo prim. llScaleTexture writes faces zero and one at different
//   values, a face past the count and then ALL_SIDES, read back on face three,
//   so a setter that ignored the face argument fails; llOffsetTexture and
//   llRotateTexture each write face zero and round-trip through the entry's
//   stored shorts, which the recording carries as the pin answers them. The
//   scale getter reads a face inside the side count, ALL_SIDES (which reads face
//   zero) and a face past the count (which answers zero), and the rotation
//   getter a face past the count, so a getter that averaged instead of reading
//   face zero fails. The texture-id write is not in this section: the privacy
//   and noperm sections carry it, and `set_face_texture_id`'s ALL_SIDES arm —
//   which, unlike the three below, leaves a face the wire lacked absent — is
//   proven by the unit test in `prim_appearance.rs`.
// - anim: a root and a child with the script in the root. llSetTextureAnim
//   (the non-link form, SetPrimTextureAnim over m_host) writes the root with
//   the full flag word, the ALL_SIDES face and the three timing floats; the
//   state lines carry the root's 16 animation bytes and the child's empty
//   bytes, so an implementation that wrote the link selection instead of the
//   script's own prim fails.
// - anim-off: a solo prim writes an animation and then the off mode (the
//   literal 0); the state line carries the empty bytes the pin stores for the
//   off mode, which also clears what the part carried.
// - link: a root and a child with the script in the root, carrying the `tex`
//   item. llSetLinkTexture writes the child (link 2) and then the root (link
//   1); each case reads llGetTexture, which answers the script's own prim, so
//   the child write leaves the root NULL_KEY and the root write answers the
//   name. The child's face-zero asset id rides a `child-tex` state line the
//   replay reads off the stored entry, the child having no getter.
//
// The five entry writes (llSetTexture, llScaleTexture, llOffsetTexture,
// llRotateTexture, llSetLinkTexture) end in the pin's ScriptSleep(200); the
// recording's pump absorbs the pause and the said lines and stored state are
// what the section carries. The animation has no LSL getter, so the two anim
// sections observe the part's final bytes: each `<part>-anim` line carries the
// part's 16 animation bytes hex-encoded, or `empty` for the off mode, as the
// texture-animation set's do. Each section carries its own script
// (`texture-<section>.lsl`) and case list (`-cases.txt`), and each section's
// `script` line is that source's SHA-256. The queue is 0 everywhere: no texture
// call posts a script event. `crates/ferroan-scene/src/frame/tests/
// texture_replay.rs` checks the recording and its input files, then replays
// each section on the Ferroan frame through the region-start path, comparing
// every said line and the parts' stored animation bytes and face-zero texture.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TextureSet : RecordingSet
    {
        public override string Name => "texture";

        public override string Record(string revision, bool yengine) =>
            RunTexture(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("texture-privacy.lsl", TxBuild(TxPrivacyCases)),
                ("texture-privacy-cases.txt", CasesText(TxPrivacyCases)),
                ("texture-noperm.lsl", TxBuild(TxNoPermCases)),
                ("texture-noperm-cases.txt", CasesText(TxNoPermCases)),
                ("texture-faces.lsl", TxBuild(TxFacesCases)),
                ("texture-faces-cases.txt", CasesText(TxFacesCases)),
                ("texture-anim.lsl", TxBuild(TxAnimCases)),
                ("texture-anim-cases.txt", CasesText(TxAnimCases)),
                ("texture-anim-off.lsl", TxBuild(TxAnimOffCases)),
                ("texture-anim-off-cases.txt", CasesText(TxAnimOffCases)),
                ("texture-link.lsl", TxBuild(TxLinkCases)),
                ("texture-link-cases.txt", CasesText(TxLinkCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ──────────

    // The root prim of every section and the linkset sections' child.
    private static readonly UUID TxRoot = new("00000000-0000-0000-0000-000050000001");
    private static readonly UUID TxChild = new("00000000-0000-0000-0000-000050000002");

    // The texture item the privacy and link sections carry: named `tex`, at the
    // pinned asset id, with its own pinned item id.
    private const string TxItemName = "tex";
    private static readonly UUID TxFaceTex = new("00000000-0000-0000-0000-0000500000a1");
    private static readonly UUID TxItem = new("00000000-0000-0000-0000-0000500000b1");

    // A texture key the prim's inventory does NOT hold, so llGetTexture reveals
    // it only on a full-perm object (ConditionalTextureNameOrUUID).
    private static readonly UUID TxKeyTex = new("00000000-0000-0000-0000-0000500000a2");

    // The two owner masks: full (copy, modify and transfer together, the
    // `IsFullPerm` test) and one a bit short of it.
    private static readonly uint TxFullPerm =
        (uint)(OpenSim.Framework.PermissionMask.Copy | OpenSim.Framework.PermissionMask.Modify
               | OpenSim.Framework.PermissionMask.Transfer);
    private static readonly uint TxNoCopyPerm =
        (uint)(OpenSim.Framework.PermissionMask.Modify | OpenSim.Framework.PermissionMask.Transfer
               | OpenSim.Framework.PermissionMask.Move);

    // ── The scripts ──────────────────────────────────────────────────────────

    // The helpers every section's cases run through. Each write-then-read case
    // is one function, because an LSL expression cannot sequence statements and
    // the pin's sleep between the write and the read must elapse before the read
    // runs; `V` and `F` are the exact-text preamble's vector and float renderers.
    private const string TxHelpers =
        "string TG(string tex, integer face)\n{\n"
        + "    llSetTexture(tex, face);\n"
        + "    return llGetTexture(face);\n}\n\n"
        + "string TS(float u, float v, integer face)\n{\n"
        + "    llScaleTexture(u, v, face);\n"
        + "    return V(llGetTextureScale(face));\n}\n\n"
        + "string TO(float u, float v, integer face)\n{\n"
        + "    llOffsetTexture(u, v, face);\n"
        + "    return V(llGetTextureOffset(face));\n}\n\n"
        + "string TR(float rot, integer face)\n{\n"
        + "    llRotateTexture(rot, face);\n"
        + "    return F(llGetTextureRot(face));\n}\n\n"
        + "string GSC(integer face)\n{\n"
        + "    return V(llGetTextureScale(face));\n}\n\n"
        + "string GSR(integer face)\n{\n"
        + "    return F(llGetTextureRot(face));\n}\n\n"
        + "string LT(integer link, string tex, integer face)\n{\n"
        + "    llSetLinkTexture(link, tex, face);\n"
        + "    return llGetTexture(face);\n}\n\n"
        + "string TA(integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)\n{\n"
        + "    llSetTextureAnim(mode, face, sx, sy, st, ln, rt);\n"
        + "    return \"done\";\n}\n\n";

    // The privacy section's three cases: by the inventory name, by a key the
    // inventory does not hold, by a name nothing holds.
    private static readonly (string Name, string Expr)[] TxPrivacyCases =
    {
        ("byname", "TG(\"" + TxItemName + "\", 0)"),
        ("bykey", "TG(\"" + TxKeyTex + "\", 1)"),
        ("missing", "TG(\"nothere\", 2)"),
    };

    // The noperm section runs the same three cases.
    private static readonly (string Name, string Expr)[] TxNoPermCases = TxPrivacyCases;

    // The faces section: two faces scaled differently, a face past the count,
    // the ALL_SIDES write read back on face zero before and face three after,
    // an offset and a rotation that round-trip through the stored shorts, and a
    // rotation past the count.
    private static readonly (string Name, string Expr)[] TxFacesCases =
    {
        ("scale0", "TS(2.0, 3.0, 0)"),
        ("scale1", "TS(4.0, 5.0, 1)"),
        ("scale-past", "GSC(6)"),
        ("scale-allsides-read0", "GSC(ALL_SIDES)"),
        ("scale-allsides", "TS(9.0, 9.0, ALL_SIDES)"),
        ("scale-allsides-read3", "GSC(3)"),
        ("offset0", "TO(0.5, 0.25, 0)"),
        ("rot0", "TR(1.5707964, 0)"),
        ("rot-past", "GSR(6)"),
    };

    // The anim section's one case: the non-link write of the full flag word.
    private static readonly (string Name, string Expr)[] TxAnimCases =
    {
        ("anim", "TA(ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0)"),
    };

    // The anim-off section's two cases: an animation on, then the off mode.
    private static readonly (string Name, string Expr)[] TxAnimOffCases =
    {
        ("on", "TA(ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0)"),
        ("off", "TA(0, 0, 0, 0, 0.0, 0.0, 0.0)"),
    };

    // The link section's two cases: the child write, then the root write, each
    // read back on the script's own prim.
    private static readonly (string Name, string Expr)[] TxLinkCases =
    {
        ("child", "LT(2, \"" + TxItemName + "\", 0)"),
        ("root", "LT(1, \"" + TxItemName + "\", 0)"),
    };

    private static string PrivacyScript => TxBuild(TxPrivacyCases);
    private static string NoPermScript => TxBuild(TxNoPermCases);
    private static string FacesScript => TxBuild(TxFacesCases);
    private static string AnimScript => TxBuild(TxAnimCases);
    private static string AnimOffScript => TxBuild(TxAnimOffCases);
    private static string LinkScript => TxBuild(TxLinkCases);

    private static string TxBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(TxHelpers);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The six sections: the two privacy masks, the face walk, the non-link
    /// animation's own-prim target and its off clear, and the link-form texture
    /// write's selection.
    /// </summary>
    private static string RunTexture(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunTxSolo(sb, "privacy", yengine, PrivacyScript, TxPrivacyCases, TxFullPerm, item: true, anim: false);
        RunTxSolo(sb, "noperm", yengine, NoPermScript, TxNoPermCases, TxNoCopyPerm, item: true, anim: false);
        RunTxSolo(sb, "faces", yengine, FacesScript, TxFacesCases, TxFullPerm, item: false, anim: false);
        RunTxLinkset(sb, "anim", yengine, AnimScript, TxAnimCases, item: false, anim: true, childTex: false);
        RunTxSolo(sb, "anim-off", yengine, AnimOffScript, TxAnimOffCases, TxFullPerm, item: false, anim: true);
        RunTxLinkset(sb, "link", yengine, LinkScript, TxLinkCases, item: true, anim: false, childTex: true);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the texture sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness TxHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// One solo section: the prim with the given owner mask, an empty texture
    /// entry, the `tex` item when the section names one, and the script rezzed
    /// into it. The state lines carry the section's facts; the animation lines
    /// only when the section records the part's animation bytes.
    /// </summary>
    private static void RunTxSolo(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases,
        uint ownerMask, bool item, bool anim)
    {
        using var h = TxHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = TxRoot,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        part.OwnerMask = ownerMask;
        part.Shape.Textures = new Primitive.TextureEntry(UUID.Zero);
        if (item)
        {
            AddTxTextureItem(part);
        }
        var run = RunTxScript(h, part, section, script, cases.Length);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + part.GetNumberOfSides());
        Line(sb, "prim root " + TxRoot + " owner " + Owner + " mask " + part.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        WriteTxSaid(sb, run.Said);
        if (anim)
        {
            WriteTxAnim(sb, "root", part);
        }
        Line(sb, "queue " + run.Queue);
    }

    /// <summary>
    /// One linkset section: the root and the child as pinned parts, the script
    /// in the root, the `tex` item in the root when the section names one, and
    /// both parts' facts on the state lines. The animation lines ride when the
    /// section records the bytes and the `child-tex` line when it records the
    /// child's face-zero asset id.
    /// </summary>
    private static void RunTxLinkset(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases,
        bool item, bool anim, bool childTex)
    {
        using var h = TxHarness(yengine);
        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = TxRoot,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Child",
            UUID = TxChild,
        };
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // OnRezScript resolves the script's host through the scene's own
        // lookup (PhloxEngine.cs), so a child the scene no longer resolves
        // after the link would rez into a null host; the run fails here
        // instead of recording it.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        root.OwnerMask = TxFullPerm;
        child.OwnerMask = TxFullPerm;
        root.Shape.Textures = new Primitive.TextureEntry(UUID.Zero);
        child.Shape.Textures = new Primitive.TextureEntry(UUID.Zero);
        if (item)
        {
            AddTxTextureItem(root);
        }
        var run = RunTxScript(h, root, section, script, cases.Length);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + root.GetNumberOfSides());
        Line(sb, "prim root " + TxRoot + " owner " + Owner + " mask " + root.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        Line(sb, "prim child " + TxChild + " owner " + Owner + " mask " + child.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        WriteTxSaid(sb, run.Said);
        if (anim)
        {
            WriteTxAnim(sb, "root", root);
            WriteTxAnim(sb, "child", child);
        }
        if (childTex)
        {
            WriteTxChildTex(sb, child);
        }
        Line(sb, "queue " + run.Queue);
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump
    /// until it said every case and waits, and record the lines and the queue.
    /// The entry writes leave the pin's 200 ms sleep, which the pump absorbs;
    /// a say off channel 0 or any debug-channel line fails the run, as no
    /// texture body shouts.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunTxScript(
        SchedulerHarness h, SceneObjectPart part, string section, string script, int caseCount)
    {
        // The compiler's own verdict first: a script that does not compile
        // never reaches an interpreter, and the loader drops the load to the
        // engine's log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        // The rez resolves the script's host through the scene's own lookup
        // (PhloxEngine.cs 807), so the part must be live before the script
        // goes in.
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the texture script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the texture script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the texture run said {said} channel-0 lines, not {caseCount}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the texture run shouted {errors} times, not none");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines on channel 0, as hex.</summary>
    private static void WriteTxSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel == 0)
                Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
            else
                throw new InvalidOperationException("the texture script said on channel " + channel);
        }
    }

    /// <summary>
    /// One part's final texture animation, as the recording's state line: the
    /// bytes the pin's `AddTextureAnimation` stored, hex-encoded, or `empty`
    /// for the off mode's `Utils.EmptyBytes`. The Ferroan compare reads the
    /// same bytes back through the frame.
    /// </summary>
    private static void WriteTxAnim(StringBuilder sb, string prefix, SceneObjectPart part)
    {
        byte[]? texAnim = part.TextureAnimation;
        Require(texAnim is not null, "the part carries no TextureAnimation at all");
        Line(sb, prefix + "-anim " + (texAnim!.Length == 0 ? "empty" : Hex(texAnim)));
    }

    /// <summary>
    /// The child's face-zero texture asset id, as the recording's state line.
    /// `llGetTexture` answers the script's own prim, so the link section's child
    /// write has no getter and the replay reads this off the stored entry.
    /// </summary>
    private static void WriteTxChildTex(StringBuilder sb, SceneObjectPart part)
    {
        var tex = part.Shape.Textures;
        Require(tex is not null, "the part carries no TextureEntry");
        var face = tex!.GetFace(0);
        Require(face is not null, "the part's face zero is null");
        Line(sb, "child-tex " + face!.TextureID);
    }

    /// <summary>
    /// The texture item every item-bearing section's root carries: named `tex`
    /// at the pinned asset id, a Texture asset, so `KeyOrName` resolves the name
    /// and `ConditionalTextureNameOrUUID` names it back whatever the
    /// permissions (an inventory item is named, not keyed).
    /// </summary>
    private static void AddTxTextureItem(SceneObjectPart part)
    {
        var item = new TaskInventoryItem
        {
            Name = TxItemName,
            AssetID = TxFaceTex,
            ItemID = TxItem,
            Type = (int)global::OpenMetaverse.AssetType.Texture,
            InvType = (int)global::OpenMetaverse.InventoryType.Texture,
            BasePermissions = TxFullPerm | (uint)OpenSim.Framework.PermissionMask.Move,
            CurrentPermissions = TxFullPerm,
            NextPermissions = TxFullPerm,
            EveryonePermissions = 0,
            OwnerID = part.OwnerID,
            CreatorID = part.OwnerID,
        };
        part.Inventory.AddInventoryItem(item, true);
    }
}