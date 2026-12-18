// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The per-agent request queue and the 30 second spam block, from the pinned
// module: `WorldMapModule.RequestMapBlocks` (WorldMapModule.cs 911-984).
//
// That method touches no scene. It reads `remoteClient.AgentId`, keeps
// `m_mapBlockRequests` (a `Dictionary<UUID, Queue<MapBlockRequestData>>`) and
// `spamBlocked` (a `Dictionary<UUID, double>`) on the module, and signals
// `m_mapBlockRequestEvent`. So the real method runs here against the pin's own
// `TestClient`, and the two private dictionaries are read back by reflection.
// The worker thread is never started — `StartThreads` runs from `AddRegion` —
// which is what leaves a queue full for the recording.
//
// `ClientLoggedOut` (330-340) is private, so it is invoked by reflection rather
// than reimplemented here.
//
// The clock is `Util.GetTimeStampMS`, the wall clock. Waiting 30 seconds twice
// would not be a test, so the release cases move `spamBlocked` into the past
// instead. Nothing here records a wall-clock-derived number: a remaining
// millisecond count moves between two reads, so the block length is recorded as
// the pin's own `SPAMBLOCKTIMEms` constant and the state as booleans. The Rust
// port's deadline arithmetic is checked by its own unit test.

using System.Collections;
using System.Reflection;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.WorldMap;
using OpenSim.Tests.Common;

namespace Ferroan.WorldMapOracle;

/// The queue and block cases, as one recording.
static class QueueCases
{
    /// One agent's queue length and whether it is spam-blocked. The fields are
    /// named as the fixture names its fields: a deadline is never recorded,
    /// because it is the wall clock and would move the digest on every run.
    readonly record struct State(int queued, bool blocked, bool expired);

    /// One queued request, exactly as the module stored it.
    readonly record struct Stored(int min_x, int min_y, int max_x, int max_y, uint flags);

    public static object Run()
    {
        var cases = new List<object>
        {
            // `agentq.Count < 150` keeps every request (975-976).
            Fill(Agent(1), 150, "150 requests fill the queue; nothing is blocked."),

            // The request past the bound is refused and starts the block (979-981).
            Fill(Agent(2), 151,
                "The 151st request is dropped and spamBlocked gets now + SPAMBLOCKTIMEms."),

            // The block belongs to one agent only.
            TwoAgents(),

            // An expired block releases the agent only when its queue is empty
            // (921-932): with a queued request the new one is dropped and the
            // expired deadline is left in place.
            DropWhileBlocked(false,
                "An expired block with a queued request still drops the new one and keeps the block."),
            DropWhileBlocked(true,
                "An expired block with an empty queue releases the agent and queues the request."),

            // The "ugly slow expire spammers" pass (936-953) has its `break`
            // inside the `foreach`, so it examines the first blocked key only.
            ExpireOne(true,
                "The first blocked agent holds no request: it is the one released, one per request."),
            ExpireOne(false,
                "The first blocked agent still holds a request: nothing is released."),

            // `ClientLoggedOut` (330-340) removes the agent's queue.
            Logout(),

            // The same logout with a deadline that has not run out, which is the
            // half `Logout` cannot reach: 921-931 reads `spamBlocked` before it
            // touches the queue, so the block outlives the logout.
            LogoutLive(),
        };
        return new
        {
            module = "Source/OpenSim.Region.CoreModules/World/WorldMap/WorldMapModule.cs",
            queue_field = "m_mapBlockRequests",
            block_field = "spamBlocked",
            bound = 150,
            bound_proved_by = new[] { "queue-150", "queue-151" },
            spam_block_ms = SpamBlockTimeMs(),
            cases,
        };
    }

    /// Fill one agent's queue with `count` requests and record what the module
    /// kept. The last request is the one that may be refused.
    static object Fill(UUID agent, int count, string note)
    {
        var module = new WorldMapModule();
        var client = Client(agent);
        for (int index = 0; index < count; ++index)
            module.RequestMapBlocks(client, 1, 2, 3, 4, 0);
        return new
        {
            id = $"queue-{count}",
            note,
            count,
            agent = agent.ToString(),
            state = Read(module, agent),
            first = Queued(module, agent, 0),
            last = Queued(module, agent, -1),
        };
    }

