// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Test doubles for the world the pinned BotManager.cs reads, beside the
// Q627/Q628 doubles in Stubs.cs. They are not a reimplementation of the bot
// module: BotManager.cs and IBotManager.cs are compiled from the pin beside
// this file and hold every decision the Q631 session recording reads, and
// these types only supply the world the module's other regions would touch —
// the navigation poll, the collision bridge, the raytrace, the sensors, the
// chat and IM doors and the persistence manager. Each stub mirrors the one
// member or expression the pin's BotManager.cs reads, at the pin's own shape
// and namespace, so the pinned file compiles against them unchanged.
//
// The Q631 scenarios call the lifecycle and outfit doors only, so no recorded
// verdict depends on a double here beyond the doubled scene's own seated
// presences and registered module interfaces; the rest of this file exists so
// the pinned file compiles. Where the pin allows several of something and the
// double allows one, the difference is noted at the member and carries no
// recording.

using System;
using System.Collections.Generic;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.NPC;

// --- OpenSim.Region.PhysicsModules.SharedBase --------------------------------

namespace OpenSim.Region.PhysicsModules.SharedBase
{
    /// <summary>
    /// One contact in a collision update. The pin's
    /// Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs 73-112
    /// carries more fields; the stub keeps the four the type exists to carry,
    /// so a doubled update can be built. No Q631 scenario raises one.
    /// </summary>
    public struct ContactPoint
    {
        public Vector3 Position;
        public Vector3 Normal;
        public float PenetrationDepth;
        public float RelativeSpeed;
    }

    /// <summary>
    /// The event argument the bot's collision handler receives
    /// (PhysicsActor.cs 116-164): the collider dictionary keyed by local id,
    /// whose key 0 is the ground. The pin's `AddCollider` deepest-penetration
    /// merge rule (137-155) and `CollisionsOnPreviousFrame` carry no recording.
    /// </summary>
    public class CollisionEventUpdate : EventArgs
    {
        public Dictionary<uint, ContactPoint> m_objCollisionList { get; } = new();

        public int Count => m_objCollisionList.Count;

        public void AddCollider(uint localID, ContactPoint contact)
            => m_objCollisionList[localID] = contact;
    }

    /// <summary>
    /// The physics actor a presence carries (PhysicsActor.cs 169 onward). The
    /// pin's is abstract with dozens of members; the stub carries the one event
    /// the bot's collision bridge subscribes to and unsubscribes from
    /// (BotManager.cs 852-870) and the jump impulse the follow path raises
    /// (BotManager.cs 1241).
    /// </summary>
    public abstract class PhysicsActor
    {
        public delegate void CollisionUpdate(EventArgs e);

        public event CollisionUpdate OnCollisionUpdate;

        /// <summary>Jumps the actor (PhysicsActor.AvatarJump).</summary>
        public abstract void AvatarJump(float impulse);

        /// <summary>Raises the pin's collision event, as the physics backend would.</summary>
        public void RaiseCollisionUpdate(EventArgs e) => OnCollisionUpdate?.Invoke(e);

        /// <summary>
        /// The delegates this actor's collision event carries. Not a pin member
        /// and not a mirror of one: the real event has no reader, and this is
        /// the doubled world's own window onto the subscription the pinned
        /// `SubscribeBotCollision` adds (BotManager.cs 861) and
        /// `UnsubscribeBotCollision` removes (867), so the Q639 recording can
        /// witness the `+=` and the `-=` and not only the two fields the record
        /// keeps beside them. Read here rather than by reflection into the
        /// compiler-generated backing field, which no build of this tool checks
        /// and a rename would turn into a silently empty list.
        /// </summary>
        public Delegate[] CollisionSubscribers
            => OnCollisionUpdate?.GetInvocationList() ?? Array.Empty<Delegate>();
    }

    /// <summary>A doubled physics actor that notes the jump it was given.</summary>
    public sealed class StubPhysicsActor : PhysicsActor
    {
        public int JumpImpulses { get; private set; }

