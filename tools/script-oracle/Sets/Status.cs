// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// status.txt: Q469's llSetStatus, llGetStatus, llVolumeDetect, llCollisionFilter,
// llPassCollisions, llGetPhysicsMaterial and llSetPhysicsMaterial recording (the
// P4.G8.6 Status, volume detect, materials and collision filters row), in seven
// sections:
//
// - status: solo prims, one per family of bits. Every STATUS_* bit is set and read
//   back through llGetStatus, and the part's stored state is written beside it.
//   The reads are the ones that separate the implementations: the axis bits answer
//   inverted (the lock is the bit in the root's RotationAxisLocks and
//   GetAxisRotation answers 1 while the bit is clear - SceneObjectGroup.cs
//   SetAxisRotation 6212 and the axisSelect enum at 96-104), so locking x answers
//   0 and freeing it answers 1; STATUS_BLOCK_GRAB and STATUS_BLOCK_GRAB_OBJECT are
//   one property (LSLSystemAPI.cs 2477-2478 and 2529-2531), so either bit's write
//   answers 1 on both reads and the word that holds both clears both; llGetStatus
//   switches on single values (2518-2546, default 0) while llSetStatus tests each
//   bit with its own guard (2451-2497), so a combined word sets every bit it names
//   and reads 0, and status 0 sets nothing. STATUS_PHYSICS goes through
//   SetObjectPhysics, whose size refusal (a part's Scale over World.m_maxPhys,
//   2505-2512) the parts here never reach at Scale one, and the inert Jolt actor
//   the harness stands up answers the flag's read on and off.
// - linkstatus: the same writes from a child prim (link 2). The group calls take
//   the object: an axis lock from the child writes the ROOT's RotationAxisLocks
//   (the child's own stay 0) and reads back through the root's, and PHANTOM
//   reaches every part through the group's UpdateFlags. The part-owned calls stay
//   on the child: BlockGrab is the host's property, so the root's reads false,
//   while DIE_AT_EDGE, RETURN_AT_EDGE and SANDBOX are written and read through the
//   root (SceneObjectPart.cs 2612-2626, 3781-3789 - SetDieAtEdge, SetReturnAtEdge and
//   SetStatusSandbox all take the RootPart), and the child's own stored die bit
//   stays false under a read that answers 1.
// - volume: llVolumeDetect on and off, and the two flag interactions. The pin
//   writes the ROOT part whatever the host (LSLSystemAPI.cs 11359-11365) and also
//   records the argument in the script's MiscAttributes, which no read answers -
//   the state is the flag. UpdatePrimFlags forces phantom on with volume detect
//   and forces it off when volume detect goes off (SceneObjectPart.cs 4943-4949),
//   so turning phantom off on a volume-detect prim answers 1 (the group passes the
//   current IsVolumeDetect into UpdateFlags) and turning volume detect off after
//   that clears the phantom bit. The chain part runs on, off and on again.
// - volumelink: the child's llVolumeDetect reaches the whole linkset, because it
//   is the root's call, and so does the root's; the state lines carry both parts'
//   bits.
// - materials: llGetPhysicsMaterial answers a list of four floats in the order
//   gravity, restitution, friction, density (LSLSystemAPI.cs 2628-2639), read here
//   through the tool's exact float text so a value one ulp off reads differently.
//   llSetPhysicsMaterial's mask picks the fields (2641-2668, the bits at
//   SlConst.cs 61-64), an unselected field keeps the part's current value, and the
//   part's setters ignore a value outside their range without storing it
//   (SceneObjectPart.cs 1978-2068: density 1..22587, gravity -1..28, friction
//   0..255, restitution 0..1). The cases: the defaults, each field alone, all
//   four, mask 0, four values under every range, the four at the low edge, the
//   four at the high edge, one field over its range beside three inside it, and
//   an attachment part, where the call is refused silently (2645-2646).
// - filter: llCollisionFilter's stored encoding and what it then answers. The
//   name is lowercased with the invariant culture and the id becomes its canonical
//   text (11338-11347), and SetCollisionFilter packs the pair into a type and a
//   string (SceneObjectPart.cs 2787-2815: 0 none, -1 disable all, 1 and 11 reject
//   or accept by name, 2 and 12 by id, 3 and 13 by both, the both-string being the
//   name and the id concatenated). Each part's block carries the stored type and
//   name and the answer to three fixed probes - a prim named box, the same name in
//   another case, and a differently named prim - read through the pin's own
//   CollisionFilteredOut (2823-2845), which compares names case-insensitively. An
//   unparseable id leaves the name-only branch, and so does the zero key: it
//   parses where that text does not, and the pin's `objectID == UUID.Zero` test
//   (11343) collapses it to the empty string as a refusal does. Both arguments
//   empty with FALSE is the disable-all the engine's own drop answers. Both
//   parities of the two id branches are carried: an id alone under FALSE stores 2
//   and a name and an id under FALSE store 3, and without those two cases the
//   section answers no probe against the predicate's two reject-by-id arms.
// - passcollide: the collision door itself. Each case is a linkset whose child is
//   driven against script-less scene prims through the part's own
//   PhysicsCollision (SceneObjectPart.cs 2982-3129) with one CollisionEventUpdate,
//   the call the physics engines make: the started colliders go to
//   SendCollisionEvent, which builds the detect arguments through the TARGET's
//   filter, notifies the target's prim and, when PassCollisions is set, notifies
//   the root through the ROOT's filter (2937-2961 and 2903-2933). The engine then
//   filters the posted records once more against the prim it posts to and drops
//   the event when none survive (PhloxEngine.cs 1229-1275), so a case whose
//   filter rejects every collider records no event at all.
//
//   Every case drives both colliders, and the script says the detected count -
//   2 where nothing is dropped, 1 where a filter takes one out, and nothing where
//   it takes both. Which collider survived is on the `record` lines, keyed and
//   named, read off the posted event's own detect array; the handler cannot say
//   it, for the two reasons `StCollisionScript`'s comment records. The link
//   number on every record is the link number of the part the physics update
//   named - the child's, 2 - because `CreateColliderArgs` is an instance method
//   on that part and `CreateDetObject` stamps `this.LinkNum` (2860); the root's
//   event carries 2 as well, which is what the `link` field below measures and
//   what a stamp read off the destination would get wrong.
//
//   The cases: no filter (the child is notified with both and the root is not -
//   PassCollisions defaults false), llPassCollisions (both sides, two records
//   each), reject by name (crate passes, box does not), accept by name (only box,
//   so crate is the one dropped), disable all (no event at all), a root filter
//   with the child passing collisions (the child takes both and the root's filter
//   leaves it crate), accept by id (box passes on its id, crate does not), and an
//   uppercase filter name against a lowercase collider name.
//
// What the recording does not carry, and why:
// - The started and ended state a prim keeps between collisions (m_lastColliders,
//   3113-3128) and the combined-event mask's role. Every case here is a first
//   contact on a fresh prim, so every drive posts collision_start only; the repeat
//   and end events belong to the production collision door, which frame.rs names
//   as P5.47b's and P4.G26.8's.
// - The detect record's population. The engine fills a record's type, position,
//   rotation, velocity, owner, group and name from the scene
//   (DetectParams.Populate), and the type carries the scripted and active bits
//   (Helpers.cs 290-302); that population is the detect row's (Q494), so the
//   replay feeds the door the records this file carries and the link number the
//   door stamps is the one asserted.
// - PhySleep, the actor pushes the material setters make, the capacity recheck
//   beside the size refusal, and the MiscAttributes write llVolumeDetect makes:
//   none is observable here (PhySleep sleeps only under the physics throttle, the
//   inert actor takes no push, and no read answers the attribute).
//
// The Rust compare in crates/ferroan-scene/src/frame/tests/status_replay.rs
// replays every section on the Ferroan frame: each part's own script runs through
// the region-start path and says what the pin's script said, the part's state is
// read back through the frame's own test request, and the collision cases are
// driven through the frame's door seam with the records this file carries.

