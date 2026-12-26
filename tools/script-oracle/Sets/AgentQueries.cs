// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// agent-queries.txt: Q562's five scene-reading P4.G27.6 calls — iwIsPlusUser,
// iwActiveGroup, iwAvatarOnLink, iwGetAppearanceParam and iwGetAgentList —
// recorded on the pin's Phlox engine at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a. The five bodies are
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 5037-5047
// (iwGetAppearanceParam), 5067 (iwIsPlusUser), 5068-5079 (iwActiveGroup),
// 5080-5089 (iwAvatarOnLink) and 11713-11740 (iwGetAgentList), with the scope
// predicate `AgentListScope` 11680-11704, the per-agent values `AvatarDetails`
// 11492-11542 and the link-number walk `GetLinkParts` 7050-7080.
//
// Four sections, each on its own harness and its own pinned ids, and every
// section carries the row's three stances — a **present** avatar, an **absent**
// one and a **bot** — over the calls that can answer them:
//
//   present  one root resident with five visual parameters and the script's own
//            prim, and no other presence. Every one of the five calls is asked
//            of the resident and of a key the scene never placed, and two of
//            them (iwActiveGroup, iwGetAppearanceParam) of a key that is not a
//            key at all, which is the TryParse refusal both bodies open with.
//            The resident's ActiveGroupId is whatever the harness's own client
//            holds, so the group cases answer the zero key or not and the
//            recording says which; the prim's group is asked too, because
//            5075-5077's second leg is a part and not a presence and the row's
//            `iwAvatarOnLink` sibling reads the same part. The agent list is
//            asked over the region scope with no parameters, with two
//            parameters that answer text, with a parameter that is not an
//            integer at all (11496's `Convert.ToInt32` throws, the element is
//            skipped, and the answer carries only the parameters that parsed), with
//            the OpenSim-only EXCLUDENPC flag set over a region with no NPC in
//            it, and with the two scopes that are neither 1, 2 nor 4 after the
//            flag is stripped (11716's one-element INVALID_SCOPE list).
//   bot      the same resident plus one real bot, made the way the pin makes
//            one: `BotManager` and `NPCModule` through
//            `SceneHelpers.SetupSceneModules` and `BotManager.RespawnBot`
//            (`BotManager.cs` 454-471), which brings the bot back under the
//            pinned key the recording names. The resident and the prim are
//            seated before the bot and not after, so the presence dictionary's
//            insertion order is the order the ids ascend in and the list the
//            pin walks is the list Ferroan's sorted walk answers. This is the
//            section the row's bot clause is about, and it is also the only one
//            whose agent list can tell the two halves of the EXCLUDENPC flag
//            apart — the strip at 11684 and the test at 11698: with the flag the
//            bot is gone and without it the bot is listed, so the bit is
//            witnessed rather than assumed. The bot's appearance is the ladder's
//            last rung, because its owner is a key the scene holds no presence
//            for (511) and the harness registers no avatar service (518-524), so
//            `new AvatarAppearance()` at 526 gives it the 218-byte
//            `SetDefaultParams` array of `AvatarAppearance.cs` 352-355 whose
//            first byte is 33 — and iwGetAppearanceParam's three answers here
//            are the bot's own and not the resident's five.
//   sitting  a linkset of a root and one child with an avatar seated on the
//            child, and the script rezzed into the root. This is the whole of
//            iwAvatarOnLink's branch table (7050-7080): LINK_SET (-1) walks the
//            parts in link order and answers the first sitter it finds, which
//            is the child's; LINK_ALL_OTHERS (-2) and LINK_ALL_CHILDREN (-3)
//            reach the child alone; LINK_THIS (-4), LINK_ROOT (1) and 0 reach
//            the root, which holds nobody, and answer the zero key; and 3, 99
//            and -99 select nothing — the first two are past the prim count and
//            the last is an unknown negative, both refused by the default arm's
//            `linknumber > 1` (7073) — so the zero key answers again. The five
//            constants are the pin's own
//            (`SlConst.cs` 134-138), which are not Second Life's: LINK_SET is
//            -1 here and -3 there. The seated avatar comes in through the
//            harness's `AddScenePresence`, whose `GenerateAgentData` builds a
//            `new AvatarAppearance()` too, so the section's one
//            iwGetAppearanceParam case answers the same 218 as the bot's and is
//            a second witness to the same default rather than a copy of it.
//   scopes   three parcels over the 256 m region through a land channel of the
//            set's own, with the west and the middle owned by one key and the
//            east by another, so PARCEL (1) and PARCEL_OWNER (2) answer two
//            different lists from one rig: the script's prim stands on the west,
//            so 11691-11693 resolves the parcel id and the parcel owner to the
//            same parcel, an avatar on the middle is inside the owner's land and
//            outside the parcel's, and an avatar on the east is in neither. The
//            section also holds the three presences the filters drop — a child
//            agent (11697), a viewer UI god (11727) and an NPC (11698, under
//            the flag alone) — and asks the box four ways: holding the west band
//            and the NPC standing in it, holding the east band alone, one corner
//            zero (11723's `useBBox` is false, so no box applies at all) and the
//            two corners the other way round (11721-11722's `InRange` takes the
//            min and the max, so a reversed box is the same box). None of the
//            four answers an empty list, the region scope leaving four presences
//            and every box here holding at least one, which is what the second
//            case's own recorded name overstates. Every
//            corner's z in all of them is 0.0, which 11721's `InRange` reads as
//            "any value on this axis", so the boxes are horizontal and separate
//            the presences by x and y alone. The height is left out because the
//            two rigs do not hold the same one: this file's `AgentQueries*At`
//            constants put every avatar at z 30 and the harness requires that
//            read back, while Ferroan's stand-in steps every presence that holds
//            an actor and `walk::integrate` snaps a grounded one down to the
//            terrain, so a box that turned on z would record that gap and not a
//            property of 11721-11723. `docs/found/Q562.md` holds the measurement.
//
// The presence order is the insertion order and the ids ascend with it. 11725
// walks `World.GetScenePresences()`, which is `Scene.cs` 5778-5782 into
// `SceneGraph.GetScenePresences` (963-988): the list it hands back is cached at
// 975 from `m_scenePresenceMap.Values` (70) and dropped on every add (745) and
// every remove (780), so for as long as a section removes nothing it re-enumerates
// a plain `Dictionary<UUID, ScenePresence>` in insertion order. Ferroan's map
// carries no arrival sequence and its handler walks the keys sorted by agent id;
// the two agree only when the pin seated them in that order, which is the same
// choice `agentinfo.txt` records and for the same reason, and
// `docs/found/Q483.md` holds the divergence a live region with out-of-order
// arrivals would show.
//
// What no section carries is named in `docs/found/Q562.md` and not left silent:
// `sp.IsDeleted` (11697) has no Ferroan counterpart, so a deleted presence is a
// case neither side can be asked; `iwGetAgentList`'s OBJECT_POS and OBJECT_ROT
// parameters answer vectors and rotations, which cross as the float and
// rotation text `agentinfo.txt` already records and which would add a float
// formatting question to a set about five ints; and the four calls the row
// leaves — iwAvatarName2Key, iwGetAgentData, iwRequestAnimationData and
// iwDetectedBot — are not asked here at all, each for a measured reason in that
// file.
//
// The lines read: `pin`, then per section `section <name>`, `engine <name>`,
// `script <sha256>` (the SHA-256 of that section's own script text, so the four
// sections' scripts are each pinned and a mistranscribed constant cannot hide
// behind another's), one `said <channel> <hex>` per line the scripts said (the
// message's UTF-8 bytes in lowercase hex, so an empty list answer is the case
// name, a `20` space byte and `5b 5d`, the two brackets of an empty dump), and
// `queue`. Every say is on channel 0: no case in this set raises a refusal that
// shouts, and the pump fails the run on one that does.
//
// The four sections' scripts are four input files, `agent-queries-present.lsl`,
// `agent-queries-bot.lsl`, `agent-queries-sitting.lsl` and
// `agent-queries-scopes.lsl`, one per section and none combined, because each
// section's `script <sha256>` line is the hash of that whole file and the replay
// beside it hashes the file it reads: a combined file would leave the replay to
// re-derive the split before it could check the binding, and a split rule the
// test invents is a second copy of this one to drift from. Q462's `environment`
// set, whose seven sections are seven runs of seven scripts, declares its seven
// the same way. `agent-queries-cases.txt` carries every case's name, section and
// expression, all five files built from the one case table below, so none of the
// five can drift from the others.