        public float LastJumpImpulse { get; private set; }

        public override void AvatarJump(float impulse)
        {
            JumpImpulses++;
            LastJumpImpulse = impulse;
        }
    }
}

// --- OpenSim.Framework -------------------------------------------------------

namespace OpenSim.Framework
{
    /// <summary>
    /// The console command table `RegisterConsoleCommands` (1821-1834) adds two
    /// commands to. Source/OpenSim.Framework/ICommandConsole.cs 35 declares it
    /// with more members; the stub carries the one the registration calls.
    /// </summary>
    public interface ICommands
    {
        void AddCommand(
            string moduleName,
            bool helpVisible,
            string name,
            string syntax,
            string help,
            Action<string, string[]> handler);
    }

    /// <summary>
    /// The console `MainConsole.Instance` answers (ICommandConsole.cs 86
    /// onward). The stub carries the one write the two handlers make.
    /// </summary>
    public interface ICommandConsole
    {
        /// <summary>`ICommandConsole.Commands` (ICommandConsole.cs 90).</summary>
        ICommands Commands { get; }

        void Output(string text);
    }

    /// <summary>
    /// The static console holder the two registration calls and the seven
    /// handler writes reach through (1823-1885). Source/OpenSim.Framework/
    /// MainConsole.cs 30-38 holds a settable static instance; the stub starts
    /// from null like the pin's field, so a scenario that never registers a
    /// command reads the same null the pinned file would.
    /// </summary>
    public static class MainConsole
    {
        public static ICommandConsole Instance { get; set; }
    }

    /// <summary>
    /// The doubled command table behind `ICommandConsole.Commands`
    /// (ICommandConsole.cs 90): it records the module and name of every command
    /// the registration adds, so the P5.45b console recording has somewhere to
    /// read. The Q631 scenarios never call `RegionLoaded`, so none is added.
    /// </summary>
    public sealed class StubCommands : ICommands
    {
        public StubConsole Owner { get; }

        public StubCommands(StubConsole owner) => Owner = owner;

        public void AddCommand(
            string moduleName,
            bool helpVisible,
            string name,
            string syntax,
            string help,
            Action<string, string[]> handler)
            => Owner.Registered.Add(moduleName + " " + name);
    }

    /// <summary>
    /// The doubled console behind the pinned `MainConsole.Instance` static
    /// (MainConsole.cs 30-38): it records the commands and every line the two
    /// handlers write, so the P5.45b console recording has somewhere to read.
    /// </summary>
    public sealed class StubConsole : ICommandConsole
    {
        public StubConsole()
        {
            Commands = new StubCommands(this);
        }

        public List<string> Registered { get; } = new();

        public List<string> Lines { get; } = new();

        public ICommands Commands { get; }

        public void Output(string text) => Lines.Add(text);
    }

    /// <summary>
    /// The two region extents the follow path clamps its target against
    /// (BotManager.cs 1175-1176). Source/OpenSim.Framework/RegionInfo.cs 98 and
    /// 106 are the pin's `uint` fields at `Constants.RegionSize`, 256; the Q628
    /// double carries the region name and scope id only, and this part adds the
    /// two the bot file reads.
    /// </summary>
    public partial class RegionInfo
    {
        public uint RegionSizeX { get; set; } = 256;
        public uint RegionSizeY { get; set; } = 256;
    }

    /// <summary>
    /// The chat message the typing-indicator branch builds (1433-1444). Source/
    /// OpenSim.Framework/OSChatMessage.cs 35 onward; the stub carries the six
    /// fields the object initializer writes.
    /// </summary>
    public class OSChatMessage : EventArgs
    {
        public ChatTypeEnum Type { get; set; }
        public int Channel { get; set; }
        public string From { get; set; }
        public string Message { get; set; }
        public Vector3 Position { get; set; }
        public IClientAPI Sender { get; set; }
        public UUID SenderUUID { get; set; }
    }

