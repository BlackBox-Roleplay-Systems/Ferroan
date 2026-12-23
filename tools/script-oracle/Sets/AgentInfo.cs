// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// agentinfo.txt: Q483's agent-information recording (P4.G9.9), the six
// functions the row names — llGetAgentInfo, llGetAgentSize,
// llGetAgentLanguage, llGetAgentList, llIsFriend and llGetVisualParams
// (LSLSystemAPI.cs 4188-4251, 4261-4268, 4252-4259, 11657-11672, 4287-4294
// and 5048-5066 at Pin10 7dbaf74dd6) — on a scene holding the avatars the
// row's oracle names. Two sections, one harness each, the same script:
//
// - agents: the pin's FriendsModule registered on the scene (the plan's rule
//   for a row whose table names a region module), every avatar the row names,
//   and the three-parcel land channel below. The flag cases the body can
//   answer from scene state are all here: the standing avatar answers 0 (its
//   actor is forced colliding, the ground contact Ferroan's stepped frame
//   gives every grounded presence and the pin's harness, which never steps
//   physics, would not), the flying one AGENT_FLYING | AGENT_IN_AIR, the
//   ground sitter 24 — AGENT_SITTING from the SIT_GROUND_CONSTRAINED implicit
//   default plus AGENT_MOUSELOOK from the pin's stale 0x00020000 literal,
//   the bit a real ground-sit control word carries, the on-object sitter
//   AGENT_ON_OBJECT | AGENT_SITTING through the scene's own sit request, and
//   typing (512), busy (2048), walking (128), crouching (1024) and crouch
//   walking (128) from their seams below. The child
//   agent answers 0, and the three agent-list scopes answer three different
//   lists: REGION holds every non-child presence, PARCEL only the west
//   parcel's, and PARCEL_OWNER the west and middle parcels' (one owner owns
//   both, so the owner scope is wider than the parcel scope and narrower
//   than the region). An invalid scope answers the one-element
//   INVALID_SCOPE list, and the AGENT_LIST_EXCLUDENPC flag is stripped before
//   the scope is matched (the NPC is in REGION and out of REGION|EXCLUDENPC);
//   a god keeps its place in every list as the zero key.
// - nomodule: the same run with no FriendsModule on the scene, the pin's
//   `friendsModule == null` early return (LSLSystemAPI.cs 4291-4292). The two
//   sections' lines are identical: the harness holds no friend data, so the
//   registered module's empty cache answers 0 for the friend key and the
//   non-friend key exactly as the absent module does, and Ferroan — which has
//   no friends module on its frame — matches both (the stage-2 plan's rule:
//   Ferroan's answer with no module is that case until a Phase 5 row supplies
//   the module). A friend key that answers 1 needs friend data neither side
//   holds; docs/found/Q483.md records it.
//
// The ground-contact forcing above is the one seam the harness cannot avoid:
// Ferroan's frame steps physics every tick and `walk::integrate` snaps a
// grounded presence to the terrain and marks it colliding, while the pin's
// harness runs no physics step, so its BasicPhysicsActor never touches the
// ground and `IsColliding` stays false — an unforced standing avatar would
// answer AGENT_IN_AIR on the pin and 0 on Ferroan. Setting `IsColliding`
// (the public setter `Scene`'s own hack uses, ScenePresence.cs 338-343) on
// every grounded, non-sitting presence makes the pin answer the state
// Ferroan's stepped frame produces. The flying presence keeps its uncollided
// actor: the pin's flying branch is the first one taken and reads no
// collision, and Ferroan's flying presence stays above its clearance.
//
// The movement seams (typing, busy, the three movement animations) mirror the
// pin's own AgentInfoQueryTests: the state byte, the BUSY animation add, and
// the `CurrentMovementAnimation` reflection the pin's tests use for
// CROUCH/WALK/CROUCHWALK. Ferroan's replay drives
// the same answers through its own paths — the viewer state byte and control
// flags on an agent update, the animation add, the natural walk integration
// and heartbeat — and the recording's `busy-animation` line ties Ferroan's
// animation table to the pin's: the replay asserts Ferroan's BUSY id equals
// the recorded one and adds it through the frame, so a table drift reddens
// the replay even though both sides answer 2048 either way.
//
// The always-run flag has no case, and the reason is the harness's physics:
// `ScenePresence.SetAlwaysRun`'s getter reads the physics actor's flag
// whenever the actor exists (ScenePresence.cs 736-756), and the test scene's
// `BasicPhysicsActor.SetAlwaysRun` is inert — `get { return false; }
// set { return; }` (BasicPhysicsActor.cs 49-53) — so a harness presence that
// requested always-run answers 0, the same as one that never did, while the
// real modules' actors keep the flag (JoltCharacter.cs 429-433, BSCharacter.cs
// 620-624) and Ferroan's forwarded viewer request sets the body flag its
// handler reads (frame.rs's `Inbound::AlwaysRun` seat). Ferroan has no
// inert-actor layer to seat and the pin's harness cannot raise the flag, so
// the recording holds neither side of it; docs/found/Q483.md records the row.
//
// The ground sit reconciles at 24 because Ferroan's real ground-sit path
// carries both halves of it: `CONTROL_SIT_ON_GROUND` (0x00020000) sets the
// sit state and the SIT_GROUND_CONSTRAINED implicit default (the pin's own
// `SetDefaultAnimation` chain through `TrySetMovementAnimation`), and the
// control flags keep the bit the pin's stale literal tests as mouselook. The
// pin-side seam sets both halves directly — `AgentControlFlags = 0x20000`
// and `SetImplicitDefaultAnimation(groundSit, ...)` — the state the real flow
// arrives at. docs/found/Q483.md records the literals' divergence from the
// measured enum.
//
// The llGetVisualParams elements are read with llList2String, not
// llList2Integer: the pin's body appends `vp[idx]`, a boxed byte (LSLSystemAPI
// .cs 5060-5062), and Phlox's GetLSLIntegerItem answers 0 for anything that is
// not an int, a float or a string (LSLList.cs 414-435) while its
// GetLSLStringItem falls through to ToString (LSLList.cs 440-462). The text
// path therefore carries the values the pin holds; Ferroan's frame answers the
// same values as integers, which its engine's llList2String spells the same
// way. The byte boxing is the reference's own quirk, recorded here and in
// docs/found/Q483.md, not reproduced: Ferroan's list answer carries no byte
// kind.
//
// `visual_index_casts` walks the index list through every member kind a
// literal can carry: text through `Encoding.CastToInt`'s hex, decimal,
// no-match, empty and overflow shapes, floats through
// `LslConvert.FloatToInteger`'s fraction-drop and `int.MinValue` arms, and a
// vector through GetLSLIntegerItem's 0 fall-through. The pin's compiler
// takes no nested-list literal — "A list can not contain another list"
// (`Compiler/TypesVisitor.cs` 853, measured on this run) — so the
// fall-through's nested-list arm stays code-parity, and the one text shape
// the pin cannot record is a hex run with a leading space (" 0x1"), whose
// `Substring(2)` cuts into the `x` and throws the `FormatException` its
// `OverflowException`-only catch does not take; docs/found/Q483.md records
// that divergence, and Ferroan answers the digits its own scan matched.
//
// The list order is the scene graph's: GetScenePresences hands back the
// presence dictionary's values in insertion order (SceneGraph.cs 963-977), and
// the tool adds its presences in ascending agent id, so the recording's order
// is the id order. Ferroan's presence map is unordered, so its handler walks
// the presences sorted by agent id — the one order both sides can pin.
//
// The file's lines, in order: `pin`, then per section `section <name>`,
// `engine`, `script` (the SHA-256 of agentinfo.lsl), one `said <channel> <hex>`
// line per chat line in run order, `queue`, and `busy-animation <uuid>` — the
// pin's table's BUSY id the section's busy case played. agentinfo.sha256 is
// the SHA-256 of agentinfo.txt alone (Q432). agentinfo.lsl is the script: the
// exact-text F and V helpers every float row shares, the dumpS list reader,
// and one llSay per case in AgentInfoCases order; agentinfo-cases.txt is the
// case name and expression of every line, tab separated, as the scale row's
// is. The Rust compare in
// crates/ferroan-scene/src/frame/tests/agent_info_replay.rs replays the run on
// the Ferroan frame through the region start and compares every line of both
// sections.
//
// Two gates run before the script is rezzed, because the run's own failure
// ("did not say every case") carries no reason with it: the pin's compiler's
// verdict on the source, and the scene's resolution of the part the script
// rezzes into — OnRezScript looks the host up through that very lookup
// (PhloxEngine.cs 798 and 807), so a part the scene does not resolve would rez
// into nothing and say nothing either.

