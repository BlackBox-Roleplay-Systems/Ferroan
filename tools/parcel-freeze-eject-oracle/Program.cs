// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Threading;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Console;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.PhysicsModules.SharedBase;
using OpenSim.Services.Interfaces;

namespace Ferroan.ParcelFreezeEjectOracle;

/// <summary>
/// Observations of the two parcel handlers the pin's <c>LandManagementModule</c>
/// answers: <c>ClientOnParcelFreezeUser</c> (LandManagementModule.cs
/// 2553-2585) with its thirty second timer and <c>OnEndParcelFrozen</c>
/// (2586-2593), and <c>ClientOnParcelEjectUser</c> (2595-2629), at Pin10
/// 7dbaf74dd6.
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the land
/// channel is the real <c>LandManagementModule</c> wired the way
/// <c>ServicesConnectorModule</c> wires it (<c>Initialise</c>, <c>AddRegion</c>,
/// <c>RegionLoaded</c>), the permission decision is the real
/// <c>DefaultPermissionsModule</c>, and the parcels are real <c>LandObject</c>s
/// added through the module's own <c>AddLandObject</c> (739), which also runs
/// <c>ForceUpdateLandInfo</c> (818) so the centre point and the AABB the
/// destination walk reads are the pin's own arithmetic. The terrain is the pin's
/// own <c>TerrainChannel</c> built by its own <c>"flat"</c> constructor
/// (TerrainChannel.cs 73), because every destination path reaches
/// <c>GetGroundHeight</c> (Scene.cs 6128-6131) and <c>SceneBase.Heightmap</c>
/// is a public field (150).
/// <para>
/// The two avatars are stand-ins: <c>RuntimeHelpers.GetUninitializedObject</c>
/// over real <c>ScenePresence</c>s. The freeze reads five of their members; the
/// eject calls <c>TeleportOnEject</c> (ScenePresence.cs 1893-1906), which
/// reaches <c>EndCarry</c>, <c>RemoveFromPhysicalScene</c>, <c>AbsolutePosition</c>,
/// <c>AddToPhysicalScene</c> (5527-5561) and <c>SendTerseUpdateToAllClients</c>
/// (4234-4245), so the stand-in carries what those need and nothing else. The
/// physics scene is a real <c>PhysicsScene</c> whose abstract <c>AddAvatar</c>
/// (PhysicsScene.cs 144) answers <c>PhysicsActor.Null</c>, and every client is a
/// recording proxy, so the alert text is what the pin handed the viewer rather
/// than what this file believes it should be. Nothing here reimplements a
/// decision.
/// </para>
/// </remarks>
static class Program
{
    /// <summary>
    /// One fixture identity. Every tail is hexadecimal, because the string is
    /// what <c>OpenMetaverse.UUID</c> parses and a tail naming its role with a
    /// non-hex letter ("g1" for the god caller) is an invalid UUID at run time
    /// rather than at compile time; <see cref="Id"/> says so by name if a tail
    /// ever stops being hex.
    /// </summary>
    static UUID Id(string tail)
    {
        if (!tail.All(Uri.IsHexDigit))
            throw new InvalidOperationException($"'{tail}' is not a hexadecimal tail");
        return new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));
    }

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID GodCaller = Id("c1");
    static readonly UUID Target = Id("d1");
    static readonly UUID WestParcel = Id("f1");
    static readonly UUID EastParcel = Id("f2");

    const int RegionSize = 256;

    /// <summary>Where the target stands: the west half of the region.</summary>
    static readonly Vector3 Standing = new(64f, 128f, 20f);

    /// <summary>
    /// Where the target was last allowed to be. Scene.cs 6184-6190 answers with
    /// it when neither the march nor the centre point finds a parcel, and the
    /// eject excludes the parcel the target stands on, so 6185's test decides
    /// between this position and the region edge.
    /// </summary>
    static readonly Vector3 LastAllowed = new(64f, 128f, 20f);

    /// <summary>
    /// How long the oracle waits before checking that the pin's own timer has
    /// not fired yet. LandManagementModule.cs 2573 passes 30000, so twenty
    /// seconds is safely before the due time.
    /// </summary>
    const int BeforeTheTimer = 20_000;

    /// <summary>The longest the oracle waits for that timer to fire.</summary>
    const int WaitForTheTimer = 45_000;

    /// <summary>
    /// How long the oracle waits for that timer's callback to finish once its
    /// dictionary entry is gone. LandManagementModule.cs 2589-2592 remove and
    /// dispose the entry before they give movement back (2591) and send the
    /// worn-off alert (2592), so the count reaching zero is the callback's
    /// first statement and not its last. Five seconds is orders of magnitude
    /// more than those two statements take, and running out fails the run
    /// rather than recording a capture taken between them.
    /// </summary>
    const int AfterTheTimer = 5_000;

    /// <summary>
    /// The <c>[Startup]</c> and <c>[Permissions]</c> keys
    /// <c>DefaultPermissionsModule.Initialise</c> and the <c>GodController</c>
    /// constructor (GodController.cs 62-130) read.
    /// </summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
                startup.Set(setting.Name, setting.Value.ToString());
            return config;
        }
    }

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // True runs ClientOnParcelEjectUser (2595-2629), false
        // ClientOnParcelFreezeUser (2553-2585).
        bool Eject = false,
        // Who sends the packet. "owner" holds both parcels; "estate-owner",
        // "manager", "stranger" and "god" are the ids below.
        string Caller = "owner",
        // The caller's account level, which is what IsAdministrator answers for
        // it at 2609 and 2603.
        int CallerLevel = 0,
        // The target's account level, which is the GodController's UserLevel
        // that 2562 tests (GodController.cs 66, filled at ScenePresence.cs
        // 1208-1218). It is not the answer Permissions.IsAdministrator(target)
        // reads at 2603: that one folds the config keys, and the two disagree
        // for an estate owner under region_owner_is_god and for a grid god on
        // the shipped section, which is what TargetActor below puts in the
        // seat for.
        int TargetLevel = 0,
        // Which fixture identity the target is. "target" is the resident every
        // case freezes; "estate-owner" is the one case that puts the estate
        // owner in the seat, because 2562's level and 1731's fold answer
        // differently for that agent.
        string TargetActor = "target",
        uint Flags = 0,
        // The flags of a second packet, for the case that sends two.
        uint SecondFlags = 0,
        // The two presence gates: 2556-2559 and 2598-2600.
        bool NoTarget = false,
        bool NoCallerPresence = false,
        // Ban the target on every parcel that exists, so
        // IsEitherBannedOrRestricted (LandObject.cs 786-808) refuses all of them
        // and GetNearestAllowedParcel returns null (Scene.cs 6223-6224).
        bool Banned = false,
        // False leaves one parcel, the one the target stands on, which the eject
        // excludes, so no allowed parcel is left.
        bool East = true,
        // The target's velocity. Scene.cs 6170-6174 negates it and marches along
        // it only when it is longer than one metre, falling back to the parcel's
        // own centre direction (LandObject.cs 181). No case sets one, because in
        // this geometry the two legs cannot answer differently. The target stands
        // at x 64 m, inside the west parcel (grid x 0-31) and a whole parcel west
        // of the only neighbour (grid x 32-63), so its test cell lies below the
        // neighbour's minx: a direction leg pointing west refuses there (218-219)
        // and one pointing east clamps to that same edge (213-214), while the
        // centre leg clamps to it too. All three roads walk onto the same first
        // cell and the recorded destination is the one the velocity-free case
        // records, so a case carrying a velocity would be a second reading of one
        // answer and a port that ignored the velocity would pass it.
        // docs/found/Q658a.md records the leg as not witnessed here.
        float VelX = 0f,
        float VelY = 0f,
        float VelZ = 0f,
        // The target's own height, which 6295-6300 keeps when it is above the
        // ground the terrain gives.
        float Height = 20f,
        // Freeze only: run OnEndParcelFrozen (2586-2593) by reflection.
        bool EndTimer = false,
        // Freeze only: wait for the pin's own timer to fire.
        bool WaitForTimer = false,
        // Send the packet twice. 2574 adds the target's key to a dictionary the
        // first call filled, so the second throws.
        bool Twice = false,
        // True when the pin is expected to throw; the run fails on any other case
        // carrying an exception.
        bool ExpectThrow = false,
        Settings Settings = null);

    static readonly Case[] Cases =
    [
        // The freeze: the god-level gate at 2562, the thirty second alert, the
        // early unfreeze and the end of the timer.
        new Case("freeze-a-resident-for-thirty-seconds"),
        new Case("freeze-an-administrator-caller-is-admitted", Caller: "god", CallerLevel: 200),
        new Case("freeze-a-god-target-is-refused", TargetLevel: 200),
        // The second direction of the same gate, and the only case whose target
        // is not the resident: 2562 tests the account level alone, so an estate
        // owner whose level is 0 is frozen here even though
        // region_owner_is_god and implicit_gods make them a god for 2398 and an
        // administrator for 1731. The recorded pair is what separates the level
        // from both folds.
        new Case("freeze-an-estate-owner-target-is-frozen",
            TargetActor: "estate-owner",
            Settings: new Settings { region_owner_is_god = true, implicit_gods = true }),
        new Case("freeze-a-caller-without-the-power-is-refused", Caller: "stranger"),
        new Case("freeze-an-unknown-target-is-silent", NoTarget: true),
        new Case("freeze-without-a-caller-presence-is-silent", NoCallerPresence: true),
        new Case("unfreeze-with-no-timer-running", Flags: 1),
        new Case("freeze-then-unfreeze-ends-the-timer", Twice: true, SecondFlags: 1),
        new Case("freeze-twice-throws-on-the-second-add", Twice: true, ExpectThrow: true),
        new Case("freeze-the-timer-end-releases-the-avatar", EndTimer: true),
        new Case("freeze-the-pin-s-own-timer-fires-at-thirty-seconds", WaitForTimer: true),
        // The eject: the administrator refusal at 2603, the parcel-power check
        // at 2608, then the destination and the two alerts.
        new Case("eject-moves-the-target-to-the-other-parcel", Eject: true),
        new Case("eject-with-every-parcel-banned-goes-to-the-region-edge", Eject: true, Banned: true),
        new Case("eject-with-one-parcel-goes-to-the-region-edge", Eject: true, East: false),
        new Case("eject-with-the-target-below-the-ground-lands-on-the-ground-height", Eject: true, Height: 0.1f),
        new Case("eject-keeps-the-height-the-avatar-was-already-above-the-ground", Eject: true, Height: 30f),
        new Case("eject-an-administrator-target-is-refused", Eject: true, TargetLevel: 200),
        new Case("eject-a-caller-without-the-power-is-refused", Eject: true, Caller: "stranger"),
        new Case("eject-an-administrator-caller-is-admitted", Eject: true, Caller: "god", CallerLevel: 200),
        new Case("eject-an-unknown-target-is-silent", Eject: true, NoTarget: true),
        new Case("eject-without-a-caller-presence-is-silent", Eject: true, NoCallerPresence: true),
        new Case("eject-with-the-lowest-bit-set-bans-the-target", Eject: true, Flags: 1),
    ];

    static object Observe(Case c)
    {
        UUID caller = ActorId(c.Caller);
        UUID target = ActorId(c.TargetActor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        info.EstateSettings.AddEstateManager(Manager);

        var config = (c.Settings ?? new Settings()).Config();
        var scene = new FixtureScene(info, config);
        scene.Heightmap = new TerrainChannel("flat", RegionSize, RegionSize, (int)Constants.RegionHeight);
        scene.PhysicsScene = new FixturePhysics();

        // The account service answers the case's two actors, each with its own
        // level. It is what IsGridAdministrator reads for an agent whose
        // presence is not in the scene's own presence map — the stand-ins are
        // not, so both readings below come from here — and the same numbers are
        // what login hands the GodController (ScenePresence.cs 1208-1218).
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
        {
            if (m != "GetUserAccount" || a.Length != 2)
                throw Unexpected(m);
            UUID asked = (UUID)a[1];
            if (asked == caller)
                return new UserAccount { UserLevel = c.CallerLevel };
            if (asked == target)
                return new UserAccount { UserLevel = c.TargetLevel };
            return null;
        }));

        var permissions = new DefaultPermissionsModule();
        permissions.Initialise(config);
        permissions.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != permissions)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        var module = new LandManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);
        if (!ReferenceEquals(scene.LandChannel, module))
            throw new InvalidOperationException("LandManagementModule did not register as the land channel");

        var log = new SendLog { Scene = scene };
        IClientAPI callerClient = Client(caller, "caller", log);
        IClientAPI targetClient = Client(target, "target", log);

        // The west half holds the target and the east half is what a walk has to
        // find. AddLandObject fills m_landIDList from the bitmaps (758-812), so
        // together they cover every cell of the region and GetLandObject(x, y)
        // answers wherever the handler asks.
        UUID banned = c.Banned ? target : UUID.Zero;
        ILandObject west = AddParcel(scene, module, WestParcel, "West", 0, 31, banned);
        if (c.East)
            AddParcel(scene, module, EastParcel, "East", 32, 63, banned);

        Vector3 at = At(Standing, c.Height);
        ScenePresence targetPresence = c.NoTarget
            ? null
            : StandIn(scene, target, "T", "Arboretum", c.TargetLevel, at,
                new Vector3(c.VelX, c.VelY, c.VelZ), LastAllowed, targetClient);
        ScenePresence callerPresence = c.NoCallerPresence
            ? null
            : StandIn(scene, caller, "C", "Quimby", null,
                new Vector3(64f, 64f, 20f), Vector3.Zero, LastAllowed, callerClient);
        if (targetPresence is not null)
            scene.Stood[target] = targetPresence;
        if (callerPresence is not null)
            scene.Stood[caller] = callerPresence;

        // The permission the pin answers for itself, read before the handler
        // runs. 2608-2609 refuse only when both readings are false, so the pair
        // recorded here is the whole of that test.
        ILandObject atTarget = module.GetLandObject(at.X, at.Y);
        bool canEdit = atTarget is not null
            && scene.Permissions.CanEditParcelProperties(caller, atTarget, GroupPowers.LandEjectAndFreeze, true);
        bool callerIsAdmin = scene.Permissions.IsAdministrator(caller);
        bool targetIsAdmin = scene.Permissions.IsAdministrator(target);

        Dictionary<UUID, System.Threading.Timer> timers = TimersOf(module);
        int timersBefore = timers.Count;
        // Nullable, because a case with no target presence has no movement flag
        // to record: the two presence gates at 2556-2559 and 2598-2600 return
        // before the handler touches it, and a false there would read as a
        // presence that starts frozen.
        bool? allowBefore = targetPresence?.AllowMovement;

        string thrown = null;
        bool? frozenAtTwenty = null;
        bool timerFired = false;
        try
        {
            Send(c, module, callerClient, caller, target);

            if (c.Twice)
            {
                try
                {
                    Send(c, module, callerClient, caller, target, c.SecondFlags);
                }
                catch (Exception second)
                {
                    thrown = Describe(second);
                }
            }

            if (c.EndTimer)
            {
                try
                {
                    EndFreeze(module, targetPresence);
                }
                catch (Exception end)
                {
                    thrown ??= Describe(end);
                }
            }

            if (c.WaitForTimer)
            {
                Thread.Sleep(BeforeTheTimer);
                frozenAtTwenty = timers.Count != 0;
                long deadline = Environment.TickCount64 + WaitForTheTimer;
                while (timers.Count != 0 && Environment.TickCount64 < deadline)
                    Thread.Sleep(50);
                timerFired = timers.Count == 0;
                // The record below reads the send log and the movement flag,
                // and 2591-2592 write neither until after the entry the wait
                // above watched goes, so wait for the callback to finish
                // before reading them.
                if (timerFired && targetPresence is not null)
                    WaitForTheCallback(log, targetPresence, "target");
            }
        }
        catch (Exception error)
        {
            thrown = Describe(error);
        }

        // A case that faulted and does not say it should has no observation to
        // compare, so the run fails rather than recording the fault as the pin's
        // answer.
        if (thrown is not null && !c.ExpectThrow)
            throw new InvalidOperationException($"{c.Id}: {thrown}");

        Vector3 before = at;
        Vector3 after = targetPresence?.AbsolutePosition ?? before;
        ILandObject found = module.GetLandObject(west.LandData.LocalID);
        return new
        {
            id = c.Id,
            eject = c.Eject,
            caller = c.Caller,
            flags = c.Flags,
            canEdit,
            isAdministratorCaller = callerIsAdmin,
            isAdministratorTarget = targetIsAdmin,
            targetLevel = c.TargetLevel,
            callerLevel = c.CallerLevel,
            timersBefore,
            allowMovementBefore = allowBefore,
            positionBefore = new[] { before.X, before.Y, before.Z },
            sends = log.Snapshot(),
            timersAfter = timers.Count,
            allowMovementAfter = targetPresence?.AllowMovement,
            positionAfter = new[] { after.X, after.Y, after.Z },
            moved = after.X != before.X || after.Y != before.Y || after.Z != before.Z,
            // Only the case that waits records these, and they are two readings
            // of one question: still frozen at twenty seconds, released before
            // the deadline. Together they say the pin's own timer ran without
            // the fixture carrying a wall-clock number.
            frozenAtTwenty,
            timerFired,
            access = found?.LandData.ParcelAccessList.Select(entry => new
            {
                agentId = entry.AgentID.ToString(),
                flags = (uint)entry.Flags,
                expires = entry.Expires,
            }).ToArray(),
            thrown,
            expectThrow = c.ExpectThrow,
        };
    }

    static void Send(Case c, LandManagementModule module, IClientAPI client, UUID caller, UUID target, uint? flags = null)
    {
        uint given = flags ?? c.Flags;
        if (c.Eject)
            module.ClientOnParcelEjectUser(client, caller, given, target);
        else
            module.ClientOnParcelFreezeUser(client, caller, given, target);
    }

    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "target" => Target,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "god" => GodCaller,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    static Vector3 At(Vector3 position, float height) => new(position.X, position.Y, height);

    /// <summary>
    /// A parcel over cells <c>from..to</c> of every row, which is half the
    /// region. The bitmaps are the pin's own input to <c>AddLandObject</c>,
    /// which fills the cell map from them (758-812) and then runs
    /// <c>ForceUpdateLandInfo</c> (818), so the centre point and the AABB the
    /// destination walk reads are computed rather than assumed.
    /// </summary>
    /// <remarks>
    /// Banning the target also sets <c>UseBanList</c> on the parcel's flags.
    /// <c>IsBannedFromLand_inner</c> (890-902) reads the access list only under
    /// that bit (892), so an entry on a parcel whose flags are zero bans nobody
    /// and the walk ranks it as allowed.
    /// </remarks>
    static ILandObject AddParcel(Scene scene, LandManagementModule module, UUID globalId, string name, int from, int to, UUID banned)
    {
        var land = new LandData { GlobalID = globalId, Name = name, OwnerID = ParcelOwner };
        if (banned != UUID.Zero)
        {
            land.Flags |= (uint)ParcelFlags.UseBanList;
            land.ParcelAccessList.Add(new LandAccessEntry { AgentID = banned, Flags = AccessList.Ban, Expires = 0 });
        }
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = from; x <= to; x++)
                bitmap[x, y] = true;
        ILandObject added = module.AddLandObject(new LandObject(land, scene) { LandBitmap = bitmap });
        if (added is null)
            throw new InvalidOperationException($"AddLandObject refused {name}");
        return added;
    }

    /// <summary>
    /// A <c>ScenePresence</c> that never ran its constructor, carrying what the
    /// freeze reads and what <c>TeleportOnEject</c> (1893-1906) needs.
    /// </summary>
    /// <remarks>
    /// The two locks <c>HandConstantForceTo</c> (6333-6340) and
    /// <c>HandAttachmentPhysicsTo</c> (6398-6407) take are field initialisers,
    /// which an uninitialized object never runs, and the <c>PhysicsActor</c>
    /// setter <c>AddToPhysicalScene</c> ends with (5560) locks both, so they are
    /// installed here. <c>m_uuid</c> and <c>m_scene</c> are declared on
    /// <c>EntityBase</c> (50, 43), so the field lookup walks the hierarchy.
    /// Everything else is a public member of the presence or a field the pin's
    /// own code names.
    /// </remarks>
    static ScenePresence StandIn(
        FixtureScene scene,
        UUID agent,
        string first,
        string last,
        int? godLevel,
        Vector3 position,
        Vector3 velocity,
        Vector3 lastKnownAllowed,
        IClientAPI client)
    {
        var presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        SetField(presence, "m_constantForceLock", new object());
        SetField(presence, "m_attachmentPhysicsLock", new object());
        SetField(presence, "m_uuid", agent);
        SetField(presence, "m_scene", scene);
        SetField(presence, "m_pos", position);
        SetField(presence, "m_velocity", velocity);
        // 1184 sets it in the constructor, which an uninitialized object never
        // runs, so without this every case would record a presence that starts
        // frozen and the freeze's own before-and-after would prove nothing.
        presence.AllowMovement = true;
        presence.lastKnownAllowedPosition = lastKnownAllowed;
        presence.Appearance = new AvatarAppearance();
        presence.ControllingClient = client;
        SetProperty(presence, nameof(ScenePresence.Firstname), first);
        SetProperty(presence, nameof(ScenePresence.Lastname), last);
        if (godLevel is { } level)
            SetProperty(presence, nameof(ScenePresence.GodController), new GodController(scene, presence, level));
        return presence;
    }

    /// <summary>
    /// <c>LandManagementModule.Timers</c> (2551), the dictionary the freeze adds
    /// to at 2574 and removes from at 2577 and 2588. It is private, and a
    /// <c>System.Threading.Timer</c> exposes no due-time getter and reports
    /// <c>Interval</c> as -1 for the one-shot 2573 builds, so the count is the
    /// only honest reading of whether a timer is running.
    /// </summary>
    static Dictionary<UUID, System.Threading.Timer> TimersOf(LandManagementModule module)
    {
        FieldInfo field = typeof(LandManagementModule)
            .GetField("Timers", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("LandManagementModule has no Timers field");
        return (Dictionary<UUID, System.Threading.Timer>)field.GetValue(module);
    }

    /// <summary>Runs the pin's own <c>OnEndParcelFrozen</c> (2586-2593).</summary>
    static void EndFreeze(LandManagementModule module, ScenePresence target)
    {
        MethodInfo method = typeof(LandManagementModule)
            .GetMethod("OnEndParcelFrozen", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("LandManagementModule has no OnEndParcelFrozen");
        try
        {
            method.Invoke(module, [target]);
        }
        catch (TargetInvocationException wrapped) when (wrapped.InnerException is not null)
        {
            throw wrapped.InnerException;
        }
    }

    static void SetField(object target, string name, object value) =>
        FindField(target.GetType(), name).SetValue(target, value);

    /// <summary>
    /// A field lookup that walks the hierarchy, because <c>m_uuid</c> and
    /// <c>m_scene</c> are declared on <c>EntityBase</c> rather than on
    /// <c>ScenePresence</c>.
    /// </summary>
    static FieldInfo FindField(Type type, string name)
    {
        for (Type walk = type; walk is not null; walk = walk.BaseType)
        {
            FieldInfo info = walk.GetField(name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            if (info is not null)
                return info;
        }
        throw new InvalidOperationException($"{type.Name} has no field {name}");
    }

    static void SetProperty(object target, string property, object value)
    {
        PropertyInfo info = target.GetType().GetProperty(property)
            ?? throw new InvalidOperationException($"{target.GetType().Name} has no {property}");
        MethodInfo set = info.GetSetMethod(true)
            ?? throw new InvalidOperationException($"{property} has no setter");
        set.Invoke(target, [value]);
    }

    /// <summary>
    /// A recording client. The handlers reach it three ways: <c>client.Scene</c>
    /// at 2555, <c>client.AgentId</c> at 2558, 2565, 2599, 2608 and 2609, and
    /// the two alert methods at 2570-2571, 2579-2580, 2592 and 2615-2616.
    /// </summary>
    static IClientAPI Client(UUID agent, string name, SendLog log) => InputProxy.For<IClientAPI>((m, a) =>
    {
        switch (m)
        {
            case "get_AgentId":
                return agent;
            case "get_Scene":
                return log.Scene;
            case "SendAlertMessage":
                if (a.Length != 1 || a[0] is not string text)
                    throw Unexpected(m);
                log.Add(name, "alert", "text", text);
                return null;
            case "SendAgentAlertMessage":
                if (a.Length != 2 || a[0] is not string message || a[1] is not bool modal)
                    throw Unexpected(m);
                log.Add(name, "agent-alert", "text", message, "modal", modal ? "true" : "false");
                return null;
            default:
                throw Unexpected(m);
        }
    });

    /// <summary>
    /// Waits for the pin's timer callback to have finished, which is not the
    /// moment its dictionary entry goes: 2589-2592 remove and dispose that
    /// entry and only then give movement back and send the worn-off alert. The
    /// wait is on the observation the record reads, and is keyed on the channel
    /// and the recipient rather than on the text, because within 2553-2629
    /// <c>SendAgentAlertMessage</c> appears only at 2592 — so an entry of that
    /// kind on the target's own client can be nothing else. The log's own lock
    /// is what makes 2591 visible as well, it preceding 2592 on the writing
    /// thread. Running out fails the run rather than recording a capture taken
    /// between the two statements.
    /// </summary>
    static void WaitForTheCallback(SendLog log, ScenePresence target, string targetClient)
    {
        long settle = Environment.TickCount64 + AfterTheTimer;
        while (Environment.TickCount64 < settle)
        {
            if (log.Has(targetClient, "agent-alert") && target.AllowMovement)
                return;
            Thread.Sleep(20);
        }
        throw new InvalidOperationException(
            $"waitForTimer: the pin's timer callback had not reached 2591-2592 "
            + $"within {AfterTheTimer} ms of its dictionary entry going");
    }

    /// <summary>One named bit of a mask, so the fixture carries the name and the
    /// number the package gives it.</summary>
    static object Named(string name, Enum value) =>
        new { name, value = Convert.ToUInt64(value) };

    static string Describe(Exception error) =>
        error is TargetInvocationException wrapped && wrapped.InnerException is not null
            ? $"{wrapped.InnerException.GetType().Name}: {wrapped.InnerException.Message}"
            : $"{error.GetType().Name}: {error.Message}";

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    /// <summary>
    /// What <c>LandManagementModule.RegisterCommands</c> (2698-2716) puts on the
    /// console, which <c>AddRegion</c> (181) calls. In a bare process
    /// <c>MainConsole.Instance</c> is null and 2700 faults, so the oracle
    /// installs a stand-in that records instead of registering.
    /// </summary>
    static readonly List<string> ConsoleCommands = [];

    static void InstallConsole()
    {
        var commands = InputProxy.For<ICommands>((method, args) =>
        {
            if (method != "AddCommand" || args.Length < 3)
                throw Unexpected(method);
            // Both AddCommand overloads carry the module at 0 and the command
            // at 2, so one line covers either.
            ConsoleCommands.Add($"{args[0]} {args[2]}");
            return null;
        });
        MainConsole.Instance = InputProxy.For<ICommandConsole>((method, args) => method switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(method),
        });
    }

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ParcelFreezeEjectOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        InstallConsole();
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            // The recorded input carries the section the case was installed
            // with, the record's own defaults resolved into it: the replay folds
            // the agent rules the region installs from that section, and a null
            // would leave it rebuilding the defaults a second time.
            var rows = Cases
                .Select(entry =>
                {
                    var input = entry with { Settings = entry.Settings ?? new Settings() };
                    return new { input, observed = Observe(input) };
                })
                .ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                users = new
                {
                    scope = Scope.ToString(),
                    estateOwner = EstateOwner.ToString(),
                    manager = Manager.ToString(),
                    parcelOwner = ParcelOwner.ToString(),
                    stranger = Stranger.ToString(),
                    godCaller = GodCaller.ToString(),
                    target = Target.ToString(),
                    westParcel = WestParcel.ToString(),
                    eastParcel = EastParcel.ToString(),
                },
                // The two bits 2565 and 2608 ask for, read off the package the
                // pin binds rather than written down here, the bit 2622 writes,
                // the bit 892 reads before it will look at an access list at
                // all, and the one number the fixture cannot read off anything:
                // the delay 2573 passes to the timer. The waiting case is its
                // witness.
                numbers = new
                {
                    landEjectAndFreeze = Named("LandEjectAndFreeze", GroupPowers.LandEjectAndFreeze),
                    allowSetHome = Named("AllowSetHome", GroupPowers.AllowSetHome),
                    ban = Named("Ban", AccessList.Ban),
                    useBanList = Named("UseBanList", ParcelFlags.UseBanList),
                    freezeDelayMs = 30_000,
                },
                // Where the target starts and where the walk would send it when
                // it knows nothing, so a reader can tell a moved avatar from a
                // still one.
                standing = new[] { Standing.X, Standing.Y, Standing.Z },
                lastAllowed = new[] { LastAllowed.X, LastAllowed.Y, LastAllowed.Z },
                // What the real AddRegion path registered: proof the run reached
                // RegisterCommands (181, 2700) rather than faulting there.
                console = new { commands = ConsoleCommands.Distinct().ToArray() },
                cases = rows,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"parcel-freeze-eject: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"parcel-freeze-eject: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("parcel-freeze-eject: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"parcel-freeze-eject: {count} cases {args[0]} passed");
        return 0;
    }

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// <summary>
        /// The two avatars <c>TryGetScenePresence</c> (2556, 2558, 2598, 2599)
        /// answers with. A case leaves a slot empty to reach one of the two
        /// refusals; neither stand-in is in the scene graph, so
        /// <c>SendTerseUpdateToAllClients</c>'s <c>ForEachScenePresence</c>
        /// (4242) iterates nothing.
        /// </summary>
        public Dictionary<UUID, ScenePresence> Stood { get; } = new();

        public override bool TryGetScenePresence(UUID agentID, out ScenePresence presence)
        {
            if (Stood.TryGetValue(agentID, out ScenePresence stood))
            {
                presence = stood;
                return true;
            }
            presence = null;
            return false;
        }
    }

    /// <summary>
    /// A physics scene whose only avatar answers with the fixture's own actor,
    /// which is the pin's null actor with one member overridden.
    /// <c>AddToPhysicalScene</c> (5527-5561) calls the seven argument
    /// <c>AddAvatar</c> (PhysicsScene.cs 188), which chains down to the abstract
    /// five argument one at 144 and then assigns <c>LocalID</c> and
    /// <c>AllowOutsideRegion</c> on the result; <c>NullPhysicsActor</c>
    /// (PhysicsActor.cs 661) overrides both, the orientation at 771 and
    /// <c>SubscribeEvents</c> at 861,
    /// so every statement the hand-off runs is the pin's.
    /// </summary>
    sealed class FixturePhysics : PhysicsScene
    {
        public override PhysicsActor AddAvatar(string avName, Vector3 position, Vector3 velocity, Vector3 size, bool isFlying)
            => new FixtureActor(position);

        public override void RemoveAvatar(PhysicsActor actor) { }

        public override void RemovePrim(PhysicsActor prim) { }

        public override PhysicsActor AddPrimShape(
            string primName, PrimitiveBaseShape pbs, Vector3 position,
            Vector3 size, Quaternion rotation, bool isPhysical, uint localid)
            => PhysicsActor.Null;

        public override float Simulate(float timeStep) => 0f;

        public override void SetTerrain(float[] heightMap) { }

        public override void SetWaterLevel(float baseheight) { }

        public override void DeleteTerrain() { }

        public override void Dispose() { }

        public override Dictionary<uint, float> GetTopColliders() => new();
    }

    /// <summary>
    /// The actor the fixture installs: the pin's own <c>NullPhysicsActor</c>
    /// (661-674) with <c>Position</c> overridden to keep what it was handed.
    /// The null actor answers <c>Vector3.Zero</c> there, and
    /// <c>AbsolutePosition</c>'s getter (ScenePresence.cs 788-795) copies the
    /// actor's position back over <c>m_pos</c> whenever an actor exists — so an
    /// eject read against it records zero for every case rather than the
    /// destination <c>TeleportOnEject</c> wrote at 1903. This actor keeps the
    /// position the <c>AddAvatar</c> chain was handed, which is
    /// <c>AbsolutePosition</c> as <c>AddToPhysicalScene</c> read it at 5548.
    /// </summary>
    sealed class FixtureActor(Vector3 start) : NullPhysicsActor
    {
        Vector3 held = start;

        public override Vector3 Position
        {
            get => held;
            set => held = value;
        }
    }

    /// <summary>
    /// What each client was handed, in the order it was handed. The pin's own
    /// timer fires on a thread-pool thread, so this is the one thing here two
    /// threads touch.
    /// </summary>
    sealed class SendLog
    {
        readonly object Gate = new();
        readonly List<Dictionary<string, string>> Entries = [];

        /// <summary>The scene <c>get_Scene</c> answers, which 2554 casts.</summary>
        public Scene Scene { get; set; }

        public void Add(string client, string kind, params string[] fields)
        {
            var entry = new Dictionary<string, string> { ["client"] = client, ["kind"] = kind };
            for (int i = 0; i < fields.Length; i += 2)
                entry[fields[i]] = fields[i + 1];
            lock (Gate)
                Entries.Add(entry);
        }

        /// <summary>
        /// Whether an entry of this kind reached this client. This is how a
        /// thread that is not the pin's timer callback asks whether it has got
        /// as far as 2592, and the lock is what orders that question against
        /// the writes the callback made before it.
        /// </summary>
        public bool Has(string client, string kind)
        {
            lock (Gate)
                return Entries.Exists(entry =>
                    entry["client"] == client && entry["kind"] == kind);
        }

        public object[] Snapshot()
        {
            lock (Gate)
                return Entries.ToArray();
        }
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}