    /// <summary>
    /// The instant message `SendInstantMessageForBot` builds (1457-1463).
    /// Source/OpenSim.Framework/GridInstantMessage.cs 74-103 is the
    /// twelve-argument constructor: it takes an `IScene` and fills a dozen
    /// fields. The stub keeps the eleven arguments the call passes, under the
    /// pin's own parameter names, so a recording can read the bot's name, the
    /// target, the dialog byte the pinned cast wrote and the position.
    ///
    /// Three of the constructor's writes are not recorded, each for a reason
    /// the doubled scene cannot answer: `ParentEstateID` and `RegionID` (97-98)
    /// are read off `scene.RegionInfo`, and the doubled `IScene` carries no
    /// region info at all; `timestamp` (101-102) is
    /// `(uint)Util.UnixTimeSinceEpoch()`, and `Util` is not among the pin's
    /// single files this oracle compiles. `AddTimestamp` records the flag the
    /// call passed, which is what decides whether the stamp exists.
    ///
    /// The parameter names matter here. Before Q636 this double called the
    /// sixth argument `offline` and the ninth `parentEstate`, which are the
    /// pin's seventh and tenth positions' neighbours: the pin's sixth is
    /// `_fromGroup` and its ninth `_offline`. Both are `false` at 1461, so no
    /// recorded value was ever wrong, but a double that names an argument after
    /// a field it does not fill cannot witness which field a scenario read.
    /// </summary>
    public class GridInstantMessage
    {
        public GridInstantMessage(
            IScene scene,
            UUID fromAgentID,
            string fromAgentName,
            UUID toAgentID,
            byte dialog,
            bool fromGroup,
            string message,
            UUID imSessionID,
            bool offline,
            Vector3 position,
            byte[] binaryBucket,
            bool addTimestamp)
        {
            FromAgentID = fromAgentID;
            FromAgentName = fromAgentName;
            ToAgentID = toAgentID;
            Dialog = dialog;
            FromGroup = fromGroup;
            Message = message;
            ImSessionID = imSessionID;
            Offline = offline;
            Position = position;
            BinaryBucket = binaryBucket;
            AddTimestamp = addTimestamp;
        }

        public UUID FromAgentID { get; }
        public string FromAgentName { get; }
        public UUID ToAgentID { get; }
        public byte Dialog { get; }

        /// <summary>`fromGroup` (84): the pin's sixth argument.</summary>
        public bool FromGroup { get; }

        public string Message { get; }
        public UUID ImSessionID { get; }

        /// <summary>
        /// `_offline` (88-91): the pin's ninth argument, which the constructor
        /// maps to a byte. Both pinned callers pass `false`, so the byte is 0.
        /// </summary>
        public bool Offline { get; }

        public Vector3 Position { get; }
        public byte[] BinaryBucket { get; }

        /// <summary>`addTimestamp` (102): the pin's twelfth argument.</summary>
        public bool AddTimestamp { get; }
    }

    /// <summary>
    /// The scene handle the instant-message constructor takes. The pin's
    /// `IScene` is the whole scene interface; the stub carries nothing, because
    /// the doubled scene is handed in and the recording reads the message.
    /// </summary>
    public interface IScene
    {
    }
}

// --- OpenSim.Region.Framework.Interfaces -------------------------------------

namespace OpenSim.Region.Framework.Interfaces
{
    /// <summary>
    /// The script engine the path-event delivery posts to (385-415). Source/
    /// OpenSim.Region.Framework/Interfaces/IScriptModule.cs 43 onward declares
    /// a much wider interface; the stub carries the one method the delivery
    /// calls.
    /// </summary>
    public interface IScriptModule
    {
        bool PostScriptEvent(UUID itemID, string name, object[] args);
    }

    /// <summary>
    /// A doubled script engine that records every event it is given, so the
    /// path-event registration a bot* create makes is readable as a delivery.
    /// </summary>
    public sealed class StubScriptModule : IScriptModule
    {
        public StubScriptModule(CallLog log) => Log = log;

        public CallLog Log { get; }

