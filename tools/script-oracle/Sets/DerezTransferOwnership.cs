// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// derez-transfer-ownership.txt: the Q451 row's recording (TASKS.md P4.G6.5) of
// the four LSL function forms that row adds — `llDerezObject(key id)` (void),
// `llDerezObject(key id, integer flag)` (integer), `llTransferOwnership(key
// agent, integer flags, list options)` (integer) and `llTransferOwnership(string
// destination)` (integer). Their pin bodies are `LSLSystemAPI.cs` 6576-6587,
// 21622-21647, 10615-10652 and 21668-21706 at Pin10 7dbaf74dd6, over
// `GiveToTempWearer` (3977-4010), `PermsChange` (3201-3222) and
// `GetInventorySelf` (527-554); the transfer's copy path is
// `BasicInventoryAccessModule.CopyToInventory` (InventoryAccessModule.cs
// 442-485) and `CreateItemForObject` (722-880), and its delete is
// `Scene.DeleteSceneObject(group, false)` (Scene.cs 2923-2926, which delegates
// with removeScripts true and so removes the script instances at 2938-2939).
// Every answer below is the pinned Phlox engine's own, said on channel 0 and
// hex-encoded; nothing here is computed by this file.
//
// The lines read:
//
// - `pin <revision>` — the checkout the run built, as every set writes it.
// - `section <name>` — one harness block, under one of the four rig names the
//   row's cases ask for: `own`, `owner`, `stranger` and `transfer`. A name
//   repeats when its rig needs more than one harness, because a derez call
//   consumes the object it names and a transfer changes the calling object's
//   owner: the two forms of each derez case, the flag cases and the transfer
//   gates cannot share one scene. `own` runs two blocks, `owner` four,
//   `stranger` two and `transfer` nine — seventeen in all, in that order. Each
//   block carries its own `engine`, `script`, `said`, `box`, `owner`, `temp`,
//   `state` and `queue` lines, so a block is self-delimiting and the four rigs
//   stay the four names.
// - `engine <name>`, `script <sha256 of that block's .lsl text>` — the file this
//   set's `Inputs` writes for the block, byte for byte the text the run rezzed,
//   so the hash ties to the file.
// - `said 0 <hex of the UTF-8 message>` — one per llSay, in the order the script
//   said them. Every line is on channel 0. A line on any other channel fails the
//   run, with one exception that is the pin's own and not the script's: the two
//   `ShoutError` texts `llTransferOwnership` shouts (10638 and 10647) ride the
//   debug channel 2147483647 (`LSLSystemAPI.cs` 658-663, SlConst.cs 77) before
//   the code is returned, so a block whose copy refuses hears those lines too.
//   They are not the script's llSay and this row's vocabulary has no kind for
//   them, so they are not recorded; `WriteDtoSaid` requires each to end with one
//   of the two texts and fails on any channel that is neither 0 nor 2147483647.
// - `box <name> gone` / `box <name> here` — every box the block seeded, sorted
//   by name, plus the scripted prim itself under the name `own-box` in every
//   block that derez's it or transfers it (both act on a pinned object). "Gone"
//   is `SceneObjectGroup.IsDeleted || Scene.GetSceneObjectGroup(uuid) == null`,
//   read once after the run and never polled.
// - `owner own <dashed uuid>` — the scripted prim group's `OwnerID` after the
//   run, in every `transfer` block: the one witness that a transfer changed the
//   calling object's owner, which no said line can carry (the pin answers
//   `llGetOwner` with the host part's uuid but Ferroan's host does not bind it,
//   docs/found/Q496.md). The derez blocks carry no owner line: their boxes are
//   gone-or-here, and the host's owner is the script owner's in every one of
//   them by construction.
// - `temp <name> on` / `temp <name> off` — the target box's
//   `PrimFlags.TemporaryOnRez` bit (`SceneObjectPart.cs` 2158-2169, the
//   `DEREZ_MAKE_TEMP` write at LSLSystemAPI.cs 21637), in the two blocks that
//   name the flag:
//   the bit is what distinguishes `DEREZ_MAKE_TEMP`'s 1 from a refusal's 0 plus
//   a survivor, and `DEREZ_TO_INVENTORY`'s 0 from a die's.
// - `state <name>` — the script's run state as the harness reads it after the
//   run, in the two blocks whose call can remove the calling object's script
//   instances: `Scene.DeleteSceneObject(group, false)` removes them at
//   2938-2939 (`RemoveScriptInstances(true)`), so `own-void` and `present-take`
//   record whether the script survived its own call (`Waiting`), the removal
//   stopped it (`Killed`), or the interpreter is already gone (`(no
//   interpreter)`). The settle accepts exactly those three outcomes and no
//   other, and each of the two is held after the settle to the channel-0 count
//   its own script says — `own-void`'s two markers, `present-take`'s silence —
//   so a run that said nothing cannot certify either block. Those two blocks
//   carry no `queue` line: the queue read needs the interpreter the removal may
//   have taken. The other fifteen blocks require `Waiting` and carry the queue
//   line and no state line, as every other set's blocks do.
// - `queue <n>` — the script's own event queue after the run, as the scale
//   recording's is.
//
// The four rigs, and what each one is for:
//
// - `own` — the script's own object. The void form (6576-6587) has no rezzer
//   test and no self test, so `llDerezObject(own key)` deletes the calling
//   object and the block records what the removal leaves of the script; the
//   two-argument form (21622-21647) tests the target's rezzer against the host
//   part's and the host group's uuid (21630), and the scripted prim enters the
//   scene with the rezzer its constructor gave it — the script owner's uuid
//   (SceneObjectPart.cs 486), which is neither of those two — so the same call
//   is refused with 0 and the object stays. The pair is the two forms' one real
//   difference on one target.
// - `owner` — another object the script's owner owns. The void form deletes it
//   with no rezzer test (the script lives and says both markers); the
//   two-argument form over a box seeded with the host part's uuid as its
//   rezzer — the state a script rez leaves — deletes it (DEREZ_DIE, 1), marks
//   it temporary (DEREZ_MAKE_TEMP, 1 and the bit on) and refuses to a
//   viewer-less inventory (DEREZ_TO_INVENTORY, 0 and the bit off, the pin's
//   21641-21643 debug line being no chat).
// - `stranger` — an object the script's owner does not own. Both forms refuse:
//   the owner test runs before the rezzer test in the two-argument body
//   (21629-21630), and the box is seeded with the host's uuid as its rezzer so
//   the refusal is the owner's and not the rezzer's. The void form answers
//   nothing at all and the script lives.
// - `transfer` — a transfer to an avatar present and absent, in both forms.
//   The three-argument body (10615-10652) refuses an absent agent at its
//   presence test (10626, -2), an attachment (-7), non-empty options and
//   unknown or combined flags (-1), a missing transfer right (-6) and a COPY
//   flag without the copy right (-6); with the flags at zero it hands the
//   calling object to the present wearer the way the scene sells an object
//   "Original" (`GiveToTempWearer`, 10633, over 3977-4010 — the owner change,
//   the propagate loop, the script item's grant reset, the `Changed.OWNER`
//   event the block's `changed` handler says, the sale reset and the full
//   update), and with TAKE it copies the object to the agent's inventory and
//   removes it (10650). COPY with the copy right present is the same call with
//   `DeRezAction.TakeCopy` (10642) and no removal behind it, 10650's
//   `if (take)` being the whole difference between the two legs: the block
//   beside the -6 above records the pin's 0 with the object still in the
//   region under its own owner, so the two copy blocks side by side say the
//   -6 is the copy bit's and not the leg's. The one-argument body
//   (21668-21706) has no presence test at all: it answers 1 and moves the
//   owner to a present or an absent agent alike, which the two blocks record
//   side by side. The harness
//   registers `BasicInventoryAccessModule` the way Q456's return rig does
//   (without one, 10635-10640 answers the "cannot deliver" refusal for every
//   TAKE and COPY case), and the region's permissions answer their module-less
//   defaults here: `PropagatePermissions` and `BypassPermissions` are both true
//   (Scene.Permissions.cs 222-249), so `GiveToTempWearer` runs its propagate
//   leg and `SetOwner` skips its fold — the legs Ferroan's replay frame
//   resolves to the same true/true defaults.
//
// No script here calls llRequestPermissions, and none of the four functions
// reads a script-item grant: their gates are the object's own permission masks
// (`EffectiveOwnerPerms` at 10629-10630, the part's `OwnerMask` at 21679), so
// no grant is seeded on the rezzed item. The masks the gate blocks need are
// seeded on the scripted prim before it enters the scene, and each block
// requires the effective permission word it means to answer before the run.
//
// Every UUID the runs use is pinned below and no random value reaches the
// recording. The boxes are built as explicit parts whose UUID is set before the
// group enters the scene, as Q456's set builds them, so the scene graph takes
// the pinned key at add time; each pinned key is required to resolve through
// `Scene.GetSceneObjectPart` and to answer the group it was seeded as. The
// scripted prim's own key is pinned the same way, and the self-derez cases name
// it as that literal and not as `llGetKey()`, which Ferroan's host does not
// bind (docs/found/Q496.md). The land is the harness scene's own: no body this
// row ports reads a parcel, so this set stands no strips of its own.
//
// What the recording deliberately does NOT carry: the inventory side of the
// TAKE and COPY copy runs. No kind of this vocabulary holds an inventory item,
// and the harness starts the pin's inventory service without user accounts
// (SceneHelpers' LocalInventoryServicesConnector, as Q456's note on the return
// copy holds), so a copy the service cannot land says itself only through the
// pin's own "could not be put in the agent's inventory" refusal (10645-10648).
// Which of the two the service answers is read off what the body returns and
// off the object it leaves: the COPY block's 0 is an answer the refusal cannot
// give, and the TAKE block's gone box is the 10650 delete, which runs only once
// `items` answered. The `DEREZ_TO_INVENTORY` debug line (21642) is a server log, no chat,
// and no channel carries it. The temp object's expiry (the `ResetExpire` at
// `SceneObjectPart.cs` 2166) is the simulator's later sweep, which no harness
// runs; the bit and its full update are what the call leaves.

