// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// npc-movement.txt: Q528's recording (P4.G17.3, "Movement" — osNpcGetPos,
// osNpcMoveTo, osNpcMoveToTarget, osNpcGetRot, osNpcSetRot and
// osNpcStopMoveToTarget), seventeen sections, one harness each.
//
// # What the pin does, and what this records
//
// At Pin10 7dbaf74dd6 the six bodies are the Phlox host layer's, not
// OpenSimulator's: `LSLSystemAPI.cs` 14423-14466, over the helpers at
// 14322-14324 (`OS_NPC_NO_FLY` 1, `OS_NPC_RUNNING` 4, `NpcMgr()` and
// `NpcKey`) and 14355-14359 (`NpcMove`). Four of the six reach the bot
// session's doors — `SetBotNavigationPoints` (`BotManager.cs` 620-647),
// `StopMovement` (1263-1268) and `SetBotRotation` (1397-1404), each behind
// `GetBotWithPermission` (276-282) — and the two pose getters read the seat
// they leave behind (`ScenePresence.AbsolutePosition` 784-821 and
// `GetWorldRotation` 1062-1073). The YEngine siblings (`OSSL_Api.cs`
// 3118-3230) are a different door: they call `INPCModule.MoveToTarget` and
// `sp.Rotation` directly and never reach the navigation record, so the mode
// their options carry is not the mode this recording holds. D124 makes Phlox
// the reference; docs/found/Q528.md records the divergence.
//
// # The scene
//
// A section that needs an NPC registers the pin's own module stack the way
// `Tests/InWorldz.Phlox.Tests/OsslNpcTests.cs` 37-52 and
// `BotRespawnKeyTests.cs` 33-53 build it — `AvatarFactoryModule`,
// `UserManagementModule`, `AttachmentsModule`, `NPCModule`,
// `BasicInventoryAccessModule`, the concrete `BotManager` and `ChatModule`
// through `SceneHelpers.SetupSceneModules` — which runs every module's
// `Initialise`, then every `PostInitialise`, then every `AddRegion`, then
// every `RegionLoaded` (`SceneHelpers.cs` 391-421). `RegionLoaded` is what
// gives the session its `m_npcModule` (`BotManager.cs` 209), and it is safe
// here: with no `[BotPersistence]` section the persistence manager stays off
// and no database opens (`BotPersistenceManager.cs` 121-128), and
// `RegisterConsoleCommands` rides the `MockConsole` `SceneHelpers.SetupScene`
// already installed (`SceneHelpers.cs` 144).
//
// The NPC itself comes back under a **fixed** key through
// `BotManager.RespawnBot` (`BotManager.cs` 454-484), the one public door that
// passes a caller-chosen agent id into `CreateBotIn` (486) and so into
// `NPCModule.CreateNPC` (157-245), which honours it at 181-189 and refuses a
// key a presence already holds (169-175). `CreateBot` draws its own
// (`NPCAvatar.cs` 80's `UUID.Random()`), and a recording cannot carry a drawn
// id: the script's argument is a literal. `scriptItemID` is the zero id, so
// `RespawnBot` registers no path-event script (468-469) and no `bot_update`
// can fire from any section — P5.47b's event, and not this row's.
//
// The owner is **not** seated, so `CreateBotIn`'s appearance resolution
// (494-527) falls through the owner's presence and the avatar service to the
// pin's `new AvatarAppearance()`; the appearance the NPC carries is not one of
// the six bodies' reads, and seating an owner would only add a value to pin.
//
// # The lines
//
// Every section writes the run's lines in this order — `section`, `engine`,
// one `ossl` line per key the section set, `bot-manager`, `npc-module`,
// `prim-owner`, `npc`, `absent`, `bot-owner`, `script` (the source's SHA-256),
// `asset` (the key the section rezzed with, one per section and not one per
// set, for the loader's bytecode cache), every `said` line with its channel and
// its bytes, `state`, `status`, `on-run-queue`, `queue`, then the seven `nav`
// lines below.
//
// - `ossl (shipped)` is the no-key stance; otherwise one line per key.
// - `bot-manager yes|no` and `npc-module yes|no` — whether the section
//   registered the pin's `BotManager` and `NPCModule`, which between them are
//   the `NpcMgr()` answer the bodies read and the module behind its
//   `CheckPermission`.
// - `prim-owner <uuid>` — the owner the section set on the harness's prim, the
//   `m_host.OwnerID` every body hands the session as its caller. A literal, not
//   the harness's own random one (`SchedulerHarness.cs` 118): sixteen sections
//   carry the NPC's owner and `not-owner` carries a second avatar's, and the one
//   difference between them is this line.
// - `npc <uuid>` / `absent <uuid>` — the bot the section created and a key no
//   presence and no session holds; `none` for a gate section, which creates no
//   bot.
// - `bot-owner <uuid>` — the session record's owner for the section's bot, read
//   back after the run, or `none`. This is the value Ferroan's permission gate
//   compares the caller against (`bot.rs` 259-263 records that the pin's
//   `CheckPermissions` reads the NPC avatar's owner and `CreateBotIn` writes the
//   one value to both records, `BotManager.cs` 531-550), so a recording that
//   carried a different pair would not be the pair the gate compares.
// - `said <channel> <hex>` — every line the run said, channel in decimal and
//   the message as lowercase hex. The gate's own denial rides here on the debug
//   channel, and the pose answers ride here through the script's own exact
//   `F`/`V` text (the `ExactText` helper of `Program.cs` 269-283) beside the
//   `RotationText` renderer `Sets/ObjectDetails.cs` 336-338 defines, so a
//   position or a rotation is carried bit for bit and not as
//   the engine's `(string)` print.
// - `nav <count>` — the session record's waypoint count, `none` for the pin's
//   null list.
// - `nav-modes <names>` — the parallel travel-mode list as the enum's names,
//   `none` for null.
// - `nav-index <int>`, `nav-in-flight`, `nav-no-fly`, `nav-running` — the
//   record's own four fields, read after the run.
// - `nav-target <x> <y> <z>` — `CurrentNavTarget`, the node the arrival test
//   reads. The pin's field is a `Vector3` and not a nullable one, so it carries
//   the zero vector before any move and keeps the last node after the stop;
//   `none` is not one of its answers and the recording does not offer one.
//
// The `nav` lines are the moves' evidence, and they are read out of the
// session's own record rather than out of what the script said, because a move
// is invisible to a script: `osNpcMoveTo` and `osNpcMoveToTarget` answer void,
// and in this harness nothing integrates the NPC's velocity —
// `BasicPhysicsScene.Simulate` runs only from `SceneGraph.UpdatePhysics`
// (`SceneGraph.cs` 222-225), whose only caller is the heartbeat thread
// `Scene.Start` starts (`Scene.cs` 1649-1689), and no test helper starts it.
// So the position a section reads after a move is the position it read before
// one, and the mode the options picked is carried by nothing the script can
// say. The record is what the door stored, and it is the same record
// Ferroan's `bot_state` answers. This is the shape `save-appearance.txt`'s
// `outfits` lines take — the write's own contents beside the call that made it
// — and the reflection that reads it is `tools/npc-oracle`'s (`Program.cs`
// 1510-1526 for the two readers, 2418-2437 for the navigation state they read):
// the name is the pin's, and a field that moved or was renamed stops the run
// rather than answering null.
//
// The record is read while the session's 500 ms navigation poll
// (`BotManager.cs` 162, 191-195) is running, on its own thread-pool thread.
// The poll acts only on a bot that is in flight or waiting, and it changes one
// only on arrival, on a due wait or on the 60 s teleport fallback (749-837).
// Every move section's target stands well outside the 1.5 m arrival tolerance
// (163) from the NPC's position and no section runs anywhere near the
// fallback, so the poll's passes find nothing to advance and the record it
// answers is the record the door stored.
//
// # The sections
//
// The eight `gate-` sections need no NPC: `OsslCheck` is the first statement
// of all six bodies, so the refusal happens before `NpcMgr()` is read, and each
// ends `Killed` with one shout on the debug channel and never reaches its `done`
// line. They are two kinds, and the difference is in what each proves.
//
// The six per-function sections set `OSFunctionThreatLevel = High` and
// `Allow_<one function> = false`, and their script makes the other five calls
// first — a function with no `Allow_` line takes the gate's `THREATLEVEL`
// default (`OsslGate.cs` 135-142) and the ceiling the section sets admits it at
// 210 — so each of the five says a marker line, and the refused call runs last
// and answers the gate's `functionControl == 0` text (213). Six sections, six
// function names: an implementation that gated the six under one name, or that
// left one of them ungated, answers a different text or reaches a line it should
// not.
//
// The two stance sections prove the stance and not a function, and a stance
// refuses the **first** call of all six: `gate-shipped` sets no `[OSSL]` key at
// all, so the gate's threat maximum is its own default `VeryLow`
// (`OsslGate.cs` 96-108) and a `High` call is refused at 210;
// `gate-switch-off` is the master switch off with the threat level high enough
// for the call otherwise, which is tested before any function's own line
// (123-124) and answers with the upstream typo and all (118). A script carrying
// the other five calls would therefore say nothing at all, so these two run one
// call — `osNpcGetPos` — and the recording carries no marker line for them and
// the shout names that function whatever the section is called.
//
// The nine NPC sections are:
//
// - pose: the two getters on the real NPC answer the seat it was created at,
//   and `NULL_KEY` and a key nothing holds answer the zero vector and the
//   identity. `NpcKey`'s zero test (14324) is the `NULL_KEY` half; the absent
//   key is `CheckPermissions`' missing-record half (`NPCModule.cs` 456-465).
//   The record beside them is the one a fresh bot holds, so a getter that also
//   wrote the navigation would show here.
// - setrot: `osNpcSetRot` then `osNpcGetRot`, twice with two rotations and once
//   with one the presence's own guard refuses. The write is visible to the read
//   inside one script run, because `SetBotRotation`'s `sp.Rotation = rotation`
//   (`BotManager.cs` 1403-1404) assigns `m_bodyRot` before any physics write
//   (`ScenePresence.cs` 970-981) and `GetWorldRotation` returns it verbatim
//   while the NPC is not seated (1062-1073); the refused write leaves the
//   previous rotation standing (`IsUsableRotation` 987-991). An implementation
//   that normalised what it stored, or that stored without the guard, answers a
//   different text on the line beside it.
// - move-to, move-run, move-walk, move-fly, move-both: the five move calls, one
//   section each, because the record holds one path. `osNpcMoveTo` always sends
//   `Fly` (14434); `osNpcMoveToTarget`'s options pick `Run` at bit 4, `Walk` at
//   bit 1 and `Fly` otherwise (14441), and `move-both` carries both bits so the
//   test order is pinned — running first. The five records differ in the mode
//   name and in `nav-no-fly`/`nav-running`, which `MoveToNextNavPoint`
//   (710-711) resolves from it, so a wrong bit test, a wrong order or a mode the
//   door never stored all answer a different line. Each section also reads the
//   position before and after the call, which pins that a move does not teleport
//   in this harness.
// - stop: a move and then `osNpcStopMoveToTarget`, which answers the whole
//   navigation cleared — the waypoint list, the index, the in-flight flag, the
//   wait flag and the follow state together (`StopAllMovement` 329-343) — and
//   not only the move the name promises. It does **not** clear the four values
//   the move resolved: the mode list, `NavNoFly`, `NavRunning` and
//   `CurrentNavTarget` (710-711, 733-735) all survive and still describe the
//   move that ended, and the section reads them back for that reason. A stop
//   that cleared only the move in flight leaves `nav` and `nav-index` standing
//   and fails here; one that cleared the mode list too answers a different
//   `nav-modes` line and fails here as well.
// - not-owner: the two getters and then the four doors, from a prim a second
//   avatar owns — the one section whose `prim-owner` is not the NPC's. The
//   getters answer the zero vector and the identity through the body's own
//   `CheckPermission` (14426, 14448), the four doors record nothing through
//   `GetBotWithPermission` (1265-1266, 1399-1400, and the navigation door's own
//   623-624), and the script reaches its marker line — a refusal that also
//   stopped the script would carry none. The record beside it is the fresh one,
//   so a door that ran anyway would show a waypoint count and an in-flight flag.
//
// `crates/ferroan-scene/src/frame/tests/npc_movement_replay.rs` replays every
// section on the Ferroan frame, comparing the said lines, the session record
// and the answers the frame gives.
//
// The pin's `NpcMgr() == null` answer is not a section. `NpcMgr()` is
// `World?.RequestModuleInterface<IBotManager>()` (`LSLSystemAPI.cs` 14323) and
// `BotManager` is an optional module, so a Tranquillity region that never
// loaded it answers the zero vector, the identity and nothing run for every
// call. Ferroan's frame holds its bot session and its NPC records
// unconditionally, so the section would be one no Ferroan run can match; the
// `absent` key of the `pose` section answers the same three ways on both sides,
// and docs/found/Q528.md records the divergence the way docs/found/Q515.md
// records Q515's.