        public List<(UUID Item, string Name, object[] Args)> Posted { get; } = new();

        public bool PostScriptEvent(UUID itemID, string name, object[] args)
        {
            Posted.Add((itemID, name, args));
            Log.Add("post:" + name);
            return true;
        }
    }

    /// <summary>
    /// The client interface an NPC avatar implements. The pin's is the whole
    /// client surface (Source/OpenSim.Region.Framework/Interfaces/
    /// IClientAPI.cs); the stub is empty because the doubled `NPCAvatar` in
    /// Stubs.cs already carries the member the pinned file reads
    /// (`ActiveGroupId`, BotManager.cs 1017) and the only other use is the
    /// assignment at 1505.
    /// </summary>
    public interface IClientAPI
    {
    }
}

// --- OpenSim.Services.Interfaces ---------------------------------------------

namespace OpenSim.Services.Interfaces
{
    using OpenSim.Region.Framework.Scenes;

    /// <summary>
    /// The avatar service `CreateBotIn` falls back to when the owner is a child
    /// agent or absent from the region (515-527). Source/OpenSim.Services.
    /// Interfaces/IAvatarService.cs 37 onward declares more; the stub carries
    /// the one call the create makes.
    /// </summary>
    public interface IAvatarService
    {
        AvatarData GetAvatar(UUID agentID);
    }

    /// <summary>
    /// The stored avatar the service answers (IAvatarService.cs 139 onward).
    /// The stub carries the one conversion the create reads (523) and the
    /// appearance it converts from.
    /// </summary>
    public class AvatarData
    {
        public AvatarData(AvatarAppearance appearance) => Appearance = appearance;

        public AvatarAppearance Appearance { get; }

        public AvatarAppearance ToAvatarAppearance() => Appearance;
    }

    /// <summary>
    /// A doubled avatar service that answers one appearance per id and records
    /// the ids it was asked for, so the create's fallback chain (491-528) is
    /// readable as a verdict.
    /// </summary>
    public sealed class StubAvatarService : IAvatarService
    {
        public StubAvatarService(CallLog log) => Log = log;

        public CallLog Log { get; }

        public List<UUID> Asked { get; } = new();

        public Dictionary<UUID, AvatarData> Answers { get; } = new();

        public AvatarData GetAvatar(UUID agentID)
        {
            Asked.Add(agentID);
            Log.Add("avatar-service");
            return Answers.TryGetValue(agentID, out AvatarData data) ? data : null;
        }
    }
}

// --- OpenSim.Region.Framework.Scenes -----------------------------------------

namespace OpenSim.Region.Framework.Scenes
{
    using OpenSim.Region.Framework.Interfaces;
    using OpenSim.Region.PhysicsModules.SharedBase;

    /// <summary>
    /// The script-event mask a part carries (SceneObjectGroup.cs 100-159). The
    /// stub declares the six collision bits the module's mask (BotManager.cs
    /// 166-169) reads at the pin's own values, so the test at 884 compares the
    /// same bits. The other thirty-odd members carry no recording.
    /// </summary>
    [Flags]
    public enum scriptEvents : ulong
    {
        None = 0,
        collision = 1UL << 4,
        collision_end = 1UL << 5,
        collision_start = 1UL << 6,
        land_collision = 1UL << 11,
        land_collision_end = 1UL << 12,
        land_collision_start = 1UL << 13,
    }

    /// <summary>
    /// A raytrace hit (EntityBase.cs 146-166). The stub carries the three
    /// fields `SomethingBetween` reads (BotManager.cs 1257).
    /// </summary>
    public class EntityIntersection
    {
        public bool HitTF = false;
        public SceneObjectPart obj;
        public float distance = 0;
    }

    /// <summary>
    /// The terrain channel the scene's `Heightmap` field is (SceneBase.cs 150,
    /// ITerrainChannel.cs 33-45). The stub carries the one indexer the wander
    /// path reads (BotManager.cs 1356).
    /// </summary>
    public interface ITerrainChannel
    {
        float this[int x, int y] { get; set; }
    }