using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DereTransferOwnershipSet : RecordingSet
    {
        public override string Name => "derez-transfer-ownership";

        public override string Record(string revision, bool yengine) => RunDto(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs
        {
            get
            {
                var files = new List<(string Name, string Text)>();
                foreach (DtoRig rig in DtoRigs())
                    files.Add((rig.File, rig.Script));
                return files;
            }
        }
    }

    // ── The pinned agents and keys ────────────────────────────────────────────

    // Every one non-zero and distinct, and none any other recording set uses:
    // the 451x tails are this row's. The scripted prim's owner is DtoOwner,
    // which is also the owner of the boxes the `owner` rig derez's.
    private static readonly UUID DtoOwner = new("00000000-0000-0000-0000-000000004510");
    private static readonly UUID DtoOther = new("00000000-0000-0000-0000-000000004511");
    private static readonly UUID DtoTarget = new("00000000-0000-0000-0000-000000004512");
    private static readonly UUID DtoAbsent = new("00000000-0000-0000-0000-000000004513");

    /// <summary>The scripted prim, whose own key the self-derez cases name.</summary>
    private static readonly UUID DtoHostPart = new("00000000-0000-0000-0000-000000004514");

    // The boxes. Each is one key of its own, pinned before it enters the scene.
    private static readonly UUID DtoOwnerBox = new("00000000-0000-0000-0000-000000004520");
    private static readonly UUID DtoRezBox = new("00000000-0000-0000-0000-000000004521");
    private static readonly UUID DtoTempBox = new("00000000-0000-0000-0000-000000004522");
    private static readonly UUID DtoToInvBox = new("00000000-0000-0000-0000-000000004523");
    private static readonly UUID DtoStrangerBox = new("00000000-0000-0000-0000-000000004524");

    private static readonly Vector3 DtoAtHost = new(128f, 128f, 25f);
    private static readonly Vector3 DtoAtTarget = new(120f, 128f, 25f);

    /// <summary>Util.cs 54-90: the mask bits the gates read.</summary>
    private const uint DtoTransfer = 1u << 13; // PermissionMask.Transfer, 0x2000
    private const uint DtoCopy = 1u << 15; // PermissionMask.Copy, 0x8000
    private const uint DtoAllAndExport = 0x9e000u; // PermissionMask.AllAndExport

    /// <summary>The `changed` mask `TriggerScriptChangedEvent(Changed.OWNER)` posts.</summary>
    private const int DtoChangedOwner = 0x80;

    /// <summary>One key as the explicit LSL cast the key parameter takes.</summary>
    private static string DtoKey(UUID id) => "(key)\"" + id + "\"";

    /// <summary>One key as the plain string literal the one-argument form takes.</summary>
    private static string DtoText(UUID id) => "\"" + id + "\"";

    // ── The blocks ────────────────────────────────────────────────────────────

    /// <summary>
    /// One harness of the recording: the section it is recorded under, the file
    /// its script is written to, the script text itself, the channel-0 line
    /// count a settled run must say exactly — asserted after the settle in both
    /// shapes, so the two blocks whose call can remove the calling script are
    /// held to the lines they say before the removal takes them (`own-void`'s
    /// two markers, `present-take`'s silence) and a run that said nothing cannot
    /// certify either — whether the block records its state and no queue
    /// (<see cref="RecordsState"/>) or its queue and no state, the box whose
    /// temp bit the block records (null when it records none), and the seeding
    /// that stands the scene up.
    /// </summary>
    private sealed class DtoRig
    {
        public DtoRig(string section, string file, string script, int says,
            (string Name, UUID Key)? tempBox, Action<DtoScene> setup, bool recordsState = false)
        {
            Section = section;
            File = file;
            Script = script;
            Says = says;
            RecordsState = recordsState;
            TempBox = tempBox;
            Setup = setup;
        }

        public string Section { get; }
        public string File { get; }
        public string Script { get; }
        public int Says { get; }
        public bool RecordsState { get; }
        public (string Name, UUID Key)? TempBox { get; }
        public Action<DtoScene> Setup { get; }
    }

    /// <summary>
    /// The seventeen blocks, in the order the recording writes them. The rig
    /// table is the only place a block is named, so the files `Inputs` yields
    /// and the blocks `Record` runs cannot drift apart.
    /// </summary>
    private static List<DtoRig> DtoRigs()
    {
        var rigs = new List<DtoRig>();

        // ── own: the script's own object, by both forms ──
        //
        // The void form has no rezzer test and no self test: the calling object
        // leaves the scene under the call and the script's instances are removed
        // with it (Scene.cs 2938-2939), so the block says its before marker,
        // makes the call and records whatever the removal leaves — the state
        // line is the witness of which.
        rigs.Add(new DtoRig("own", "derez-transfer-ownership-own-void.lsl", DtoVoidScript(
            "own_void_before", "own_void_after",
            "llDerezObject(" + DtoKey(DtoHostPart) + ");"),
            2, null, s => s.EnterHost(), recordsState: true));
        // The two-argument form tests the target's rezzer (21630): the scripted
        // prim enters with the rezzer its constructor gave it — the script
        // owner's uuid — which is neither its own part uuid nor its group uuid,
        // so the same target the void form deletes is refused here.
        rigs.Add(new DtoRig("own", "derez-transfer-ownership-own-2arg.lsl", DtoCaseScript(new[]
        {
            ("own_2arg", "llDerezObject(" + DtoKey(DtoHostPart) + ", 0)"),
        }), 1, null, s => s.EnterHost()));

        // ── owner: another object the script's owner owns ──
        //
        // The void form over the owner's box: no rezzer test, the box leaves and
        // the script lives to say both markers.
        rigs.Add(new DtoRig("owner", "derez-transfer-ownership-owner-void.lsl", DtoVoidScript(
            "owner_void_before", "owner_void_after",
            "llDerezObject(" + DtoKey(DtoOwnerBox) + ");"),
            2, null,
            s =>
            {
                s.EnterHost();
                s.AddBox("owner-box", DtoOwner, DtoOwnerBox, DtoRezSpot(0), UUID.Zero);
            }));
        // The two-argument form over a box the host part rezzed — the rezzer the
        // seeded box carries is the host part's pinned uuid, the state a script
        // rez leaves — by the three wiki flags: die deletes (1), make-temp marks
        // and answers 1, and to-inventory is refused without a viewer session
        // (0, the pin's debug line no chat).
        rigs.Add(new DtoRig("owner", "derez-transfer-ownership-owner-2arg-die.lsl", DtoCaseScript(new[]
        {
            ("owner_2arg_die", "llDerezObject(" + DtoKey(DtoRezBox) + ", 0)"),
        }), 1, null, s =>
        {
            s.EnterHost();
            s.AddBox("rez-box", DtoOwner, DtoRezBox, DtoRezSpot(1), DtoHostPart);
        }));
        rigs.Add(new DtoRig("owner", "derez-transfer-ownership-owner-2arg-temp.lsl", DtoCaseScript(new[]
        {
            ("owner_2arg_temp", "llDerezObject(" + DtoKey(DtoTempBox) + ", 1)"),
        }), 1, ("temp-box", DtoTempBox), s =>
        {
            s.EnterHost();
            s.AddBox("temp-box", DtoOwner, DtoTempBox, DtoRezSpot(2), DtoHostPart);
        }));
        rigs.Add(new DtoRig("owner", "derez-transfer-ownership-owner-2arg-toinv.lsl", DtoCaseScript(new[]
        {
            ("owner_2arg_toinv", "llDerezObject(" + DtoKey(DtoToInvBox) + ", 2)"),
        }), 1, ("toinv-box", DtoToInvBox), s =>
        {
            s.EnterHost();
            s.AddBox("toinv-box", DtoOwner, DtoToInvBox, DtoRezSpot(3), DtoHostPart);
        }));

        // ── stranger: an object the script's owner does not own ──
        //
        // The stranger's box carries the host's uuid as its rezzer in both
        // blocks, so the two-argument form's refusal (0) is the owner test at
        // 21629 and not the rezzer test behind it; the void form answers nothing
        // and the script lives.
        rigs.Add(new DtoRig("stranger", "derez-transfer-ownership-stranger-void.lsl", DtoVoidScript(
            "stranger_void_before", "stranger_void_after",
            "llDerezObject(" + DtoKey(DtoStrangerBox) + ");"),
            2, null, s =>
            {
                s.EnterHost();
                s.AddBox("stranger-box", DtoOther, DtoStrangerBox, DtoRezSpot(0), DtoHostPart);
            }));
        rigs.Add(new DtoRig("stranger", "derez-transfer-ownership-stranger-2arg.lsl", DtoCaseScript(new[]
        {
            ("stranger_2arg", "llDerezObject(" + DtoKey(DtoStrangerBox) + ", 0)"),
        }), 1, null, s =>
        {
            s.EnterHost();
            s.AddBox("stranger-box", DtoOther, DtoStrangerBox, DtoRezSpot(0), DtoHostPart);
        }));

        // ── transfer: to an avatar present and absent, by both forms ──
        //
        // flags 0 hands the calling object to the present wearer the way the
        // scene sells an object "Original": the owner change, the grant reset,
        // the sale reset and the `Changed.OWNER` event the block's changed
        // handler says (10633 over GiveToTempWearer 3977-4010). The case line
        // and the handler's line are the block's two.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-flags0.lsl",
            DtoChangedCaseScript("present_flags0",
                "llTransferOwnership(" + DtoKey(DtoTarget) + ", 0, [])", "present_owner_changed"),
            2, null, s => s.SeedTarget(present: true)));
        // TAKE over a present agent: the copy to the agent's inventory and the
        // removal (10650). The call can remove the calling script's
        // instances, so this block records its state like `own-void` does.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-take.lsl",
            DtoCaseScript(new[]
            {
                ("present_take", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 2, [])"),
            }),
            0, null, s => s.SeedTarget(present: true), recordsState: true));
        // The transfer gate (10629-10630): the scripted prim enters with the
        // transfer bit cleared from both of its masks, so the effective word
        // answers without it and the call refuses with -6.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-noperms.lsl", DtoCaseScript(new[]
        {
            ("present_noperms", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 2, [])"),
        }), 1, null, s => s.SeedTarget(transfer: false, present: true)));
        // The copy gate (10631): the transfer bit stays and the copy bit goes,
        // so a COPY flag refuses with -6 — the two bits are tested apart, the
        // transfer right the block keeps proving the refusal is the copy's.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-nocopy.lsl", DtoCaseScript(new[]
        {
            ("present_nocopy", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 4, [])"),
        }), 1, null, s => s.SeedTarget(copy: false, present: true)));
        // The copy leg with the copy right present: the same `CopyToInventory`
        // the TAKE above rides, answered with `DeRezAction.TakeCopy` (10642) and
        // with no removal behind it, 10650's `if (take)` being the whole
        // difference between the two legs. The object stays in the region under
        // its own owner and the answer is the pin's 0, which the -6 above cannot
        // give; the script lives, so this block records its say and its queue.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-copy.lsl", DtoCaseScript(new[]
        {
            ("present_copy", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 4, [])"),
        }), 1, null, s => s.SeedTarget(present: true)));
        // The argument tests (10621-10623): non-empty options, a flag outside
        // TAKE|COPY, and the two flags together each refuse with -1 before
        // anything moves, so all three share one harness.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-gates.lsl", DtoCaseScript(new[]
        {
            ("present_badopt", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 2, [\"x\"])"),
            ("present_badflag", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 8, [])"),
            ("present_takecopy", "llTransferOwnership(" + DtoKey(DtoTarget) + ", 6, [])"),
        }), 3, null, s => s.SeedTarget(present: true)));
        // The one-argument form over a present agent: no presence test to pass,
        // the owner moves and the answer is 1 (21668-21706).
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-present-1arg.lsl", DtoCaseScript(new[]
        {
            ("present_1arg", "llTransferOwnership(" + DtoText(DtoTarget) + ")"),
        }), 1, null, s => s.SeedTarget(present: true)));
        // The three-argument form over an absent agent: the presence test
        // (10626) answers -2 bare, no shout, and nothing moves.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-absent-3arg.lsl", DtoCaseScript(new[]
        {
            ("absent_3arg", "llTransferOwnership(" + DtoKey(DtoAbsent) + ", 2, [])"),
        }), 1, null, s => s.SeedTarget(present: false)));
        // The one-argument form over the same absent agent: the form has no
        // presence test, so it answers 1 and moves the owner exactly as it does
        // for a present agent — the two one-argument blocks side by side are the
        // witness that the asymmetry is the pin's.
        rigs.Add(new DtoRig("transfer", "derez-transfer-ownership-absent-1arg.lsl", DtoCaseScript(new[]
        {
            ("absent_1arg", "llTransferOwnership(" + DtoText(DtoAbsent) + ")"),
        }), 1, null, s => s.SeedTarget(present: false)));

        return rigs;
    }

    /// <summary>A box's position, one stride east of the scripted prim's.</summary>
    private static Vector3 DtoRezSpot(int stride) => new(128f + 4f * (stride + 1), 128f, 25f);

    // ── The script shapes ─────────────────────────────────────────────────────

    /// <summary>
    /// One case per line, as the scale and return-objects sets build them: the
    /// case name, an equals sign and the answer the pin's function returned,
    /// through `(string)` so an integer, a zero and a negative all say
    /// themselves.
    /// </summary>
    private static string DtoCaseScript((string Name, string Expr)[] cases)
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
    /// A void-form script: a marker before the call and a marker after it. The
    /// void form answers nothing, so the pair is the witness that the call
    /// returned and the script went on — or, in the block whose call removes the
    /// calling object, that it did not.
    /// </summary>
    private static string DtoVoidScript(string before, string after, string call)
    {
        return "default\n{\n    state_entry()\n    {\n"
            + "        llSay(0, \"" + before + "\");\n"
            + "        " + call + "\n"
            + "        llSay(0, \"" + after + "\");\n"
            + "    }\n}\n";
    }

    /// <summary>
    /// The flags-0 transfer script: the case line as everywhere else, plus the
    /// `changed` handler the pin's `Changed.OWNER` event (3999) reaches. The
    /// handler says its fixed line for the owner bit and for no other, so the
    /// recording's second line is the event's own witness.
    /// </summary>
    private static string DtoChangedCaseScript(string name, string expr, string changedLine)
    {
        return "default\n{\n    state_entry()\n    {\n"
            + "        llSay(0, \"" + name + "=\" + (string)(" + expr + "));\n"
            + "    }\n"
            + "    changed(integer mask)\n"
            + "    {\n"
            + "        if (mask & " + DtoChangedOwner + ")\n"
            + "            llSay(0, \"" + changedLine + "\");\n"
            + "    }\n"
            + "}\n";
    }

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The seventeen blocks, one harness each, built and finished before the
    /// next is. The delete the derez and TAKE paths run removes the group on
    /// the calling thread (Scene.cs 2972-2978 through UnlinkSceneObject, which
    /// sets IsDeleted at 3009), so every block's state is decided when its
    /// script settles and no holder outlives the block that made it.
    /// </summary>
    private static string RunDto(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        foreach (DtoRig rig in DtoRigs())
        {
            string script = rig.Script;
            string hash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));

            using var h = DtoHarness(yengine);
            var scene = new DtoScene(h);
            rig.Setup(scene);
            var run = RunDtoSection(h, scene, script, rig.Says, rig.RecordsState);

            Line(sb, "section " + rig.Section);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + hash);
            WriteDtoSaid(sb, run.Said);
            WriteDtoBoxes(sb, h, scene);
            if (scene.TransferBlocks)
                Line(sb, "owner own " + scene.PartGroup.OwnerID);
            if (rig.TempBox is (string tempName, UUID tempKey))
            {
                SceneObjectGroup box = scene.Boxes[tempName];
                Require(box.RootPart.UUID == tempKey,
                    "the temp box '" + tempName + "' is not the key the rig named");
                bool temp = ((int)box.RootPart.Flags & (int)PrimFlags.TemporaryOnRez) != 0;
                Line(sb, "temp " + tempName + (temp ? " on" : " off"));
            }
            if (run.State != null)
                Line(sb, "state " + run.State);
            if (run.Queue != null)
                Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the derez and transfer blocks: the chat config and the
    /// ChatModule that records every llSay, and the BasicInventoryAccessModule
    /// the pin's TAKE and COPY paths need — without one, 10635-10640 answers the
    /// "cannot deliver" refusal for every TAKE and COPY case, which is the pin's
    /// own no-module answer and not this row's recording. The module enables
    /// itself only from the config, as Q456's return harness found: the
    /// `Modules:InventoryAccessModule` entry is set and the registration
    /// required here rather than left to the run.
    /// </summary>
    private static SchedulerHarness DtoHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            cfg.AddConfig("Modules").Set("InventoryAccessModule", "BasicInventoryAccessModule");
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(), new BasicInventoryAccessModule());
        Require(h.Scene.RequestModuleInterface<IInventoryAccessModule>() != null,
            "the scene has no inventory access module, so every TAKE and COPY case would answer the no-module refusal");
        return h;
    }

    /// <summary>
    /// One block's run: rez the block's script into the scripted part, pump
    /// until the script settled and said every expected line, and record the
    /// lines, the state (for a block whose call can remove the calling script),
    /// the queue and the post-run readings.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, string State, int? Queue) RunDtoSection(
        SchedulerHarness h, DtoScene scene, string script, int says, bool recordsState)
    {
        UUID item = h.RezScriptInto(scene.Part, script);
        var tap = new EventTap(h, item);
        string state = null;
        int? queue = null;
        if (recordsState)
        {
            // The block whose call can remove the calling script's instances:
            // settle on the state the removal leaves — `Killed` when it stopped
            // the script, `Waiting` when the running execution carried on, the
            // harness's `(no interpreter)` reading when the removal already
            // took it — the three outcomes the recording's `state` line names
            // and no other, then settle for two seconds so the holder is
            // accounted for before the next harness is built, then hold the run
            // to the channel-0 count the block's script says before the removal
            // takes it (`own-void`'s two markers, `present-take`'s silence) — a
            // block that said nothing fails here instead of certifying an empty
            // section. No queue line: the read needs the interpreter the
            // removal may have taken.
            if (!tap.PumpUntil(() =>
                {
                    string st = h.RunStateOf(item);
                    return st == "Killed" || st == "Waiting" || st == "(no interpreter)";
                }, Cap))
            {
                throw new InvalidOperationException(
                    "the derez-transfer-ownership script did not settle: " + h.Diagnose(item));
            }
            tap.PumpFor(TimeSpan.FromSeconds(2));
            if (DtoMarkers(h) != says)
                throw new InvalidOperationException(
                    $"the derez-transfer-ownership run said {DtoMarkers(h)} lines on channel 0, not {says}");
            state = h.RunStateOf(item);
        }
        else
        {
            if (!tap.PumpUntil(() => DtoMarkers(h) >= says && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the derez-transfer-ownership script did not say every case: " + h.Diagnose(item));
            // A fixed window after it, so a line that comes later is recorded too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the derez-transfer-ownership script is " + h.RunStateOf(item));
            queue = tap.Queue().Count;
            if (DtoMarkers(h) != says)
                throw new InvalidOperationException(
                    $"the derez-transfer-ownership run said {DtoMarkers(h)} lines on channel 0, not {says}");
        }

        return (h.SaidOn.ToList(), state, queue);
    }

    /// <summary>
    /// How many lines the script itself said on channel 0. The engine's own
    /// error shouts on the debug channel are not the script's and are not
    /// counted here; `WriteDtoSaid` accounts for every one of them it finds.
    /// </summary>
    private static int DtoMarkers(SchedulerHarness h) => h.SaidOn.Count(s => s.Channel == 0);

    /// <summary>
    /// One block's said lines. Every line the recording carries is on channel 0;
    /// a line on any other channel fails the run, with one exception that is the
    /// pin's own and not the script's.
    ///
    /// The two texts `llTransferOwnership` shouts (10638 and 10647) ride the
    /// debug channel with `ShoutError`'s "Script error: " prefix in front
    /// (`LSLSystemAPI.cs` 658-663), so a block whose copy refuses hears a line
    /// on 2147483647 as well as its own llSay lines. Those are the engine
    /// speaking, not the script, and this row's line vocabulary has no kind for
    /// them, so they are not recorded — but they are accounted for: a
    /// debug-channel line must end with one of the two texts, and a line on any
    /// channel that is neither 0 nor the debug channel fails the run.
    /// </summary>
    private static void WriteDtoSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel == 0)
            {
                Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
                continue;
            }
            Require(channel == DtoDebugChannel,
                "the derez-transfer-ownership run said on channel " + channel.ToString(CultureInfo.InvariantCulture)
                + ", which is neither 0 nor the error channel");
            Require(DtoErrorShouts.Any(shout => message.EndsWith(shout, StringComparison.Ordinal)),
                "the derez-transfer-ownership run said an unrecognised error line: " + message);
        }
    }

    /// <summary>SlConst.cs 77: the error channel ShoutError speaks on.</summary>
    private const int DtoDebugChannel = 2147483647;

    /// <summary>
    /// The two texts `llTransferOwnership` shouts, each with `ShoutError`'s
    /// "Script error: " prefix in front (662). Only the reason is matched, so a
    /// prefix the chat module rewrites cannot fail a correct run.
    /// </summary>
    private static readonly string[] DtoErrorShouts =
    {
        "llTransferOwnership: this region cannot deliver an object to an inventory",
        "llTransferOwnership: the object could not be put in the agent's inventory",
    };

    /// <summary>
    /// One block's box lines, every box it seeded sorted by name, plus the
    /// scripted prim under `own-box` in every block that derez's it or
    /// transfers it. The state is read once, after the run, and is never
    /// polled: the delete the derez and TAKE paths run sets `IsDeleted` on the
    /// calling thread (Scene.cs 2972-2978 through UnlinkSceneObject, which sets
    /// it at 3009), so a box the call removed is gone by the time the script
    /// settles.
    /// </summary>
    private static void WriteDtoBoxes(StringBuilder sb, SchedulerHarness h, DtoScene scene)
    {
        var boxes = new Dictionary<string, SceneObjectGroup>(scene.Boxes, StringComparer.Ordinal);
        if (scene.TransferBlocks || scene.HostBoxed)
            boxes["own-box"] = scene.PartGroup;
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
    /// One harness's scene: the harness, the scripted part under the pinned
    /// owner and key, and the boxes it seeded by the name the recording prints.
    /// The scripted part is built before the seeding, as every other set's host
    /// part is; the mask seeding a gate block needs lands on it before it enters
    /// the scene, and each seeding requires the effective permission word it
    /// means to answer.
    /// </summary>
    private sealed class DtoScene
    {
        public DtoScene(SchedulerHarness harness)
        {
            H = harness;
            Part = new SceneObjectPart(DtoOwner, PrimitiveBaseShape.Default, Vector3.Zero,
                Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = DtoHostPart,
                Scale = Vector3.One,
            };
        }

        public SchedulerHarness H { get; }
        public SceneObjectPart Part { get; }
        public SceneObjectGroup PartGroup { get; private set; }
        public Dictionary<string, SceneObjectGroup> Boxes { get; } = new(StringComparer.Ordinal);
        public bool TransferBlocks { get; private set; }
        public bool HostBoxed { get; private set; }

        /// <summary>
        /// The scripted prim enters the scene at its pinned key and position,
        /// with the rezzer its constructor gave it — the script owner's uuid,
        /// which is neither its own part uuid nor its group uuid, so the
        /// two-argument derez form refuses it — and without the transfer or
        /// copy bits touched. The blocks that derez it record it as `own-box`;
        /// the transfer blocks seed through <see cref="SeedTarget"/> instead,
        /// which enters it and seats the agent.
        /// </summary>
        public void EnterHost()
        {
            Require(PartGroup == null, "the scripted prim entered the scene twice");
            PartGroup = new SceneObjectGroup(Part);
            Require(H.Scene.AddNewSceneObject(PartGroup, false), "the scripted prim did not enter the scene");
            PartGroup.UpdateGroupPosition(DtoAtHost);
            Require(Vector3.Distance(PartGroup.AbsolutePosition, DtoAtHost) < 0.01f,
                "the scripted prim is at " + PartGroup.AbsolutePosition + ", not " + DtoAtHost);
            Require(H.Scene.GetSceneObjectPart(DtoHostPart)?.ParentGroup == PartGroup,
                "the scene does not resolve the scripted prim by its pinned key");
            Require(PartGroup.OwnerID == DtoOwner,
                "the scripted prim's owner is " + PartGroup.OwnerID + ", not the script owner");
            Require(PartGroup.RezzerID == DtoOwner,
                "the scripted prim carries the rezzer " + PartGroup.RezzerID + ", not " + DtoOwner
                + " the SceneObjectPart constructor gives it (SceneObjectPart.cs 486)");
            PartGroup.InvalidateDeepEffectivePerms();
            HostBoxed = true;
        }

        /// <summary>
        /// The scripted prim enters the scene with the transfer or the copy bit
        /// cleared from both of its masks as the gate blocks need, and with the
        /// target agent seated as a root presence when the block names one
        /// present. The effective permission word is required to answer the
        /// masks before the run, so a gate block records the gate it means.
        /// </summary>
        public void SeedTarget(bool transfer = true, bool copy = true, bool present = true)
        {
            TransferBlocks = true;
            uint masks = DtoAllAndExport;
            if (!transfer)
                masks &= ~DtoTransfer;
            if (!copy)
                masks &= ~DtoCopy;
            Part.BaseMask = masks;
            Part.OwnerMask = masks;
            EnterHost();
            bool hasTransfer = (PartGroup.EffectiveOwnerPerms & DtoTransfer) != 0;
            bool hasCopy = (PartGroup.EffectiveOwnerPerms & DtoCopy) != 0;
            Require(hasTransfer == transfer,
                "the scripted prim's effective owner perms answer transfer " + hasTransfer + ", not " + transfer);
            Require(hasCopy == copy,
                "the scripted prim's effective owner perms answer copy " + hasCopy + ", not " + copy);
            if (present)
            {
                Viewer(H, DtoTarget, DtoAtTarget);
                var sp = H.Scene.GetScenePresence(DtoTarget);
                Require(sp != null && !sp.IsChildAgent,
                    "the harness did not seat the target as a root agent");
            }
        }

        /// <summary>
        /// One box, by a pinned key, on a pinned position, with the rezzer the
        /// block's two-argument cases read: zero for the box the void form
        /// takes, or the scripted prim's own uuid for the boxes the host
        /// "rezzed" — the state a script rez leaves.
        /// </summary>
        public void AddBox(string name, UUID owner, UUID uuid, Vector3 at, UUID rezzer)
        {
            var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
                Quaternion.Identity, Vector3.Zero)
            {
                Name = name,
                UUID = uuid,
                Scale = Vector3.One,
                RezzerID = rezzer,
            };
            var group = new SceneObjectGroup(part);
            Require(H.Scene.AddNewSceneObject(group, false), "the box '" + name + "' did not enter the scene");
            group.InvalidateDeepEffectivePerms();
            group.UpdateGroupPosition(at);
            Require(Vector3.Distance(group.AbsolutePosition, at) < 0.01f,
                "the box '" + name + "' is at " + group.AbsolutePosition + ", not " + at);
            Require(H.Scene.GetSceneObjectPart(uuid)?.ParentGroup == group,
                "the scene does not resolve the box '" + name + "' by its pinned key");
            Require(group.RezzerID == rezzer,
                "the box '" + name + "' carries the rezzer " + group.RezzerID + ", not " + rezzer);
            Boxes.Add(name, group);
        }
    }
}