using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.OptionalModules.World.NPC;
using BotManagerModule = OpenSim.Region.OptionalModules.World.NPC.BotManager;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class NpcMovementSet : RecordingSet
    {
        public override string Name => "npc-movement";

        public override string Record(string revision, bool yengine) => RunNpcMovement(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("npc-movement-pose.lsl", NpcMovementPoseScript),
                ("npc-movement-setrot.lsl", NpcMovementSetRotScript),
                ("npc-movement-move-to.lsl", NpcMovementMoveScript(NpcMoveKind.To)),
                ("npc-movement-move-run.lsl", NpcMovementMoveScript(NpcMoveKind.Run)),
                ("npc-movement-move-walk.lsl", NpcMovementMoveScript(NpcMoveKind.Walk)),
                ("npc-movement-move-fly.lsl", NpcMovementMoveScript(NpcMoveKind.Fly)),
                ("npc-movement-move-both.lsl", NpcMovementMoveScript(NpcMoveKind.Both)),
                ("npc-movement-stop.lsl", NpcMovementStopScript),
                ("npc-movement-not-owner.lsl", NpcMovementNotOwnerScript),
            }
            .Concat(NpcMovementGates.Select(g => ("npc-movement-gate-" + g.Key + ".lsl", NpcMovementGateScript(g))))
            .Concat(new[] { ("npc-movement-gate-stance.lsl", NpcMovementStanceScript) })
            .ToArray();
    }

    // ── The ids the recording names ──────────────────────────────────────────

    // The key each section rezzes with, for the loader's bytecode cache's
    // reason (`Sets/SaveAppearance.cs` 169-173): the cache is a file keyed on
    // the asset id under a folder every harness of this assembly shares, and
    // two sections on one key would have the second start the first's compiled
    // script. Every section of the set takes its own, in one run.
    private const string NpcAssetPrefix = "00000000-0000-0000-0000-00000528";

    private static UUID NpcAsset(int section) =>
        new(NpcAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // The bot's key, a key nothing holds, the owner the NPC is created with, and
    // the second avatar that owns the `not-owner` section's prim. All are ids no
    // other set uses, and the bot's is the one `RespawnBot` passes as the
    // caller-chosen agent id.
    private const string NpcNpcText = "00000000-0000-0000-0000-000005280a01";
    private const string NpcAbsentText = "00000000-0000-0000-0000-000005280a02";
    private const string NpcOwnerText = "00000000-0000-0000-0000-000005280b01";
    private const string NpcOtherText = "00000000-0000-0000-0000-000005280b02";

    private static readonly UUID NpcNpc = new(NpcNpcText);
    private static readonly UUID NpcAbsent = new(NpcAbsentText);
    private static readonly UUID NpcOwner = new(NpcOwnerText);
    private static readonly UUID NpcOther = new(NpcOtherText);

    // The NPC's own position, the target every move section sends it at, and
    // the two rotations `setrot` writes and the third one the presence's guard
    // refuses. The target stands well outside the 1.5 m arrival tolerance
    // (`BotManager.cs` 163) from the NPC's position so the poll's pass finds
    // nothing to advance, and inside the region so `MoveToTarget`'s clamp
    // (`ScenePresence.cs` 3243-3251) leaves it.
    private static readonly Vector3 NpcAt = new(128.5f, 129.25f, 30f);
    private static readonly Vector3 NpcTarget = new(140.5f, 129.25f, 30f);

    /// <summary>The five move calls and the mode each is expected to store.</summary>
    private enum NpcMoveKind
    {
        /// <summary>`osNpcMoveTo`, whose mode is always `Fly` (14434).</summary>
        To,

        /// <summary>`osNpcMoveToTarget` at `OS_NPC_RUNNING` (4): `Run`.</summary>
        Run,

        /// <summary>`osNpcMoveToTarget` at `OS_NPC_NO_FLY` (1): `Walk`.</summary>
        Walk,

        /// <summary>`osNpcMoveToTarget` at 0: `Fly`.</summary>
        Fly,

        /// <summary>`osNpcMoveToTarget` at 5, both bits: running is tested first.</summary>
        Both,
    }

    /// <summary>
    /// What a section expects the session's record to hold when the run ends.
    /// Three shapes, because the pin's `StopAllMovement` (329-343) clears four
    /// of the record's navigation fields and leaves four others standing, and a
    /// recording that expected one shape for all three would not tell a stop
    /// that cleared too much from one that cleared too little.
    /// </summary>
    private enum NpcNavExpect
    {
        /// <summary>No move ever ran: the list and the modes are the pin's null, the index is 0 and the target the zero vector.</summary>
        Fresh,

        /// <summary>A move ran and was not stopped: the one node, the mode it stored, the index the send left and the two flags it resolved.</summary>
        Moved,

        /// <summary>A move ran and `osNpcStopMoveToTarget` cleared the list — and left the mode, the flags and the target describing it.</summary>
        Cleared,
    }

    // The gate's three refusal texts, each the pin's own thrown string: the
    // threat ceiling's (`OsslGate.cs` 211 through `Check`'s 127 prefix, and the
    // two spaces after "denied" are the pin's), the master switch's with the
    // upstream typo (118 and 124), and a function's own `Allow_` line false
    // (213). A stance section refuses the script's first call, which is
    // `osNpcGetPos` in `NpcMovementStanceScript`, so the threat text names that
    // function whatever the section's own name says.
    private const string NpcThreatRefusal =
        "OSSL Permission Error: osNpcGetPos permission denied.  "
        + "Allowed threat level is VeryLow but function threat level is High";
    private const string NpcSwitchRefusal =
        "OSSL Permission Error: All unsafe OSSL funtions disabled";

    private static string NpcDisabledRefusal(string function) =>
        "OSSL Permission Error: " + function + " disabled in region configuration";

    // The six functions, the `Allow_` key each is refused under, the mode its
    // move call is expected to store and the denial text its section carries.
    // The order is the order the sections run in.
    private static readonly (string Key, string Function)[] NpcMovementGates =
    {
        ("getpos", "osNpcGetPos"),
        ("moveto", "osNpcMoveTo"),
        ("movetotarget", "osNpcMoveToTarget"),
        ("getrot", "osNpcGetRot"),
        ("setrot", "osNpcSetRot"),
        ("stop", "osNpcStopMoveToTarget"),
    };

    // ── The scripts ──────────────────────────────────────────────────────────

    // The rotation renderer is `ObjectDetails.cs`'s `RotationText` (336-338),
    // not this set's own: a rotation's fourth component is `.s` in LSL and not
    // `.w`, which is the spelling that set settled, and two sets rendering one
    // quaternion two ways would answer two texts for one value. `ExactText`'s
    // `F` carries the four components in the pin's exact float spelling, so a
    // rotation is carried bit for bit and not as the engine's `(string)` print.

    // The position and rotation literals every script names, as LSL text. The
    // position is the seat the NPC is created at and the target every move
    // section sends it at; the first rotation is a 90-degree turn about Y and
    // the second a 45-degree turn about Z, both normal, and the third the
    // presence's own guard refuses (`ScenePresence.cs` 987-991 wants a squared
    // length of at least 1e-6 and 0.0001 squared is 1e-8).
    private const string NpcTargetText = "<140.5, 129.25, 30>";
    private const string NpcFirstRotText = "<0, 0.3826834, 0, 0.9238795>";
    private const string NpcSecondRotText = "<0, 0, 0.7071068, 0.7071068>";

    /// <summary>
    /// One script of the exact-text helpers, the shared rotation renderer, any
    /// helpers the section adds, and one `llSay` line per case in list order —
    /// the shape `ExactScript` takes over `ExactText` alone (`Program.cs`
    /// 285-296).
    /// </summary>
    private static string NpcScript(string helpers, (string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(RotationText);
        sb.Append(helpers);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // The pose section: the two getters on the real NPC, and the two keys a
    // script can name and the module cannot reach — `NULL_KEY`, which
    // `NpcKey`'s `IsNotZero` refuses, and a key nothing holds, which
    // `CheckPermissions`' missing-record branch refuses.
    private static string NpcMovementPoseScript => NpcScript("", new[]
    {
        ("pos", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
        ("rot", "R(osNpcGetRot(\"" + NpcNpcText + "\"))"),
        ("null-pos", "V(osNpcGetPos(NULL_KEY))"),
        ("null-rot", "R(osNpcGetRot(NULL_KEY))"),
        ("absent-pos", "V(osNpcGetPos(\"" + NpcAbsentText + "\"))"),
        ("absent-rot", "R(osNpcGetRot(\"" + NpcAbsentText + "\"))"),
    });

    // The rotation section: two writes each read back, then a write the
    // presence's own guard refuses. Every line is a write followed by a read, so
    // a section that stored without the guard, or that normalised what it
    // stored, answers a different text on the line beside it.
    private const string NpcRotationHelpers =
        "string SR1(key k)\n{\n    osNpcSetRot(k, " + NpcFirstRotText + ");\n    return R(osNpcGetRot(k));\n}\n\n"
        + "string SR2(key k)\n{\n    osNpcSetRot(k, " + NpcSecondRotText + ");\n    return R(osNpcGetRot(k));\n}\n\n"
        + "string SR0(key k)\n{\n    osNpcSetRot(k, <0, 0, 0, 0.0001>);\n    return R(osNpcGetRot(k));\n}\n\n";

    private static string NpcMovementSetRotScript => NpcScript(NpcRotationHelpers, new[]
    {
        ("first", "SR1(\"" + NpcNpcText + "\")"),
        ("second", "SR2(\"" + NpcNpcText + "\")"),
        ("kept-short", "SR0(\"" + NpcNpcText + "\")"),
    });

    /// <summary>
    /// The move section for one kind: the position read back, the call, and the
    /// position read back again. The second read pins that a move does not
    /// teleport in this harness and is not the move's evidence — the `nav` lines
    /// are that — so the same two lines appear in all five move sections and only
    /// the record beside them differs.
    /// </summary>
    private static string NpcMovementMoveScript(NpcMoveKind kind)
    {
        string call = kind switch
        {
            NpcMoveKind.To => "osNpcMoveTo(\"" + NpcNpcText + "\", " + NpcTargetText + "); return \"moved\";",
            NpcMoveKind.Run => "osNpcMoveToTarget(\"" + NpcNpcText + "\", " + NpcTargetText + ", 4); return \"moved\";",
            NpcMoveKind.Walk => "osNpcMoveToTarget(\"" + NpcNpcText + "\", " + NpcTargetText + ", 1); return \"moved\";",
            NpcMoveKind.Fly => "osNpcMoveToTarget(\"" + NpcNpcText + "\", " + NpcTargetText + ", 0); return \"moved\";",
            NpcMoveKind.Both => "osNpcMoveToTarget(\"" + NpcNpcText + "\", " + NpcTargetText + ", 5); return \"moved\";",
            _ => throw new InvalidOperationException("the move kind has no call"),
        };
        string helpers = "string SM(key k)\n{\n    " + call + "\n}\n\n";
        return NpcScript(helpers, new[]
        {
            ("before", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
            ("call", "SM(\"" + NpcNpcText + "\")"),
            ("after", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
        });
    }

    // The stop section: a move, then the stop, then the position read back.
    private const string NpcStopHelpers =
        "string SS(key k)\n{\n"
        + "    osNpcMoveTo(k, " + NpcTargetText + ");\n"
        + "    osNpcStopMoveToTarget(k);\n"
        + "    return \"stopped\";\n}\n\n";

    private static readonly string NpcMovementStopScript = NpcScript(NpcStopHelpers, new[]
    {
        ("before", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
        ("call", "SS(\"" + NpcNpcText + "\")"),
        ("after", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
    });

    // The not-owner section: the two getters and then the four doors, from a prim
    // another avatar owns.
    private const string NpcNotOwnerHelpers =
        "string SA(key k)\n{\n"
        + "    osNpcMoveTo(k, " + NpcTargetText + ");\n"
        + "    osNpcMoveToTarget(k, " + NpcTargetText + ", 4);\n"
        + "    osNpcSetRot(k, " + NpcFirstRotText + ");\n"
        + "    osNpcStopMoveToTarget(k);\n"
        + "    return \"done\";\n}\n\n";

    private static readonly string NpcMovementNotOwnerScript = NpcScript(NpcNotOwnerHelpers, new[]
    {
        ("pos", "V(osNpcGetPos(\"" + NpcNpcText + "\"))"),
        ("rot", "R(osNpcGetRot(\"" + NpcNpcText + "\"))"),
        ("call", "SA(\"" + NpcNpcText + "\")"),
    });

    /// <summary>
    /// A stance section's script: one call and a `done` line after it, and
    /// nothing else. The two stance sections refuse the **first** call of any of
    /// the six — the shipped ceiling is the gate's own `VeryLow` default
    /// (`OsslGate.cs` 96-108) and the master switch is tested before any
    /// function's own line (123-124) — so a script carrying the other five calls
    /// would say nothing at all and the section would carry one shout and no
    /// evidence of which call the stance stopped. This one names `osNpcGetPos`
    /// and nothing else, so the shout the recording carries is that function's
    /// and the stance's, and the three stances' sections still read against the
    /// six per-function ones beside them.
    /// </summary>
    private static string NpcMovementStanceScript =>
        ExactText + RotationText + "default\n{\n    state_entry()\n    {\n        "
        + NpcGateCall("osNpcGetPos") + "\n        llSay(0, \"done\");\n    }\n}\n";

    /// <summary>
    /// One per-function gate section's script: the five calls the section does
    /// **not** refuse each run and then say a marker line, and the refused call
    /// runs last and stops the script, before a `done` line it must never reach.
    /// The five markers are the evidence that the other five passed the threat
    /// test on their own `Allow_` line's absence — a function with no `Allow_`
    /// line takes the gate's `THREATLEVEL` default (`OsslGate.cs` 135-142) and
    /// is measured against the ceiling the section sets, `High`, which admits it.
    /// </summary>
    private static string NpcMovementGateScript((string Key, string Function) gate)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(RotationText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach ((string key, string function) in NpcMovementGates)
        {
            if (key == gate.Key)
            {
                continue;
            }
            sb.Append("        ").Append(NpcGateCall(function)).Append('\n');
            sb.Append("        llSay(0, \"ran-").Append(key).Append("\");\n");
        }
        sb.Append("        ").Append(NpcGateCall(gate.Function)).Append('\n');
        sb.Append("        llSay(0, \"done\");\n");
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>
    /// One call of the function, in an argument shape every one of the six
    /// accepts, as a statement that runs and answers nothing. The key is the
    /// absent one, so a call the gate admits reaches the body and the body finds
    /// nothing to do — which is the state the section wants beside its refusal.
    /// </summary>
    private static string NpcGateCall(string function) => function switch
    {
        "osNpcGetPos" => "osNpcGetPos(\"" + NpcAbsentText + "\");",
        "osNpcGetRot" => "osNpcGetRot(\"" + NpcAbsentText + "\");",
        "osNpcMoveTo" => "osNpcMoveTo(\"" + NpcAbsentText + "\", " + NpcTargetText + ");",
        "osNpcMoveToTarget" => "osNpcMoveToTarget(\"" + NpcAbsentText + "\", " + NpcTargetText + ", 4);",
        "osNpcSetRot" => "osNpcSetRot(\"" + NpcAbsentText + "\", " + NpcFirstRotText + ");",
        "osNpcStopMoveToTarget" => "osNpcStopMoveToTarget(\"" + NpcAbsentText + "\");",
        _ => throw new InvalidOperationException("the gate section names a function this set does not bind"),
    };

    // ── The stances ──────────────────────────────────────────────────────────

    // `IConfig.Set` answers nothing, so a two-key stance is two statements
    // (`Sets/SaveAppearance.cs` 244-247). Every set here names its own stance
    // helper after its own set, because every one of them is a member of the
    // same `partial class Program` and two sets' identically named helpers are
    // one error (`Sets/MakeNotecard.cs` 302's `SwitchOff` is this same
    // two-key stance under that name; `Sets/Url.cs` 251 and `Sets/Notecard.cs`
    // 298 are the other two shapes).
    private static void NpcSwitchOff(IConfigSource cfg)
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "High");
        ossl.Set("AllowOSFunctions", "false");
    }

    private static Action<IConfigSource> NpcAllowFalse(string function) => cfg =>
    {
        var ossl = cfg.AddConfig("OSSL");
        ossl.Set("OSFunctionThreatLevel", "High");
        ossl.Set("Allow_" + function, "false");
    };

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunNpcMovement(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        int asset = 1;

        // The eight gate sections, which need no NPC: `OsslCheck` is the first
        // statement of all six bodies, so the refusal happens before `NpcMgr()`.
        // The two stance sections refuse the script's first call and say nothing
        // else; the six per-function ones run the other five first and each says
        // a marker line beside them.
        RunNpcGateSection(
            sb, yengine, "gate-shipped", null, new[] { "(shipped)" },
            NpcMovementStanceScript, NpcAsset(asset++),
            Array.Empty<string>(), NpcThreatRefusal);
        RunNpcGateSection(
            sb, yengine, "gate-switch-off", NpcSwitchOff,
            new[] { "OSFunctionThreatLevel = High", "AllowOSFunctions = false" },
            NpcMovementStanceScript, NpcAsset(asset++),
            Array.Empty<string>(), NpcSwitchRefusal);
        foreach ((string key, string function) in NpcMovementGates)
        {
            string[] markers = NpcMovementGates
                .Where(other => other.Key != key)
                .Select(other => "ran-" + other.Key)
                .ToArray();
            RunNpcGateSection(
                sb, yengine, "gate-" + key, NpcAllowFalse(function),
                new[] { "OSFunctionThreatLevel = High", "Allow_" + function + " = false" },
                NpcMovementGateScript((key, function)), NpcAsset(asset++), markers,
                NpcDisabledRefusal(function));
        }

        // The nine NPC sections. `expect` is the shape the record must hold when
        // the run ends and `mode` the travel mode the section's own call stores,
        // which `Moved` and `Cleared` both check: `Moved` as the mode the send
        // resolved and `Cleared` as the one the stop left standing.
        RunNpcSceneSection(
            sb, yengine, "pose", NpcMovementPoseScript, NpcAsset(asset++),
            new[] { NpcNpc }, NpcNavExpect.Fresh, null, NpcOwner);
        RunNpcSceneSection(
            sb, yengine, "setrot", NpcMovementSetRotScript, NpcAsset(asset++),
            new[] { NpcNpc }, NpcNavExpect.Fresh, null, NpcOwner);
        foreach ((NpcMoveKind kind, string section, string mode) in new[]
        {
            (NpcMoveKind.To, "move-to", "Fly"),
            (NpcMoveKind.Run, "move-run", "Run"),
            (NpcMoveKind.Walk, "move-walk", "Walk"),
            (NpcMoveKind.Fly, "move-fly", "Fly"),
            (NpcMoveKind.Both, "move-both", "Run"),
        })
        {
            RunNpcSceneSection(
                sb, yengine, section, NpcMovementMoveScript(kind), NpcAsset(asset++),
                new[] { NpcNpc }, NpcNavExpect.Moved, mode, NpcOwner);
        }
        RunNpcSceneSection(
            sb, yengine, "stop", NpcMovementStopScript, NpcAsset(asset++),
            new[] { NpcNpc }, NpcNavExpect.Cleared, "Fly", NpcOwner);
        RunNpcSceneSection(
            sb, yengine, "not-owner", NpcMovementNotOwnerScript, NpcAsset(asset++),
            new[] { NpcNpc }, NpcNavExpect.Fresh, null, NpcOther);

        Require(asset == 18, "the set wrote " + (asset - 1) + " sections' assets, not seventeen");
        return sb.ToString();
    }

    /// <summary>
    /// One gate section: a harness with the section's `[OSSL]` keys and no NPC
    /// module at all, the fixed prim owner, the script rez'd on the section's own
    /// asset key, and the run's lines. The script's last call is the one the
    /// section refuses, so the run ends `Killed`, the `done` line is never said,
    /// and the denial names the function.
    /// </summary>
    private static void RunNpcGateSection(
        StringBuilder sb,
        bool yengine,
        string section,
        Action<IConfigSource> configure,
        string[] osslLines,
        string script,
        UUID asset,
        string[] markers,
        string denial)
    {
        using var h = new SchedulerHarness(configure, withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Prim.OwnerID = NpcOwner;

        Require(
            h.Scene.RequestModuleInterface<IBotManager>() == null,
            "the gate section " + section + " resolved an IBotManager it never registered");

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        foreach (string line in osslLines)
            Line(sb, "ossl " + line);
        Line(sb, "bot-manager no");
        Line(sb, "npc-module no");
        Line(sb, "prim-owner " + h.Prim.OwnerID);
        Line(sb, "npc none");
        Line(sb, "absent " + NpcAbsent);
        Line(sb, "bot-owner none");

        UUID item = h.RezScript(script, asset);
        var tap = new EventTap(h, item);
        bool settled = tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap);
        Require(
            settled,
            "the gate section " + section + " was not stopped by the gate: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        Require(
            status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
            "the stopped script's status is " + status);
        Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
        Require(
            !h.SaidOn.Any(s => s.Channel == 0 && s.Message == "done"),
            "the refused section " + section + " reached its done line");
        // Every marker the stance admits, and nothing else on channel 0: a
        // per-function section carries its five, a stance section carries none,
        // because a stance refuses the first call of all six.
        foreach (string marker in markers)
        {
            Require(
                h.SaidOn.Any(x => x.Channel == 0 && x.Message == marker),
                "the refused section " + section + " never said the admitted call's marker "
                    + marker);
        }
        int said = h.SaidOn.Count(x => x.Channel == 0);
        Require(
            said == markers.Length,
            "the refused section " + section + " said " + said
                + " channel-0 lines and the stance admits " + markers.Length);
        Require(
            h.SaidOn.Any(s => s.Channel == DebugChannel && s.Message.Contains(denial)),
            "the refused section " + section + " carries no denial holding \"" + denial + "\"");

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset.ToString());
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// One NPC section: a harness with the pin's module stack, the bot created
    /// under the fixed key, the prim owned by the section's own caller, the
    /// script rez'd on the section's own asset key, the run's lines, and the
    /// session record's seven fields read after it. `primOwner` is the one
    /// argument that differs between the sixteen sections and `not-owner`, and
    /// it is the `m_host.OwnerID` every one of the six bodies hands the session
    /// as its caller.
    /// </summary>
    private static void RunNpcSceneSection(
        StringBuilder sb,
        bool yengine,
        string section,
        string script,
        UUID asset,
        UUID[] nav,
        NpcNavExpect expect,
        string mode,
        UUID primOwner)
    {
        using var h = new SchedulerHarness(NpcSceneConfig, withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Prim.OwnerID = primOwner;

        var bots = new BotManagerModule();
        try
        {
            SceneHelpers.SetupSceneModules(h.Scene, h.Config,
                new AvatarFactoryModule(), new UserManagementModule(), new AttachmentsModule(),
                new NPCModule(), new BasicInventoryAccessModule(), bots, new ChatModule());
            Require(
                h.Scene.RequestModuleInterface<INPCModule>() != null,
                "the " + section + " section registered the NPC module and it does not resolve");
            Require(
                h.Scene.RequestModuleInterface<IBotManager>() != null,
                "the " + section + " section registered the bot manager and it does not resolve");

            UUID created = bots.RespawnBot(
                h.Scene, NpcNpc, "Test", "Npc", NpcAt, UUID.Zero, NpcOwner, out string reason);
            Require(
                created == NpcNpc && reason == null,
                "the " + section + " section's bot did not come back under its fixed key: "
                    + created + (reason is null ? "" : " " + reason));
            Require(
                h.Scene.GetScenePresence(NpcNpc) != null,
                "the " + section + " section's bot holds no presence");

            // The record exists before the run: `RespawnBot` stored it, and its
            // owner is the value the permission gate compares the caller against.
            object record = NpcBotDataOf(bots, created);
            Require(record is not null, "the " + section + " section's bot holds no session record");

            Line(sb, "section " + section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl OSFunctionThreatLevel = High");
            Line(sb, "bot-manager yes");
            Line(sb, "npc-module yes");
            Line(sb, "prim-owner " + h.Prim.OwnerID);
            Line(sb, "npc " + created);
            Line(sb, "absent " + NpcAbsent);
            Line(sb, "bot-owner " + NpcBotDataField(record, "OwnerID"));

            UUID item = h.RezScript(script, asset);
            var tap = new EventTap(h, item);
            int markers = NpcSays(script);
            bool settled = tap.PumpUntil(
                () => h.SaidOn.Count >= markers && h.RunStateOf(item) == "Waiting", Cap);
            Require(
                settled,
                "the npc-movement section " + section + " did not settle: " + h.Diagnose(item));
            // A fixed window after it, so a line that comes later is recorded too
            // and the poll's passes have had their turn.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            string status = h.StatusOf(item);
            Require(
                h.RunStateOf(item) == "Waiting",
                "the npc-movement script is " + h.RunStateOf(item) + ", not Waiting");

            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
            Line(sb, "asset " + asset.ToString());
            foreach (var (channel, message) in h.SaidOn)
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
            Line(sb, "state " + h.RunStateOf(item));
            Line(sb, "status " + status);
            Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
            Line(sb, "queue " + tap.Queue().Count);

            foreach (UUID bot in nav)
                NpcNavigationLines(sb, bots, bot, expect, mode);
        }
        finally
        {
            // The poll is stopped here and not in the setup, because `Close`
            // (`BotManager.cs` 253-261) only stops and disposes that timer and
            // leaves the session's maps alone — but the record is read above, so
            // closing any earlier would close it before the recording took its
            // contents. `Close` is null-safe and idempotent, so a section that
            // throws above closes here on the way out.
            bots.Close();
        }
    }

    private static void NpcSceneConfig(IConfigSource cfg)
    {
        cfg.AddConfig("NPC").Set("Enabled", "true");
        cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "High");
        cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        cfg.AddConfig("Chat");
    }

    /// <summary>
    /// The number of `llSay` lines a script says, which is the count the pump
    /// waits for.
    /// </summary>
    private static int NpcSays(string script)
        => script.Split('\n').Count(line => line.TrimStart().StartsWith("llSay(0,"));

    /// <summary>
    /// The session record's seven fields for one bot and the shape the section
    /// expected beside them. The reflection is `tools/npc-oracle`'s
    /// (`Program.cs` 1510-1526): a field that moved or was renamed stops the run
    /// rather than answering null, so a recording can never carry a stale name.
    /// </summary>
    private static void NpcNavigationLines(
        StringBuilder sb, BotManagerModule bots, UUID bot, NpcNavExpect expect, string mode)
    {
        object data = NpcBotDataOf(bots, bot);
        Require(data is not null, "the session holds no record for the bot " + bot);

        List<Vector3> points = (List<Vector3>)NpcBotDataField(data, "NavPoints");
        List<TravelMode> modes = (List<TravelMode>)NpcBotDataField(data, "NavModes");
        int index = (int)NpcBotDataField(data, "NavIndex");
        bool inFlight = (bool)NpcBotDataField(data, "NavInFlight");
        bool noFly = (bool)NpcBotDataField(data, "NavNoFly");
        bool running = (bool)NpcBotDataField(data, "NavRunning");
        Vector3 target = (Vector3)NpcBotDataField(data, "CurrentNavTarget");

        Line(sb, "nav " + (points is null ? "none" : points.Count.ToString(CultureInfo.InvariantCulture)));
        Line(sb, "nav-modes " + (modes is null
            ? "none"
            : string.Join(",", modes.Select(m => m.ToString()))));
        Line(sb, "nav-index " + index.ToString(CultureInfo.InvariantCulture));
        Line(sb, "nav-in-flight " + (inFlight ? "true" : "false"));
        Line(sb, "nav-no-fly " + (noFly ? "true" : "false"));
        Line(sb, "nav-running " + (running ? "true" : "false"));
        Line(sb, "nav-target " + NpcVec(target));

        // The two flags the mode resolves to (710-711), which every shape that
        // ran a move still carries after a stop, because `StopAllMovement`
        // (331-339) does not clear them.
        bool wantNoFly = mode is "Walk" or "Run";
        bool wantRunning = mode == "Run";
        string held = "the record holds "
            + (points is null ? "no points" : points.Count + " points")
            + ", " + (modes is null ? "no modes" : string.Join(",", modes.Select(m => m.ToString())))
            + " at index " + index + (inFlight ? ", in flight" : ", not in flight")
            + ", no-fly " + noFly + ", running " + running + ", target " + NpcVec(target);

        switch (expect)
        {
            case NpcNavExpect.Fresh:
                Require(
                    points is null && modes is null && index == 0 && !inFlight && !noFly && !running
                        && NpcVec(target) == NpcVec(Vector3.Zero),
                    "the section expected the record a bot holds before any move; " + held);
                break;

            case NpcNavExpect.Moved:
                Require(
                    points is { Count: 1 } && NpcVec(points[0]) == NpcVec(NpcTarget),
                    "the section expected the bot sent at its one node; " + held);
                Require(
                    modes is { Count: 1 } && modes[0].ToString() == mode,
                    "the section expected mode " + mode + "; " + held);
                Require(
                    index == 1 && inFlight,
                    "the section expected the send to leave the bot in flight past its one node; "
                        + held);
                Require(
                    noFly == wantNoFly && running == wantRunning,
                    "the section expected the flags mode " + mode + " resolves to; " + held);
                Require(
                    NpcVec(target) == NpcVec(NpcTarget),
                    "the section expected the node the arrival test reads; " + held);
                break;

            case NpcNavExpect.Cleared:
                // 334-337: the list, the index and the in-flight flag clear.
                Require(
                    points is null && index == 0 && !inFlight,
                    "the section expected the stop to clear the whole navigation; " + held);
                // 710-711, 733-735: the four the stop leaves standing, still
                // describing the move that ended. A stop that cleared these too
                // is a different body and answers different lines.
                Require(
                    modes is { Count: 1 } && modes[0].ToString() == mode,
                    "the section expected the stop to leave the mode it stored; " + held);
                Require(
                    noFly == wantNoFly && running == wantRunning,
                    "the section expected the stop to leave the flags mode " + mode + " resolved to; "
                        + held);
                Require(
                    NpcVec(target) == NpcVec(NpcTarget),
                    "the section expected the stop to leave the node it was sent at; " + held);
                break;
        }
    }

    /// <summary>A number in the invariant round-trip form the recording carries.</summary>
    private static string NpcNumber(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>
    /// One position in the recording's form. The assertions below compare these
    /// as text and not through the struct's own equality, so the comparison is
    /// exact and carries no tolerance the assembly happens to define.
    /// </summary>
    private static string NpcVec(Vector3 value) =>
        NpcNumber(value.X) + " " + NpcNumber(value.Y) + " " + NpcNumber(value.Z);

    /// <summary>The pin's non-public instance field of the session.</summary>
    private static object NpcPrivateField(object target, string name)
    {
        FieldInfo field = target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic);
        if (field is null)
            throw new InvalidOperationException($"the pin's {name} field moved or was renamed");
        return field.GetValue(target);
    }

    /// <summary>
    /// The `BotData` the pin's session holds for one bot, or null. `BotData` is
    /// internal to the pin's assembly, so the map is read through the
    /// non-generic interface.
    /// </summary>
    private static object NpcBotDataOf(BotManagerModule bots, UUID botId)
    {
        if (NpcPrivateField(bots, "m_bots") is not System.Collections.IDictionary map)
            throw new InvalidOperationException("the pin's bot map moved or was renamed");
        return map.Contains(botId) ? map[botId] : null;
    }

    /// <summary>One public field of a `BotData`, read by name.</summary>
    private static object NpcBotDataField(object data, string name)
    {
        if (data is null)
            throw new InvalidOperationException("the session holds no record for the bot");
        FieldInfo field = data.GetType().GetField(name);
        if (field is null)
            throw new InvalidOperationException($"the pin's BotData.{name} field moved or was renamed");
        return field.GetValue(data);
    }
}