    /// <summary>A flat doubled terrain at a set height.</summary>
    public sealed class StubTerrain : ITerrainChannel
    {
        public StubTerrain(float height) => Height = height;

        public float Height { get; set; }

        public float this[int x, int y]
        {
            get => Height;
            set => Height = value;
        }
    }

    /// <summary>
    /// The animator a presence carries (ScenePresence.cs 286, Animation/
    /// ScenePresenceAnimator.cs 40). The stub carries the two calls the
    /// animation doors make (BotManager.cs 1523, 1534) and the presence they
    /// were made on, because the real animator's first statement is the child
    /// guard (82-83 for the add, 123-124 for the remove) and a recording that
    /// dropped it would say the door added an animation to a child presence
    /// where the pin adds nothing.
    ///
    /// Q637 (P5.47a) widens the stub from the two ids to the four arguments the
    /// doors pass: the pin's <c>AddAnimation</c> takes the object the animation
    /// belongs to under the name <c>objectID</c> (81) and
    /// <c>BotManager</c> hands it the door's <c>hostID</c> (1523), and its
    /// <c>RemoveAnimation</c> takes <c>allowNoDefault</c> (122), which
    /// <c>BotManager</c> passes as the literal <c>false</c> (1534). Both are
    /// recorded as relations beside the id, so a port that swapped the two
    /// arguments, dropped the host, or passed <c>true</c> at the stop fails a
    /// line instead of matching one. The rest of the real animator — the
    /// sequence number, the default-animation reset, the pack and the presence
    /// update (92-97, 137-138) — is cited in the tests and not recorded:
    /// Animation/ScenePresenceAnimator.cs is not compiled here.
    /// </summary>
    public class ScenePresenceAnimator
    {
        public ScenePresenceAnimator(ScenePresence presence) => Presence = presence;

        /// <summary>The presence this animator applies to (ScenePresenceAnimator.cs 73).</summary>
        public ScenePresence Presence { get; }

        public List<UUID> Added { get; } = new();

        public List<UUID> Removed { get; } = new();

        /// <summary>The <c>objectID</c> each add carried (81, 92).</summary>
        public List<UUID> AddHosts { get; } = new();

        /// <summary>The <c>allowNoDefault</c> flag each remove carried (122, 137).</summary>
        public List<bool> RemoveResetFlags { get; } = new();

        public void AddAnimation(UUID animID, UUID hostID)
        {
            if (Presence.IsChildAgent)
                return;
            Added.Add(animID);
            AddHosts.Add(hostID);
        }

        public void RemoveAnimation(UUID animID, bool reset)
        {
            if (Presence.IsChildAgent)
                return;
            Removed.Add(animID);
            RemoveResetFlags.Add(reset);
        }
    }

    /// <summary>
    /// The part a collision resolves to (SceneObjectPart.cs). The stub carries
    /// the members `BuildColliderArgs` (988-1002) and `GroundArgs` (1060-1080)
    /// read, plus the scale `SomethingBetween` compares (1257).
    /// </summary>
    public class SceneObjectPart
    {
        public UUID UUID { get; set; }
        public string Name { get; set; } = "";
        public UUID OwnerID { get; set; }
        public UUID GroupID { get; set; }
        public Vector3 AbsolutePosition { get; set; }
        public Vector3 Velocity { get; set; }
        public Vector3 Scale { get; set; } = Vector3.One;
        public int LinkNum { get; set; }
        public uint LocalId { get; set; }
        public scriptEvents ScriptEvents { get; set; }

        public Quaternion GetWorldRotation() => Quaternion.Identity;
    }

    /// <summary>
    /// The object group a collision host or a raytrace is (SceneObjectGroup.cs).
    /// The stub carries the three flags and the root part the pinned file reads
    /// (878-881, 1255-1257) and the intersection the doubled group answers.
    /// </summary>
    public class SceneObjectGroup
    {
        public UUID UUID { get; set; }
        public bool IsDeleted { get; set; }
        public bool IsAttachment { get; set; }
        public bool IsPhantom { get; set; }
        public SceneObjectPart RootPart { get; set; } = new();