using OpenSim.Region.CoreModules.Avatar.Attachments;
using OpenSim.Region.CoreModules.Avatar.AvatarFactory;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.OptionalModules.World.NPC;
using BotManagerModule = OpenSim.Region.OptionalModules.World.NPC.BotManager;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class AgentQueriesSet : RecordingSet
    {
        public override string Name => "agent-queries";

        public override string Record(string revision, bool yengine) =>
            RunAgentQueries(revision, yengine);

        // One .lsl per section, in the order the sections run, then the case list.
        public override IEnumerable<(string Name, string Text)> Inputs =>
            AgentQueriesSections
                .Select(section => ("agent-queries-" + section + ".lsl", AgentQueriesScript(section)))
                .Append(("agent-queries-cases.txt", AgentQueriesCasesText()));
    }

    // ── The pinned ids, words and places ────────────────────────────────────

    /// <summary>
    /// Every key this set names, drawn from the row's own block and used by no
    /// other set. The avatars' keys ascend with the order their sections insert
    /// them, which is the order the agent list answers (see the file header).
    /// </summary>
    private static readonly UUID AgentQueriesResident =
        new("00000000-0000-0000-0000-000005620001");
    private static readonly UUID AgentQueriesAbsent =
        new("00000000-0000-0000-0000-000005620002");
    private static readonly UUID AgentQueriesBot =
        new("00000000-0000-0000-0000-000005620003");
    private static readonly UUID AgentQueriesSitter =
        new("00000000-0000-0000-0000-000005620009");
    private static readonly UUID AgentQueriesWest =
        new("00000000-0000-0000-0000-00000562000a");
    private static readonly UUID AgentQueriesMiddle =
        new("00000000-0000-0000-0000-00000562000b");
    private static readonly UUID AgentQueriesEast =
        new("00000000-0000-0000-0000-00000562000c");
    private static readonly UUID AgentQueriesGod =
        new("00000000-0000-0000-0000-00000562000d");
    private static readonly UUID AgentQueriesNpc =
        new("00000000-0000-0000-0000-00000562000e");
    private static readonly UUID AgentQueriesChildAgent =
        new("00000000-0000-0000-0000-00000562000f");

    /// <summary>The two keys and the two group keys the group cases ask with,
    /// and the three parcel ids and owners the scope section's land channel
    /// holds. The west and the middle share an owner, which is what tells
    /// PARCEL from PARCEL_OWNER.</summary>
    private const string AgentQueriesZeroKey = "00000000-0000-0000-0000-000000000000";
    private const string AgentQueriesNotAKey = "not a key";

    private static readonly UUID AgentQueriesGroupA =
        new("00000000-0000-0000-0000-000005620004");
    private static readonly UUID AgentQueriesGroupB =
        new("00000000-0000-0000-0000-000005620005");
    private static readonly UUID AgentQueriesPrim =
        new("00000000-0000-0000-0000-000005620006");
    private static readonly UUID AgentQueriesSeatPart =
        new("00000000-0000-0000-0000-000005620007");
    private static readonly UUID AgentQueriesWestGlobal =
        new("00000000-0000-0000-0000-000005620101");
    private static readonly UUID AgentQueriesMiddleGlobal =
        new("00000000-0000-0000-0000-000005620102");
    private static readonly UUID AgentQueriesEastGlobal =
        new("00000000-0000-0000-0000-000005620103");
    private static readonly UUID AgentQueriesWestOwner =
        new("00000000-0000-0000-0000-000005620104");
    private static readonly UUID AgentQueriesEastOwner =
        new("00000000-0000-0000-0000-000005620105");

    private const string AgentQueriesResidentFirst = "Q Fifty";
    private const string AgentQueriesResidentLast = "SixtyTwo";
    private const string AgentQueriesBotFirst = "Test";
    private const string AgentQueriesBotLast = "Bot";
    private const string AgentQueriesPrimName = "AgentQueriesPrim";
    private const string AgentQueriesSeatName = "AgentQueriesSeat";

    /// <summary>The resident's five visual parameters, every one of them
    /// distinct and none of them a default, so a read of the wrong index, of
    /// the wrong avatar, of the count instead of an element or of nothing
    /// answers different text.</summary>
    private static readonly byte[] AgentQueriesVisualParams = { 11, 22, 33, 44, 55 };

    // The places. The prim stands on the west parcel in every section, and the
    // three scope-section avatars stand in the three bands the land channel
    // answers: below x=100 is the west, 100 to 199 the middle and 200 and above
    // the east, on the four-metre cell the pin's own banding uses.
    private static readonly Vector3 AgentQueriesPrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 AgentQueriesResidentAt = new(64f, 64f, 30f);
    private static readonly Vector3 AgentQueriesBotAt = new(100f, 100f, 30f);
    private static readonly Vector3 AgentQueriesSeatAt = new(80f, 80f, 23f);
    private static readonly Vector3 AgentQueriesSitterAt = new(80f, 80f, 28f);
    private static readonly Vector3 AgentQueriesWestAt = new(40f, 40f, 30f);
    private static readonly Vector3 AgentQueriesMiddleAt = new(150f, 150f, 30f);
    private static readonly Vector3 AgentQueriesEastAt = new(220f, 220f, 30f);
    private static readonly Vector3 AgentQueriesGodAt = new(44f, 44f, 30f);
    private static readonly Vector3 AgentQueriesNpcAt = new(48f, 48f, 30f);
    private static readonly Vector3 AgentQueriesChildAgentAt = new(30f, 30f, 30f);

    /// <summary>The three agent-list scopes and the OpenSim-only flag that
    /// strips off before the comparison (`LSLSystemAPI.cs` 11682-11686). LSL has
    /// no constants for them, so the expressions carry the numbers.</summary>
    private const int AgentQueriesScopeParcel = 1;
    private const int AgentQueriesScopeParcelOwner = 2;
    private const int AgentQueriesScopeRegion = 4;
    private const int AgentQueriesExcludeNpc = 0x0400_0000;

    // ── The cases ───────────────────────────────────────────────────────────

    /// <summary>One case: the section it runs in, the name its line opens with
    /// and the LSL expression, already wrapped in the cast or the dump its answer
    /// needs.</summary>
    private sealed record AgentQueriesCase(string Section, string Name, string Expr);

    private static AgentQueriesCase AgentQ(string section, string name, string expr) =>
        new(section, name, expr);

    /// <summary>One scalar answer, cast so the recording carries its text and not
    /// LSL's own conversion of a key or an integer.</summary>
    private static string AgentQScalar(string expr) => "(string)" + expr;

    private static readonly AgentQueriesCase[] AgentQueriesPresentCases =
    {
        // iwIsPlusUser: 5067's whole body is `return 0`, so all four answer 0 and
        // the four are recorded to say that the constant is the answer and not a
        // refusal that happens to look like one.
        AgentQ("present", "plus_present", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesResident}\")")),
        AgentQ("present", "plus_absent", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesAbsent}\")")),
        AgentQ("present", "plus_zero", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesZeroKey}\")")),
        AgentQ("present", "plus_malformed", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesNotAKey}\")")),
        // iwActiveGroup: the presence leg (5072-5074), the part leg (5075-5077)
        // and the two TryParse refusals that answer 0 before either is reached
        // (5070-5071).
        AgentQ("present", "group_resident_a", AgentQScalar($"iwActiveGroup(\"{AgentQueriesResident}\", \"{AgentQueriesGroupA}\")")),
        AgentQ("present", "group_resident_b", AgentQScalar($"iwActiveGroup(\"{AgentQueriesResident}\", \"{AgentQueriesGroupB}\")")),
        AgentQ("present", "group_resident_zero", AgentQScalar($"iwActiveGroup(\"{AgentQueriesResident}\", \"{AgentQueriesZeroKey}\")")),
        AgentQ("present", "group_absent_a", AgentQScalar($"iwActiveGroup(\"{AgentQueriesAbsent}\", \"{AgentQueriesGroupA}\")")),
        AgentQ("present", "group_malformed_target", AgentQScalar($"iwActiveGroup(\"{AgentQueriesNotAKey}\", \"{AgentQueriesGroupA}\")")),
        AgentQ("present", "group_malformed_group", AgentQScalar($"iwActiveGroup(\"{AgentQueriesResident}\", \"{AgentQueriesNotAKey}\")")),
        AgentQ("present", "group_prim_zero", AgentQScalar($"iwActiveGroup(\"{AgentQueriesPrim}\", \"{AgentQueriesZeroKey}\")")),
        AgentQ("present", "group_prim_a", AgentQScalar($"iwActiveGroup(\"{AgentQueriesPrim}\", \"{AgentQueriesGroupA}\")")),
        // iwAvatarOnLink with nobody seated: the zero key, three times over, from
        // three branches that all reach the same `return` (5088).
        AgentQ("present", "onlink_root_empty", AgentQScalar("iwAvatarOnLink(1)")),
        AgentQ("present", "onlink_zero_empty", AgentQScalar("iwAvatarOnLink(0)")),
        AgentQ("present", "onlink_past_empty", AgentQScalar("iwAvatarOnLink(3)")),
        // iwGetAppearanceParam: the count (5044), two elements, one index past
        // the end and one below it (5045), and the two refusals — the TryParse at
        // 5040 and the missing presence at 5042.
        AgentQ("present", "appearance_count", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesResident}\", -1)")),
        AgentQ("present", "appearance_first", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesResident}\", 0)")),
        AgentQ("present", "appearance_last", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesResident}\", 4)")),
        AgentQ("present", "appearance_past_end", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesResident}\", 5)")),
        AgentQ("present", "appearance_below", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesResident}\", -2)")),
        AgentQ("present", "appearance_absent", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesAbsent}\", -1)")),
        AgentQ("present", "appearance_malformed", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesNotAKey}\", -1)")),
        // iwGetAgentList over the region scope, which holds the resident alone.
        AgentQ("present", "list_region", "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("present", "list_region_details",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, [OBJECT_NAME, OBJECT_OWNER]))"),
        AgentQ("present", "list_region_unparsable_param",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, [\"no\", OBJECT_NAME]))"),
        // 11736 branches on the parameter list's own `Length` and not on the
        // count `Convert.ToInt32` leaves behind, and `AvatarDetails` skips every
        // element it cannot convert (11496), so a list whose elements all refuse
        // conversion takes the details arm and adds no entry at all: the agent
        // drops out of the answer and the answer is the empty list. The case
        // above mixes a refused element with a converted one and so cannot see
        // the difference between the two reads of `Length`.
        AgentQ("present", "list_region_all_unparsable_params",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, [\"no\", \"" + AgentQueriesNotAKey + "\"]))"),
        AgentQ("present", "list_region_excludenpc",
            "dump(iwGetAgentList(" + (AgentQueriesScopeRegion + AgentQueriesExcludeNpc) + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("present", "list_invalid_scope_zero",
            "dump(iwGetAgentList(0, ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("present", "list_invalid_scope_three",
            "dump(iwGetAgentList(3, ZERO_VECTOR, ZERO_VECTOR, []))"),
    };

    private static readonly AgentQueriesCase[] AgentQueriesBotCases =
    {
        // The bot asked of all five calls. Its appearance is the one the bot
        // manager gives it, so the three parameter answers are the bot's own.
        AgentQ("bot", "bot_plus", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesBot}\")")),
        AgentQ("bot", "bot_group_a", AgentQScalar($"iwActiveGroup(\"{AgentQueriesBot}\", \"{AgentQueriesGroupA}\")")),
        AgentQ("bot", "bot_group_zero", AgentQScalar($"iwActiveGroup(\"{AgentQueriesBot}\", \"{AgentQueriesZeroKey}\")")),
        AgentQ("bot", "bot_onlink_root", AgentQScalar("iwAvatarOnLink(1)")),
        AgentQ("bot", "bot_appearance_count", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesBot}\", -1)")),
        AgentQ("bot", "bot_appearance_first", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesBot}\", 0)")),
        AgentQ("bot", "bot_appearance_past", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesBot}\", 999)")),
        AgentQ("bot", "bot_appearance_absent", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesAbsent}\", -1)")),
        // The two halves of the `noNpc` flag — the strip at 11684 and the test at
        // 11698 — over a list that holds both the resident and the bot: with the
        // flag the bot is gone, without it the bot is there, and the order is the
        // pin's insertion order in both, which ascends with the ids because the
        // resident is seated before the bot.
        AgentQ("bot", "list_region", "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("bot", "list_region_excludenpc",
            "dump(iwGetAgentList(" + (AgentQueriesScopeRegion + AgentQueriesExcludeNpc) + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("bot", "list_region_details",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, [OBJECT_NAME, OBJECT_OWNER]))"),
        // Two boxes, one per avatar: each answers the one inside it, which is the
        // row's box clause over two presences rather than over one. Both are
        // horizontal — every corner's z is 0.0 — for the reason the file header
        // gives, and the bot is the reason it matters here: it holds an actor
        // through the create the pin's bot manager reaches, so the height it
        // answers at is Ferroan's snapped one and not the 30 this file assigns.
        AgentQ("bot", "list_box_resident",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", <60.0, 60.0, 0.0>, <70.0, 70.0, 0.0>, []))"),
        AgentQ("bot", "list_box_bot",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", <95.0, 95.0, 0.0>, <105.0, 105.0, 0.0>, []))"),
    };

    private static readonly AgentQueriesCase[] AgentQueriesSittingCases =
    {
        // The five link-number branches and the two past the prim count, over a
        // root that holds nobody and a child that holds the sitter.
        AgentQ("sitting", "onlink_set", AgentQScalar("iwAvatarOnLink(-1)")),
        AgentQ("sitting", "onlink_all_others", AgentQScalar("iwAvatarOnLink(-2)")),
        AgentQ("sitting", "onlink_all_children", AgentQScalar("iwAvatarOnLink(-3)")),
        AgentQ("sitting", "onlink_this", AgentQScalar("iwAvatarOnLink(-4)")),
        AgentQ("sitting", "onlink_root", AgentQScalar("iwAvatarOnLink(1)")),
        AgentQ("sitting", "onlink_zero", AgentQScalar("iwAvatarOnLink(0)")),
        AgentQ("sitting", "onlink_child", AgentQScalar("iwAvatarOnLink(2)")),
        AgentQ("sitting", "onlink_third", AgentQScalar("iwAvatarOnLink(3)")),
        AgentQ("sitting", "onlink_past", AgentQScalar("iwAvatarOnLink(99)")),
        // An unknown negative number selects nothing from the same default arm:
        // `linknumber > 1` is false, so no part is yielded (7072-7078) and the
        // zero key answers again.
        AgentQ("sitting", "onlink_unknown_negative", AgentQScalar("iwAvatarOnLink(-99)")),
        // The seated avatar is a presence like any other, so the other four calls
        // answer of it too: the appearance the harness gives it and the group its
        // client holds.
        AgentQ("sitting", "sitter_appearance_count", AgentQScalar($"iwGetAppearanceParam(\"{AgentQueriesSitter}\", -1)")),
        AgentQ("sitting", "sitter_group_zero", AgentQScalar($"iwActiveGroup(\"{AgentQueriesSitter}\", \"{AgentQueriesZeroKey}\")")),
        AgentQ("sitting", "sitter_plus", AgentQScalar($"iwIsPlusUser(\"{AgentQueriesSitter}\")")),
        AgentQ("sitting", "list_region", "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
    };

    private static readonly AgentQueriesCase[] AgentQueriesScopesCases =
    {
        // The three scopes over one rig. PARCEL and PARCEL_OWNER answer different
        // lists because the script's prim stands on the west, whose owner also
        // owns the middle, and the middle's avatar is inside the owner's land and
        // outside the parcel's.
        AgentQ("scopes", "list_region", "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("scopes", "list_parcel", "dump(iwGetAgentList(" + AgentQueriesScopeParcel + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("scopes", "list_parcel_owner", "dump(iwGetAgentList(" + AgentQueriesScopeParcelOwner + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        // The flag over the two parcel scopes, which is where the NPC stands: it
        // is on the west, so both lists lose it and only the flag says so.
        AgentQ("scopes", "list_parcel_excludenpc",
            "dump(iwGetAgentList(" + (AgentQueriesScopeParcel + AgentQueriesExcludeNpc) + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        AgentQ("scopes", "list_parcel_owner_excludenpc",
            "dump(iwGetAgentList(" + (AgentQueriesScopeParcelOwner + AgentQueriesExcludeNpc) + ", ZERO_VECTOR, ZERO_VECTOR, []))"),
        // The box four ways. The first holds the west band and the NPC standing in
        // it; the second — whose recorded name says `outside` — holds the east band
        // alone and no other presence, because the region scope leaves four
        // presences and no box here excludes all of them, so that name is read as
        // outside the west and middle bands and not as an empty answer; the third
        // has one corner zero so no box applies at all, and the fourth has the two
        // corners the other way round. All four are horizontal, every corner's z
        // being 0.0, for the reason the file header gives; the NPC in the west band
        // is the one this section would lose to it, since the create that makes an
        // NPC gives it the actor Ferroan's stand-in then snaps to the terrain.
        AgentQ("scopes", "list_box_inside",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", <35.0, 35.0, 0.0>, <55.0, 55.0, 0.0>, []))"),
        AgentQ("scopes", "list_box_outside",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", <200.0, 200.0, 0.0>, <230.0, 230.0, 0.0>, []))"),
        AgentQ("scopes", "list_box_one_corner_zero",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", ZERO_VECTOR, <230.0, 230.0, 0.0>, []))"),
        AgentQ("scopes", "list_box_reversed",
            "dump(iwGetAgentList(" + AgentQueriesScopeRegion + ", <55.0, 55.0, 0.0>, <35.0, 35.0, 0.0>, []))"),
        // A scope that is neither 1, 2 nor 4 answers INVALID_SCOPE whatever the
        // box and the parameters are, because 11685-11686 return null before
        // either is read. The box carried here is the horizontal one above, so
        // the answer says the refusal came before it was read.
        AgentQ("scopes", "list_invalid_scope_six",
            "dump(iwGetAgentList(6, <35.0, 35.0, 0.0>, <55.0, 55.0, 0.0>, [OBJECT_NAME]))"),
    };

    private static AgentQueriesCase[] AgentQueriesCasesIn(string section) =>
        (section switch
        {
            "present" => AgentQueriesPresentCases,
            "bot" => AgentQueriesBotCases,
            "sitting" => AgentQueriesSittingCases,
            "scopes" => AgentQueriesScopesCases,
            _ => throw new InvalidOperationException("no agent-queries section is named " + section),
        }).Where(c => c.Section == section).ToArray();

    private static readonly string[] AgentQueriesSections = { "present", "bot", "sitting", "scopes" };

    /// <summary>Every case of the set, in the order the sections run them: the
    /// table order inside each section, and the sections in the order above.</summary>
    private static AgentQueriesCase[] AgentQueriesAllCases() =>
        AgentQueriesSections.SelectMany(AgentQueriesCasesIn).ToArray();

    // ── The scripts ─────────────────────────────────────────────────────────

    /// <summary>One list as the script says it: every element in order, pipe
    /// separated, inside brackets so an empty answer is visible and cannot be
    /// mistaken for a line that never came. Each element goes through the
    /// engine's own string cast, so the two text parameters of
    /// `AvatarDetails` record as the name and the key beside them.</summary>
    private const string AgentQueriesDumpHelper =
        "string dump(list l)\n{\n    return \"[\" + llDumpList2String(l, \"|\") + \"]\";\n}\n\n";

    /// <summary>One section's whole script text — the file
    /// `agent-queries-&lt;section&gt;.lsl` and the text its `script` line hashes:
    /// the dump helper and then one `state_entry` line per case, in the case
    /// table's order, so the recording's order is the table's order and not the
    /// order two cases happened to run in.</summary>
    private static string AgentQueriesScript(string section)
    {
        var sb = new StringBuilder();
        sb.Append(AgentQueriesDumpHelper);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (AgentQueriesCase call in AgentQueriesCasesIn(section))
        {
            sb.Append("        llSay(0, \"").Append(call.Name).Append(" \" + ")
                .Append(call.Expr).Append(");\n");
        }

        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>agent-queries-cases.txt: one tab-separated line per case,
    /// `name, section, expr`, built from the same table the scripts are.</summary>
    private static string AgentQueriesCasesText()
    {
        var sb = new StringBuilder();
        foreach (AgentQueriesCase call in AgentQueriesAllCases())
            Line(sb, call.Name + "\t" + call.Section + "\t" + call.Expr);
        return sb.ToString();
    }

    // ── The harness and the scene ───────────────────────────────────────────

    /// <summary>The harness a section without a bot runs on: the chat module
    /// wired, so an `llSay` is heard, and nothing else, because four of the five
    /// bodies read the scene and no service.</summary>
    private static SchedulerHarness AgentQueriesHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The bot section's config: the NPC module enabled and the
    /// inventory access module named the way `BasicInventoryAccessModule
    /// .Initialise` (`InventoryAccessModule.cs` 76-91) gates on, which is what
    /// the bot manager's own setup needs.</summary>
    private static void AgentQueriesBotConfig(IConfigSource cfg)
    {
        cfg.AddConfig("NPC").Set("Enabled", "true");
        cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        cfg.AddConfig("Chat");
    }

    /// <summary>One prim in a group of its own at a place, the shape every
    /// section's script part is: the pinned key, the shared owner and a position
    /// the scene resolves before the rez reads its host through. The group is
    /// returned as well as the part because the sitting section links two of
    /// them into one linkset, and a link takes groups
    /// (<c>SceneObjectGroup.LinkToGroup</c>, SceneObjectGroup.cs 4257).</summary>
    private static SceneObjectGroup AgentQueriesAddPrimGroup(
        SchedulerHarness h, UUID uuid, Vector3 at, string name)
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
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the " + name + " part " + part.LocalId + " after adding it");
        Require(part.UUID == uuid, "the " + name + " part is " + part.UUID + ", not the pinned " + uuid);
        return group;
    }

    private static SceneObjectPart AgentQueriesAddPrim(
        SchedulerHarness h, UUID uuid, Vector3 at, string name) =>
        AgentQueriesAddPrimGroup(h, uuid, at, name).RootPart;

    /// <summary>One root presence from a pinned key and two pinned words, at a
    /// place, with the scene's own assertion that it stayed there.</summary>
    private static ScenePresence AgentQueriesAddAvatar(
        SchedulerHarness h, UUID id, string first, string last, Vector3 at)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddScenePresence(h.Scene, data);
        presence.AbsolutePosition = at;
        Require(presence.UUID == id, "the presence is " + presence.UUID + ", not the pinned " + id);
        Require(h.Scene.GetScenePresence(id) != null, "the scene does not resolve the presence " + id);
        Require(!presence.IsChildAgent, "the presence " + id + " is a child agent");
        Require(presence.Name == first + " " + last,
            "the presence is named '" + presence.Name + "', not " + first + " " + last);
        if (Vector3.Distance(presence.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException(
                "presence " + id + " is at " + presence.AbsolutePosition + ", not " + at);
        return presence;
    }

    /// <summary>The resident with its five visual parameters, the appearance the
    /// three iwGetAppearanceParam cases read.</summary>
    private static ScenePresence AgentQueriesAddResident(SchedulerHarness h)
    {
        ScenePresence resident = AgentQueriesAddAvatar(
            h, AgentQueriesResident, AgentQueriesResidentFirst, AgentQueriesResidentLast,
            AgentQueriesResidentAt);
        Require(resident.Appearance != null, "the resident's presence has no appearance");
        resident.Appearance.VisualParams = (byte[])AgentQueriesVisualParams.Clone();
        Require(resident.Appearance.VisualParams.Length == AgentQueriesVisualParams.Length,
            "the resident's visual parameters read back as "
                + resident.Appearance.VisualParams.Length + ", not " + AgentQueriesVisualParams.Length);
        return resident;
    }

    /// <summary>A CHILD agent at a place, from the same pinned circuit data as a
    /// root agent with `acd.child` set (SceneHelpers.cs 591-598) and introduced
    /// without `CompleteMovement`, so the presence keeps the constructor's
    /// `IsChildAgent` — the shape `AgentData.cs` 464-477 adds and the one 11697's
    /// `sp.IsChildAgent` filter reads. The section's box cases put it below the
    /// west band's lower corner, so it is filtered by the child test and never
    /// reaches the box.</summary>
    private static ScenePresence AgentQueriesAddChildAvatar(
        SchedulerHarness h, UUID id, string first, string last, Vector3 at)
    {
        var data = SceneHelpers.GenerateAgentData(id);
        data.firstname = first;
        data.lastname = last;
        var presence = SceneHelpers.AddChildScenePresence(h.Scene, data);
        presence.AbsolutePosition = at;
        Require(presence.UUID == id, "the child is " + presence.UUID + ", not the pinned " + id);
        Require(h.Scene.GetScenePresence(id) != null, "the scene does not resolve the child " + id);
        Require(presence.IsChildAgent, "the child presence is a root agent");
        Require(presence.Name == first + " " + last,
            "the child is named '" + presence.Name + "', not " + first + " " + last);
        if (Vector3.Distance(presence.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException(
                "child " + id + " is at " + presence.AbsolutePosition + ", not " + at);
        return presence;
    }

    /// <summary>The set's rez: the compiler's own verdict first (a script that
    /// does not compile never reaches an interpreter and the loader drops the
    /// load to the engine's log, which the run cannot see), then the part's
    /// liveness, then the script.</summary>
    private static UUID AgentQueriesRez(SchedulerHarness h, SceneObjectPart part, string section, string script)
    {
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(item != UUID.Zero, "the rezzed " + section + " script has no item");
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the rezzed " + section + " item is not in the part's inventory");
        return item;
    }

    /// <summary>One section's pump: until every case said and the script waits,
    /// then a fixed window so a line that comes later is recorded too. No case in
    /// this set raises a refusal that shouts, so the debug-channel count is
    /// held at zero and a say on any channel but 0 fails the run.</summary>
    private static (List<(int Channel, string Message)> Said, int Queue) AgentQueriesPump(
        SchedulerHarness h, UUID item, string section, int caseCount)
    {
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount
                    && h.RunStateOf(item) == "Waiting",
                Cap))
        {
            throw new InvalidOperationException(
                $"the {section} script did not say every case: " + h.Diagnose(item)
                    + DiagnoseLoader(h.Loader, item));
        }

        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        Require(h.RunStateOf(item) == "Waiting", "the " + section + " script is " + h.RunStateOf(item));
        Require(h.SaidOn.Count(s => s.Channel == 0) == caseCount,
            $"the {section} run said {h.SaidOn.Count(s => s.Channel == 0)} channel-0 lines, not {caseCount}");
        Require(h.SaidOn.All(s => s.Channel == 0),
            "the " + section + " script said on a channel other than 0");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's lines: its header, its script's hash, every said
    /// line in the order the pin spoke it and the queue the run left.</summary>
    private static void AgentQueriesSection(
        StringBuilder sb, string section, SchedulerHarness h, string script,
        List<(int Channel, string Message)> said, int queue)
    {
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in said)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "queue " + queue);
    }

    /// <summary>Run one section's cases into one prim and write its lines.</summary>
    private static void AgentQueriesRun(
        StringBuilder sb, string section, SchedulerHarness h, SceneObjectPart part)
    {
        string script = AgentQueriesScript(section);
        UUID item = AgentQueriesRez(h, part, section, script);
        var (said, queue) = AgentQueriesPump(h, item, section, AgentQueriesCasesIn(section).Length);
        AgentQueriesSection(sb, section, h, script, said, queue);
    }

    // ── The land channel ────────────────────────────────────────────────────

    /// <summary>
    /// The scope section's land channel: three parcels over the 256 m region —
    /// west (metre x below 100), middle (100 to 199) and east (200 and above) —
    /// with the global ids and the owners the section names, the west and the
    /// middle sharing one owner so PARCEL and PARCEL_OWNER answer two different
    /// lists from one rig. A position outside the region answers nothing. Every
    /// other member delegates to the harness's own channel, so the rest of the
    /// scene behaves as it did before.
    /// </summary>
    private sealed class AgentQueriesLandChannel : ILandChannel
    {
        private readonly TestLandChannel _inner;
        private readonly ILandObject _west;
        private readonly ILandObject _middle;
        private readonly ILandObject _east;

        public AgentQueriesLandChannel(Scene scene)
        {
            _inner = new TestLandChannel(scene);
            _west = AgentQueriesParcel(AgentQueriesWestGlobal, AgentQueriesWestOwner, scene);
            _middle = AgentQueriesParcel(AgentQueriesMiddleGlobal, AgentQueriesWestOwner, scene);
            _east = AgentQueriesParcel(AgentQueriesEastGlobal, AgentQueriesEastOwner, scene);
        }

        private static ILandObject AgentQueriesParcel(UUID globalId, UUID owner, Scene scene)
        {
            var obj = new LandObject(owner, false, scene);
            obj.LandData.GlobalID = globalId;
            return obj;
        }

        /// <summary>The parcel at a position, or nothing outside the region:
        /// truncate each axis to a whole metre as the pin's region channel does
        /// (`LandManagementModule.cs` 972-975's `GetLandObject((int)x_float,
        /// (int)y_float, true)`, which `LandChannel.cs` 103-106 delegates to),
        /// then band by the four-metre cell.</summary>
        private ILandObject AgentQueriesAt(float x, float y)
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
        public ILandObject GetLandObject(int x, int y) => AgentQueriesAt(x, y);
        public ILandObject GetLandObject(float x, int y) => throw new NotSupportedException();
        public ILandObject GetLandObject(float x, float y) => AgentQueriesAt(x, y);
        public ILandObject GetLandObjectClippedXY(float x, float y) => _inner.GetLandObjectClippedXY(x, y);
        public ILandObject GetLandObject(Vector3 position) => AgentQueriesAt(position.X, position.Y);
        public List<ILandObject> ParcelsNearPoint(Vector3 position) => _inner.ParcelsNearPoint(position);
        public ILandObject GetLandObject(int localID) => _inner.GetLandObject(localID);
        public ILandObject GetLandObject(UUID GlobalID) => _inner.GetLandObject(GlobalID);
        public void Clear(bool setupDefaultParcel) => _inner.Clear(setupDefaultParcel);
        public bool IsForcefulBansAllowed() => _inner.IsForcefulBansAllowed();
        public void UpdateLandObject(int localID, LandData data) => _inner.UpdateLandObject(localID, data);
        public void SendParcelsOverlay(IClientAPI remoteClient) => _inner.SendParcelsOverlay(remoteClient);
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

    // ── The runs ────────────────────────────────────────────────────────────

    /// <summary>
    /// Q562's recording: four sections on four harnesses, each asserting the
    /// behaviour the row names before it records what the engine said.
    /// </summary>
    private static string RunAgentQueries(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunAgentQueriesPresent(sb, yengine);
        RunAgentQueriesBot(sb, yengine);
        RunAgentQueriesSitting(sb, yengine);
        RunAgentQueriesScopes(sb, yengine);
        return sb.ToString();
    }

    /// <summary>The present section: one resident and the script's own prim, and
    /// no other presence, so every key the cases name but the resident's is
    /// absent from the scene and the scene is asked to say so.</summary>
    private static void RunAgentQueriesPresent(StringBuilder sb, bool yengine)
    {
        using var h = AgentQueriesHarness(yengine);
        SceneObjectPart part = AgentQueriesAddPrim(h, AgentQueriesPrim, AgentQueriesPrimAt, AgentQueriesPrimName);
        AgentQueriesAddResident(h);
        Require(h.Scene.GetScenePresence(AgentQueriesAbsent) == null,
            "the absent key resolves in a scene that never placed it");
        Require(h.Scene.GetScenePresence(AgentQueriesBot) == null,
            "the bot key resolves in a section that holds no bot");
        AgentQueriesRun(sb, "present", h, part);
    }

    /// <summary>The bot section: the resident and one real bot under the pinned
    /// key, made through the pin's own bot manager and NPC module. The resident
    /// is seated first, because the pin's presence dictionary walks in insertion
    /// order and the bot's key is the higher of the two.</summary>
    private static void RunAgentQueriesBot(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(AgentQueriesBotConfig, withYEngine: yengine);
        RequireEngines(h, yengine);
        var bots = new BotManagerModule();
        try
        {
            SceneHelpers.SetupSceneModules(h.Scene, h.Config,
                new AvatarFactoryModule(), new UserManagementModule(), new AttachmentsModule(),
                new NPCModule(), new BasicInventoryAccessModule(), bots, new ChatModule());
            Require(h.Scene.RequestModuleInterface<INPCModule>() != null,
                "the bot section registered the NPC module and it does not resolve");
            Require(h.Scene.RequestModuleInterface<IBotManager>() != null,
                "the bot section registered the bot manager and it does not resolve");

            SceneObjectPart part = AgentQueriesAddPrim(h, AgentQueriesPrim, AgentQueriesPrimAt, AgentQueriesPrimName);
            AgentQueriesAddResident(h);
            Require(h.Scene.GetScenePresence(AgentQueriesAbsent) == null,
                "the absent key resolves in a scene that never placed it");

            UUID created = bots.RespawnBot(
                h.Scene, AgentQueriesBot, AgentQueriesBotFirst, AgentQueriesBotLast,
                AgentQueriesBotAt, UUID.Zero, Owner, out string reason);
            Require(created == AgentQueriesBot && reason == null,
                "the bot section's bot did not come back under its fixed key: "
                    + created + (reason is null ? "" : " " + reason));
            Require(h.Scene.GetScenePresence(AgentQueriesBot) != null,
                "the bot section's bot holds no presence");
            AgentQueriesRun(sb, "bot", h, part);
        }
        finally
        {
            // `Close` (`BotManager.cs` 253-261) stops and disposes the poll and
            // leaves the session's maps alone, so a section that throws above
            // closes on the way out and nothing below reads the record after.
            bots.Close();
        }
    }

    /// <summary>The sitting section: a linkset of a root and one child with an
    /// avatar seated on the child, and the script rezzed into the root, which is
    /// the only part of the set where the two differ.</summary>
    private static void RunAgentQueriesSitting(StringBuilder sb, bool yengine)
    {
        using var h = AgentQueriesHarness(yengine);
        SceneObjectGroup rootGroup = AgentQueriesAddPrimGroup(
            h, AgentQueriesPrim, AgentQueriesSeatAt, AgentQueriesPrimName);
        SceneObjectGroup seatGroup = AgentQueriesAddPrimGroup(
            h, AgentQueriesSeatPart, AgentQueriesSeatAt, AgentQueriesSeatName);
        SceneObjectPart root = rootGroup.RootPart;
        SceneObjectPart seat = seatGroup.RootPart;
        Require(root.LocalId != seat.LocalId, "the two prims of the sitting linkset share a local id");
        // The link is the pin's own test route: both roots clear their update
        // schedules ("Required for linking", SceneObjectLinkingTests.cs 81-83)
        // and the parent links the child's group (87). The scene's other door,
        // Scene.LinkObjects (Scene.Inventory.cs 3690), goes through
        // Permissions.CanLinkObject and this harness registers no permissions
        // module, so it would refuse the link and leave every case answering the
        // zero key — a recording that says nothing about 7050-7080.
        root.ClearUpdateSchedule();
        seat.ClearUpdateSchedule();
        rootGroup.LinkToGroup(seatGroup);
        Require(rootGroup.Parts.Length == 2,
            "the sitting linkset holds " + rootGroup.Parts.Length + " parts, not 2");
        Require(seat.ParentGroup is { IsDeleted: false } && seat.ParentGroup.RootPart.LocalId == root.LocalId,
            "the seat part is not a live child of the root after linking");
        // The sit resolves its target through the scene's part lookup by UUID
        // (ScenePresence.cs 3574), and that lookup keeps a linked child because
        // the child's own group is the one that is deleted, not the part's new
        // parent (SceneGraph.cs 1316-1328) — so the pinned seat key still finds it.
        Require(h.Scene.GetSceneObjectPart(AgentQueriesSeatPart) != null,
            "the scene no longer resolves the seat part by its pinned key after linking");
        Require(seat.GetSittingAvatarsCount() == 0,
            "the seat part already holds a sitter before the section sits anyone");

        ScenePresence sitter = AgentQueriesAddAvatar(
            h, AgentQueriesSitter, AgentQueriesResidentFirst, "Seated", AgentQueriesSitterAt);
        sitter.HandleAgentRequestSit(sitter.ControllingClient, sitter.UUID, AgentQueriesSeatPart, Vector3.Zero);
        Require(sitter.ParentID != 0, "the sitting avatar did not sit");
        Require(seat.GetSittingAvatarsCount() == 1,
            "the seat part holds " + seat.GetSittingAvatarsCount() + " sitters after the sit, not 1");
        Require(root.GetSittingAvatarsCount() == 0,
            "the root of the sitting linkset holds a sitter");

        AgentQueriesRun(sb, "sitting", h, root);
    }

    /// <summary>The scope section: three parcels, the script's prim on the west
    /// and the six presences the scopes and the box filter.</summary>
    private static void RunAgentQueriesScopes(StringBuilder sb, bool yengine)
    {
        using var h = AgentQueriesHarness(yengine);
        h.Scene.LandChannel = new AgentQueriesLandChannel(h.Scene);
        SceneObjectPart part = AgentQueriesAddPrim(h, AgentQueriesPrim, AgentQueriesPrimAt, AgentQueriesPrimName);
        Require(h.Scene.LandChannel.GetLandObject(AgentQueriesPrimAt) != null,
            "the script's prim stands on no parcel");

        // Ascending id order, the order the lists answer.
        AgentQueriesAddAvatar(h, AgentQueriesWest, AgentQueriesResidentFirst, "West", AgentQueriesWestAt);
        AgentQueriesAddAvatar(h, AgentQueriesMiddle, AgentQueriesResidentFirst, "Middle", AgentQueriesMiddleAt);
        AgentQueriesAddAvatar(h, AgentQueriesEast, AgentQueriesResidentFirst, "East", AgentQueriesEastAt);
        ScenePresence god = AgentQueriesAddAvatar(h, AgentQueriesGod, AgentQueriesResidentFirst, "God", AgentQueriesGodAt);
        god.IsViewerUIGod = true;
        ScenePresence npc = AgentQueriesAddAvatar(h, AgentQueriesNpc, AgentQueriesResidentFirst, "Npc", AgentQueriesNpcAt);
        AgentQueriesSetPresenceType(npc, PresenceType.Npc);
        Require(npc.IsNPC, "the section's NPC does not read as an NPC");
        ScenePresence child = AgentQueriesAddChildAvatar(
            h, AgentQueriesChildAgent, AgentQueriesResidentFirst, "Child", AgentQueriesChildAgentAt);
        Require(child.IsChildAgent, "the section's child agent does not read as a child");
        Require(h.Scene.GetScenePresence(AgentQueriesAbsent) == null,
            "the absent key resolves in a scene that never placed it");

        AgentQueriesRun(sb, "scopes", h, part);
    }

    /// <summary>The presence type through the property's private setter
    /// (`ScenePresence.cs` 130-139), the seam `agentinfo.txt`'s set uses: the
    /// setter is what sets `IsNPC`, and the scope section has no bot manager to
    /// create an NPC through.</summary>
    private static void AgentQueriesSetPresenceType(ScenePresence sp, PresenceType type)
    {
        var property = typeof(ScenePresence).GetProperty(
            "PresenceType", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
        Require(property != null, "ScenePresence has no PresenceType property");
        property.SetValue(sp, type);
    }
}