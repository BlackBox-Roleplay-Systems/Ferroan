// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// forced-link.txt: Q541's recording (P4.G21.2, "Forced link and counts") — the
// three forced link writes and the five group reads, both forms of each read
// that has two, at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a. Seven
// sections, one harness each, and one asset key per section for the reason
// MakeNotecard.cs 211-221 gives: the pin's Phlox loader keys its bytecode disk
// cache on the asset id alone (PhloxScriptLoader.cs 622-674, GetCachePath
// 1217-1221), so two sections rezzing one key would run the first section's
// compiled script in the second, and a gate's stop shout names the key too.
//
// The three writes are the `ll` calls' own bodies with the script-permission
// question taken out. Each `ll` body opens with the checks that are *not*
// ported here: the null inventory item (llCreateLink 6802-6804, llBreakLink
// 6886-6887, llBreakAllLinks 6968-6969), the PERMISSION_CHANGE_LINKS mask gate
// with its shout and its ScriptSleep(1000) (6806-6812, 6888-6893,
// 6970-6974), the granter gate (6815-6819, 6975-6979), the region's
// CanEditObject on both objects (6825-6833) and the ShoutError wrapper around a
// failed core (6835-6836). What the cores keep is what the sections below
// record: CreateLinkCore 6847-6878, BreakLinkCore 6899-6955 and
// BreakAllLinksCore 6985-7000, all in LSLSystemAPI.cs.
//
// - create: a solo prim and a separate one. osForceCreateLink in both
//   directions — LINK_SET as the parent, so the target joins the caller's
//   linkset at link 2 (6867-6870), and 0, so the caller joins the target's and
//   the target becomes the root — with a break between them, and the reads that
//   see each result. osGetLinkNumber is the one read of the row that is a
//   genuinely new port: SceneObjectGroup.GetLinkNumber 6877-6935, the
//   name-to-link map built once per group and then the sitting tail at
//   `m_parts.Count + 1`.
// - break: a three-prim linkset, every branch of BreakLinkCore — the invalid
//   number below LINK_THIS, the three set shapes that name no single prim
//   (6938-6941), LINK_THIS when the caller *is* the root (6942-6951), a real
//   link number resolved through GetLinkNumPart (6946), and LINK_ROOT, which
//   takes the root out and re-links the rest to its first (6904-6928).
// - break-all: a three-prim linkset and BreakAllLinksCore's real delink
//   (6990-6999), one call, leaving a solo at 1 with both child names gone; the
//   `PrimCount < 2` silence a second call would owe is the frame's solo scene.
// - counts: a two-prim linkset with one avatar seated on the child, so the
//   counts are answered with a sitter present, as the row's oracle asks. Both
//   forms of both counts, the zero key, a key that does not parse, a key naming
//   no part here, and osGetLinkNumber over the root, the child, the sitter's
//   name (the sitting tail) and two misses.
// - shipped: the three `Allow_` lines the region-shipped osslDefaultEnable.ini
//   enables (98, 99 and 159, the estate form) written into the harness's
//   config. The gate's owner is the script item's own (OsslGate.cs 216), which
//   is the pinned `Owner` every set's prims carry (`Program.cs` 33); the
//   harness's estate owner is a random UUID (SceneHelpers.cs 157-158) and its
//   manager list is empty, and `IsEstateManagerOrOwner` (EstateSettings.cs
//   376-379) tests both, so neither the estate owner nor the estate manager can
//   satisfy the line and the first forced write is refused — OsslGate.cs
//   229-241 — which stops the script. The recording carries the stop shout and
//   the stopped status beside the count the script said first, so the refusal is
//   proved by what the run did *not* do as well as by the text.
// - switch-off: `AllowOSFunctions = false`, the master switch alone
//   (OsslGate.cs 115-119). The four count forms answer anyway, because their
//   pin bodies carry no OsslCheck line at all — the pin's own comments at
//   14182, 14185, 14192 and 14195 call them "ungated upstream" — and then
//   osForceCreateLink is refused by the switch and the script stops. This is
//   the one section that records the two halves of the row's gate shape.
// - threat: `OSFunctionThreatLevel = None`, the lowest level the gate's own
//   table names under the three writes' TlVeryLow (LSLSystemAPI.cs 12633,
//   12640, 12647), so the threat test refuses with both levels in the text
//   (OsslGate.cs 142, 208-211) while osGetPrimCount still answers. `Nuisance`
//   is not a level the gate can be set to — its table (OsslGate.cs 97-108) has
//   no arm for it and falls through to the `VeryLow` default at 107 — which is
//   what this section's first run recorded: no refusal at all, and the write it
//   made named the caller's own prim, so the core's already-one-linkset no-op
//   (6865) answered instead. The pin's own test for the neighbouring shape is
//   NumbersFormattingTests.cs 434-442, which raises the level to Severe so the
//   threat test cannot be what answers, zeroes the script's perms mask and
//   asserts osForceBreakAllLinks still runs.
//
// The shipped ini's `osslParcelO` and `osslParcelOG` (62-63) are *not*
// reproduced. The gate never expands a Nini variable: it reads the raw value
// and splits it on commas (OsslGate.cs 138-205), so the literal
// "${OSSL|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER" would parse as two garbage
// tokens and be logged as a warning at 182 rather than resolved. What the
// shipped line means is the estate form, which is what `shipped` writes.
//
// Every fact is a return value the script says on channel 0 beside its case
// name, and every scene the set builds is pinned: the prims' UUIDs, names,
// owner masks and positions, the script item's and asset's ids, and the seated
// avatar's id and name. The prims' OwnerMask is set explicitly, because
// CreateLinkCore reads `RootPart.OwnerMask & Modify` on both objects (6857-
// 6860) and a section whose prims did not carry it would record a silent
// refusal instead of a link.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ForcedLinkSet : RecordingSet
    {
        public override string Name => "forced-link";

        public override string Record(string revision, bool yengine) => RunForcedLink(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("forced-link-create.lsl", FlCreateScript),
                ("forced-link-create-cases.txt", FlCases(FlCreateCases)),
                ("forced-link-break.lsl", FlBreakScript),
                ("forced-link-break-cases.txt", FlCases(FlBreakCases)),
                ("forced-link-break-all.lsl", FlBreakAllScript),
                ("forced-link-break-all-cases.txt", FlCases(FlBreakAllCases)),
                ("forced-link-counts.lsl", FlCountsScript),
                ("forced-link-counts-cases.txt", FlCases(FlCountsCases)),
                ("forced-link-shipped.lsl", FlShippedScript),
                ("forced-link-shipped-cases.txt", FlCases(FlShippedCases)),
                ("forced-link-switch-off.lsl", FlSwitchOffScript),
                ("forced-link-switch-off-cases.txt", FlCases(FlSwitchOffCases)),
                ("forced-link-threat.lsl", FlThreatScript),
                ("forced-link-threat-cases.txt", FlCases(FlThreatCases)),
            };
    }

    // ── The pinned ids, items and assets of this set ──────────────────────────

    // Four-digit block per family, so a prim, a script item, an asset and the
    // sitter never share one number. Nothing else in the tree uses this prefix.
    private const string FlPrefix = "00000000-0000-0000-0000-00000541";

    private static UUID FlId(int block, int n) =>
        new(FlPrefix + (block * 0x1000 + n).ToString("X4", CultureInfo.InvariantCulture));

    private static UUID FlPrim(int n) => FlId(1, n);
    private static UUID FlItem(int n) => FlId(2, n);
    private static UUID FlAsset(int n) => FlId(3, n);

    // The seated avatar of the counts section, from a pinned id and name, the
    // shape IdentityGetters.cs 497-510 uses and the pin's own seated-avatar
    // test uses (SeatedAvatarLinkTests.cs 54-59).
    private static readonly UUID FlSitter = FlId(4, 1);
    private const string FlSitterFirst = "Q541";
    private const string FlSitterLast = "Sitter";

    // The prim names the sections give their prims, which osGetLinkNumber
    // reads by name.
    private const string FlRootName = "Q541Root";
    private const string FlChildName = "Q541Child";
    private const string FlGrandName = "Q541Grand";
    private const string FlTargetName = "Q541Target";

    // The zero key and a key that does not parse, the two the key forms refuse
    // before they look anything up (LSLSystemAPI.cs 14186-14190 and
    // 14196-14200).
    private const string FlNilKey = "00000000-0000-0000-0000-000000000000";
    private const string FlBadKey = "not-a-key";

    // SlConst.cs 134-138 and the compiler's table at DefaultConstants.cs
    // 291-295: LINK_SET -1, LINK_ROOT 1, LINK_ALL_OTHERS -2,
    // LINK_ALL_CHILDREN -3, LINK_THIS -4. The scripts name the constants;
    // these are the values they resolve to, quoted in the case list.

    /// <summary>
    /// The modify bit CreateLinkCore compares both roots' OwnerMask against
    /// (LSLSystemAPI.cs 6855-6860), and the Export bit the set's prims carry
    /// with it so the mask is the one a rez'd prim has.
    /// </summary>
    private const uint FlModify = (uint)OpenSim.Framework.PermissionMask.Modify;
    private const uint FlOwnerMask = (uint)(OpenSim.Framework.PermissionMask.All | OpenSim.Framework.PermissionMask.Export);

    // ── The scripts ──────────────────────────────────────────────────────────

    // Each case is a name, the statements that run before the say (possibly
    // none) and the expression the say carries.
    private static readonly (string Name, string Setup, string Expr)[] FlCreateCases =
    {
        ("before", "", "llGetNumberOfPrims()"),
        ("before-count", "", "osGetPrimCount()"),
        ("force-set", "osForceCreateLink(\"" + FlPrim(2) + "\", LINK_SET);", "llGetNumberOfPrims()"),
        ("force-count", "", "osGetPrimCount()"),
        ("force-target-count", "", "osGetPrimCount(\"" + FlPrim(2) + "\")"),
        ("force-root-name", "", "osGetLinkNumber(\"" + FlRootName + "\")"),
        ("force-child-name", "", "osGetLinkNumber(\"" + FlTargetName + "\")"),
        ("absent-name", "", "osGetLinkNumber(\"Q541Absent\")"),
        ("undo", "osForceBreakLink(2);", "llGetNumberOfPrims()"),
        ("force-parent-zero", "osForceCreateLink(\"" + FlPrim(2) + "\", 0);", "llGetNumberOfPrims()"),
        ("zero-parent-target-name", "", "osGetLinkNumber(\"" + FlTargetName + "\")"),
        ("zero-parent-host-name", "", "osGetLinkNumber(\"" + FlRootName + "\")"),
        ("nil-key", "", "osGetPrimCount(\"" + FlNilKey + "\")"),
        ("bad-key", "", "osGetPrimCount(\"" + FlBadKey + "\")"),
        ("absent-key", "", "osGetPrimCount(\"" + FlId(1, 99) + "\")"),
    };

    private static readonly (string Name, string Setup, string Expr)[] FlBreakCases =
    {
        ("before", "", "llGetNumberOfPrims()"),
        ("before-count", "", "osGetPrimCount()"),
        ("zero", "osForceBreakLink(0);", "llGetNumberOfPrims()"),
        ("set", "osForceBreakLink(LINK_SET);", "llGetNumberOfPrims()"),
        ("children", "osForceBreakLink(LINK_ALL_CHILDREN);", "llGetNumberOfPrims()"),
        ("others", "osForceBreakLink(LINK_ALL_OTHERS);", "llGetNumberOfPrims()"),
        ("this", "osForceBreakLink(LINK_THIS);", "llGetNumberOfPrims()"),
        ("link2", "osForceBreakLink(2);", "llGetNumberOfPrims()"),
        ("link2-count", "", "osGetPrimCount()"),
        ("link2-child-name", "", "osGetLinkNumber(\"" + FlChildName + "\")"),
        ("root", "osForceBreakLink(LINK_ROOT);", "llGetNumberOfPrims()"),
        ("root-count", "", "osGetPrimCount()"),
        ("all", "osForceBreakAllLinks();", "llGetNumberOfPrims()"),
        ("child-gone", "", "osGetLinkNumber(\"" + FlChildName + "\")"),
    };

    private static readonly (string Name, string Setup, string Expr)[] FlBreakAllCases =
    {
        ("before", "", "llGetNumberOfPrims()"),
        ("before-count", "", "osGetPrimCount()"),
        ("before-child-name", "", "osGetLinkNumber(\"" + FlChildName + "\")"),
        ("force", "osForceBreakAllLinks();", "llGetNumberOfPrims()"),
        ("force-count", "", "osGetPrimCount()"),
        ("child-gone", "", "osGetLinkNumber(\"" + FlChildName + "\")"),
        ("grand-gone", "", "osGetLinkNumber(\"" + FlGrandName + "\")"),
        ("root-name", "", "osGetLinkNumber(\"" + FlRootName + "\")"),
        ("sit-zero", "", "osGetSittingAvatarsCount()"),
        ("sit-zero-key", "", "osGetSittingAvatarsCount(\"" + FlPrim(8) + "\")"),
    };

    private static readonly (string Name, string Setup, string Expr)[] FlCountsCases =
    {
        ("prim-count", "", "osGetPrimCount()"),
        ("prim-count-root", "", "osGetPrimCount(\"" + FlPrim(9) + "\")"),
        ("prim-count-child", "", "osGetPrimCount(\"" + FlPrim(10) + "\")"),
        ("prim-count-nil", "", "osGetPrimCount(\"" + FlNilKey + "\")"),
        ("prim-count-bad", "", "osGetPrimCount(\"" + FlBadKey + "\")"),
        ("prim-count-absent", "", "osGetPrimCount(\"" + FlId(1, 99) + "\")"),
        ("sit-count", "", "osGetSittingAvatarsCount()"),
        ("sit-count-root", "", "osGetSittingAvatarsCount(\"" + FlPrim(9) + "\")"),
        ("sit-count-child", "", "osGetSittingAvatarsCount(\"" + FlPrim(10) + "\")"),
        ("sit-count-nil", "", "osGetSittingAvatarsCount(\"" + FlNilKey + "\")"),
        ("sit-count-absent", "", "osGetSittingAvatarsCount(\"" + FlId(1, 99) + "\")"),
        ("link-root", "", "osGetLinkNumber(\"" + FlRootName + "\")"),
        ("link-child", "", "osGetLinkNumber(\"" + FlChildName + "\")"),
        ("link-sitter", "", "osGetLinkNumber(\"" + FlSitterFirst + " " + FlSitterLast + "\")"),
        ("link-object", "", "osGetLinkNumber(\"Object\")"),
        ("link-primitive", "", "osGetLinkNumber(\"Primitive\")"),
        ("link-empty", "", "osGetLinkNumber(\"\")"),
        ("link-absent", "", "osGetLinkNumber(\"Q541Absent\")"),
    };

    // The shipped section says one count before the write it expects to be
    // refused, so the recording carries the state the refusal left alone.
    private static readonly (string Name, string Setup, string Expr)[] FlShippedCases =
    {
        ("before-count", "", "osGetPrimCount()"),
        ("force", "osForceCreateLink(\"" + FlPrim(12) + "\", LINK_SET);", "llGetNumberOfPrims()"),
    };

    // The switch-off section: the four ungated counts first, then the write the
    // master switch refuses. osGetLinkNumber is not in it — its body opens with
    // the bare OsslCheck() (LSLSystemAPI.cs 14040), so it stops with the write.
    private static readonly (string Name, string Setup, string Expr)[] FlSwitchOffCases =
    {
        ("prim-count", "", "osGetPrimCount()"),
        ("prim-count-key", "", "osGetPrimCount(\"" + FlPrim(13) + "\")"),
        ("sit-count", "", "osGetSittingAvatarsCount()"),
        ("sit-count-key", "", "osGetSittingAvatarsCount(\"" + FlPrim(13) + "\")"),
        ("force", "osForceCreateLink(\"" + FlPrim(14) + "\", LINK_SET);", "llGetNumberOfPrims()"),
    };

    // The threat section says one count before the write it expects the threat
    // test to refuse, as `shipped` does. The write names the section's *target*
    // prim and not the caller's own: a forced create aimed at the caller's own
    // prim is the core's already-one-linkset no-op (LSLSystemAPI.cs 6865), which
    // would leave a refused call and a silently-no-op call indistinguishable.
    private static readonly (string Name, string Setup, string Expr)[] FlThreatCases =
    {
        ("prim-count", "", "osGetPrimCount()"),
        ("force", "osForceCreateLink(\"" + FlPrim(16) + "\", LINK_SET);", "llGetNumberOfPrims()"),
    };

    private static string FlCreateScript => FlBuild(FlCreateCases);
    private static string FlBreakScript => FlBuild(FlBreakCases);
    private static string FlBreakAllScript => FlBuild(FlBreakAllCases);
    private static string FlCountsScript => FlBuild(FlCountsCases);
    private static string FlShippedScript => FlBuild(FlShippedCases);
    private static string FlSwitchOffScript => FlBuild(FlSwitchOffCases);
    private static string FlThreatScript => FlBuild(FlThreatCases);

    // The script builder, in the shape IdentityGetters.cs 313-326 uses: each
    // case's statements are written verbatim, they carry their own semicolon,
    // and the say casts its expression to a string, because every integer the
    // tree's sets concatenate is cast (`(string)llGetNumberOfPrims()` at
    // IdentityGetters.cs 256, `(string)llGetFreeURLs()` and its forty
    // siblings). The cast is what makes an integer answer readable in the
    // recording, and the recording is compared as bytes.
    private static string FlBuild((string Name, string Setup, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, setup, expr) in cases)
        {
            if (setup.Length != 0)
                sb.Append("        ").Append(setup).Append('\n');
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>The case name, the statements and the expression, tab separated.</summary>
    private static string FlCases((string Name, string Setup, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        foreach (var (name, setup, expr) in cases)
            sb.Append(name).Append('\t').Append(setup).Append('\t').Append(expr).Append('\n');
        return sb.ToString();
    }

    // ── The runs ──────────────────────────────────────────────────────────────

    private static string RunForcedLink(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunFlCreate(sb, yengine);
        RunFlBreak(sb, yengine);
        RunFlBreakAll(sb, yengine);
        RunFlCounts(sb, yengine);
        RunFlShipped(sb, yengine);
        RunFlSwitchOff(sb, yengine);
        RunFlThreat(sb, yengine);
        return sb.ToString();
    }

    /// <summary>
    /// The create section: a solo prim carrying the script and a separate one it
    /// links into its own linkset, then unlinks and links into the other's.
    /// </summary>
    private static void RunFlCreate(StringBuilder sb, bool yengine)
    {
        using var h = FlChatHarness(yengine);
        var root = FlAddPrim(h, FlPrim(1), FlRootName, PrimAt);
        var target = FlAddPrim(h, FlPrim(2), FlTargetName, PrimAt + new Vector3(8f, 0f, 0f));
        Require(
            root.ParentGroup.PrimCount == 1 && target.ParentGroup.PrimCount == 1,
            "the two prims are not each their own group before the run");
        Require(
            root.ParentGroup.OwnerID == target.ParentGroup.OwnerID,
            "the two prims do not share an owner, which CreateLinkCore 6857 requires");

        var script = FlCreateScript;
        UUID item = FlRez(h, root, "create", script, FlItem(1), FlAsset(1));
        FlRun(sb, h, item, "create", script, FlAsset(1), FlCreateCases.Length, expectStop: false);

        Require(root.ParentGroup.PrimCount == 2,
            "the create section left " + root.ParentGroup.PrimCount + " prims in the caller's group, not 2");
        Require(target.ParentGroup == root.ParentGroup,
            "the target is not in the caller's group after the run");
    }

    /// <summary>
    /// The break section: three prims pre-linked, and every branch of
    /// BreakLinkCore in one run.
    /// </summary>
    private static void RunFlBreak(StringBuilder sb, bool yengine)
    {
        using var h = FlChatHarness(yengine);
        var root = FlAddPrim(h, FlPrim(3), FlRootName, PrimAt);
        var child = FlAddPrim(h, FlPrim(4), FlChildName, PrimAt + new Vector3(2f, 0f, 0f));
        var grand = FlAddPrim(h, FlPrim(5), FlGrandName, PrimAt + new Vector3(4f, 0f, 0f));
        FlLink(h, root, child);
        FlLink(h, root, grand);
        FlRequireLinkset(h, root, child, grand);

        var script = FlBreakScript;
        UUID item = FlRez(h, root, "break", script, FlItem(2), FlAsset(2));
        FlRun(sb, h, item, "break", script, FlAsset(2), FlBreakCases.Length, expectStop: false);
    }

    /// <summary>
    /// The break-all section: three prims pre-linked and BreakAllLinksCore's
    /// real delink, one call, leaving the caller a solo at 1 with both children gone.
    /// </summary>
    private static void RunFlBreakAll(StringBuilder sb, bool yengine)
    {
        using var h = FlChatHarness(yengine);
        var root = FlAddPrim(h, FlPrim(6), FlRootName, PrimAt);
        var child = FlAddPrim(h, FlPrim(7), FlChildName, PrimAt + new Vector3(2f, 0f, 0f));
        var grand = FlAddPrim(h, FlPrim(8), FlGrandName, PrimAt + new Vector3(4f, 0f, 0f));
        FlLink(h, root, child);
        FlLink(h, root, grand);
        FlRequireLinkset(h, root, child, grand);

        var script = FlBreakAllScript;
        UUID item = FlRez(h, root, "break-all", script, FlItem(3), FlAsset(3));
        FlRun(sb, h, item, "break-all", script, FlAsset(3), FlBreakAllCases.Length, expectStop: false);

        Require(root.ParentGroup.PrimCount == 1,
            "the break-all section left " + root.ParentGroup.PrimCount + " prims in the caller's group, not 1");
    }

    /// <summary>
    /// The counts section: a two-prim linkset with one avatar seated on the
    /// child, so every count is answered with a sitter present.
    /// </summary>
    private static void RunFlCounts(StringBuilder sb, bool yengine)
    {
        using var h = FlChatHarness(yengine);
        var root = FlAddPrim(h, FlPrim(9), FlRootName, PrimAt);
        var child = FlAddPrim(h, FlPrim(10), FlChildName, PrimAt + new Vector3(2f, 0f, 0f));
        FlLink(h, root, child);
        FlRequireLinkset(h, root, child);

        // The sit, through the scene's own request and after the presence has
        // completed its movement: HandleAgentRequestSit returns immediately for
        // a child agent, which SceneHelpers.AddScenePresence's complete does
        // (ScenePresence.cs 3569-3583). IdentityGetters.cs 497-510 is the same
        // recipe, and the pin's own test is SeatedAvatarLinkTests.cs 54-59.
        var data = SceneHelpers.GenerateAgentData(FlSitter);
        data.firstname = FlSitterFirst;
        data.lastname = FlSitterLast;
        var sitter = SceneHelpers.AddScenePresence(h.Scene, data);
        sitter.AbsolutePosition = child.AbsolutePosition + new Vector3(1f, 1f, 0f);
        sitter.HandleAgentRequestSit(sitter.ControllingClient, sitter.UUID, child.UUID, Vector3.Zero);
        Require(sitter.ParentID != 0, sitter.Name + " did not sit on " + child.UUID);
        Require(sitter.UUID == FlSitter, "the seated presence is " + sitter.UUID + ", not the pinned " + FlSitter);
        Require(sitter.Name == FlSitterFirst + " " + FlSitterLast, "the seated presence is named '" + sitter.Name + "'");
        Require(root.ParentGroup.GetSittingAvatarsCount() == 1,
            "the group holds " + root.ParentGroup.GetSittingAvatarsCount() + " sitters, not 1");

        var script = FlCountsScript;
        UUID item = FlRez(h, root, "counts", script, FlItem(4), FlAsset(4));
        FlRun(sb, h, item, "counts", script, FlAsset(4), FlCountsCases.Length, expectStop: false);
    }

    /// <summary>
    /// The shipped section: the three `Allow_` lines the region-shipped
    /// osslDefaultEnable.ini enables (98, 99 and 159), which nobody in the
    /// harness can satisfy — the gate reads the script item's own owner
    /// (`OsslGate.cs` 216), which is the pinned `Owner` every set's prims carry
    /// (`Program.cs` 33), while the harness's estate owner is a random UUID
    /// (`SceneHelpers.cs` 157-158) and its manager list is empty (`EstateSettings.cs`
    /// 251, 310-312) — so the first forced write is refused with the gate's bare
    /// "{function} permission denied" (240-241) and the script stops.
    /// </summary>
    private static void RunFlShipped(StringBuilder sb, bool yengine)
    {
        using var h = FlHarness(yengine, cfg =>
        {
            cfg.AddConfig("Chat");
            var ossl = cfg.AddConfig("OSSL");
            // osslDefaultEnable.ini 98, 99 and 159, the estate form every one of
            // the three writes carries.
            ossl.Set("Allow_osForceBreakAllLinks", "ESTATE_MANAGER,ESTATE_OWNER");
            ossl.Set("Allow_osForceBreakLink", "ESTATE_MANAGER,ESTATE_OWNER");
            ossl.Set("Allow_osForceCreateLink", "ESTATE_MANAGER,ESTATE_OWNER");
        });
        var root = FlAddPrim(h, FlPrim(11), FlRootName, PrimAt);
        var target = FlAddPrim(h, FlPrim(12), FlTargetName, PrimAt + new Vector3(8f, 0f, 0f));

        var script = FlShippedScript;
        UUID item = FlRez(h, root, "shipped", script, FlItem(5), FlAsset(5));
        FlRun(sb, h, item, "shipped", script, FlAsset(5), FlShippedCases.Length, expectStop: true,
            osslLines: new[] {
                "Allow_osForceBreakAllLinks = ESTATE_MANAGER,ESTATE_OWNER",
                "Allow_osForceBreakLink = ESTATE_MANAGER,ESTATE_OWNER",
                "Allow_osForceCreateLink = ESTATE_MANAGER,ESTATE_OWNER",
            });

        Require(root.ParentGroup.PrimCount == 1,
            "the refused write linked anyway: " + root.ParentGroup.PrimCount + " prims");
        Require(target.ParentGroup != root.ParentGroup, "the refused write moved the target into the caller's group");
    }

    /// <summary>
    /// The switch-off section: the master switch alone. The four count forms
    /// answer under it, because their bodies carry no OsslCheck line; then
    /// osForceCreateLink is refused and the script stops.
    /// </summary>
    private static void RunFlSwitchOff(StringBuilder sb, bool yengine)
    {
        using var h = FlHarness(yengine, cfg =>
        {
            cfg.AddConfig("Chat");
            cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
        });
        var root = FlAddPrim(h, FlPrim(13), FlRootName, PrimAt);
        var target = FlAddPrim(h, FlPrim(14), FlTargetName, PrimAt + new Vector3(8f, 0f, 0f));

        var script = FlSwitchOffScript;
        UUID item = FlRez(h, root, "switch-off", script, FlItem(6), FlAsset(6));
        FlRun(sb, h, item, "switch-off", script, FlAsset(6), FlSwitchOffCases.Length, expectStop: true,
            osslLines: new[] { "AllowOSFunctions = false" });

        Require(root.ParentGroup.PrimCount == 1,
            "the refused write linked anyway: " + root.ParentGroup.PrimCount + " prims");
    }

    /// <summary>
    /// The threat section: a maximum below the three writes' TlVeryLow, so the
    /// threat test refuses with the level in the text while the ungated
    /// osGetPrimCount still answers. The level has to be one the gate's own
    /// table names — `Nuisance` is not among them and would fall through to the
    /// `VeryLow` default, refusing nothing.
    /// </summary>
    private static void RunFlThreat(StringBuilder sb, bool yengine)
    {
        using var h = FlHarness(yengine, cfg =>
        {
            cfg.AddConfig("Chat");
            cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "None");
        });
        var root = FlAddPrim(h, FlPrim(15), FlRootName, PrimAt);
        var target = FlAddPrim(h, FlPrim(16), FlTargetName, PrimAt + new Vector3(8f, 0f, 0f));

        var script = FlThreatScript;
        UUID item = FlRez(h, root, "threat", script, FlItem(7), FlAsset(7));
        FlRun(sb, h, item, "threat", script, FlAsset(7), FlThreatCases.Length, expectStop: true,
            osslLines: new[] { "OSFunctionThreatLevel = None" });

        Require(root.ParentGroup.PrimCount == 1,
            "the refused write linked anyway: " + root.ParentGroup.PrimCount + " prims");
    }

    // ── The helpers ──────────────────────────────────────────────────────────

    private static SchedulerHarness FlHarness(bool yengine, Action<IConfigSource> configure)
    {
        var h = new SchedulerHarness(configure, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    private static SchedulerHarness FlChatHarness(bool yengine) => FlHarness(yengine, cfg => cfg.AddConfig("Chat"));

    /// <summary>
    /// One prim of the scene at a pinned UUID, name and owner mask. The mask is
    /// set because CreateLinkCore reads `RootPart.OwnerMask &amp; Modify` on
    /// both objects (LSLSystemAPI.cs 6857-6860) and a prim that did not carry it
    /// would answer the core's refusal instead of linking.
    /// </summary>
    private static SceneObjectPart FlAddPrim(SchedulerHarness h, UUID uuid, string name, Vector3 at)
    {
        var part = new SceneObjectPart(
            Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = uuid,
            Scale = Vector3.One,
            OwnerMask = FlOwnerMask,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require((part.OwnerMask & FlModify) != 0, "the prim's owner mask does not carry Modify");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the prim " + name);
        return part;
    }

    /// <summary>Link <paramref name="other"/> into <paramref name="root"/>'s group and pin the result.</summary>
    private static void FlLink(SchedulerHarness h, SceneObjectPart root, SceneObjectPart other)
    {
        root.ParentGroup.LinkToGroup(other.ParentGroup);
        Require(
            other.ParentGroup == root.ParentGroup,
            "the link did not put " + other.Name + " into the root's group");
    }

    /// <summary>
    /// The pre-run shape every link section needs: one group, the prims in root
    /// order from link 1, and the scene resolving each of them — the resolution
    /// the rez and the core's own `World?.GetSceneObjectPart` both go through.
    /// </summary>
    private static void FlRequireLinkset(SchedulerHarness h, SceneObjectPart root, params SceneObjectPart[] others)
    {
        var parts = new List<SceneObjectPart> { root };
        parts.AddRange(others);
        Require(root.ParentGroup.PrimCount == parts.Count,
            "the linkset is not " + parts.Count + " prims in one group: " + root.ParentGroup.PrimCount);
        for (int i = 0; i < parts.Count; i++)
        {
            Require(parts[i].LinkNum == i + 1,
                parts[i].Name + " is at link " + parts[i].LinkNum + ", not " + (i + 1));
            Require(h.Scene.GetSceneObjectPart(parts[i].LocalId) != null,
                "the scene does not resolve " + parts[i].Name + " after the link");
        }
    }

    /// <summary>
    /// The section's rez, with both ids pinned. The harness's own
    /// `RezScriptInto` randomises the asset, and the loader's bytecode cache is
    /// keyed on it (PhloxScriptLoader.cs 622-674), so every section carries its
    /// own key here instead. The compiler's verdict comes first: a script that
    /// does not compile never reaches an interpreter, and the loader drops the
    /// load to the engine's log, which the run cannot see.
    ///
    /// The pinned ids cost one extra step the randomised rezzes do not need.
    /// The Phlox state database is a **file** under the tool's own output
    /// directory (`StateManager.cs` 80-82, `…/ScriptEngines/Phlox/state`), not a
    /// per-run directory like the bytecode cache, so a row an earlier run on
    /// this host wrote for these very ids is still there when this run rezzes.
    /// `LoadState` matches item and asset together (494, called from
    /// `PhloxExecutionScheduler.cs` 291), finds the row, and the scheduler takes
    /// its restored branch (301, `freshStart = false` at 327) — which never
    /// reaches the `OnFreshStart()` and `PostEvent(STATE_ENTRY)` a fresh start
    /// posts at 407-412. The script comes back Waiting with its queue empty and
    /// its says already spent, and the section pumps for its whole window saying
    /// nothing. Deleting the row before the rez is what makes this set
    /// reproducible on a host that has generated once already, `verify`
    /// included: the row is deleted again on that run too.
    /// </summary>
    private static UUID FlRez(
        SchedulerHarness h, SceneObjectPart part, string section, string script, UUID item, UUID asset)
    {
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            $"the scene does not resolve the {section} part before the rez");
        Require(h.Engine.StateManager != null, $"the {section} engine carries no state manager");
        h.Engine.StateManager.DeleteState(item);
        Require(
            !h.Engine.HasSavedScriptState(item, asset),
            $"the {section} item still carries a saved state row after the delete");
        TaskInventoryHelpers.AddScript(h.Scene.AssetService, part, item, asset, "script", script);
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the engine carries no OnRezScript");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, item, script, 0, false, h.Engine.Name, 0 });
        var added = part.Inventory.GetInventoryItem(item);
        Require(added != null, $"the {section} script item is not in the part's inventory after the rez");
        Require(added!.AssetID == asset, $"the {section} item's asset is {added.AssetID}, not this section's {asset}");
        return item;
    }

    /// <summary>
    /// This set's own pump window, wider than Program.Cap's 120 s. A script that
    /// loaded and has not been scheduled yet reports runState=Waiting with an empty
    /// said list, and Cap cannot tell that apart from a script that will never say;
    /// the create family's first case reads a linkset the rez itself changed, so
    /// that first section is the one that pays. PumpUntil returns the moment its
    /// predicate holds, so a well host costs nothing and only a stuck run waits.
    /// </summary>
    private static readonly TimeSpan FlPumpWindow = TimeSpan.FromMinutes(10);

    /// <summary>
    /// The harness's two readouts joined. Diagnose reports the loader and the
    /// interpreter but not the scheduler; StatusOf is the scheduler's own record
    /// and carries queued and terminated, which is what says whether a script that
    /// never spoke was never scheduled or was stopped on the way.
    /// </summary>
    private static string FlDiagnoseOf(SchedulerHarness h, UUID item)
        => h.Diagnose(item) + " " + h.StatusOf(item);

    /// <summary>
    /// One section's run and its lines. A section the gate stops pumps until the
    /// script is Killed and records the stopped status; a section that runs to
    /// the end pumps until every case has said and the script waits, then a
    /// fixed window so a line that comes later is recorded too. Either way every
    /// said line is recorded with its channel, in the order it fired, and the
    /// queue the run left.
    /// </summary>
    private static void FlRun(
        StringBuilder sb, SchedulerHarness h, UUID item, string section, string script, UUID asset, int caseCount,
        bool expectStop, string[]? osslLines = null)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        if (osslLines != null)
        {
            foreach (string line in osslLines)
                Line(sb, "ossl " + line);
        }
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        // The asset the run rezzed with, which a gate's stop shout names. FlRez
        // has already required the item to carry it; the line records it, so the
        // replay drives the same key its section recorded.
        Line(sb, "asset " + asset.ToString());

        var tap = new EventTap(h, item);
        bool settled = expectStop
            ? tap.PumpUntil(() => h.RunStateOf(item) == "Killed", FlPumpWindow)
            : tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                FlPumpWindow);
        Require(
            settled,
            expectStop
                ? $"the {section} script was not stopped by the gate: " + FlDiagnoseOf(h, item)
                : $"the {section} script did not say every case: " + FlDiagnoseOf(h, item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (expectStop)
        {
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the stopped script's status is " + status);
            Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
        }
        else
        {
            Require(h.RunStateOf(item) == "Waiting", $"the {section} script is {h.RunStateOf(item)}, not Waiting");
            int said = h.SaidOn.Count(s => s.Channel == 0);
            Require(said == caseCount, $"the {section} run said {said} channel-0 lines, not {caseCount}");
            foreach (var (channel, _) in h.SaidOn)
                Require(
                    channel == 0 || channel == DebugChannel,
                    "the " + section + " script said on channel " + channel);
        }

        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        if (expectStop)
        {
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + status);
            Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }
}