        /// <summary>The intersection the doubled group answers, set per scenario.</summary>
        public EntityIntersection Intersection { get; set; }

        /// <summary>
        /// The pin's group always answers an object — it builds
        /// `EntityIntersection result = new()` and fills it from the closest
        /// part hit (SceneObjectGroup.cs 2415-2460), so `SomethingBetween`'s
        /// `hit.HitTF` (BotManager.cs 1257) never dereferences null. An unset
        /// scenario intersection is that empty answer.
        /// </summary>
        public EntityIntersection TestIntersection(Ray ray, bool frontFacesOnly, bool faceCenters)
            => Intersection ?? new EntityIntersection();
    }

    /// <summary>
    /// The event manager the collision and chat doors reach through (920,
    /// 1444, 1463). Source/OpenSim.Region.Framework/Scenes/EventManager.cs
    /// 3045-3170 declares the six collision triggers and 2125/2625 the instant
    /// message and the chat broadcast. The stub records every call, so a
    /// scenario that raises a collision reads the delivery.
    /// </summary>
    public class EventManager
    {
        public CallLog Log { get; } = new();

        public List<uint> CollidingStart { get; } = new();
        public List<uint> Colliding { get; } = new();
        public List<uint> CollidingEnd { get; } = new();
        public List<uint> LandCollidingStart { get; } = new();
        public List<uint> LandColliding { get; } = new();
        public List<uint> LandCollidingEnd { get; } = new();
        public List<OSChatMessage> ChatBroadcast { get; } = new();
        public List<GridInstantMessage> InstantMessages { get; } = new();

        public void TriggerScriptCollidingStart(uint localId, ColliderArgs colliders)
        {
            CollidingStart.Add(localId);
            Log.Add("colliding-start");
        }

        public void TriggerScriptColliding(uint localId, ColliderArgs colliders)
        {
            Colliding.Add(localId);
            Log.Add("colliding");
        }

        public void TriggerScriptCollidingEnd(uint localId, ColliderArgs colliders)
        {
            CollidingEnd.Add(localId);
            Log.Add("colliding-end");
        }

        public void TriggerScriptLandCollidingStart(uint localId, ColliderArgs colliders)
        {
            LandCollidingStart.Add(localId);
            Log.Add("land-colliding-start");
        }

        public void TriggerScriptLandColliding(uint localId, ColliderArgs colliders)
        {
            LandColliding.Add(localId);
            Log.Add("land-colliding");
        }

        public void TriggerScriptLandCollidingEnd(uint localId, ColliderArgs colliders)
        {
            LandCollidingEnd.Add(localId);
            Log.Add("land-colliding-end");
        }

        public void TriggerOnChatBroadcast(object sender, OSChatMessage chat)
        {
            ChatBroadcast.Add(chat);
            Log.Add("chat-broadcast");
        }

        public void TriggerIncomingInstantMessage(GridInstantMessage message)
        {
            InstantMessages.Add(message);
            Log.Add("instant-message");
        }
    }

    /// <summary>
    /// The height the doubled terrain answers, set per scenario.
    /// </summary>
    public partial class Scene : OpenSim.Framework.IScene
    {
        /// <summary>The doubled event manager every delivery reaches through.</summary>
        public EventManager Events { get; } = new();

        /// <summary>The doubled terrain field (SceneBase.cs 150).</summary>
        public ITerrainChannel Heightmap { get; set; } = new StubTerrain(0f);

        /// <summary>The object groups the raytrace walks (Scene.cs 5812).</summary>
        public List<SceneObjectGroup> ObjectGroups { get; } = new();

        /// <summary>The parts keyed by local id the collision resolves (988).</summary>
        public Dictionary<uint, SceneObjectPart> ObjectParts { get; } = new();

