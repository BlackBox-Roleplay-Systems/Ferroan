// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// return-objects.txt: the Q456 row's recording (TASKS.md P4.G7.4) of the two LSL
// functions that row adds — llReturnObjectsByOwner(key owner, integer scope) and
// llReturnObjectsByID(list objects). Their pin bodies are LSLSystemAPI.cs
// 14737-14816 and 14818-14874 at Pin10 7dbaf74dd6, over CheckReturnPermission
// (14612-14623), IsInGroupOwnersRole (14626-14636), MayReturnOnParcel
// (14646-14647), IsEstateOwnerOrManager (14649-14650), IsExemptFromReturn
// (14655-14656), ReturnThrottle (14662-14668), ReturnGroupsToOwners
// (14676-14710), ReturnScriptItem (14713-14719) and ReturnObjectsError
// (14725-14735). Every answer below is the pinned Phlox engine's own, said on
// channel 0 and hex-encoded; nothing here is computed by this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `section <name>` — one harness block, under one of the five rig names the row
//   asks for: `scope`, `grant`, `exempt`, `mix` and `attach`. A name repeats when
//   its rig needs more than one harness, because a return call consumes the
//   objects it names: two scopes, a grant and a foreign grant, and a list and a
//   self-return cannot share one scene. `scope` runs four blocks, `grant` three,
//   `mix` two, `exempt` and `attach` one — eleven in all, in that order. Each
//   block carries its own `engine`, `script`, `said`, `box` and `queue` lines, so
//   a block is self-delimiting and the five rigs stay the five names.
// - `engine <name>`, `script <sha256 of that block's .lsl text>` — the file this
//   set's `Inputs` writes for the block, byte for byte the text the run rezzed,
//   so the hash ties to the file.
// - `said 0 <hex of the UTF-8 message>` — one per llSay, in the order the script
//   said them. Every line is `case-name=answer`, the answer the pin's function
//   returned. Every recorded line is on channel 0 and a line on any other channel
//   fails the run, with one exception that is the engine's and not the script's:
//   every ERR_* code these two functions report through `ReturnObjectsError`
//   (14725-14735) is shouted by `LSLError` on the debug channel 2147483647 before
//   the code is returned (`LSLSystemAPI.cs` 277, 658-663; SlConst.cs 77), so a
//   block whose cases answer -2 or -4 hears those lines too. They are not the
//   script's llSay and this row's vocabulary has no kind for them, so they are not
//   recorded; `WriteReturnSaid` requires each to end with one of the four texts the
//   pin's switch names and fails on any channel that is neither 0 nor 2147483647.
// - `box <name> gone` / `box <name> here` — every box the block seeded, sorted by
//   name. "Gone" is `SceneObjectGroup.IsDeleted || Scene.GetSceneObjectGroup(uuid)
//   == null`, read once after the run and never polled: the pin's return path sets
//   `IsDeleted` on the calling thread (AsyncSceneObjectGroupDeleter.cs 85-89,
//   reached from Scene.Inventory.cs 3016-3020 with `permissionToDelete` true for a
//   Return) and leaves only the inventory copy and the graph removal to the
//   deleter's thread, so the state the recording reads is already decided when the
//   script's last llSay lands.
// - `queue <n>` — the script's own event queue after the run, as the scale
//   recording's is.
//
// The land is the pin's own three vertical strips (ReturnObjectsTests.cs
// `StripLand`): local id 1 over x < 86 and local id 2 over 86 <= x < 172 owned by
// the script's owner, local id 3 over x >= 172 owned by another agent.
// `AllParcels()` answers the three, which is what OBJECT_RETURN_PARCEL_OWNER walks
// (14773-14774), and every `GetLandObject` overload resolves by x, or by local id
// and global id where the pin's own strip does. The scripted prim stands at
// (40, 128, 25), the west strip, so the parcel the engine reads under it when the
// script rez's (PhloxEngine.cs 1487-1494) is one its own owner owns and the script
// is not left paused.
//
// No script here calls llRequestPermissions. Ferroan's replay runs the same .lsl
// with no viewer to answer a permission question, so each block's grant is seeded
// on the task-inventory item the run rezzed into — `TaskInventoryItem.PermsGranter`
// and `.PermsMask` (TaskInventoryItem.cs 123-124), the two fields
// CheckReturnPermission reads at 14614 — after `RezScriptInto` returns the item id
// and before the first pump. The ungranted blocks leave both at their defaults.
//
// The scope literals are the pin's own constants, written into the script as
// numbers: OBJECT_RETURN_PARCEL 1, OBJECT_RETURN_PARCEL_OWNER 2 and
// OBJECT_RETURN_REGION 4 (SlConst.cs 168-170), and PERMISSION_RETURN_OBJECTS
// 0x10000 (SlConst.cs 216). Scope 3 and scope 0 are the two numbers that are not a
// scope, which is what the `grant` rig's third block aims at 14750-14751.
//
// Every UUID the runs use is pinned below and no random value reaches the
// recording. The single-prim boxes are built as explicit parts whose UUID is set
// before the group enters the scene, so the scene graph takes the pinned key at
// add time rather than being re-keyed afterwards; the linkset is three explicit
// parts linked before the add, and its child key — the one the `mix` case names —
// is the same pinned constant. Each pinned key is required to resolve through
// `Scene.GetSceneObjectPart` and to answer the group it was seeded as, so a key the
// scene cannot resolve fails the run instead of recording a null. The scripted
// prim's own key is pinned the same way, and the `mix` self-return case names it
// as that literal and not as `llGetKey()`, which the pin answers with the host
// part's own uuid (`LSLSystemAPI.cs` 1792) but Ferroan's host does not bind, so a
// replay of a script calling it faults (docs/found/Q496.md).
//
// What the recording deliberately does NOT carry: the returned objects go to their
// owners' Lost and Found through the core's own parcel-return call (14700-14707,
// one object per `DeRezObjects` call, as Halcyon's by-ID return does), and that
// copy runs on the deleter's thread inside a `catch` that swallows everything
// (AsyncSceneObjectGroupDeleter.cs 143-148). No user accounts are created here, so
// the copy is not among this row's closes and a swallowed copy failure cannot fail
// this recording; the scene removal above is what "gone" reads, and it is not on
// that thread. The hourly return throttle (14662-14668, 14693-14702) is nowhere
// near its bound: the region's object capacity is 15000 (RegionInfo.cs 83) and the
// largest list any block returns is four prims.
//
// The five rigs, and what each one is for:
//
// - `scope` — the three scopes over one three-box seeding (TARGET's west, middle
//   and east boxes) with the grant from the script's own owner: parcel answers 1
//   and returns the west box only, parcel-owner answers 2 because it walks
//   `AllParcels()` for the parcels the script's owner owns and the east strip is
//   another agent's, and region answers -2 until the script's owner is made an
//   estate manager (14780) and 3 once they are, the manager block returning every
//   parcel's box.
// - `grant` — the order of the checks, which is the point of the rig. With no
//   grant at all a malformed owner key still answers -3, because the key parse runs
//   before the permission (14740-14741), and a NULL_KEY owner answers 0 before the
//   item and the grant are read at all (14742); an owner key that is neither
//   malformed nor nil answers -4 even for a scope that is not a scope, because
//   14747-14748 checks the permission before 14750 checks the scope, and
//   llReturnObjectsByID answers -4 for the same reason. A grant from an agent who
//   is not the script's owner answers -4 for both functions (14620-14621). A grant
//   from the script's own owner then reaches the scope check, so scope 3 and scope
//   0 answer -3 (14750-14751), and a list with one element that is not a key
//   answers -3 with nothing moved, because every element is parsed before anything
//   moves (14829-14836). Nothing moves in any of the three blocks.
// - `exempt` — SL's "parcel owner, estate owner and estate managers can not have
//   their objects returned by this method". The script's owner is granted, the
//   estate owner is a fourth agent and a fifth is an estate manager, and the west
//   parcel carries a group. The four by-owner cases answer 0: the script owner's
//   own box through `IsExemptFromReturn`'s parcel-owner test (14656), the estate
//   owner's and the manager's through 14785, and the group's through 14800. The
//   by-ID case over all four is the rig's finding: llReturnObjectsByID has no
//   group-owned-parcel test of its own, so the group's box is the one of the four
//   it returns and the only one that leaves the scene.
// - `mix` — one list over every kind of object the scene holds: the script's
//   owner's box, an estate manager's box, a box on a parcel nobody may return over,
//   a three-prim linkset named twice (its child key and its root key, counted once
//   however many of its keys are given, 14846), NULL_KEY and a key nothing
//   resolves. It answers 2. The rig's second block is the self-return: the
//   calling object returns itself, which 14853 lifts the exemption for, and its own
//   box is recorded gone so the section proves it rather than assuming it.
// - `attach` — an attachment is never returned, by either function (14790 and
//   14845): both answer 0 and the worn box stays in the scene.