using OpenSim.Region.CoreModules.Avatar.Friends;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes.Animation;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AgentInfoSet : RecordingSet
    {
        public override string Name => "agentinfo";

        public override string Record(string revision, bool yengine) => RunAgentInfo(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("agentinfo.lsl", AgentInfoScript),
                ("agentinfo-cases.txt", CasesText(AgentInfoCases)),
            };
    }

    // ── The fixed ids (Q483) ─────────────────────────────────────────────────
    //
    // Pinned to values no other set uses: the harness's asset service is shared
    // by every run of one process. The avatars are added in ascending id order,
    // which is the order the agent lists answer (see the file header).

    private static readonly UUID Stand = new("00000000-0000-0000-0000-000004830001");
    private static readonly UUID Fly = new("00000000-0000-0000-0000-000004830002");
    private static readonly UUID Sit = new("00000000-0000-0000-0000-000004830003");
    private static readonly UUID West = new("00000000-0000-0000-0000-000004830004");
    private static readonly UUID Middle = new("00000000-0000-0000-0000-000004830005");
    private static readonly UUID Child = new("00000000-0000-0000-0000-000004830006");
    private static readonly UUID God = new("00000000-0000-0000-0000-000004830007");
    private static readonly UUID Npc = new("00000000-0000-0000-0000-000004830008");
    private static readonly UUID Far = new("00000000-0000-0000-0000-000004830009");
    // The flag-case avatars, past the first block: typing, busy, the three
    // movement animations and the on-object sitter. Their ids sit above the
    // first block's so the lists answer them after the first nine. The id
    // …0106 stays unused: the always-run seat it belonged to is gone and the
    // header records why.
    private static readonly UUID Typing = new("00000000-0000-0000-0000-000004830101");
    private static readonly UUID Busy = new("00000000-0000-0000-0000-000004830102");
    private static readonly UUID Walk = new("00000000-0000-0000-0000-000004830103");
    private static readonly UUID Crouch = new("00000000-0000-0000-0000-000004830104");
    private static readonly UUID CrouchWalk = new("00000000-0000-0000-0000-000004830105");
    private static readonly UUID SitObj = new("00000000-0000-0000-0000-000004830107");
    // The two friend keys and the absent key: no presence carries them, so the
    // lists never hold them and the friend answers are about the module alone.
    private static readonly UUID Friend = new("00000000-0000-0000-0000-00000483000a");
    private static readonly UUID Stranger = new("00000000-0000-0000-0000-00000483000b");
    private static readonly UUID Absent = new("00000000-0000-0000-0000-00000483000c");
    // The part the on-object sitter sits on: a plain part of its own group, so
    // the sit exercises the scene's sit request and not a sit target.
    private static readonly UUID SitterPart = new("00000000-0000-0000-0000-0000048300d0");

    // The three parcels: one owner (Ow) owns the west and the middle, a second
    // (Oz) owns the east, and the global ids differ, so the PARCEL scope
    // (GlobalID of the prim's parcel), the PARCEL_OWNER scope (OwnerID of the
    // prim's parcel) and the REGION scope answer three different lists.
    private static readonly UUID WestGlobal = new("00000000-0000-0000-0000-0000048300e1");
    private static readonly UUID MiddleGlobal = new("00000000-0000-0000-0000-0000048300e2");
    private static readonly UUID EastGlobal = new("00000000-0000-0000-0000-0000048300e3");
    private static readonly UUID WestOwner = new("00000000-0000-0000-0000-0000048300f0");
    private static readonly UUID EastOwner = new("00000000-0000-0000-0000-0000048300f1");

    // The standing avatar's appearance: a height no default answers (the login
    // path leaves 1.9 from AddToPhysicalScene's SetSize) and five visual
    // parameters, so a size or a parameter read of the wrong avatar, of the
    // default or of nothing answers different text.
    private const float StandHeight = 2.25f;
    private static readonly byte[] StandVisualParams = { 10, 20, 30, 40, 50 };

    // The scope constants (SlConst.cs 28-30) and the OpenSim EXCLUDENPC flag
    // (LSLSystemAPI.cs 11682): REGION 4, PARCEL 1, PARCEL_OWNER 2, and
    // 0x4000000 stripped before the scope is matched. An invalid scope is 3.
    private const int ScopeRegion = 4;
    private const int ScopeParcel = 1;
    private const int ScopeParcelOwner = 2;
    private const int ScopeInvalid = 3;
    private const int ExcludeNpc = 0x4000000;

    // The ground-sit control bit: the pin's stale literal it tests as
    // mouselook (LSLSystemAPI.cs 4208-4210), and the enum's SIT_ON_GROUND,
    // which is what a real ground-sit control word carries.
    private const uint SitOnGroundControl = 0x00020000;

    // ── The positions ────────────────────────────────────────────────────────
    //
    // The bands are the parcel map's four-metre cells: the west is below
    // x=100, the middle to x=199 and the east beyond. The script part stands on
    // the west, so the two parcel scopes read the west parcel's id and owner,
    // and every flag-case avatar sits on the west too. The two walking avatars
    // drift east while the script runs — Ferroan integrates their movement, the
    // pin's harness steps none — and stay far inside the band: the west
    // boundary is 70 metres beyond them and the run is seconds long.

    private static readonly Vector3 StandAt = new(64f, 64f, 30f);
    private static readonly Vector3 FlyAt = new(60f, 64f, 30f);
    private static readonly Vector3 SitAt = new(68f, 64f, 30f);
    private static readonly Vector3 WestAt = new(40f, 40f, 30f);
    private static readonly Vector3 MiddleAt = new(150f, 150f, 30f);
    private static readonly Vector3 GodAt = new(44f, 44f, 30f);
    private static readonly Vector3 AgentInfoNpcAt = new(48f, 48f, 30f);
    private static readonly Vector3 FarAgentAt = new(220f, 220f, 30f);
    private static readonly Vector3 TypingAt = new(36f, 36f, 30f);
    private static readonly Vector3 BusyAt = new(32f, 32f, 30f);
    private static readonly Vector3 WalkAt = new(20f, 36f, 30f);
    private static readonly Vector3 CrouchAt = new(24f, 32f, 30f);
    private static readonly Vector3 CrouchWalkAt = new(28f, 28f, 30f);
    private static readonly Vector3 SitObjAt = new(80f, 80f, 30f);
    private static readonly Vector3 SitterAt = new(80f, 80f, 25f);

    // ── The script ───────────────────────────────────────────────────────────

    // One case per line: the name and the expression the say concatenates. The
    // list cases read through dumpS (llList2String), the float and vector cases
    // through the shared V.
    private static readonly (string Name, string Expr)[] AgentInfoCases =
    {
        ("info_standing", "(string)llGetAgentInfo(\"" + Stand + "\")"),
        ("info_flying", "(string)llGetAgentInfo(\"" + Fly + "\")"),
        ("info_sitting", "(string)llGetAgentInfo(\"" + Sit + "\")"),
        ("info_on_object", "(string)llGetAgentInfo(\"" + SitObj + "\")"),
        ("info_typing", "(string)llGetAgentInfo(\"" + Typing + "\")"),
        ("info_busy", "(string)llGetAgentInfo(\"" + Busy + "\")"),
        ("info_walk", "(string)llGetAgentInfo(\"" + Walk + "\")"),
        ("info_crouch", "(string)llGetAgentInfo(\"" + Crouch + "\")"),
        ("info_crouchwalk", "(string)llGetAgentInfo(\"" + CrouchWalk + "\")"),
        ("info_child", "(string)llGetAgentInfo(\"" + Child + "\")"),
        ("info_absent", "(string)llGetAgentInfo(\"" + Absent + "\")"),
        ("info_unparsable", "(string)llGetAgentInfo(\"not a key\")"),
        ("size_standing", "V(llGetAgentSize(\"" + Stand + "\"))"),
        ("size_absent", "V(llGetAgentSize(\"" + Absent + "\"))"),
        ("size_unparsable", "V(llGetAgentSize(\"not a key\"))"),
        ("language_standing", "\"[\" + llGetAgentLanguage(\"" + Stand + "\") + \"]\""),
        ("language_absent", "\"[\" + llGetAgentLanguage(\"" + Absent + "\") + \"]\""),
        ("visual_standing", "dumpS(llGetVisualParams(\"" + Stand + "\", [0, 1, 2, 3, 9, 255]))"),
        ("visual_absent", "dumpS(llGetVisualParams(\"" + Absent + "\", [0]))"),
        ("visual_unparsable", "dumpS(llGetVisualParams(\"not a key\", [0]))"),
        ("visual_index_casts", "dumpS(llGetVisualParams(\"" + Stand + "\", [\"2\", \"+3\", \"0x0\", \"0X2\", \"0x\", \"-3\", \"abc\", \"\", \"99999999999\", 1.5, -0.5, 2147483648.0, <1, 2, 3>]))"),
        ("friend", "(string)llIsFriend(\"" + Friend + "\")"),
        ("friend_nx", "(string)llIsFriend(\"" + Stranger + "\")"),
        ("friend_zero", "(string)llIsFriend(\"00000000-0000-0000-0000-000000000000\")"),
        ("friend_unparsable", "(string)llIsFriend(\"not a key\")"),
        ("list_region", "dumpS(llGetAgentList(" + ScopeRegion + ", []))"),
        ("list_parcel", "dumpS(llGetAgentList(" + ScopeParcel + ", []))"),
        ("list_parcel_owner", "dumpS(llGetAgentList(" + ScopeParcelOwner + ", []))"),
        ("list_invalid", "dumpS(llGetAgentList(" + ScopeInvalid + ", []))"),
        ("list_region_excludenpc", "dumpS(llGetAgentList(" + (ScopeRegion | ExcludeNpc) + ", []))"),
        ("list_parcel_excludenpc", "dumpS(llGetAgentList(" + (ScopeParcel | ExcludeNpc) + ", []))"),
        ("list_region_options", "dumpS(llGetAgentList(" + ScopeRegion + ", [\"ignored\"]))"),
    };

    // The script: the exact-text helpers, the list reader, then one llSay line
    // per case in list order, as every said-case set builds it.
    private static string AgentInfoScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            // The loop variable is declared before its for, as every other
            // said-case set's are: Phlox's grammar takes a for-init as an
            // expression, not a declaration (grammar/LSL.g forStmt, the rule
            // the JSON set's helpers cite).
            sb.Append(
                "string dumpS(list l)\n{\n"
                + "    string s = \"\";\n"
                + "    integer n = llGetListLength(l);\n"
                + "    integer i;\n"
                + "    for (i = 0; i < n; i++)\n"
                + "    {\n"
                + "        if (i > 0) s += \"|\";\n"
                + "        s += llList2String(l, i);\n"
                + "    }\n"
                + "    return s;\n}\n\n"
            );
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in AgentInfoCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // ── The land channel ─────────────────────────────────────────────────────

    /// <summary>
    /// The recording's land channel: three parcels over the 256 m region — west
    /// (metre x below 100), middle (100 to 199) and east (200 and above) —
    /// with the global ids and owners the recording names, so the three agent
    /// list scopes answer three different lists. A position outside the region
    /// answers nothing, as Ferroan's ParcelMap.at_metres does; the bands match
    /// its four-metre cells (cell = truncated metre / 4). Every other member
    /// delegates to the harness's TestLandChannel, so the rest of the scene
    /// behaves as it did before.
    /// </summary>
    private sealed class AgentInfoLandChannel : ILandChannel
    {
        private readonly TestLandChannel _inner;
        private readonly ILandObject _west;
        private readonly ILandObject _middle;
        private readonly ILandObject _east;

        public AgentInfoLandChannel(Scene scene)
        {
            _inner = new TestLandChannel(scene);
            _west = Parcel(WestGlobal, WestOwner, scene);
            _middle = Parcel(MiddleGlobal, WestOwner, scene);
            _east = Parcel(EastGlobal, EastOwner, scene);
        }

        private static ILandObject Parcel(UUID globalId, UUID owner, Scene scene)
        {
            var obj = new LandObject(owner, false, scene);
            obj.LandData.GlobalID = globalId;
            return obj;
        }

        /// <summary>
        /// The parcel at a position, or nothing outside the region: truncate
        /// each axis to a whole metre as the pin's GetLandObject(float, float)
        /// does, then band by the four-metre cell.
        /// </summary>
        private ILandObject At(float x, float y)
        {
            if (!float.IsFinite(x) || !float.IsFinite(y))
                return null;
            int ix = (int)x;
            int iy = (int)y;
            if (ix < 0 || iy < 0 || ix >= 256 || iy >= 256)
                return null;
            int cell = ix / 4;
            return cell < 25 ? _west : cell < 50 ? _middle : _east;
        }

        public float BanLineSafeHeight => _inner.BanLineSafeHeight;
        public List<ILandObject> AllParcels() => _inner.AllParcels();
        public ILandObject GetLandObject(int x, int y) => At(x, y);
        public ILandObject GetLandObject(float x, float y) => At(x, y);
        public ILandObject GetLandObjectClippedXY(float x, float y) => _inner.GetLandObjectClippedXY(x, y);
        public ILandObject GetLandObject(Vector3 position) => At(position.X, position.Y);
        public List<ILandObject> ParcelsNearPoint(Vector3 position) => _inner.ParcelsNearPoint(position);
        public ILandObject GetLandObject(int localID) => _inner.GetLandObject(localID);
        public ILandObject GetLandObject(UUID GlobalID) => _inner.GetLandObject(GlobalID);
        public void Clear(bool setupDefaultParcel) => _inner.Clear(setupDefaultParcel);
        public bool IsForcefulBansAllowed() => _inner.IsForcefulBansAllowed();
        public void UpdateLandObject(int localID, LandData data) => _inner.UpdateLandObject(localID, data);
        public void SendParcelsOverlay(IClientAPI client) => _inner.SendParcelsOverlay(client);
        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs, UUID[] taskIDs, IClientAPI remoteClient)
            => _inner.ReturnObjectsInParcel(localID, returnType, agentIDs, taskIDs, remoteClient);
        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel)
            => _inner.setParcelObjectMaxOverride(overrideDel);
        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideDel)
            => _inner.setSimulatorObjectMaxOverride(overrideDel);
        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime)
            => _inner.SetParcelOtherCleanTime(remoteClient, localID, otherCleanTime);
        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id)
            => _inner.Join(start_x, start_y, end_x, end_y, attempting_user_id);
        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id)
            => _inner.Subdivide(start_x, start_y, end_x, end_y, attempting_user_id);
        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay)
            => _inner.sendClientInitialLandInfo(remoteClient, overlay);
        public void ClearAllEnvironments() => _inner.ClearAllEnvironments();
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The two sections: the full script on a harness with the pin's
    /// FriendsModule registered, then the same on one without it. Both harnesses
    /// hold the same scene — the two prims, the avatars and the land channel —
    /// so the sections differ in the module alone, and their lines come out
    /// identical (the empty friend cache answers what the absent module does).
    /// </summary>
    private static string RunAgentInfo(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(AgentInfoScript)));

        Line(sb, "section agents");
        using (var h = AgentInfoHarness(yengine, withFriends: true, out var part))
        {
            var (said, queue) = RunAgentInfoSection(h, part);
            WriteAgentInfoSection(sb, h, scriptHash, said, queue);
        }

        Line(sb, "section nomodule");
        using (var h = AgentInfoHarness(yengine, withFriends: false, out var barePart))
        {
            var (said, queue) = RunAgentInfoSection(h, barePart);
            WriteAgentInfoSection(sb, h, scriptHash, said, queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// One section's harness: the ChatModule that records every llSay, the
    /// three-parcel land channel, the script prim on the west parcel, the plain
    /// part the on-object sitter sits on, and the avatars in ascending id
    /// order — the standing, flying and sitting avatars the row names, the
    /// flag-case avatars (typing, busy, the three movement animations), the
    /// west, middle and east presences the scopes filter, the child
    /// agent, the god, the NPC and the far presence.
    /// <paramref name="withFriends"/> registers the pin's FriendsModule (bare:
    /// the body only asks the scene for the interface and reads its cache,
    /// which holds nothing here).
    /// </summary>
    private static SchedulerHarness AgentInfoHarness(bool yengine, bool withFriends, out SceneObjectPart part)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        h.Scene.LandChannel = new AgentInfoLandChannel(h.Scene);

        var scriptPart = AddPrim(h, Source, PrimAt, PrimName);
        // The sitting avatar's target: a plain part of its own group, as the
        // pin's SeatedAvatarLinkTests sits on, so the sit exercises the scene's
        // sit request and not a sit target.
        AddPrim(h, SitterPart, SitterAt, "Sitter");

        // Ascending id order, the order the lists answer (SceneGraph.cs 963-977).
        ScenePresence stand = AddPresence(h, Stand, StandAt);
        Require(stand.Appearance != null, "the harness presence has no appearance");
        stand.Appearance.AvatarHeight = StandHeight;
        stand.Appearance.VisualParams = (byte[])StandVisualParams.Clone();
        // The ground contact Ferroan's stepped frame gives: see the file header.
        stand.IsColliding = true;

        ScenePresence fly = AddPresence(h, Fly, FlyAt);
        // The login made its BasicActor (MakeRootAgent -> AddToPhysicalScene);
        // the flight flag rides it, and no physics step runs here, so the actor
        // stays uncollided and the flying branch is the pin's first.
        fly.Flying = true;

        ScenePresence sit = AddPresence(h, Sit, SitAt);
        // The ground sit's two halves, the state the real flow arrives at: the
        // implicit default the body compares (LSLSystemAPI.cs 4224-4226), and
        // the control bit its stale literal tests as mouselook (4208-4210) —
        // the bit a real ground-sit control word carries.
        UUID groundSit = DefaultAvatarAnimations.GetDefaultAnimation("SIT_GROUND_CONSTRAINED");
        Require(groundSit != UUID.Zero, "the pin holds no SIT_GROUND_CONSTRAINED animation");
        sit.Animator.Animations.SetImplicitDefaultAnimation(groundSit, 0, UUID.Zero);
        sit.AgentControlFlags = SitOnGroundControl;

        ScenePresence west = AddPresence(h, West, WestAt);
        west.IsColliding = true;
        ScenePresence middle = AddPresence(h, Middle, MiddleAt);
        middle.IsColliding = true;
        // The child agent: added without CompleteMovement, so it stays a child
        // (ScenePresence.cs 1185) and every scope filters it.
        SceneHelpers.AddChildScenePresence(h.Scene, Child);

        ScenePresence god = AddPresence(h, God, GodAt);
        god.IsViewerUIGod = true;
        god.IsColliding = true;

        ScenePresence npc = AddPresence(h, Npc, AgentInfoNpcAt);
        SetPresenceType(npc, PresenceType.Npc);
        npc.IsColliding = true;

        ScenePresence far = AddPresence(h, Far, FarAgentAt);
        far.IsColliding = true;

        // The flag cases, each on the seam the pin's own tests use: the state
        // byte (AgentInfoQueryTests), the BUSY animation add and the
        // CurrentMovementAnimation reflection.
        ScenePresence typing = AddPresence(h, Typing, TypingAt);
        typing.State |= (byte)OpenMetaverse.AgentState.Typing;
        typing.IsColliding = true;

        ScenePresence busy = AddPresence(h, Busy, BusyAt);
        UUID busyAnimation = DefaultAvatarAnimations.GetDefaultAnimation("BUSY");
        Require(busyAnimation != UUID.Zero, "the pin holds no BUSY animation");
        busy.Animator.AddAnimation(busyAnimation, UUID.Zero);
        busy.IsColliding = true;

        SetMovementAnimation(AddPresence(h, Walk, WalkAt), "WALK");
        SetMovementAnimation(AddPresence(h, Crouch, CrouchAt), "CROUCH");
        SetMovementAnimation(AddPresence(h, CrouchWalk, CrouchWalkAt), "CROUCHWALK");

        // The on-object sitter: the scene's own sit request, as
        // SeatedAvatarLinkTests seats its avatars, on a plain part. The sit
        // sets the ParentPart the body tests (LSLSystemAPI.cs 4230-4234).
        ScenePresence sitObj = AddPresence(h, SitObj, SitObjAt);
        sitObj.HandleAgentRequestSit(sitObj.ControllingClient, sitObj.UUID, SitterPart, Vector3.Zero);
        Require(sitObj.ParentID != 0, "the sitting avatar did not sit");

        if (withFriends)
            h.Scene.RegisterModuleInterface<IFriendsModule>(new FriendsModule());

        part = scriptPart;
        return h;
    }

    /// <summary>
    /// One prim of its own group at <paramref name="at"/>, added and resolved
    /// the way the script part's is: OnRezScript and the sit request both look
    /// the host up through the scene's part lookup, so a part the scene does
    /// not resolve would rez into nothing or refuse the sit, and the run fails
    /// here instead, naming the local id the engine would be asked for.
    /// </summary>
    private static SceneObjectPart AddPrim(
        SchedulerHarness h, UUID uuid, Vector3 at, string partName)
    {
        var prim = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = partName,
            UUID = uuid,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(prim);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require(h.Scene.GetSceneObjectPart(prim.LocalId) != null,
            "the scene does not resolve the " + partName + " part " + prim.LocalId + " after adding it");
        return prim;
    }

    /// <summary>One root presence at a position, as the shared Viewer helper does.</summary>
    private static ScenePresence AddPresence(SchedulerHarness h, UUID id, Vector3 at)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, id);
        sp.AbsolutePosition = at;
        if (Vector3.Distance(sp.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException("presence " + id + " is at " + sp.AbsolutePosition + ", not " + at);
        return sp;
    }

    /// <summary>
    /// The presence type through the property's private setter (ScenePresence.cs
    /// 130-139), the seam ApiCallRig.SetPrivate uses: the setter is what sets
    /// IsNPC, and the harness has no NPC module to create one through.
    /// </summary>
    private static void SetPresenceType(ScenePresence sp, PresenceType type)
    {
        var property = typeof(ScenePresence).GetProperty(
            "PresenceType", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
        Require(property != null, "ScenePresence has no PresenceType property");
        property.SetValue(sp, type);
    }

    /// <summary>
    /// The movement animation through the property's private setter on the
    /// presence's animator (`ScenePresenceAnimator.CurrentMovementAnimation`,
    /// `ScenePresenceAnimator.cs` 53), the seam the pin's own
    /// `AgentInfoQueryTests` use via `ApiCallRig.SetPrivate(sp.Animator, ...)`
    /// for CROUCH/WALK/CROUCHWALK: the body compares `CurrentMovementAnimation`'s
    /// name (LSLSystemAPI.cs 4221-4223), and the harness runs no animator
    /// heartbeat that would set one from control flags.
    /// </summary>
    private static void SetMovementAnimation(ScenePresence sp, string movement)
    {
        var property = typeof(ScenePresenceAnimator).GetProperty(
            "CurrentMovementAnimation", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
        Require(property != null, "ScenePresenceAnimator has no CurrentMovementAnimation property");
        property.SetValue(sp.Animator, movement);
        sp.IsColliding = true;
    }

    /// <summary>
    /// One section's run: rez the script into the prim, pump until it said every
    /// case and waits, and record the lines and the queue. The run fails loudly
    /// unless the script settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunAgentInfoSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        // The pin's compiler's verdict first. A script it refuses never loads,
        // and the run's own failure ("did not say every case") carries no
        // reason with it, so the recording says here what the compiler said.
        var compiled = PhloxCompiler.Compile(AgentInfoScript);
        Require(!compiled.HasErrors(),
            "the agent-info script does not compile: " + string.Join("; ", compiled.Errors));
        UUID item = h.RezScriptInto(part, AgentInfoScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count >= AgentInfoCases.Length && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException("the agent-info script did not say every case: " + h.Diagnose(item));
        }
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the agent-info script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != AgentInfoCases.Length)
            throw new InvalidOperationException(
                $"the agent-info run said {h.SaidOn.Count} lines, not {AgentInfoCases.Length}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's lines: the engine, the script hash, every say, the queue and the BUSY id.</summary>
    private static void WriteAgentInfoSection(
        StringBuilder sb, SchedulerHarness h, string scriptHash,
        List<(int Channel, string Message)> said, int queue)
    {
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + scriptHash);
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the agent-info script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + queue);
        // The pin's table's BUSY id the busy case played, so the replay can
        // tie Ferroan's animation table to it (see the file header).
        Line(sb, "busy-animation " + DefaultAvatarAnimations.GetDefaultAnimation("BUSY"));
    }
}