        /// <summary>The inventory moves the give door made (1508).</summary>
        public List<UUID> InventoryMoves { get; } = new();

        /// <summary>
        /// `Scene.EventManager` (Scene.cs), the property the collision, chat and
        /// IM doors read (920, 1444, 1463).
        /// </summary>
        public EventManager EventManager => Events;

        public List<SceneObjectGroup> GetSceneObjectGroups() => ObjectGroups;

        public SceneObjectPart GetSceneObjectPart(uint localID)
            => ObjectParts.TryGetValue(localID, out SceneObjectPart part) ? part : null;

        /// <summary>
        /// The presence a local id names (`Scene.GetScenePresence(uint)`,
        /// Scene.cs 5759-5762, reached at 1005 and 1054). The pin delegates to
        /// the scene graph; the doubled scene walks its seated presences.
        /// </summary>
        public ScenePresence GetScenePresence(uint localID)
        {
            foreach (ScenePresence presence in Presences.Values)
            {
                if (presence.LocalId == localID)
                    return presence;
            }
            return null;
        }

        /// <summary>
        /// `SceneBase.RequestModuleInterfaces<T>` (SceneBase.cs 505-519): every
        /// registered instance of the interface, which the path-event delivery
        /// posts to (385). The pin keeps a list per type; the doubled scene
        /// registers one instance per interface, so the plural answers one or
        /// none. No Q631 recording reads the difference.
        /// </summary>
        public T[] RequestModuleInterfaces<T>() where T : class
        {
            if (m_modules.TryGetValue(typeof(T), out object module) && module is T typed)
                return new[] { typed };
            return Array.Empty<T>();
        }

        /// <summary>
        /// `Scene.MoveTaskInventoryItem` (the give door's inventory transfer,
        /// 1508). The stub records the item and answers no error.
        /// </summary>
        public void MoveTaskInventoryItem(
            IClientAPI client, UUID transactionID, SceneObjectPart host, UUID itemID, out string error)
        {
            InventoryMoves.Add(itemID);
            error = null;
        }
    }

    /// <summary>
    /// The appearance the follow path reads a height off (BotManager.cs 1219).
    /// Source/OpenSim.Framework/AvatarAppearance.cs carries the real fields;
    /// the Q628 double records what the copy constructor was given, and this
    /// part adds the one field the pinned bot file reads.
    /// </summary>
    public partial class AvatarAppearance
    {
        /// <summary>`AvatarAppearance.AvatarHeight`, the follow path's clearance.</summary>
        public float AvatarHeight { get; set; }

        /// <summary>
        /// A Ferroan test marker, not a pin field: which appearance a scenario
        /// meant. The copy constructor carries it (Stubs.cs), so a recording can
        /// read which of several appearances a create took its look from after
        /// the copies `CreateBotIn` (513) and `CreateNPC` (204-212) put between
        /// the seat and the original. Null on an appearance a scenario never
        /// tagged.
        /// </summary>
        public string Tag { get; set; }
    }

    /// <summary>
    /// The presence members BotManager.cs reads that Stubs.cs's `ScenePresence`
    /// does not carry: the pose and rotation the position, teleport and
    /// collider paths read (348, 656-657, 1013-1015, 1381, 1393, 1404), the
    /// speed the speed door writes (1308), the animator the animation doors
    /// reach (1523, 1534), the physics actor the collision bridge subscribes to
    /// and the follow path jumps (856, 1241) and the colliding flag the jump
    /// test reads (1240). Source/OpenSim.Region.Framework/Scenes/
    /// ScenePresence.cs.
    /// </summary>
    public partial class ScenePresence
    {
        /// <summary>`sp.AbsolutePosition` — the pose the packets and colliders carry.</summary>
        public Vector3 AbsolutePosition { get; set; }

        /// <summary>`sp.Rotation` — the rotation the pose and set-rotation doors carry.</summary>
        public Quaternion Rotation { get; set; } = Quaternion.Identity;