using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ReturnObjectsSet : RecordingSet
    {
        public override string Name => "return-objects";

        public override string Record(string revision, bool yengine) => RunReturnObjects(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs
        {
            get
            {
                var files = new List<(string Name, string Text)>();
                foreach (ReturnObjectRig rig in ReturnObjectRigs())
                    files.Add((rig.File, ScriptFor(rig.Cases)));
                files.Add(("return-objects-cases.txt", CasesText(ReturnObjectAllCases())));
                return files;
            }
        }
    }

    // ── The pinned agents, the group and the keys ─────────────────────────────

    // Every one non-zero and distinct, and none any other recording set uses: the
    // 456x through 458x tails are this row's. The scripted prim's owner is
    // SCRIPT_OWNER, which is also the granter of every granted block, and the part
    // the engine reads as `m_host.OwnerID` (14618) is that part's owner.
    private static readonly UUID ReturnScriptOwner = new("00000000-0000-0000-0000-000000004560");
    private static readonly UUID ReturnTarget = new("00000000-0000-0000-0000-000000004561");
    private static readonly UUID ReturnOther = new("00000000-0000-0000-0000-000000004562");
    private static readonly UUID ReturnEstate = new("00000000-0000-0000-0000-000000004563");
    private static readonly UUID ReturnManager = new("00000000-0000-0000-0000-000000004564");
    private static readonly UUID ReturnGroup = new("00000000-0000-0000-0000-000000004565");

    /// <summary>A key nothing in any scene resolves, as the `mix` list's last element.</summary>
    private static readonly UUID ReturnUnknown = new("00000000-0000-0000-0000-000000004566");

    /// <summary>The scripted prim, whose own key the `mix` self-return block returns.</summary>
    private static readonly UUID ReturnHostPart = new("00000000-0000-0000-0000-000000004580");

    // The boxes. Each is one key of its own, pinned before it enters the scene.
    private static readonly UUID ReturnWBox = new("00000000-0000-0000-0000-000000004570");
    private static readonly UUID ReturnMBox = new("00000000-0000-0000-0000-000000004571");
    private static readonly UUID ReturnEBox = new("00000000-0000-0000-0000-000000004572");
    private static readonly UUID ReturnOwnerBox = new("00000000-0000-0000-0000-000000004573");
    private static readonly UUID ReturnManagerBox = new("00000000-0000-0000-0000-000000004574");
    private static readonly UUID ReturnEstateBox = new("00000000-0000-0000-0000-000000004575");
    private static readonly UUID ReturnGroupBox = new("00000000-0000-0000-0000-000000004576");
    private static readonly UUID ReturnWornBox = new("00000000-0000-0000-0000-000000004577");
    private static readonly UUID ReturnLinkRoot = new("00000000-0000-0000-0000-000000004578");
    private static readonly UUID ReturnLinkChild = new("00000000-0000-0000-0000-000000004579");
    private static readonly UUID ReturnLinkChildTwo = new("00000000-0000-0000-0000-00000000457a");

    // The three strips' bounds and the positions the blocks place things at.
    private const int ReturnWestBound = 86;
    private const int ReturnMiddleBound = 172;

    private static readonly Vector3 ReturnAtHost = new(40f, 128f, 25f);
    private static readonly Vector3 ReturnAtWest = new(42f, 128f, 25f);
    private static readonly Vector3 ReturnAtMiddle = new(128f, 128f, 25f);
    private static readonly Vector3 ReturnAtEast = new(210f, 128f, 25f);

    /// <summary>
    /// SlConst.cs 216, PERMISSION_RETURN_OBJECTS. The grant is seeded straight onto
    /// the task-inventory item rather than asked for, because the replay has no
    /// viewer to answer a permission question.
    /// </summary>
    private const int ReturnObjectsPermission = 0x10000;

    /// <summary>One key as an LSL string literal.</summary>
    private static string Q(UUID id) => "\"" + id + "\"";

    // ── The cases ─────────────────────────────────────────────────────────────

    // scope (a): the script's own parcel only. OBJECT_RETURN_PARCEL is 1
    // (SlConst.cs 168), written into the script as the number.
    private static readonly (string Name, string Expr)[] ScopeParcelCases =
    {
        ("scope_parcel", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 1)"),
    };

    // scope (b): every parcel the script's owner owns, which the body collects by
    // walking AllParcels() (14773-14774). OBJECT_RETURN_PARCEL_OWNER is 2 (169).
    private static readonly (string Name, string Expr)[] ScopeParcelOwnerCases =
    {
        ("scope_parcel_owner", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 2)"),
    };

    // scope (c): the region scope with the script's owner neither the estate owner
    // nor an estate manager, which 14780 refuses. OBJECT_RETURN_REGION is 4 (170),
    // not 3: 3 is not a scope at all.
    private static readonly (string Name, string Expr)[] ScopeRegionCases =
    {
        ("scope_region_denied", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 4)"),
    };

    // scope (d): the same call with the script's owner made an estate manager.
    private static readonly (string Name, string Expr)[] ScopeRegionManagerCases =
    {
        ("scope_region_manager", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 4)"),
    };

    // grant (a): no grant at all, and the order the body's first four returns are
    // in. The malformed key answers before the permission (14740-14741), the nil
    // key answers 0 before the item and the grant are read (14742), and an owner
    // key that is neither answers -4 even for a scope that is not a scope, because
    // 14747-14748 runs before 14750-14751. llReturnObjectsByID reads the item and
    // the grant before it parses a single element (14823-14836), so it answers -4
    // for a perfectly good key.
    private static readonly (string Name, string Expr)[] GrantNoneCases =
    {
        ("grant_none_bad_key", "llReturnObjectsByOwner(\"not a key\", 1)"),
        ("grant_none_null_key", "llReturnObjectsByOwner(NULL_KEY, 1)"),
        ("grant_none_unknown_scope", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 3)"),
        ("grant_none_by_id", "llReturnObjectsByID([" + Q(ReturnWBox) + "])"),
    };

    // grant (b): a grant from an agent who is not the script's owner. 14620-14621
    // refuses it for both functions, and neither moves anything.
    private static readonly (string Name, string Expr)[] GrantForeignCases =
    {
        ("grant_foreign_by_owner", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 1)"),
        ("grant_foreign_by_id", "llReturnObjectsByID([" + Q(ReturnWBox) + "])"),
    };

    // grant (c): the grant from the script's own owner, so the permission passes
    // and the scope check at 14750-14751 is what answers. 3 and 0 are not scopes.
    // The third case puts a non-key element after a good one: every element is
    // parsed into the list before anything moves (14829-14836), so the good key is
    // not returned either.
    private static readonly (string Name, string Expr)[] GrantGrantedCases =
    {
        ("grant_granted_scope_three", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 3)"),
        ("grant_granted_scope_zero", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 0)"),
        ("grant_granted_by_id_bad_key", "llReturnObjectsByID([" + Q(ReturnWBox) + ", \"not a key\"])"),
    };

    // exempt: the four owners SL refuses to have their objects returned, each by
    // owner with the parcel scope, then all four by ID in one list.
    private static readonly (string Name, string Expr)[] ExemptCases =
    {
        ("exempt_by_owner_script_owner",
            "llReturnObjectsByOwner(" + Q(ReturnScriptOwner) + ", 1)"),
        ("exempt_by_owner_estate_owner",
            "llReturnObjectsByOwner(" + Q(ReturnEstate) + ", 1)"),
        ("exempt_by_owner_manager",
            "llReturnObjectsByOwner(" + Q(ReturnManager) + ", 1)"),
        ("exempt_by_owner_group",
            "llReturnObjectsByOwner(" + Q(ReturnGroup) + ", 1)"),
        ("exempt_by_id_all",
            "llReturnObjectsByID([" + Q(ReturnOwnerBox) + ", " + Q(ReturnEstateBox) + ", "
            + Q(ReturnManagerBox) + ", " + Q(ReturnGroupBox) + "])"),
    };

    // mix: one list over every kind of object the scene holds. The linkset is named
    // twice, by its child's key and by its root's, and counted once (14846);
    // NULL_KEY is skipped (14842); the unknown key resolves to no part (14843-14845);
    // the script owner's and the estate manager's boxes are exempt (14853); and the
    // east box sits on a parcel the script's owner may not return over, which sets
    // `parcelRefused` (14854) but does not answer ERR_PARCEL_PERMISSIONS while
    // something else is returnable (14861).
    //
    // Every key in that list goes through `Q`, the linkset's child key included. An
    // unquoted uuid is not a key to Phlox but a chain of integer subtractions, which
    // compiles and runs, so the case would answer ERR_MALFORMED_PARAMS and record a
    // number about a list element that was never a key — the wrong answer with no
    // failure to show for it.
    private static readonly (string Name, string Expr)[] MixCases =
    {
        ("mix_by_id",
            "llReturnObjectsByID([" + Q(ReturnWBox) + ", " + Q(ReturnLinkChild) + ", "
            + Q(ReturnLinkRoot) + ", " + Q(ReturnOwnerBox) + ", " + Q(ReturnManagerBox) + ", "
            + Q(ReturnEBox) + ", NULL_KEY, " + Q(ReturnUnknown) + "])"),
    };

    // mix, second block: the calling object returns itself. 14853 lifts the
    // exemption for `sog == m_host.ParentGroup`, so the script's own owner's box on
    // the script's own owner's parcel is returned anyway.
    //
    // The key is the literal `ReturnHostPart` and not `llGetKey()`. The pin answers
    // that call with the host part's own uuid — `LSLSystemAPI.cs` 1792,
    // `m_host?.UUID.ToString() ?? UUID.Zero.ToString()` — so both spellings record
    // the same value and the block answers 1 either way. Ferroan's host binds no
    // `llGetKey`, the engine declaring the name and Ferroan carrying no body for it
    // (docs/found/Q496.md), so a script that calls it compiles here and then faults
    // with `attempt to call a nil value`. The literal is the pinned key the scripted
    // prim enters the scene under, so nothing drifts that was not already pinned —
    // `ReturnHostPart` is a set constant and every other key this recording names
    // is one too — and the replay runs these bytes verbatim, which is what makes
    // 14853's lifted exemption a capture and not an inference.
    private static readonly (string Name, string Expr)[] MixSelfCases =
    {
        ("mix_self_by_id", "llReturnObjectsByID([" + Q(ReturnHostPart) + "])"),
    };

    // attach: an attachment is not an object either function will return.
    private static readonly (string Name, string Expr)[] AttachCases =
    {
        ("attach_by_owner", "llReturnObjectsByOwner(" + Q(ReturnTarget) + ", 1)"),
        ("attach_by_id", "llReturnObjectsByID([" + Q(ReturnWornBox) + "])"),
    };

    /// <summary>Every section's case table, concatenated in recording order, for the one cases file.</summary>
    private static (string Name, string Expr)[] ReturnObjectAllCases()
        => ReturnObjectRigs().SelectMany(rig => rig.Cases).ToArray();

    /// <summary>
    /// One script per block, built from that block's case table as the scale set
    /// builds its own: one llSay line per case in list order, each saying the case
    /// name, an equals sign and the answer the pin's function returned. The answer
    /// goes through `(string)` so an integer, a zero and a negative all say
    /// themselves; no float is recorded here, so the exact-text `F` and `V` helpers
    /// are not part of this set's script.
    /// </summary>
    private static string ScriptFor((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append("=\" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>
    /// One harness of the recording: the section it is recorded under, the file its
    /// script is written to, the cases it says, the agent whose grant is seeded on
    /// the rezzed item (`UUID.Zero` for a block that asks for none), the seeding
    /// that stands the scene up, and whether the block's run settles the long way —
    /// the self-return block, whose own object leaves the scene under the call.
    /// </summary>
    private sealed class ReturnObjectRig
    {
        public ReturnObjectRig(string section, string file, (string Name, string Expr)[] cases,
            UUID granter, Action<ReturnObjectsScene> setup, bool selfReturn = false)
        {
            Section = section;
            File = file;
            Cases = cases;
            Granter = granter;
            Setup = setup;
            SelfReturn = selfReturn;
        }

        public string Section { get; }
        public string File { get; }
        public (string Name, string Expr)[] Cases { get; }
        public UUID Granter { get; }
        public Action<ReturnObjectsScene> Setup { get; }
        public bool SelfReturn { get; }
    }

    /// <summary>
    /// The eleven blocks, in the order the recording writes them. The rig table is
    /// the only place a block is named, so the files `Inputs` yields and the blocks
    /// `Record` runs cannot drift apart.
    /// </summary>
    private static List<ReturnObjectRig> ReturnObjectRigs() => new()
    {
        // ── scope: the three scopes over one three-box seeding ──
        new("scope", "return-objects-scope-parcel.lsl", ScopeParcelCases, ReturnScriptOwner,
            s => s.SeedTargetStrips()),
        new("scope", "return-objects-scope-parcel-owner.lsl", ScopeParcelOwnerCases, ReturnScriptOwner,
            s => s.SeedTargetStrips()),
        new("scope", "return-objects-scope-region-denied.lsl", ScopeRegionCases, ReturnScriptOwner,
            s => s.SeedTargetStrips()),
        new("scope", "return-objects-scope-region-manager.lsl", ScopeRegionManagerCases, ReturnScriptOwner,
            s => { s.SeedTargetStrips(); s.MakeScriptOwnerAnEstateManager(); }),

        // ── grant: the order of the checks ──
        new("grant", "return-objects-grant-none.lsl", GrantNoneCases, UUID.Zero,
            s => s.SeedTargetStrips()),
        new("grant", "return-objects-grant-foreign.lsl", GrantForeignCases, ReturnOther,
            s => s.SeedTargetStrips()),
        new("grant", "return-objects-grant-granted.lsl", GrantGrantedCases, ReturnScriptOwner,
            s => s.SeedTargetStrips()),

        // ── exempt: the four owners SL will not return ──
        new("exempt", "return-objects-exempt.lsl", ExemptCases, ReturnScriptOwner,
            s =>
            {
                s.SetEstateOwner(ReturnEstate);
                s.AddEstateManager(ReturnManager);
                s.MakeWestParcelGroupOwned(ReturnGroup);
                s.SeedWestBoxes(
                    ("owner-box", ReturnScriptOwner, ReturnOwnerBox, new Vector3(42f, 128f, 25f)),
                    ("estate-box", ReturnEstate, ReturnEstateBox, new Vector3(44f, 128f, 25f)),
                    ("manager-box", ReturnManager, ReturnManagerBox, new Vector3(46f, 128f, 25f)),
                    ("group-box", ReturnGroup, ReturnGroupBox, new Vector3(48f, 128f, 25f)));
            }),

        // ── mix: one list over every kind of object, then the self-return ──
        new("mix", "return-objects-mix.lsl", MixCases, ReturnScriptOwner,
            s =>
            {
                s.AddEstateManager(ReturnManager);
                s.AddBox("w-box", ReturnTarget, ReturnWBox, ReturnAtWest);
                s.AddLinkSet("link-box", ReturnTarget);
                s.AddBox("owner-box", ReturnScriptOwner, ReturnOwnerBox, new Vector3(44f, 128f, 25f));
                s.AddBox("manager-box", ReturnManager, ReturnManagerBox, new Vector3(46f, 128f, 25f));
                s.AddBox("e-box", ReturnTarget, ReturnEBox, ReturnAtEast);
            }),
        new("mix", "return-objects-mix-self.lsl", MixSelfCases, ReturnScriptOwner,
            s => { s.RecordHostAs("self-box"); }, selfReturn: true),

        // ── attach: an attachment is never returned ──
        new("attach", "return-objects-attach.lsl", AttachCases, ReturnScriptOwner,
            s => { s.SeedWornAttachment(); }),
    };

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The eleven blocks, one harness each, built and finished before the next is.
    /// The delete queue the pin's return path goes through is static
    /// (AsyncSceneObjectGroupDeleter.cs 60-62) and every block's return runs to
    /// completion inside its own harness, so no holder outlives the block that
    /// queued it.
    /// </summary>
    private static string RunReturnObjects(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        foreach (ReturnObjectRig rig in ReturnObjectRigs())
        {
            string script = ScriptFor(rig.Cases);
            string hash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));

            using var h = ReturnHarness(yengine);
            var scene = new ReturnObjectsScene(h);
            rig.Setup(scene);
            var run = RunReturnSection(h, scene, script, rig.Cases.Length, rig.Granter, rig.SelfReturn);

            Line(sb, "section " + rig.Section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + hash);
            WriteReturnSaid(sb, run.Said);
            WriteReturnBoxes(sb, h, scene.Boxes);
            Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the return blocks: the chat throttle's config and the ChatModule
    /// that records every llSay, and the BasicInventoryAccessModule the pin's
    /// return path needs — without one, ReturnGroupsToOwners answers ERR_GENERIC at
    /// 14679-14683 and every box stays in the scene, which is the pin's own
    /// WithoutAnInventoryAccessModuleNothingIsTouched case.
    ///
    /// The module enables itself only from the config: its `Initialise`
    /// (InventoryAccessModule.cs 76-91) leaves `m_Enabled` false unless
    /// `Modules:InventoryAccessModule` names it, and `AddRegion` (107-111) then
    /// returns without joining the scene, so passing the instance alone to
    /// `SetupSceneModules` registers a module that is not on. The `Modules` entry is
    /// therefore set as the pin's own ReturnObjectsTests rig sets it, and the
    /// registration is required here rather than left to the run: a scene with no
    /// inventory access module would answer -1 on every case that is meant to
    /// return something and leave every box in place, which is a recording of the
    /// wrong thing rather than a failure.
    /// </summary>
    private static SchedulerHarness ReturnHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(), new BasicInventoryAccessModule());
        Require(h.Scene.RequestModuleInterface<IInventoryAccessModule>() != null,
            "the scene has no inventory access module, so every return would answer ERR_GENERIC");
        return h;
    }

    /// <summary>
    /// One block's run: rez the block's script into the scripted part, seed the
    /// grant on the item it returned, pump until the script said every case and
    /// waits, and record the lines and the queue.
    ///
    /// The self-return block settles differently. Its call returns the scripted
    /// prim itself, so the scene's own deletion path runs on the deleter's thread
    /// while the script is still inside the call; the block reads the queue the
    /// instant its line lands, before any further pump can let the loader unload the
    /// interpreter, and then settles for two seconds so the holder the deleter's
    /// thread took is accounted for before the next harness is built.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunReturnSection(
        SchedulerHarness h, ReturnObjectsScene scene, string script, int count, UUID granter, bool selfReturn)
    {
        UUID item = h.RezScriptInto(scene.Part, script);
        // The granter comes from the rig and not from the scene, because a grant the
        // scene was never told about is not a crash but a quiet wrong recording: every
        // case in that block answers ERR_RUNTIME_PERMISSIONS, which is also the right
        // answer for the block that asks for none. UUID.Zero is the rig that asks for
        // none, and it is the only value that skips the seeding.
        if (granter != UUID.Zero)
            scene.SeedGrant(item, granter);

        var tap = new EventTap(h, item);
        int queue;
        if (selfReturn)
        {
            if (!tap.PumpUntil(() => ReturnMarkers(h) >= count, Cap))
                throw new InvalidOperationException(
                    "the return-objects script did not say every case: " + h.Diagnose(item));
            queue = tap.Queue().Count;
            tap.PumpFor(TimeSpan.FromSeconds(2));
        }
        else
        {
            if (!tap.PumpUntil(() => ReturnMarkers(h) >= count && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the return-objects script did not say every case: " + h.Diagnose(item));
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the return-objects script is " + h.RunStateOf(item));
            queue = tap.Queue().Count;
        }

        if (ReturnMarkers(h) != count)
            throw new InvalidOperationException(
                $"the return-objects run said {ReturnMarkers(h)} lines on channel 0, not {count}");
        return (h.SaidOn.ToList(), queue);
    }

    /// <summary>
    /// How many lines the script itself said on channel 0. The engine's own error
    /// shouts on the debug channel are not the script's and are not counted here;
    /// `WriteReturnSaid` accounts for every one of them it finds.
    /// </summary>
    private static int ReturnMarkers(SchedulerHarness h) => h.SaidOn.Count(s => s.Channel == 0);

    /// <summary>
    /// One block's said lines. Every line the recording carries is on channel 0, as
    /// the scale recording's are; a line on any other channel fails the run, with one
    /// exception that is the pin's own and not the script's.
    ///
    /// Every ERR_* code these two functions report through `ReturnObjectsError`
    /// (14725-14735) is shouted by `LSLError` on the debug channel before the code is
    /// returned (`LSLSystemAPI.cs` 277 and 658-663, DEBUG_CHANNEL at SlConst.cs 77),
    /// so a block whose cases answer -2 or -4 hears lines on 2147483647 as well as its
    /// own llSay lines. Those are the engine speaking, not the script, and this row's
    /// line vocabulary has no kind for them, so they are not recorded — but they are
    /// accounted for: a debug-channel line must end with one of the four texts the
    /// pin's switch names, and a line on any channel that is neither 0 nor the debug
    /// channel fails the run. `ShoutErrorFilter` (660-661) can silence one, so the
    /// number of them is not fixed and is not required to be.
    /// </summary>
    private static void WriteReturnSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel == 0)
            {
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
                continue;
            }
            Require(channel == ReturnDebugChannel,
                "the return-objects run said on channel " + channel.ToString(CultureInfo.InvariantCulture)
                + ", which is neither 0 nor the error channel");
            Require(ReturnErrorShouts.Any(shout => message.EndsWith(shout, StringComparison.Ordinal)),
                "the return-objects run said an unrecognised error line: " + message);
        }
    }

    /// <summary>SlConst.cs 77: the error channel ShoutError speaks on.</summary>
    private const int ReturnDebugChannel = 2147483647;

    /// <summary>
    /// The four texts `ReturnObjectsError` (14725-14735) shouts, one per ERR_* code
    /// it reports, each with `LSLError`'s "LSL Runtime Error: " prefix (277) and
    /// `ShoutError`'s "Script error: " prefix (662) in front of it. Only the reason
    /// is matched, so a prefix the chat module rewrites cannot fail a correct run.
    /// </summary>
    private static readonly string[] ReturnErrorShouts =
    {
        "No parcel found for permissions to return objects",
        "No parcel/region permission to return objects",
        "No permissions to return objects",
        "Bad parameters on scripted call to return objects",
    };

    /// <summary>
    /// One block's box lines, every box it seeded sorted by name. The state is read
    /// once, after the run, and is never polled: `IsDeleted` is set on the calling
    /// thread by the return path, so a box the call returned is gone by the time the
    /// script's last llSay lands, whatever the inventory copy on the deleter's
    /// thread does or fails to do.
    /// </summary>
    private static void WriteReturnBoxes(
        StringBuilder sb, SchedulerHarness h, Dictionary<string, SceneObjectGroup> boxes)
    {
        Require(boxes.Count > 0, "the block seeded no box, so its recording would carry no box line");
        foreach (string name in boxes.Keys.OrderBy(n => n, StringComparer.Ordinal))
        {
            SceneObjectGroup group = boxes[name];
            bool gone = group.IsDeleted || h.Scene.GetSceneObjectGroup(group.UUID) == null;
            Line(sb, "box " + name + (gone ? " gone" : " here"));
        }
    }

    // ── One block's scene ─────────────────────────────────────────────────────

    /// <summary>
    /// One harness's scene: the harness, the scripted part and its group, the three
    /// strips, the grant the block seeds, and the boxes it seeded by the name the
    /// recording prints. The scripted part is built before the seeding, as every
    /// other set's host part is, with its owner and its key pinned, and stands on the
    /// west strip so the parcel the engine reads under it belongs to its owner.
    /// </summary>
    private sealed class ReturnObjectsScene
    {
        public ReturnObjectsScene(SchedulerHarness harness)
        {
            H = harness;
            Land = ReturnStripLand.Strips(harness.Scene);
            harness.Scene.LandChannel = Land;

            var part = new SceneObjectPart(ReturnScriptOwner, PrimitiveBaseShape.Default, Vector3.Zero,
                Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = ReturnHostPart,
                Scale = Vector3.One,
            };
            PartGroup = new SceneObjectGroup(part);
            Require(H.Scene.AddNewSceneObject(PartGroup, false), "the scripted prim did not enter the scene");
            PartGroup.UpdateGroupPosition(ReturnAtHost);
            Require(Vector3.Distance(PartGroup.AbsolutePosition, ReturnAtHost) < 0.01f,
                "the scripted prim is at " + PartGroup.AbsolutePosition + ", not " + ReturnAtHost);
            Require(H.Scene.GetSceneObjectPart(ReturnHostPart)?.ParentGroup == PartGroup,
                "the scene does not resolve the scripted prim by its pinned key");
            Require(PartGroup.OwnerID == ReturnScriptOwner,
                "the scripted prim's owner is " + PartGroup.OwnerID + ", not the script owner");
            Part = part;
        }

        public SchedulerHarness H { get; }
        public SceneObjectPart Part { get; }
        public SceneObjectGroup PartGroup { get; }
        public ReturnStripLand Land { get; }
        public Dictionary<string, SceneObjectGroup> Boxes { get; } = new(StringComparer.Ordinal);

        /// <summary>One box, by a pinned key, on a pinned position.</summary>
        public SceneObjectGroup AddBox(string name, UUID owner, UUID uuid, Vector3 at)
        {
            var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
                Quaternion.Identity, Vector3.Zero)
            {
                Name = name,
                UUID = uuid,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(part);
            Require(H.Scene.AddNewSceneObject(group, false), "the box '" + name + "' did not enter the scene");
            group.InvalidateDeepEffectivePerms();
            group.UpdateGroupPosition(at);
            Require(Vector3.Distance(group.AbsolutePosition, at) < 0.01f,
                "the box '" + name + "' is at " + group.AbsolutePosition + ", not " + at);
            Require(H.Scene.GetSceneObjectPart(uuid)?.ParentGroup == group,
                "the scene does not resolve the box '" + name + "' by its pinned key");
            Boxes.Add(name, group);
            return group;
        }

        /// <summary>
        /// The three-prim linkset the `mix` block names twice, by its child's key and
        /// by its root's. The parts are linked before the group enters the scene, as
        /// the pin's own `SceneHelpers.CreateSceneObject` links them, and the child
        /// key the case spells is required to be the key `GetLinkNumPart(2)` answers
        /// and the scene resolves, so a wrong literal fails the run.
        /// </summary>
        public SceneObjectGroup AddLinkSet(string name, UUID owner)
        {
            var root = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
                Quaternion.Identity, Vector3.Zero)
            {
                Name = name,
                UUID = ReturnLinkRoot,
                Scale = Vector3.One,
            };
            var group = new SceneObjectGroup(root);
            group.AddPart(new SceneObjectPart(owner, PrimitiveBaseShape.Default, new Vector3(0.5f, 0f, 0f),
                Quaternion.Identity, Vector3.Zero)
            {
                Name = name + "Part2",
                UUID = ReturnLinkChild,
                Scale = Vector3.One,
            });
            group.AddPart(new SceneObjectPart(owner, PrimitiveBaseShape.Default, new Vector3(-0.5f, 0f, 0f),
                Quaternion.Identity, Vector3.Zero)
            {
                Name = name + "Part3",
                UUID = ReturnLinkChildTwo,
                Scale = Vector3.One,
            });
            Require(H.Scene.AddNewSceneObject(group, false), "the linkset did not enter the scene");
            group.InvalidateDeepEffectivePerms();
            group.UpdateGroupPosition(ReturnAtMiddle);
            Require(group.PrimCount == 3, "the linkset holds " + group.PrimCount + " prims, not 3");
            SceneObjectPart child = group.GetLinkNumPart(2);
            Require(child != null && child.UUID == ReturnLinkChild,
                "the linkset's second link is " + (child?.UUID.ToString() ?? "null") + ", not " + ReturnLinkChild);
            Require(H.Scene.GetSceneObjectPart(ReturnLinkChild)?.ParentGroup == group,
                "the scene does not resolve the linkset's child by its pinned key");
            Require(H.Scene.GetSceneObjectPart(ReturnLinkRoot)?.ParentGroup == group,
                "the scene does not resolve the linkset's root by its pinned key");
            Boxes.Add(name, group);
            return group;
        }

        /// <summary>The three TARGET boxes every `scope` and `grant` block is seeded with.</summary>
        public void SeedTargetStrips()
        {
            AddBox("w-box", ReturnTarget, ReturnWBox, ReturnAtWest);
            AddBox("m-box", ReturnTarget, ReturnMBox, ReturnAtMiddle);
            AddBox("e-box", ReturnTarget, ReturnEBox, ReturnAtEast);
        }

        /// <summary>Boxes on the west strip, one per exempt owner, at the positions given.</summary>
        public void SeedWestBoxes(params (string Name, UUID Owner, UUID Key, Vector3 At)[] boxes)
        {
            foreach (var (name, owner, key, at) in boxes)
                AddBox(name, owner, key, at);
        }

        /// <summary>The estate owner the `exempt` block's region-level exemptions turn on.</summary>
        public void SetEstateOwner(UUID owner)
        {
            H.Scene.RegionInfo.EstateSettings.EstateOwner = owner;
            Require(H.Scene.RegionInfo.EstateSettings.IsEstateManagerOrOwner(owner),
                "the estate owner was not set");
        }

        public void AddEstateManager(UUID manager)
        {
            H.Scene.RegionInfo.EstateSettings.AddEstateManager(manager);
            Require(H.Scene.RegionInfo.EstateSettings.IsEstateManagerOrOwner(manager),
                "the estate manager was not added");
        }

        public void MakeScriptOwnerAnEstateManager()
        {
            H.Scene.RegionInfo.EstateSettings.AddEstateManager(ReturnScriptOwner);
            Require(H.Scene.RegionInfo.EstateSettings.IsEstateManagerOrOwner(ReturnScriptOwner),
                "the script owner was not made an estate manager");
        }

        /// <summary>
        /// The west parcel carries the group the `exempt` block's deeded box is owned
        /// by, which is what 14800 reads: an object owned by the group the land is set
        /// to is not returned by owner.
        /// </summary>
        public void MakeWestParcelGroupOwned(UUID group)
        {
            LandData west = Land.Of(1);
            west.GroupID = group;
            west.IsGroupOwned = true;
            Require(Land.Of(1).GroupID == group && Land.Of(1).IsGroupOwned,
                "the west parcel does not carry the group");
        }

        /// <summary>
        /// The attachment the `attach` block seeds: TARGET's presence, and one of
        /// TARGET's boxes worn on the chest, as the pin's own AttachmentsAreNeverReturned
        /// rig wears it.
        /// </summary>
        public void SeedWornAttachment()
        {
            var presence = SceneHelpers.AddScenePresence(H.Scene, ReturnTarget);
            Require(presence != null && presence.UUID == ReturnTarget,
                "the harness did not seat the target");
            SceneObjectGroup worn = AddBox("worn-box", ReturnTarget, ReturnWornBox, ReturnAtWest);
            worn.AttachedAvatar = presence.UUID;
            worn.IsAttachment = true;
            worn.AttachmentPoint = (uint)AttachmentPoint.Chest;
            presence.AddAttachment(worn);
            Require(worn.IsAttachment && worn.AttachedAvatar == presence.UUID,
                "the worn box is not an attachment");
        }

        /// <summary>
        /// Records the scripted prim itself as a box, which the `mix` self-return
        /// block does so that the section proves the self-return rather than
        /// assuming it: the only box that block seeds, and the one its call returns.
        /// </summary>
        public void RecordHostAs(string name) => Boxes.Add(name, PartGroup);

        /// <summary>
        /// Seeds PERMISSION_RETURN_OBJECTS on the rezzed item, straight onto the two
        /// fields CheckReturnPermission reads (LSLSystemAPI.cs 14614), instead of
        /// asking a viewer for it: the replay runs the same script with nobody to
        /// answer. `GetInventorySelf` (3196-3199, 527-545) reads the same item out of
        /// the part's task inventory and requires its type to be LSL text, so both
        /// are checked here before the grant is written.
        /// </summary>
        public void SeedGrant(UUID item, UUID granter)
        {
            Require(Part.TaskInventory.TryGetValue(item, out TaskInventoryItem entry) && entry != null,
                "the rezzed script is not in the part's task inventory");
            Require(entry.Type == 10, "the rezzed item is not LSL text (type " + entry.Type + ")");
            entry.PermsGranter = granter;
            entry.PermsMask = ReturnObjectsPermission;
            Require(entry.PermsGranter == granter && entry.PermsMask == ReturnObjectsPermission,
                "the seeded grant did not take");
        }
    }

    // ── The recorded land ─────────────────────────────────────────────────────

    /// <summary>
    /// The three vertical strips every block's land is, as the pin's own
    /// ReturnObjectsTests rig has them: local id 1 over x &lt; 86 and local id 2 over
    /// 86 &lt;= x &lt; 172 owned by the script's owner, local id 3 over x &gt;= 172
    /// owned by another agent. `At` answers the first strip whose bound the x is
    /// below and the last one past them, so no position in the region answers null —
    /// which is what keeps 14759's null-parcel branch out of these blocks, the branch
    /// the region-identity recording exercises instead. `AllParcels()` answers all
    /// three, which is what OBJECT_RETURN_PARCEL_OWNER walks at 14773-14774, and the
    /// local-id and global-id overloads resolve as the pin's StripLand resolves them.
    /// This is this set's own channel; the region-identity set's is not reused.
    /// </summary>
    private sealed class ReturnStripLand : ILandChannel
    {
        private readonly Scene m_scene;
        private readonly List<(int Bound, ILandObject Parcel)> m_strips = new();

        private ReturnStripLand(Scene scene) => m_scene = scene;

        /// <summary>The three strips with the owners and local ids the rigs name.</summary>
        public static ReturnStripLand Strips(Scene scene)
        {
            var land = new ReturnStripLand(scene);
            land.Add(0, ReturnWestBound, 1, "return-west", ReturnScriptOwner, new UUID("00000000-0000-0000-0000-000000004567"));
            land.Add(ReturnWestBound, ReturnMiddleBound, 2, "return-middle", ReturnScriptOwner, new UUID("00000000-0000-0000-0000-000000004568"));
            land.Add(ReturnMiddleBound, int.MaxValue, 3, "return-east", ReturnOther, new UUID("00000000-0000-0000-0000-000000004569"));
            return land;
        }

        /// <summary>
        /// One strip covering `[minX, maxX)` by integer metre, with the local id, the
        /// name, the owner and the global id the rigs name. The land object the
        /// channel answers is the one built here, so the body reads exactly these
        /// fields and the `exempt` block can set the group on the west one.
        /// </summary>
        private void Add(int minX, int maxX, int localID, string name, UUID owner, UUID globalID)
        {
            var land = new LandObject(owner, false, m_scene);
            land.LandData.LocalID = localID;
            land.LandData.Name = name;
            land.LandData.OwnerID = owner;
            land.LandData.GroupID = UUID.Zero;
            land.LandData.IsGroupOwned = false;
            land.LandData.GlobalID = globalID;
            m_strips.Add((maxX, land));
            Require(land.LandData.LocalID == localID && land.LandData.OwnerID == owner,
                "the strip " + name + " did not take its data");
        }

        public List<ILandObject> Parcels => m_strips.Select(s => s.Parcel).ToList();

        /// <summary>The land data of one local id, for a rig that sets the group on it.</summary>
        public LandData Of(int localID)
        {
            ILandObject parcel = GetLandObject(localID);
            Require(parcel != null && parcel.LandData.LocalID == localID,
                "the channel has no parcel with local id " + localID);
            return parcel.LandData;
        }

        private ILandObject At(float x)
        {
            if (float.IsNaN(x))
                return null;
            foreach ((int bound, ILandObject parcel) in m_strips)
            {
                if (x < bound) return parcel;
            }
            return m_strips[^1].Parcel;
        }

        public List<ILandObject> AllParcels() => Parcels;

        public List<ILandObject> ParcelsNearPoint(Vector3 position) => new() { At(position.X) };

        public ILandObject GetLandObject(Vector3 position) => At(position.X);

        public ILandObject GetLandObject(int x, int y) => At(x);

        public ILandObject GetLandObject(float x, float y) => At(x);

        public ILandObject GetLandObjectClippedXY(float x, float y) => At(x);

        public ILandObject GetLandObject(int localID)
            => m_strips.FirstOrDefault(s => s.Parcel.LandData.LocalID == localID).Parcel;

        public ILandObject GetLandObject(UUID globalID)
            => m_strips.FirstOrDefault(s => s.Parcel.LandData.GlobalID == globalID).Parcel;

        public float BanLineSafeHeight => 100f;

        public bool IsLandPrimCountTainted() => false;

        public bool IsForcefulBansAllowed() => false;

        public void Clear(bool setupDefaultParcel) { }

        public void UpdateLandObject(int localID, LandData data) { }

        public void SendParcelsOverlay(IClientAPI client) { }

        public void ReturnObjectsInParcel(int localID, uint returnType, UUID[] agentIDs,
            UUID[] taskIDs, IClientAPI remoteClient) { }

        public void setParcelObjectMaxOverride(overrideParcelMaxPrimCountDelegate overrideDel) { }

        public void setSimulatorObjectMaxOverride(overrideSimulatorMaxPrimCountDelegate overrideDel) { }

        public void SetParcelOtherCleanTime(IClientAPI remoteClient, int localID, int otherCleanTime) { }

        public void Join(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void Subdivide(int start_x, int start_y, int end_x, int end_y, UUID attempting_user_id) { }

        public void sendClientInitialLandInfo(IClientAPI remoteClient, bool overlay) { }

        public void ClearAllEnvironments() { }
    }
}