    /// One agent filled past the bound, one agent asking once.
    static object TwoAgents()
    {
        UUID blocked = Agent(20);
        UUID other = Agent(21);
        var module = new WorldMapModule();
        for (int index = 0; index < 151; ++index)
            module.RequestMapBlocks(Client(blocked), 1, 1, 1, 1, 0);
        module.RequestMapBlocks(Client(other), 2, 2, 2, 2, 2);
        return new
        {
            id = "two-agents-independent",
            note = "A blocked agent does not block another agent's request.",
            blocked = blocked.ToString(),
            other = other.ToString(),
            blocked_state = Read(module, blocked),
            other_state = Read(module, other),
        };
    }

    /// One request from an agent whose block has already expired. With a queued
    /// request the new one is dropped; with an empty queue the agent is
    /// released and the new one is queued.
    static object DropWhileBlocked(bool drained, string note)
    {
        UUID agent = Agent(drained ? 3 : 4);
        var module = new WorldMapModule();
        var client = Client(agent);
        if (!drained)
            module.RequestMapBlocks(client, 1, 2, 3, 4, 0);
        Block(module, agent, Expired());
        var before = Read(module, agent);
        module.RequestMapBlocks(client, 5, 6, 7, 8, 2);
        return new
        {
            id = drained ? "block-released-when-drained" : "block-drops-with-a-queue",
            note,
            drained,
            agent = agent.ToString(),
            before,
            after = Read(module, agent),
            queued = Queued(module, agent, -1),
        };
    }

    /// Two expired, blocked agents and one request from a third. The expire
    /// pass examines the first blocked key only, so exactly one is released,
    /// and only when that one holds no request.
    static object ExpireOne(bool drained, string note)
    {
        UUID first = Agent(drained ? 5 : 8);
        UUID second = Agent(drained ? 6 : 9);
        UUID asker = Agent(drained ? 7 : 10);
        var module = new WorldMapModule();
        if (!drained)
            module.RequestMapBlocks(Client(first), 1, 1, 1, 1, 0);
        module.RequestMapBlocks(Client(second), 2, 2, 2, 2, 0);
        Block(module, first, Expired());
        Block(module, second, Expired());
        var before = Blocked(module);
        module.RequestMapBlocks(Client(asker), 3, 3, 3, 3, 0);
        return new
        {
            id = drained ? "expire-one-releases-one" : "expire-one-releases-none",
            note,
            drained,
            first = first.ToString(),
            second = second.ToString(),
            asker = asker.ToString(),
            blocked_before = before,
            blocked_after = Blocked(module),
            asker_state = Read(module, asker),
        };
    }

    /// `ClientLoggedOut` removes the queue, through the pinned method itself.
    static object Logout()
    {
        UUID agent = Agent(11);
        var module = new WorldMapModule();
        var client = Client(agent);
        module.RequestMapBlocks(client, 1, 2, 3, 4, 0);
        Block(module, agent, Expired());
        LoggedOut(module, agent);
        var removed = Read(module, agent);
        module.RequestMapBlocks(client, 5, 6, 7, 8, 2);
        return new
        {
            id = "client-logged-out",
            note = "A logged-out agent's queue is removed; a later request starts a new one.",
            agent = agent.ToString(),
            removed,
            after = Read(module, agent),
            queued = Queued(module, agent, -1),
        };
    }

    /// The same logout as `Logout`, with a deadline that has not run out.
    /// 921-931 reads `spamBlocked` before it touches the queue and returns at
    /// 931, so the request is refused, the block stands and the deadline does not
    /// move. `ClientLoggedOut` (330-340) has already removed the queue, so what
    /// comes back is an empty queue under a live block: the block outlives the
    /// logout, and only a request after the deadline releases it.
    static object LogoutLive()
    {
        UUID agent = Agent(12);
        var module = new WorldMapModule();
        var client = Client(agent);
        module.RequestMapBlocks(client, 1, 2, 3, 4, 0);
        Block(module, agent, Live());
        LoggedOut(module, agent);
        var removed = Read(module, agent);
        double deadline = Deadline(module, agent);
        module.RequestMapBlocks(client, 5, 6, 7, 8, 2);
        return new
        {
            id = "client-logged-out-live",
            note = "A logged-out agent whose 30 seconds have not run out is still "
                + "blocked: 921-931 refuses the request before it touches the queue, "
                + "so the block and the empty queue are both left alone and the "
                + "deadline does not move.",
            agent = agent.ToString(),
            removed,
            refused = Read(module, agent),
            deadline_moved = Deadline(module, agent) != deadline,
            queued = Queued(module, agent, -1),
        };
    }