using CollisionEventUpdate = OpenSim.Region.PhysicsModules.SharedBase.CollisionEventUpdate;
using ContactPoint = OpenSim.Region.PhysicsModules.SharedBase.ContactPoint;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class StatusSet : RecordingSet
    {
        public override string Name => "status";

        public override string Record(string revision, bool yengine) => RunStatus(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs
        {
            get
            {
                foreach (StSolo part in StatusAllSolos())
                    yield return ($"status-{part.Key}.lsl", StScript(part.Calls));
                foreach (StLink link in StatusAllLinks())
                {
                    // Every script the pin compiled gets a file, including the
                    // collision cases' no-call sides: the recording writes a
                    // `script` line for each of them, and the replay ties each
                    // line's hash to the bytes on disk.
                    if (link.BothScripted || link.RootCalls is { Length: > 0 })
                        yield return ($"status-{link.Key}-root.lsl", StCollisionScript(link.Key + "-root", link.RootCalls));
                    if (link.BothScripted || link.ChildCalls is { Length: > 0 })
                        yield return ($"status-{link.Key}-child.lsl", StCollisionScript(link.Key + "-child", link.ChildCalls));
                }
            }
        }
    }

    // ── The parts ─────────────────────────────────────────────────────────────

    /// <summary>
    /// One solo part of a section: the key its script's lines carry, the part
    /// number its uuid is built from, its name, whether the Physics flag lands
    /// after the add, whether its group is an attachment, and the calls its script
    /// makes.
    /// </summary>
    private sealed record StSolo(string Key, int Uuid, string Name, bool Physics, bool Attachment, string[] Calls);

    /// <summary>
    /// One linkset part: the key, the root's and the child's part numbers, the
    /// calls each side's script makes, and whether both sides hold a script
    /// whatever their calls. A side with no calls holds no script in the link
    /// sections, which is what the look-at set's link parts are; the collision
    /// cases give both sides a script even where one makes no call, so a side
    /// that must stay silent is silent against a handler that could have said.
    /// <see cref="BothScripted"/> is what the input list below keys on, so every
    /// script the pin compiled has a file the replay can tie to its own hash.
    /// </summary>
    private sealed record StLink(
        string Key,
        int RootUuid,
        int ChildUuid,
        string[] RootCalls,
        string[] ChildCalls,
        bool BothScripted = false);

    /// <summary>
    /// One collision case: the linkset's key and part numbers, both sides' calls,
    /// the colliders the child is driven against by name, and the say lines each
    /// side must answer with - each one the side's prefix and the detected count,
    /// and empty for the side that must stay silent.
    /// </summary>
    private sealed record StCollide(
        string Key,
        int RootUuid,
        int ChildUuid,
        string[] RootCalls,
        string[] ChildCalls,
        string[] ColliderNames,
        string[] ExpectChild,
        string[] ExpectRoot);

    // The uuids of the recording's parts, in the item's 4690 block: the parts at
    // 0001-0080, the filter probes at 0061-0063 and the two collider prims at
    // 0091-0092. The replay test holds the same values.
    private static UUID StUuid(int n) => new("00000000-0000-0000-0000-00004690" + n.ToString("X4"));

    private const string StBoxName = "box";
    private const string StCrateName = "crate";
    private static readonly Vector3 StBoxAt = new(1f, 2f, 3f);
    private static readonly Vector3 StCrateAt = new(4f, 5f, 6f);

    /// Both colliders, every collision case. A filter that takes one out of two
    /// leaves a count the handler can say; a filter that takes one out of one
    /// leaves the same count an unfiltered drive does, and the recording could
    /// not tell the two parities apart from what the script said.
    private static readonly string[] StBoth = { StBoxName, StCrateName };

    // The three fixed probes the filter section answers: a prim named box, the same
    // name under another case, and a differently named prim, under ids no part of
    // the recording carries.
    private static readonly (UUID Key, string Name)[] StProbes =
    {
        (StUuid(0x61), StBoxName),
        (StUuid(0x62), "Box"),
        (StUuid(0x63), StCrateName),
    };

    // ── The tables ────────────────────────────────────────────────────────────

    private static StSolo[] StatusBitParts => new StSolo[]
    {
        // The physics bit: the size refusal never fires at Scale one, and the inert
        // actor answers the flag's read on and off.
        new("st-physics", 0x01, PrimName, false, false, new[]
        {
            "llSetStatus(1, TRUE);",
            StSayInt("st-physics on", "(string)llGetStatus(1)"),
            "llSetStatus(1, FALSE);",
            StSayInt("st-physics off", "(string)llGetStatus(1)"),
        }),
        // The three axis bits, then the word that holds all three: set together,
        // read one by one, read as a word (0 - the switch has no combined case),
        // then cleared. The setter's TRUE is the unlock, which is why "on" answers
        // 1 and "off" answers 0 here and nowhere else in this file: the pin reads
        // zero as locked (`SetAxisRotation`, 6217) and the getter answers 1 while
        // the lock bit is clear (`GetAxisRotation`, 6249-6262). A row that locked
        // on TRUE, or that answered the lock bit instead of its complement, says
        // the reverse of every line below.
        new("st-axes", 0x02, PrimName, false, false, new[]
        {
            "llSetStatus(2, TRUE);",
            StSayInt("st-axes x on", "(string)llGetStatus(2)"),
            "llSetStatus(2, FALSE);",
            StSayInt("st-axes x off", "(string)llGetStatus(2)"),
            "llSetStatus(4, TRUE);",
            StSayInt("st-axes y on", "(string)llGetStatus(4)"),
            "llSetStatus(4, FALSE);",
            StSayInt("st-axes y off", "(string)llGetStatus(4)"),
            "llSetStatus(8, TRUE);",
            StSayInt("st-axes z on", "(string)llGetStatus(8)"),
            "llSetStatus(8, FALSE);",
            StSayInt("st-axes z off", "(string)llGetStatus(8)"),
            "llSetStatus(14, TRUE);",
            StSayInt("st-axes all on", J("(string)llGetStatus(2)", "(string)llGetStatus(4)", "(string)llGetStatus(8)")),
            StSayInt("st-axes word", "(string)llGetStatus(14)"),
            "llSetStatus(14, FALSE);",
            StSayInt("st-axes all off", J("(string)llGetStatus(2)", "(string)llGetStatus(4)", "(string)llGetStatus(8)")),
        }),
        new("st-phantom", 0x03, PrimName, false, false, new[]
        {
            "llSetStatus(16, TRUE);",
            StSayInt("st-phantom on", "(string)llGetStatus(16)"),
            "llSetStatus(16, FALSE);",
            StSayInt("st-phantom off", "(string)llGetStatus(16)"),
        }),
        // The two grab bits are one property: either write answers on both reads,
        // and the word that holds both clears both. Status 0 sets nothing, so the
        // read after it still answers the grab's own state.
        new("st-grab", 0x04, PrimName, false, false, new[]
        {
            "llSetStatus(64, TRUE);",
            StSayInt("st-grab one", J("(string)llGetStatus(64)", "(string)llGetStatus(1024)")),
            "llSetStatus(1024, TRUE);",
            StSayInt("st-grab both", J("(string)llGetStatus(64)", "(string)llGetStatus(1024)")),
            "llSetStatus(0, TRUE);",
            StSayInt("st-grab zero", "(string)llGetStatus(64)"),
            "llSetStatus(1088, FALSE);",
            StSayInt("st-grab off", J("(string)llGetStatus(64)", "(string)llGetStatus(1024)")),
        }),
        new("st-shadows", 0x05, PrimName, false, false, new[]
        {
            "llSetStatus(512, TRUE);",
            StSayInt("st-shadows on", "(string)llGetStatus(512)"),
            "llSetStatus(512, FALSE);",
            StSayInt("st-shadows off", "(string)llGetStatus(512)"),
        }),
        // The two edge bits, the word that holds both (0 on the read), then each
        // cleared on its own.
        new("st-edge", 0x06, PrimName, false, false, new[]
        {
            "llSetStatus(128, TRUE);",
            StSayInt("st-edge die", "(string)llGetStatus(128)"),
            "llSetStatus(256, TRUE);",
            StSayInt("st-edge return", "(string)llGetStatus(256)"),
            StSayInt("st-edge word", "(string)llGetStatus(384)"),
            "llSetStatus(128, FALSE);",
            StSayInt("st-edge die off", J("(string)llGetStatus(128)", "(string)llGetStatus(256)")),
            "llSetStatus(256, FALSE);",
            StSayInt("st-edge return off", "(string)llGetStatus(256)"),
        }),
        new("st-sandbox", 0x07, PrimName, false, false, new[]
        {
            "llSetStatus(32, TRUE);",
            StSayInt("st-sandbox on", "(string)llGetStatus(32)"),
            "llSetStatus(32, FALSE);",
            StSayInt("st-sandbox off", "(string)llGetStatus(32)"),
        }),
        // The two flag bits in one word, which is the case that tells the pin's
        // re-read apart from a port that reads both bits before either write.
        // Each flag write runs the group's `UpdateFlags`, and
        // `ScriptSetPhysicsStatus` passes `IsPhantom` in while
        // `ScriptSetPhantomStatus` passes `UsesPhysics`
        // (`SceneObjectGroup.cs` 3601-3618), so the phantom write of a word
        // naming both sees the physics write's result: 17 on a part holding
        // neither leaves both on, where a port that read both first leaves
        // physics off and phantom on. Nothing above reaches it — `st-physics`
        // and `st-phantom` each write one bit, and `st-grab`'s combined word
        // 1088 holds the two grab bits, neither of them a flag bit. The word
        // read answers 0, the getter's switch having no combined case
        // (`LSLSystemAPI.cs` 2518-2546), as it does for the axes and the edge
        // bits. `st-flags-on` leaves the word set so the part's stored `flags`
        // line carries both bits after the script settles, and `st-flags-off`
        // clears it from both on and reads both back.
        new("st-flags-on", 0x08, PrimName, false, false, new[]
        {
            "llSetStatus(17, TRUE);",
            StSayInt("st-flags-on word", "(string)llGetStatus(17)"),
            StSayInt("st-flags-on bits", J("(string)llGetStatus(1)", "(string)llGetStatus(16)")),
        }),
        new("st-flags-off", 0x09, PrimName, false, false, new[]
        {
            "llSetStatus(17, TRUE);",
            StSayInt("st-flags-off on", J("(string)llGetStatus(1)", "(string)llGetStatus(16)")),
            "llSetStatus(17, FALSE);",
            StSayInt("st-flags-off off", J("(string)llGetStatus(1)", "(string)llGetStatus(16)")),
        }),
    };

    private static StLink[] StatusLinkParts => new StLink[]
    {
        // The axis locks are the object's: the child writes the root's and reads
        // them back through it. The last write locks all three, so the root's own
        // lock byte reads 14 while the child's reads 0 - the byte is the root's
        // field alone, and the getter's answers are its complement. "on" and
        // "off" carry the setter's polarity, as the solo axis case's comment
        // records.
        new("ls-axes", 0x11, 0x12, null, new[]
        {
            "llSetStatus(2, TRUE);",
            StSayInt("ls-axes x on", "(string)llGetStatus(2)"),
            "llSetStatus(4, TRUE);",
            "llSetStatus(8, TRUE);",
            StSayInt("ls-axes all on", J("(string)llGetStatus(2)", "(string)llGetStatus(4)", "(string)llGetStatus(8)")),
            "llSetStatus(14, FALSE);",
            StSayInt("ls-axes all off", J("(string)llGetStatus(2)", "(string)llGetStatus(4)", "(string)llGetStatus(8)")),
        }),
        // BlockGrab is the host's own property, so the root's stays false.
        new("ls-grab", 0x13, 0x14, null, new[]
        {
            "llSetStatus(64, TRUE);",
            StSayInt("ls-grab child", J("(string)llGetStatus(64)", "(string)llGetStatus(1024)")),
        }),
        // The edge bits and the sandbox flag are written and read through the root.
        new("ls-edge", 0x15, 0x16, null, new[]
        {
            "llSetStatus(128, TRUE);",
            "llSetStatus(256, TRUE);",
            StSayInt("ls-edge child", J("(string)llGetStatus(128)", "(string)llGetStatus(256)")),
        }),
        // Phantom reaches every part through the group.
        new("ls-phantom", 0x17, 0x18, null, new[]
        {
            "llSetStatus(16, TRUE);",
            StSayInt("ls-phantom", "(string)llGetStatus(16)"),
        }),
        new("ls-sandbox", 0x19, 0x1A, null, new[]
        {
            "llSetStatus(32, TRUE);",
            StSayInt("ls-sandbox", "(string)llGetStatus(32)"),
        }),
    };

    private static StSolo[] VolumeParts => new StSolo[]
    {
        new("vd-on", 0x21, PrimName, false, false, new[]
        {
            "llVolumeDetect(TRUE);",
            StSay("vd-on"),
        }),
        new("vd-off", 0x22, PrimName, false, false, new[]
        {
            "llVolumeDetect(FALSE);",
            StSay("vd-off"),
        }),
        // On, off and on again: the phantom bit follows volume detect down with it
        // and back up.
        new("vd-chain", 0x23, PrimName, false, false, new[]
        {
            "llVolumeDetect(TRUE);",
            "llVolumeDetect(FALSE);",
            "llVolumeDetect(TRUE);",
            StSay("vd-chain"),
        }),
        // Phantom off on a volume-detect prim: the group passes the current volume
        // detect into the flag update, which forces phantom on again.
        new("vd-phantom-off", 0x24, PrimName, false, false, new[]
        {
            "llVolumeDetect(TRUE);",
            "llSetStatus(16, FALSE);",
            StSayInt("vd-phantom-off", "(string)llGetStatus(16)"),
        }),
        // Volume detect off after that clears the phantom bit volume detect had
        // forced on, so the getter's phantom arm answers 0 where the case above
        // answered 1 - and the section's state lines carry the two bits the
        // clearing leaves, `volume=0 phantom=0`, where that case carries
        // `volume=1 phantom=1`.
        new("vd-phantom-clear", 0x25, PrimName, false, false, new[]
        {
            "llVolumeDetect(TRUE);",
            "llSetStatus(16, FALSE);",
            "llVolumeDetect(FALSE);",
            StSayInt("vd-phantom-clear", "(string)llGetStatus(16)"),
        }),
    };

    private static StLink[] VolumeLinkParts => new StLink[]
    {
        // The child's call is the root's: the whole linkset takes the bit.
        new("vl-child", 0x31, 0x32, null, new[]
        {
            "llVolumeDetect(TRUE);",
            StSay("vl-child"),
        }),
        // And so is the root's.
        new("vl-root", 0x33, 0x34, new[]
        {
            "llVolumeDetect(TRUE);",
            StSay("vl-root"),
        }, null),
    };

    private static StSolo[] MaterialParts => new StSolo[]
    {
        new("mat-default", 0x41, PrimName, false, false, StMaterial("mat-default")),
        new("mat-density", 0x42, PrimName, false, false,
            StMaterial("mat-density", "llSetPhysicsMaterial(1, 0.0, 0.0, 0.0, 250.0);")),
        new("mat-gravity", 0x43, PrimName, false, false,
            StMaterial("mat-gravity", "llSetPhysicsMaterial(8, 2.0, 0.0, 0.0, 0.0);")),
        new("mat-restitution", 0x44, PrimName, false, false,
            StMaterial("mat-restitution", "llSetPhysicsMaterial(4, 0.0, 0.75, 0.0, 0.0);")),
        new("mat-friction", 0x45, PrimName, false, false,
            StMaterial("mat-friction", "llSetPhysicsMaterial(2, 0.0, 0.0, 0.125, 0.0);")),
        new("mat-all", 0x46, PrimName, false, false,
            StMaterial("mat-all", "llSetPhysicsMaterial(15, 3.0, 0.25, 0.5, 400.0);")),
        // Mask 0 selects no field, so all four keep the part's current values.
        new("mat-mask0", 0x47, PrimName, false, false,
            StMaterial("mat-mask0", "llSetPhysicsMaterial(0, 9.0, 9.0, 9.0, 9.0);")),
        // Four values under every range: each setter ignores its own.
        new("mat-low", 0x48, PrimName, false, false,
            StMaterial("mat-low", "llSetPhysicsMaterial(15, -2.0, -0.5, -1.0, 0.0);")),
        // The four at the low edge, each inside its own range.
        new("mat-edge-low", 0x49, PrimName, false, false,
            StMaterial("mat-edge-low", "llSetPhysicsMaterial(15, -1.0, 0.0, 0.0, 1.0);")),
        // And the four at the high edge.
        new("mat-edge-high", 0x4A, PrimName, false, false,
            StMaterial("mat-edge-high", "llSetPhysicsMaterial(15, 28.0, 1.0, 255.0, 22587.0);")),
        // One field over its range beside three inside it: the range check is per
        // field, not per call.
        new("mat-partial", 0x4B, PrimName, false, false,
            StMaterial("mat-partial", "llSetPhysicsMaterial(15, 3.0, 0.25, 0.5, 30000.0);")),
        // An attachment part refuses the call silently.
        new("mat-attachment", 0x4C, PrimName, false, true,
            StMaterial("mat-attachment", "llSetPhysicsMaterial(15, 3.0, 0.25, 0.5, 400.0);")),
    };

    private static StSolo[] FilterParts => new StSolo[]
    {
        new("flt-none", 0x51, PrimName, false, false, new[] { StSay("flt-none") }),
        // Accept by name, written under another case than the probe answers.
        new("flt-accept-name", 0x52, PrimName, false, false, new[]
        {
            "llCollisionFilter(\"Box\", \"\", TRUE);",
            StSay("flt-accept-name"),
        }),
        new("flt-drop-name", 0x53, PrimName, false, false, new[]
        {
            "llCollisionFilter(\"Box\", \"\", FALSE);",
            StSay("flt-drop-name"),
        }),
        // Accept by id alone: the name is empty, so the stored string is the id's.
        new("flt-accept-id", 0x54, PrimName, false, false, new[]
        {
            $"llCollisionFilter(\"\", \"{StUuid(0x61)}\", TRUE);",
            StSay("flt-accept-id"),
        }),
        // Name and id: the stored string is the two concatenated.
        new("flt-both", 0x55, PrimName, false, false, new[]
        {
            $"llCollisionFilter(\"Box\", \"{StUuid(0x61)}\", TRUE);",
            StSay("flt-both"),
        }),
        // Both arguments empty and FALSE: everything is filtered out.
        new("flt-disable", 0x56, PrimName, false, false, new[]
        {
            "llCollisionFilter(\"\", \"\", FALSE);",
            StSay("flt-disable"),
        }),
        // An unparseable id leaves the name-only branch.
        new("flt-bad-id", 0x57, PrimName, false, false, new[]
        {
            "llCollisionFilter(\"Box\", \"not-a-uuid\", TRUE);",
            StSay("flt-bad-id"),
        }),
        // The reject parity of the two id branches, which the accept cases above
        // do not reach. They store 12 and 13 and answer !key_match and
        // !both_match; without these two the section answers no probe against
        // key_match and both_match as SceneObjectPart's own reject arms carry
        // them (2823-2845), and the only witness for the two would be the port's
        // unit test, whose expected values come from the port being tested. Both
        // probe the id 0x61 the first case's filter names, so probe 0 matches on
        // the id alone and on the id and the name together, and probes 1 and 2
        // miss both.
        new("flt-drop-id", 0x58, PrimName, false, false, new[]
        {
            $"llCollisionFilter(\"\", \"{StUuid(0x61)}\", FALSE);",
            StSay("flt-drop-id"),
        }),
        new("flt-drop-both", 0x59, PrimName, false, false, new[]
        {
            $"llCollisionFilter(\"Box\", \"{StUuid(0x61)}\", FALSE);",
            StSay("flt-drop-both"),
        }),
        // The zero key, which is the pin's nil branch and not the unparseable id's
        // above: `UUID.TryParse` succeeds on it and `objectID == UUID.Zero`
        // (11343) stores the empty string exactly as a refusal does, so the pin
        // answers type 11 here as it answers for `flt-bad-id`. The two inputs take
        // different routes on this side - one fails the grammar's parse and one
        // parses to the nil UUID and is then filtered - and a port that dropped
        // the filter would store the 36-character zero text and answer 13, which
        // no earlier case in the section reaches.
        new("flt-nil-id", 0x5a, PrimName, false, false, new[]
        {
            "llCollisionFilter(\"Box\", \"00000000-0000-0000-0000-000000000000\", TRUE);",
            StSay("flt-nil-id"),
        }),
    };

    private static StCollide[] PassCollideCases => new StCollide[]
    {
        // No filter and PassCollisions at its default: the child is notified with
        // both colliders and the root is not.
        new("pc-plain", 0x71, 0x72, Array.Empty<string>(), Array.Empty<string>(),
            StBoth, new[] { "pc-plain-child 2" }, Array.Empty<string>()),
        // The child passes its collisions on, so the root is notified through its
        // own filter. Both events carry the same two records, and both carry the
        // link number of the part the physics update named - the child's, not the
        // root's (`CreateDetObject`'s `linkNumber = LinkNum`, 2860).
        new("pc-pass", 0x73, 0x74, Array.Empty<string>(), new[] { "llPassCollisions(TRUE);" },
            StBoth, new[] { "pc-pass-child 2" }, new[] { "pc-pass-root 2" }),
        // Reject by name: box is dropped and crate passes.
        new("pc-drop", 0x75, 0x76, Array.Empty<string>(), new[] { "llCollisionFilter(\"box\", \"\", FALSE);" },
            StBoth, new[] { "pc-drop-child 1" }, Array.Empty<string>()),
        // Accept by name: only box passes, so crate is the one dropped. The two
        // cases above and below say the same count; the surviving record's key
        // and name are what tell them apart.
        new("pc-accept", 0x77, 0x78, Array.Empty<string>(), new[] { "llCollisionFilter(\"box\", \"\", TRUE);" },
            StBoth, new[] { "pc-accept-child 1" }, Array.Empty<string>()),
        // Disable all: every collider is dropped, the engine posts nothing and
        // neither side says anything.
        new("pc-all-drop", 0x79, 0x7A, Array.Empty<string>(), new[] { "llCollisionFilter(\"\", \"\", FALSE);" },
            StBoth, Array.Empty<string>(), Array.Empty<string>()),
        // The child passes its collisions on and the root's filter rejects box:
        // the child is notified with both and the root with crate alone.
        new("pc-root-filter", 0x7B, 0x7C, new[] { "llCollisionFilter(\"box\", \"\", FALSE);" },
            new[] { "llPassCollisions(TRUE);" },
            StBoth, new[] { "pc-root-filter-child 2" }, new[] { "pc-root-filter-root 1" }),
        // Accept by id: the recorded id is box's, so box passes and crate does not.
        new("pc-id", 0x7D, 0x7E, Array.Empty<string>(), new[] { $"llCollisionFilter(\"\", \"{StUuid(0x91)}\", TRUE);" },
            StBoth, new[] { "pc-id-child 1" }, Array.Empty<string>()),
        // The filter name in upper case against the collider's lower-case name: the
        // stored name is lowercased and the answer compares case-insensitively.
        new("pc-case", 0x7F, 0x80, Array.Empty<string>(), new[] { "llCollisionFilter(\"BOX\", \"\", TRUE);" },
            StBoth, new[] { "pc-case-child 1" }, Array.Empty<string>()),
    };

    private static IEnumerable<StSolo> StatusAllSolos()
        => StatusBitParts.Concat(VolumeParts).Concat(MaterialParts).Concat(FilterParts);

    private static IEnumerable<StLink> StatusAllLinks()
        => StatusLinkParts.Concat(VolumeLinkParts).Concat(PassCollideCases.Select(PassCollideLink));

    private static StLink PassCollideLink(StCollide c)
        => new(c.Key, c.RootUuid, c.ChildUuid, c.RootCalls, c.ChildCalls, true);

    // ── The scripts ───────────────────────────────────────────────────────────

    /// <summary>One part's script: the exact-float helpers, then the calls.</summary>
    private static string StScript(string[] calls)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var call in calls)
        {
            sb.Append("        ").Append(call).Append('\n');
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>
    /// A collision case's script: the calls in state_entry, then a collision_start
    /// handler that says the detected count - the one fact the handler can read
    /// that the filter's answer moves, and the reason every case drives both
    /// colliders so the count is 2, 1 or nothing at all.
    ///
    /// The survivor's own identity is not the handler's to say, and the recording
    /// carries it on the `record` lines instead - read off the posted event's own
    /// detect array, keyed and named, and compared by the replay against the
    /// door's answer field for field. Two reads that would carry it are closed.
    /// `llDetectedName` and `llDetectedKey` are Q493's (P4.G11.1, not started)
    /// and Ferroan holds no binding for either, so a call to one faults the run
    /// with the engine's generic runtime error; adding one here would take a name
    /// the scan refuses twice over when Q493 lands. The position cannot stand in
    /// for the name: the harness's physics actor stands at the origin and
    /// `GroupPosition`'s getter reads `actor.Position` into the stored field on
    /// every read of a solo prim (`SceneObjectPart.cs` 873-882), so both colliders
    /// record `<+0,+0,+0>` however far apart the case builds them - which is what
    /// the `drive` lines below measure, not a choice this file makes.
    /// </summary>
    private static string StCollisionScript(string sayPrefix, string[] calls)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var call in calls)
        {
            sb.Append("        ").Append(call).Append('\n');
        }
        sb.Append("    }\n"
            + "    collision_start(integer n)\n"
            + "    {\n"
            + "        llSay(0, \"" + sayPrefix + " \" + (string)n);\n"
            + "    }\n"
            + "}\n");
        return sb.ToString();
    }

    /// <summary>One llSay of a plain text line.</summary>
    private static string StSay(string text) => "llSay(0, \"" + text + "\");";

    /// <summary>One llSay of a prefix and one expression.</summary>
    private static string StSayInt(string prefix, string expr) => "llSay(0, \"" + prefix + " \" + " + expr + ");";

    /// <summary>Several expressions joined with a space between them, as one say.</summary>
    private static string J(params string[] parts) => string.Join(" + \" \" + ", parts);

    /// <summary>
    /// A material case's calls: the sets it makes, then the list read and said -
    /// the length and the four floats as their exact text, in the order
    /// llGetPhysicsMaterial answers them.
    /// </summary>
    private static string[] StMaterial(string key, params string[] sets)
        => sets.Concat(new[]
            {
                "list m = llGetPhysicsMaterial();",
                StSayInt(key, J(
                    "(string)llGetListLength(m)",
                    "F(llList2Float(m, 0))",
                    "F(llList2Float(m, 1))",
                    "F(llList2Float(m, 2))",
                    "F(llList2Float(m, 3))")),
            })
            .ToArray();

    /// <summary>How many say lines one part's calls answer.</summary>
    private static int StSayCount(string[] calls)
        => calls.Count(c => c.StartsWith("llSay(0,", StringComparison.Ordinal));

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunStatus(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunStSoloSection(sb, yengine, "status", StatusBitParts, false);
        RunStLinkSection(sb, yengine, "linkstatus", StatusLinkParts);
        RunStSoloSection(sb, yengine, "volume", VolumeParts, false);
        RunStLinkSection(sb, yengine, "volumelink", VolumeLinkParts);
        RunStSoloSection(sb, yengine, "materials", MaterialParts, false);
        RunStSoloSection(sb, yengine, "filter", FilterParts, true);
        RunStCollideSection(sb, yengine, "passcollide", PassCollideCases);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the status sections: the ChatModule that records every llSay
    /// and the pin's Jolt module with the backend null, before the parts are added
    /// (the look-at set's order) - no native loads, and AddPrimShape answers
    /// PhysicsActor.Null inertly, so the physics flag's write and read are the
    /// scene's own and the material setters' actor push is inert.
    /// </summary>
    private static SchedulerHarness StatusHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        var jolt = new OpenSim.Region.PhysicsModules.Jolt.JoltScene();
        var backend = new OpenSim.Region.PhysicsModules.Jolt.Backend.JoltPhysicsBackend();
        var baseType = typeof(OpenSim.Region.PhysicsModules.SharedBase.PhysicsScene);
        baseType.GetProperty("EngineType")!.GetSetMethod(true)!.Invoke(jolt, new object[] { jolt.Name });
        baseType.GetProperty("EngineName")!.GetSetMethod(true)!
            .Invoke(jolt, new object[] { backend.Name + " " + backend.Version });
        h.Scene.PhysicsScene = jolt;
        return h;
    }

    /// <summary>One scene prim built and added at <paramref name="at"/>, script-less.</summary>
    private static SceneObjectPart StBuildPart(SchedulerHarness h, int uuid, string name, Vector3 at)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = StUuid(uuid),
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>The two parts of a linkset, linked as the region links them.</summary>
    private static (SceneObjectPart Root, SceneObjectPart Child) StBuildLink(
        SchedulerHarness h, string key, int rootUuid, int childUuid)
    {
        SceneObjectPart root = StBuildPart(h, rootUuid, PrimName, PrimAt);
        SceneObjectPart child = StBuildPart(h, childUuid, "Child",
            new Vector3(PrimAt.X, PrimAt.Y + 0.5f, PrimAt.Z));
        var rootGroup = root.ParentGroup;
        var childGroup = child.ParentGroup;
        rootGroup.LinkToGroup(childGroup);
        Require(rootGroup.PrimCount == 2 && rootGroup.RootPart == root
                && child.ParentGroup == rootGroup && root.LinkNum == 1 && child.LinkNum == 2,
            "the " + key + " linkset is not two prims at links 1 and 2: " + rootGroup.PrimCount
            + " prims, root link " + root.LinkNum + ", child link " + child.LinkNum);
        return (root, child);
    }

    /// <summary>
    /// One solo section: every part built, its script rezzed into it and pumped as
    /// a group tap until it said its lines, and the part's state, the filter's
    /// probes and its script's lines written after it settled.
    /// </summary>
    private static void RunStSoloSection(
        StringBuilder sb, bool yengine, string name, StSolo[] parts, bool probes)
    {
        using var h = StatusHarness(yengine);
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        var taps = new List<EventTap>();
        int saidSoFar = 0;
        foreach (var part in parts)
        {
            int says = StSayCount(part.Calls);
            Require(says > 0, "the " + part.Key + " part's script says nothing");
            saidSoFar += says;

            SceneObjectPart p = StBuildPart(h, part.Uuid, part.Name, PrimAt);
            if (part.Physics)
            {
                p.AddFlag(PrimFlags.Physics);
            }
            if (part.Attachment)
            {
                p.ParentGroup.IsAttachment = true;
            }
            string source = StScript(part.Calls);
            UUID item = h.RezScriptInto(p, source);
            var tap = new EventTap(h, item);
            taps.Add(tap);
            int expected = saidSoFar;
            if (!tap.PumpGroupUntil(taps,
                    () => h.SaidOn.Count >= expected && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the " + part.Key + " script did not say its " + says + " line(s): " + h.Diagnose(item));
            tap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the " + part.Key + " script is " + h.RunStateOf(item));

            Line(sb, "part " + part.Key + " root " + p.UUID);
            Line(sb, "script " + part.Key + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            StWriteState(sb, p, "root");
            if (probes) StWriteProbes(sb, p);
            WriteStSaid(sb, h, part.Key, says);
            Line(sb, "queue " + tap.Queue().Count);
            Line(sb, "run-state " + h.RunStateOf(item));
        }
        Require(h.SaidOn.Count == saidSoFar,
            $"the {name} section said {h.SaidOn.Count} lines, not the {saidSoFar} its parts answer");
    }

    /// <summary>
    /// One linkset section: the root and the child built and linked, each side's
    /// script rezzed where it has calls, both parts' states written and the driven
    /// side's lines recorded.
    /// </summary>
    private static void RunStLinkSection(
        StringBuilder sb, bool yengine, string name, StLink[] links)
    {
        using var h = StatusHarness(yengine);
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        var taps = new List<EventTap>();
        int saidSoFar = 0;
        foreach (var link in links)
        {
            int says = StSayCount(link.RootCalls ?? Array.Empty<string>())
                     + StSayCount(link.ChildCalls ?? Array.Empty<string>());
            Require(says > 0, "the " + link.Key + " linkset's scripts say nothing");
            saidSoFar += says;

            (SceneObjectPart root, SceneObjectPart child) = StBuildLink(h, link.Key, link.RootUuid, link.ChildUuid);
            UUID? rootItem = null;
            UUID? childItem = null;
            string rootSource = null;
            string childSource = null;
            if (link.RootCalls is { Length: > 0 })
            {
                rootSource = StCollisionScript(link.Key + "-root", link.RootCalls);
                rootItem = h.RezScriptInto(root, rootSource);
                taps.Add(new EventTap(h, rootItem.Value));
            }
            if (link.ChildCalls is { Length: > 0 })
            {
                childSource = StCollisionScript(link.Key + "-child", link.ChildCalls);
                childItem = h.RezScriptInto(child, childSource);
                taps.Add(new EventTap(h, childItem.Value));
            }
            UUID driven = childItem ?? rootItem.Value;
            var drivenTap = taps[^1];
            int expected = saidSoFar;
            if (!drivenTap.PumpGroupUntil(taps,
                    () => h.SaidOn.Count >= expected && h.RunStateOf(driven) == "Waiting", Cap))
                throw new InvalidOperationException(
                    "the " + link.Key + " script did not say its " + says + " line(s): " + h.Diagnose(driven));
            drivenTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(driven) != "Waiting")
                throw new InvalidOperationException("the " + link.Key + " script is " + h.RunStateOf(driven));

            Line(sb, "part " + link.Key + " root " + root.UUID + " child " + child.UUID);
            if (rootSource is not null)
                Line(sb, "script " + link.Key + "-root " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(rootSource))));
            if (childSource is not null)
                Line(sb, "script " + link.Key + "-child " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(childSource))));
            StWriteState(sb, root, "root");
            StWriteState(sb, child, "child");
            // The side that holds the script answers the lines; the other side holds
            // none, so nothing under this key can come from it.
            WriteStSaid(sb, h, link.Key,
                link.ChildCalls is { Length: > 0 } ? StSayCount(link.ChildCalls) : StSayCount(link.RootCalls));
            Line(sb, "queue " + drivenTap.Queue().Count);
            Line(sb, "run-state " + h.RunStateOf(driven));
        }
        Require(h.SaidOn.Count == saidSoFar,
            $"the {name} section said {h.SaidOn.Count} lines, not the {saidSoFar} its scripts answer");
    }

    /// <summary>
    /// The collision section: every case's linkset built and its two scripts rezzed
    /// and settled, the child driven against the case's colliders through the part's
    /// own PhysicsCollision, and the case's block written - both sides' traces, the
    /// drive's records, both parts' states and the lines each side answered.
    /// </summary>
    private static void RunStCollideSection(StringBuilder sb, bool yengine, string name, StCollide[] cases)
    {
        using var h = StatusHarness(yengine);
        Line(sb, "section " + name);
        Line(sb, "engine " + h.Engine.Name);
        var colliders = new Dictionary<string, SceneObjectPart>(StringComparer.Ordinal)
        {
            [StBoxName] = StBuildPart(h, 0x91, StBoxName, StBoxAt),
            [StCrateName] = StBuildPart(h, 0x92, StCrateName, StCrateAt),
        };
        foreach (var c in cases)
        {
            (SceneObjectPart root, SceneObjectPart child) = StBuildLink(h, c.Key, c.RootUuid, c.ChildUuid);
            string rootSource = StCollisionScript(c.Key + "-root", c.RootCalls);
            string childSource = StCollisionScript(c.Key + "-child", c.ChildCalls);
            UUID rootItem = h.RezScriptInto(root, rootSource);
            UUID childItem = h.RezScriptInto(child, childSource);
            var rootTap = new EventTap(h, rootItem);
            var childTap = new EventTap(h, childItem);
            var taps = new List<EventTap> { rootTap, childTap };
            UUID[] items = { rootItem, childItem };
            if (!SettleGroup(h, taps, items))
                throw new InvalidOperationException(
                    "the " + c.Key + " scripts never settled: " + h.Diagnose(childItem));
            Require((child.ScriptEvents & scriptEvents.collision_start) != 0,
                "the " + c.Key + " child advertises no collision_start");
            Require((root.ScriptEvents & scriptEvents.collision_start) != 0,
                "the " + c.Key + " root advertises no collision_start");

            var contacts = new Dictionary<uint, ContactPoint>();
            foreach (string cname in c.ColliderNames)
            {
                SceneObjectPart collider = colliders[cname];
                contacts[collider.LocalId] = new ContactPoint(collider.AbsolutePosition, Vector3.UnitZ, 0f);
            }
            child.PhysicsCollision(new CollisionEventUpdate(contacts));

            int want = c.ExpectChild.Length + c.ExpectRoot.Length;
            int saidBefore = h.SaidOn.Count;
            childTap.PumpGroupUntil(taps, () => h.SaidOn.Count >= saidBefore + want, TimeSpan.FromSeconds(5));
            childTap.PumpGroupFor(taps, TimeSpan.FromMilliseconds(300));
            foreach (UUID item in items)
            {
                if (h.RunStateOf(item) != "Waiting")
                    throw new InvalidOperationException(
                        "the " + c.Key + " script is " + h.RunStateOf(item) + " after the drive");
            }

            Line(sb, "part " + c.Key + " root " + root.UUID + " child " + child.UUID);
            Line(sb, "script " + c.Key + "-root " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(rootSource))));
            Line(sb, "script " + c.Key + "-child " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(childSource))));
            Line(sb, "collide " + c.Key + " target " + child.UUID + " root " + root.UUID
                + " driven " + c.ColliderNames.Length);
            for (int i = 0; i < c.ColliderNames.Length; i++)
            {
                SceneObjectPart collider = colliders[c.ColliderNames[i]];
                Line(sb, "drive " + i + " key " + collider.UUID
                    + " name " + Hex(Encoding.UTF8.GetBytes(collider.Name))
                    + " type " + StColliderType(collider)
                    + " pos " + V(collider.AbsolutePosition)
                    + " grab " + V(Vector3.Zero));
            }
            StWriteState(sb, root, "root");
            StWriteState(sb, child, "child");
            AppendEvents(sb, childTap, c.Key + "-child");
            AppendEvents(sb, rootTap, c.Key + "-root");
            RequireStSaid(sb, h, c.Key + "-child", c.ExpectChild);
            RequireStSaid(sb, h, c.Key + "-root", c.ExpectRoot);
            Line(sb, "queue child " + childTap.Queue().Count);
            Line(sb, "queue root " + rootTap.Queue().Count);
            Line(sb, "run-state " + h.RunStateOf(childItem));
        }
    }

    /// <summary>
    /// Whether every tap's item has settled - waiting, and past its state_entry -
    /// pumping the group while it waits.
    /// </summary>
    private static bool SettleGroup(SchedulerHarness h, List<EventTap> taps, UUID[] items)
        => taps[0].PumpGroupUntil(taps,
            () => items.All(i => h.RunStateOf(i) == "Waiting")
                && taps.All(t => t.Finished(SupportedEventList.Events.STATE_ENTRY)), Cap);

    /// <summary>
    /// The detect type the pin's Populate answers for a scene prim collider: the
    /// zero-velocity passive type or the active one, plus the scripted bit when the
    /// prim's root group holds a script (Helpers.cs 290-302). The recording's
    /// colliders hold none, so the answer is the passive type alone; the replay
    /// feeds the door what the drive line carries.
    /// </summary>
    private static int StColliderType(SceneObjectPart collider)
    {
        SceneObjectGroup group = collider.ParentGroup;
        int type = collider.Velocity.IsZero() ? 4 : 2;
        foreach (SceneObjectPart p in group.Parts)
        {
            if (p.Inventory.ContainsScripts())
            {
                if ((group.RootPart.Flags & PrimFlags.Physics) != 0) type = 10;
                else type |= 8;
                break;
            }
        }
        return type;
    }

    /// <summary>
    /// The say lines one side of a collision case answered: each exactly once, in
    /// the order the case expects, and nothing else under the side's key.
    /// </summary>
    private static void RequireStSaid(StringBuilder sb, SchedulerHarness h, string prefix, string[] expected)
    {
        var mine = h.SaidOn
            .Where(s => s.Message == prefix || s.Message.StartsWith(prefix + " ", StringComparison.Ordinal))
            .Select(s => s.Message)
            .ToArray();
        Require(mine.SequenceEqual(expected),
            $"the {prefix} side said [{string.Join(", ", mine)}], the case expects [{string.Join(", ", expected)}]");
        foreach (string message in mine)
        {
            if (h.SaidOn.Count(s => s.Channel == 0 && s.Message == message) != 1)
                throw new InvalidOperationException("the line [" + message + "] was said more than once");
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// One part's lines the recording carries: its state through the pin's own
    /// reads and the stored fields by reflection.
    /// </summary>
    private static void StWriteState(StringBuilder sb, SceneObjectPart part, string who)
    {
        Line(sb, "flags " + who + " " + StFlagsText(part));
        Line(sb, "status " + who + " " + StStatusText(part));
        Line(sb, "filter " + who + " " + StFilterText(part));
        Line(sb, "pass " + who + " " + StBit(part.PassCollisions));
        Line(sb, "material " + who + " " + StMaterialText(part));
    }

    private static string StFlagsText(SceneObjectPart part)
        => "physics=" + StBit((part.Flags & PrimFlags.Physics) != 0)
         + " phantom=" + StBit((part.Flags & PrimFlags.Phantom) != 0)
         + " volume=" + StBit(part.VolumeDetectActive)
         + " shadows=" + StBit((part.Flags & PrimFlags.CastShadows) != 0);

    private static string StStatusText(SceneObjectPart part)
        => "blockgrab=" + StBit(part.BlockGrab)
         + " die=" + StBit(part.DIE_AT_EDGE)
         + " return=" + StBit(part.RETURN_AT_EDGE)
         + " sandbox=" + StBit(part.StatusSandbox)
         + " axes=" + part.RotationAxisLocks.ToString(CultureInfo.InvariantCulture);

    private static readonly FieldInfo StFilterTypeField =
        typeof(SceneObjectPart).GetField("m_CollisionFilterType", BindingFlags.NonPublic | BindingFlags.Instance)!;

    private static readonly FieldInfo StFilterNameField =
        typeof(SceneObjectPart).GetField("m_CollisionFilterString", BindingFlags.NonPublic | BindingFlags.Instance)!;

    private static string StFilterText(SceneObjectPart part)
        => "type=" + Convert.ToInt32(StFilterTypeField.GetValue(part), CultureInfo.InvariantCulture)
         + " name=" + Hex(Encoding.UTF8.GetBytes((string)StFilterNameField.GetValue(part)!));

    private static string StMaterialText(SceneObjectPart part)
        => "gravity=" + StFloatHex(part.GravityModifier)
         + " restitution=" + StFloatHex(part.Restitution)
         + " friction=" + StFloatHex(part.Friction)
         + " density=" + StFloatHex(part.Density);

    private static string StFloatHex(float f) => Convert.ToHexString(BitConverter.GetBytes(f)).ToLowerInvariant();

    private static string StBit(bool b) => b ? "1" : "0";

    private static void StWriteProbes(StringBuilder sb, SceneObjectPart part)
    {
        for (int i = 0; i < StProbes.Length; i++)
        {
            (UUID key, string name) = StProbes[i];
            Line(sb, "probe " + i + " key " + key + " name " + Hex(Encoding.UTF8.GetBytes(name))
                + " out " + StBit(part.CollisionFilteredOut(key, name)));
        }
    }

    /// <summary>
    /// One part's say lines as the recording carries them: the <paramref name="says"/>
    /// lines its script answers, in order, as hex, and nothing else under its key.
    /// </summary>
    private static void WriteStSaid(StringBuilder sb, SchedulerHarness h, string key, int says)
    {
        var mine = h.SaidOn
            .Where(s => s.Message == key || s.Message.StartsWith(key + " ", StringComparison.Ordinal))
            .ToArray();
        if (mine.Length != says)
            throw new InvalidOperationException(
                $"the {key} script said {mine.Length} lines, not the {says} its calls answer");
        foreach (var (channel, message) in mine)
        {
            if (channel != 0)
                throw new InvalidOperationException("the " + key + " script said on channel " + channel);
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}