        /// <summary>`sp.SpeedModifier` — the speed the speed door writes (1308).</summary>
        public float SpeedModifier { get; set; } = 1.0f;

        /// <summary>`sp.IsColliding` — the jump test's gate (1240).</summary>
        public bool IsColliding { get; set; }

        /// <summary>
        /// `sp.Flying` (ScenePresence.cs 328) — the follow path reads the target's
        /// flight and clears the bot's on landing (1186-1187, 1209).
        /// </summary>
        public bool Flying { get; set; }

        /// <summary>
        /// `sp.SetAlwaysRun` (ScenePresence.cs 736-755), which the pin delegates
        /// to the physics actor; the stub keeps the flag the follow path reads
        /// (1238).
        /// </summary>
        public bool SetAlwaysRun { get; set; }

        /// <summary>`sp.Animator` — the animation doors reach through (286).</summary>
        public ScenePresenceAnimator Animator => animator ??= new ScenePresenceAnimator(this);

        private ScenePresenceAnimator animator;

        /// <summary>`sp.PhysicsActor` — the collision bridge's actor (856).</summary>
        public PhysicsActor PhysicsActor { get; set; }
    }
}

// --- OpenSim.Region.OptionalModules.World.NPC --------------------------------

namespace OpenSim.Region.OptionalModules.World.NPC
{
    using OpenSim.Region.Framework.Interfaces;
    using OpenSim.Region.Framework.Scenes;

    /// <summary>
    /// The Q628 double takes on the empty client interface, because
    /// BotManager.cs 1505 assigns a presence's controlling client to an
    /// `IClientAPI`. The interface carries no member, so the double's own
    /// members are unchanged.
    /// </summary>
    public partial class NPCAvatar : IClientAPI
    {
    }

    /// <summary>
    /// One active persistent bot the persistence manager lists
    /// (BotManager.cs 1844-1866). Source/OpenSim.Region.OptionalModules/World/
    /// NPC/BotPersistenceManager.cs; the stub carries the six fields the two
    /// console handlers read. The Q631 scenarios never construct one: the row
    /// puts persistence on P5.45a.
    /// </summary>
    public class PersistentBotRecord
    {
        public UUID BotID { get; set; }
        public string BotFirstName { get; set; } = "";
        public string BotLastName { get; set; } = "";
        public UUID OwnerID { get; set; }
        public Vector3 Position { get; set; }
        public DateTime? ExpiresAt { get; set; }
    }

    /// <summary>
    /// The persistence manager `RegionLoaded` builds and `RemoveBot` notifies
    /// (157, 206-226, 573). Source/OpenSim.Region.OptionalModules/World/NPC/
    /// BotPersistenceManager.cs is 1352 lines of SQLite the P5.45a row ports;
    /// the stub records the calls and answers the lists and clears the console
    /// handlers read. Q631's remove door reaches `OnBotRemoved` and nothing
    /// else, so the recording reads that one call.
    /// </summary>
    public class BotPersistenceManager
    {
        public CallLog Log { get; } = new();

        public List<UUID> Removed { get; } = new();

        public List<PersistentBotRecord> Active { get; set; } = new();

        public int ClearResult { get; set; }

        public bool Initialized { get; private set; }

        public void Initialize(Scene scene, IBotManager manager, IConfigSource config)
        {
            Initialized = true;
            Log.Add("persistence-initialize");
        }

        public void LoadPersistentBots() => Log.Add("persistence-load");

        public void StartTimers() => Log.Add("persistence-timers");

        public void OnRegionShutdown() => Log.Add("persistence-shutdown");

        public void OnBotRemoved(UUID botID)
        {
            Removed.Add(botID);
            Log.Add("bot-removed");
        }

        public List<PersistentBotRecord> ListActiveBots() => Active;

        public int ClearOwnerPersistentBots(UUID ownerID)
        {
            Log.Add("clear-owner");
            return ClearResult;
        }

        public int ClearAllPersistentBots()
        {
            Log.Add("clear-all");
            return ClearResult;
        }
    }
}