    static UUID Agent(int last) => new("00000000-0000-0000-0000-0000000000" + last.ToString("x2"));

    /// A second in the future, so the block reads as live.
    static double Live() => Util.GetTimeStampMS() + SpamBlockTimeMs();

    /// The raw deadline, compared inside the oracle and never recorded: it is the
    /// wall clock, and a recorded value would move the digest on every run.
    static double Deadline(WorldMapModule module, UUID agent)
    {
        IDictionary blocked = (IDictionary)Field(module, "spamBlocked");
        return blocked.Contains(agent) ? (double)blocked[agent] : 0;
    }

    /// The pin's own client double. `RequestMapBlocks` reads only `AgentId`
    /// from it, and the constructor takes a null scene for everything else.
    static IClientAPI Client(UUID agent) =>
        new TestClient(new AgentCircuitData { AgentID = agent }, null);

    /// A second in the past, so the block reads as expired.
    static double Expired() => Util.GetTimeStampMS() - 1000;

    /// `SPAMBLOCKTIMEms` (901), read off the module rather than typed here.
    static double SpamBlockTimeMs()
    {
        FieldInfo field = typeof(WorldMapModule).GetField("SPAMBLOCKTIMEms",
            BindingFlags.NonPublic | BindingFlags.Static);
        if (field is null)
            throw new InvalidOperationException("SPAMBLOCKTIMEms was not found");
        return (double)field.GetRawConstantValue();
    }

    /// Put `agent` into `spamBlocked` at `until`, as 979 does.
    static void Block(WorldMapModule module, UUID agent, double until)
    {
        IDictionary blocked = (IDictionary)Field(module, "spamBlocked");
        blocked[agent] = until;
    }

    /// The pinned private `ClientLoggedOut(UUID, Scene)` (330-340).
    static void LoggedOut(WorldMapModule module, UUID agent)
    {
        MethodInfo method = typeof(WorldMapModule).GetMethod("ClientLoggedOut",
            BindingFlags.Instance | BindingFlags.NonPublic);
        if (method is null)
            throw new InvalidOperationException("ClientLoggedOut was not found");
        method.Invoke(module, [agent, null]);
    }

    /// The blocked agents, in the order the module enumerates them. The
    /// deadline beside each is not recorded: it is the wall clock.
    static List<string> Blocked(WorldMapModule module)
    {
        var blocked = (IEnumerable<KeyValuePair<UUID, double>>)Field(module, "spamBlocked");
        return blocked.Select(entry => entry.Key.ToString()).ToList();
    }

    static State Read(WorldMapModule module, UUID agent)
    {
        IDictionary requests = Requests(module);
        IDictionary blocked = (IDictionary)Field(module, "spamBlocked");
        int queued = requests.Contains(agent) ? Queue(module, agent).Count : 0;
        bool is_blocked = blocked.Contains(agent);
        double until = is_blocked ? (double)blocked[agent] : 0;
        return new State(queued, is_blocked, is_blocked && until < Util.GetTimeStampMS());
    }

    /// The request at `index`, counted from the end when negative, as stored. An
    /// agent the module holds no queue for — `ClientLoggedOut` (330-340) removed
    /// it, and a request inside its block does not put it back — has no request,
    /// which is the same `default` an empty queue gives.
    static Stored Queued(WorldMapModule module, UUID agent, int index)
    {
        if (!Requests(module).Contains(agent))
            return default;
        MapBlockRequestData[] items = Queue(module, agent).ToArray();
        if (items.Length == 0)
            return default;
        MapBlockRequestData data = index < 0 ? items[items.Length + index] : items[index];
        return new Stored(data.minX, data.minY, data.maxX, data.maxY, data.flags);
    }

    static Queue<MapBlockRequestData> Queue(WorldMapModule module, UUID agent) =>
        (Queue<MapBlockRequestData>)Requests(module)[agent];

    static IDictionary Requests(WorldMapModule module) =>
        (IDictionary)Field(module, "m_mapBlockRequests");

    static object Field(WorldMapModule module, string name)
    {
        FieldInfo field = typeof(WorldMapModule).GetField(name,
            BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (field is null)
            throw new InvalidOperationException(name + " was not found");
        return field.GetValue(module);
    }
}