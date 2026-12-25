// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.MoneyModule;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

namespace Ferroan.AccessListOracle;

/// <summary>
/// Observations of the pinned parcel access and ban list paths at Pin10
/// 7dbaf74dd6: <c>LandManagementModule.ClientOnParcelAccessListRequest</c>
/// (LandManagementModule.cs 672-681) into <c>LandObject.SendAccessList</c>
/// (LandObject.cs 1075-1113), and
/// <c>ClientOnParcelAccessListUpdateRequest</c> (683-730) into
/// <c>LandObject.UpdateAccessList</c> (1115-1172).
/// </summary>
/// <remarks>
/// Every case drives the real <c>LandManagementModule</c> — initialised,
/// added to a real <c>Scene</c> and region-loaded the way
/// <c>RegionServer.cs</c> does — over a real <c>LandObject</c> added through
/// the module's own <c>AddLandObject</c>, with the real
/// <c>DefaultPermissionsModule</c> installed through <c>Initialise</c> and
/// <c>AddRegion</c> (the path that wires <c>CanEditParcelProperties</c> into
/// the scene's permission event, PermissionsModule.cs 241, 273). The
/// land-object-updated event is counted, and the stored
/// <c>LandData</c> is read back after every call, so the record shows both
/// the lists the parcel holds and whether the pin's <c>UpdateLandObject</c>
/// (721-723) ran. The wire section rebuilds each reply packet with the
/// pinned OpenMetaverse classes the way <c>LLClientView.SendLandAccessListData</c>
/// (LLClientView.cs 6895-6920) does and serialises it with the pin's own
/// <c>Packet.ToBytes</c> and <c>Helpers.ZeroEncode</c> — the same two calls
/// the send path reaches through <c>LLUDPServer.SendPacket</c> (706) and
/// <c>SendPacketData</c> (763-794). Nothing here reimplements a decision.
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID AgentA = Id("c1");
    static readonly UUID AgentB = Id("c2");
    static readonly UUID AgentC = Id("c3");
    static readonly UUID AgentD = Id("c4");
    static readonly UUID AgentE = Id("c5");
    static readonly UUID AgentF = Id("c6");
    static readonly UUID AgentG = Id("c7");
    static readonly UUID AgentH = Id("c8");
    static readonly UUID Banned = Id("b2");
    static readonly UUID Session = Id("5e1");
    // The ban rows' NPC and its owner (Q653). Declared beside the other fixed
    // ids because `Users`' initialiser reads them, and static field
    // initialisers run in declaration order.
    static readonly UUID NpcOwner = Id("e3");
    static readonly UUID Npc = Id("e4");

    const int RegionSize = 256;

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), the value the
    /// parcel-props oracle uses too: bit 9 (<c>ParcelFlags.UseAccessList</c>,
    /// 512) and bit 10 (<c>ParcelFlags.UseBanList</c>, 1024) are both off, so
    /// the update's <c>|=</c> and the clear-all's <c>&amp;= ~</c> are each
    /// observable on a parcel that starts from it.
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    static readonly (string Name, UUID Id)[] Users =
    [
        ("estateOwner", EstateOwner),
        ("manager", Manager),
        ("parcelOwner", ParcelOwner),
        ("stranger", Stranger),
        ("parcelGroup", ParcelGroup),
        ("agentA", AgentA),
        ("agentB", AgentB),
        ("agentC", AgentC),
        ("agentD", AgentD),
        ("agentE", AgentE),
        ("agentF", AgentF),
        ("agentG", AgentG),
        ("agentH", AgentH),
        ("banned", Banned),
        ("npcOwner", NpcOwner),
        ("npc", Npc),
        ("zero", UUID.Zero),
    ];

    static UUID User(string name) => name switch
    {
        "estateOwner" => EstateOwner,
        "manager" => Manager,
        "parcelOwner" => ParcelOwner,
        "stranger" => Stranger,
        "parcelGroup" => ParcelGroup,
        "agentA" => AgentA,
        "agentB" => AgentB,
        "agentC" => AgentC,
        "agentD" => AgentD,
        "agentE" => AgentE,
        "agentF" => AgentF,
        "agentG" => AgentG,
        "agentH" => AgentH,
        "banned" => Banned,
        "npcOwner" => NpcOwner,
        "npc" => Npc,
        "zero" => UUID.Zero,
        _ => throw new InvalidOperationException($"unknown user {name}"),
    };

    static string NameOf(UUID id) => Users.FirstOrDefault(u => u.Id == id).Name
        ?? throw new InvalidOperationException($"unrecorded agent {id}");

    /// <summary>The `[Startup]` keys <c>DefaultPermissionsModule.Initialise</c> reads.</summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false,
        bool propagate_permissions = true)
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

    /// <summary>One seeded <c>LandAccessEntry</c>. <paramref name="ExpiresOffset"/>
    /// is seconds from the case's seed instant, and null is the absolute 0 —
    /// the never-expiring row 1085 keeps on its second test; the fixture
    /// stores offsets, so a regenerated run records the same file. A zero
    /// offset is the row whose expiry equals the seed instant, which 1085's
    /// <c>&gt; now</c> refuses at any drift; keep the positive offsets at a
    /// minute or more, so a second boundary between the seed and the call
    /// cannot flip the row's own classification.</summary>
    record Seed(string Agent, int? ExpiresOffset, uint Flags);

    /// <summary>One <c>ParcelAccessListRequest</c> (672-681). The pin's
    /// <c>SendAccessList</c> reads neither the flags nor the sequence
    /// (1075-1077), and a case may send any value to show it.</summary>
    record Request(uint Flags = 0, int SequenceId = 0, int? LandLocalId = null);

    /// <summary>One packet block as <c>HandleParcelAccessListUpdate</c>
    /// (LLClientView.cs 10846-10872) reads it: the ID, the Time and the
    /// block's own Flags. The stored entry takes the packet's masked flags,
    /// not the block's (LandObject.cs 1157-1162), so the two differ on
    /// purpose wherever the case is not a plain bucket.</summary>
    record Entry(string Agent, int? ExpiresOffset, uint BlockFlags);

    /// <summary>One <c>ParcelAccessListUpdate</c> (683-730).</summary>
    record Update(uint Flags, string Transaction, List<Entry> Entries = null);

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // Who sends the packet. "owner", "estate-owner", "manager", "admin",
        // "stranger", or "stranger" plus "member".
        string Actor = "owner",
        bool Member = false,
        ulong Powers = 0,
        int UserLevel = 0,
        bool GroupOwned = false,
        string GroupId = null,
        string OwnerId = null,
        // The parcel's flags before the case; null keeps LandData's own
        // default, the same value every case sets explicitly.
        uint? SeedFlags = null,
        List<Seed> Seed = null,
        bool TaxFree = false,
        bool EstateManagers = false,
        // The region runs without a `DefaultPermissionsModule`, so
        // `Scene.Permissions` finds no handler and answers true
        // (Scene.Permissions.cs 911-923, 942-953).
        bool NoPermissionsModule = false,
        Request Request = null,
        List<Update> Updates = null);

    /// <summary>One wire packet input: the arguments
    /// <c>SendLandAccessListData</c> (6895-6920) takes, with the block values
    /// fixed so the recorded bytes regenerate exactly.</summary>
    record WireCase(string Id, string Agent, uint Flags, int LocalId, List<WireEntry> Entries);

    record WireEntry(string Agent, int Time, uint BlockFlags);

    static readonly Case[] Cases =
    [
        // ---- the request: both lists, expired rows, the zero entry ----
        // Every bucket rule in one case: a future access row, the never-
        // expiring ban row, an expired access row, an access row whose expiry
        // equals the seed instant (1085 keeps `> now || == 0`, so the row is
        // gone at any drift), an experience row (flags 8) and a `Both` row
        // (flags 3) that no bucket takes (1087-1094 compare with `==`). The
        // two unbucketed rows are never-expiring, so their absence is the
        // bucket test's, not the expiry's.
        new("both-lists",
            Seed:
            [
                new("agentA", 3600, 1),
                new("banned", null, 2),
                new("agentB", -60, 1),
                new("agentC", 0, 1),
                new("agentD", null, 8),
                new("agentE", null, 3),
            ],
            Request: new()),
        // An empty parcel answers each list as the single zero entry
        // (1098-1112), the block's flags the bucket's (6911).
        new("empty-lists", Request: new()),
        // One side empty, one side not.
        new("only-access", Seed: [new("agentA", 86400, 1)], Request: new()),
        new("only-ban", Seed: [new("banned", null, 2)], Request: new()),
        // Everything expired: both lists are the zero entry.
        new("expired-only",
            Seed: [new("agentA", -3600, 1), new("banned", -1, 2)],
            Request: new()),
        // The stored order travels: three access rows and two ban rows, all
        // unexpired, come back in the order the parcel holds them. Never-
        // expiring and far-future rows mix, so the order is the only thing
        // the reply can get wrong.
        new("stored-order",
            Seed:
            [
                new("agentF", null, 1),
                new("agentA", 3600, 1),
                new("banned", null, 2),
                new("agentG", 3600, 1),
                new("agentH", null, 2),
            ],
            Request: new()),
        // A missing parcel answers nothing (`land?.`, 680): no reply rows.
        new("unknown-parcel", Request: new(0, 0, 999)),
        // The packet's flags and sequence reach a method that reads neither
        // (1075-1077): the full mask and a nonzero sequence answer the same
        // reply as zeros would.
        new("request-flags-ignored",
            Seed: [new("agentA", null, 1)],
            Request: new(0x1B, 42)),
        // A far-future row stays; the never-expiring row stays on its own test.
        new("far-future",
            Seed: [new("agentA", 31536000, 1), new("agentB", null, 2)],
            Request: new()),

        // ---- the update: the Use flags, the clear, the gates ----
        // The first packet on a transaction clears before adding (1124-1130):
        // the seeded access row goes, the new one stores under the packet's
        // masked flags, and UseAccessList (512) turns on over the base.
        new("access-update-turns-on-use-flag",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(1, "t1", [new("agentB", 3600, 1)])]),
        // The ban side: UseBanList (1024) turns on.
        new("ban-update-turns-on-use-flag",
            SeedFlags: BaseFlags,
            Seed: [new("banned", 0, 2)],
            Updates: [new(2, "t1", [new("agentB", 3600, 2)])]),
        // The stored flags are the packet's masked word (1161), not the
        // block's: two blocks with different flags store under 3 alike, and
        // both Use bits turn on.
        new("combined-flags-store-masked-word",
            SeedFlags: BaseFlags,
            Updates: [new(3, "t1", [new("agentA", 0, 1), new("banned", 0, 2)])]),
        // The delete all command (1141-1151): the zero agent removes the
        // matching rows and clears the matching Use bit, and leaves the other
        // list's rows and bit alone.
        new("clear-all-access",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed: [new("agentA", 0, 1), new("banned", 0, 2)],
            Updates: [new(1, "t1", [new("zero", 0, 1)])]),
        new("clear-all-ban",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed: [new("agentA", 0, 1), new("banned", 0, 2)],
            Updates: [new(2, "t1", [new("zero", 0, 2)])]),
        // The mask gate (689-690): flags 0 and flags 4 store nothing.
        new("mask-gate-zero",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(0, "t1", [new("agentB", 0, 1)])]),
        new("mask-gate-outside",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Updates: [new(4, "t1", [new("agentB", 0, 1)])]),
        // Flags 5 masks to 1: the access bit alone runs, and the stored flags
        // are 1, not 5.
        new("mask-mixed-5",
            SeedFlags: BaseFlags,
            Updates: [new(5, "t1", [new("agentA", 0, 5)])]),
        // The estate's TaxFree (692-693): the update returns before the
        // lookup, so the stored lists and flags stay.
        new("tax-free-keeps-stored",
            SeedFlags: BaseFlags | 512,
            Seed: [new("agentA", 0, 1)],
            TaxFree: true,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        // The permission gate (716-717): a stranger is refused, the estate
        // manager is refused (the handler passes allowManager false, and the
        // helper drops it anyway — TB233), the administrator passes.
        new("stranger-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Actor: "stranger",
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("estate-manager-refused",
            SeedFlags: BaseFlags,
            EstateManagers: true,
            Actor: "manager",
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("admin-stores",
            SeedFlags: BaseFlags,
            Actor: "admin",
            UserLevel: 200,
            Updates: [new(2, "t1", [new("banned", 0, 2)])]),
        // The group path (GenericParcelOwnerPermission 1143-1144): a member
        // of the group-owned parcel's group with the asked power passes; a
        // member without it is refused; the ban power passes the ban bit.
        new("group-member-allowed",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("group-member-wrong-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),
        new("group-member-ban-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(2, "t1", [new("agentB", 0, 2)])]),
        // With no permissions module the handler-less Scene.Permissions
        // answers true (942-953) and a stranger's update stores.
        new("stranger-no-permissions-module-stores",
            SeedFlags: BaseFlags,
            Actor: "stranger",
            NoPermissionsModule: true,
            Updates: [new(1, "t1", [new("agentB", 0, 1)])]),

        // ---- the transaction (1124-1152) ----
        // The second packet on the same transaction appends without clearing.
        new("transaction-append",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t1", [new("agentB", 0, 1)]),
            ]),
        // A new transaction id clears the first's rows before adding.
        new("transaction-new-id-clears",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t2", [new("agentB", 0, 1)]),
            ]),
        // The cache tracks each flags word on its own: the ban packet's id
        // does not suppress the next access packet's clear, and reusing the
        // first packet's id appends to the access rows.
        new("transaction-per-flags",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(2, "t2", [new("banned", 0, 2)]),
                new(1, "t1", [new("agentC", 0, 1)]),
            ]),
        // The delete all removes the transaction entry (1149): the next
        // packet on the same id is again a first packet, so the zero agent
        // clears again instead of storing a zero row.
        new("clear-all-removes-transaction",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("zero", 0, 1)]),
                new(1, "t1", [new("zero", 0, 1)]),
            ]),
        // Inside an open transaction the zero agent is an ordinary row: the
        // delete-all test runs only on the first packet (1128, 1142).
        new("zero-agent-row-within-transaction",
            SeedFlags: BaseFlags,
            Updates:
            [
                new(1, "t1", [new("agentA", 0, 1)]),
                new(1, "t1", [new("zero", 0, 1)]),
            ]),
        // The ban update leaves the access bit on: `|=` (1168-1171), not `=`.
        new("ban-update-keeps-access-bit",
            SeedFlags: BaseFlags | 512,
            Updates: [new(2, "t1", [new("banned", 0, 2)])]),

        // ---- the experience flags (Q662, P5.4b) ----
        // The shared handler masks 8 and 0x10 like any other bit and stores
        // the rows under the packet's word; no Use bit belongs to them
        // (1145-1148, 1168-1171 test only the access and ban bits). The two
        // owner cases record the storage; the member cases record the powers
        // the row names — flag 8 asks LandManageAllowed (536870912, 708-709)
        // and flag 0x10 asks LandManageBanned (1073741824, 710-711) — one
        // power per member, so a transposed pair, a dropped bit or a fold
        // accepting any asked power moves the record. IsGroupMember's
        // (held & powers) == powers (PermissionsModule.cs 539) makes the
        // 0x18 pair ask both powers at once.
        new("experience-allow-stores",
            SeedFlags: BaseFlags,
            Actor: "owner",
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        new("experience-block-stores",
            SeedFlags: BaseFlags,
            Actor: "owner",
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // The allow entry through the group rule: a member of the
        // group-owned parcel's group holding LandManageAllowed only stores
        // under 8, and the parcel's flags stand.
        new("experience-allow-member-allowed-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // The allow bit asks LandManageAllowed, which this member — holding
        // the block power only — does not: refused (716-717), the seeded
        // access row stands and the parcel is never updated (no
        // LandObjectUpdated event, 723).
        new("experience-allow-member-block-power",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // The mirror: a member holding LandManageBanned only stores the block
        // entry under 0x10, and the parcel's flags stand.
        new("experience-block-member-banned-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 1073741824,
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // The mirror's refusal: the block bit asked by a member holding
        // LandManageAllowed only. It lacks the power the bit asks (710-711),
        // so 716-717 refuses and the seeded access row stands.
        new("experience-block-member-allowed-power",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(0x10, "t1", [new("agentE", 0, 0x10)])]),
        // A stranger holds no power at all: the allow bit refuses as the
        // access bit does.
        new("experience-allow-stranger-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            Actor: "stranger",
            Updates: [new(8, "t1", [new("agentD", 0, 8)])]),
        // Flags 0x9 (access and experience allow) ask one power — both bits
        // map to LandManageAllowed — and store under the masked word 9, which
        // turns UseAccessList on; the block's own flag (8) never reaches the
        // row (1157-1162).
        new("experience-mixed-9-allowed-power",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(9, "t1", [new("agentD", 0, 8)])]),
        // Flags 0x18 ask both powers: a member holding only one is refused
        // (539's fold), and a member holding both stores under 0x18 with no
        // Use bit belonging to it.
        new("experience-mixed-18-allowed-only-refused",
            SeedFlags: BaseFlags,
            Seed: [new("agentA", 0, 1)],
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912,
            Updates: [new(0x18, "t1", [new("agentD", 0, 0x18)])]),
        new("experience-mixed-18-both-powers-stores",
            SeedFlags: BaseFlags,
            GroupOwned: true,
            GroupId: ParcelGroup.ToString(),
            OwnerId: ParcelGroup.ToString(),
            Actor: "stranger",
            Member: true,
            Powers: 536870912 | 1073741824,
            Updates: [new(0x18, "t1", [new("agentD", 0, 0x18)])]),
        // The lone zero agent on flag 8 (1141-1151): the flag-8 row goes and
        // the 0x10 row stands beside the access and ban rows, with both Use
        // bits the seed carried — 1145-1148 test only the access and ban
        // bits, so a flag-8 clear moves neither.
        new("clear-all-experience",
            SeedFlags: BaseFlags | 512 | 1024,
            Seed:
            [
                new("agentA", 0, 1),
                new("banned", 0, 2),
                new("agentD", 0, 8),
                new("agentE", 0, 0x10),
            ],
            Updates: [new(8, "t1", [new("zero", 0, 8)])]),
        // The first packet of a flag-8 transaction clears the rows whose
        // stored flags touch 8 (1132-1139) — the flag-8 row and the mixed
        // word stored under 9 both go, 9 & 8 being 8, where an equality clear
        // would have left the mixed word — keeps the access row and the block
        // row, and appends the packet's two entries under 8.
        new("experience-transaction-clear-masks",
            SeedFlags: BaseFlags,
            Seed:
            [
                new("agentA", 0, 1),
                new("agentD", 0, 8),
                new("agentF", 0, 9),
                new("agentE", 0, 0x10),
            ],
            Updates: [new(8, "t1", [new("agentB", 0, 8), new("agentC", 0, 8)])]),
        // What the viewer sees of the stored experience rows: the pin buckets
        // 8 and 0x10 into the allowed and blocked lists (1091-1094) and sends
        // neither, so the reply carries only the access and ban buckets. The
        // experience rows never expire, so their absence is the bucket test's,
        // not 1085's.
        new("experience-rows-not-sent",
            Seed:
            [
                new("agentA", null, 1),
                new("banned", null, 2),
                new("agentD", null, 8),
                new("agentE", null, 0x10),
            ],
            Request: new()),
    ];

    /// <summary>
    /// The wire cases: fixed inputs, so the recorded bytes regenerate exactly.
    /// Each mirrors a shape <c>SendAccessList</c> produces — an empty bucket's
    /// single zero entry (1100, 1108) and filled buckets (1104, 1112) — with
    /// the times fixed at values that need no clock.
    /// </summary>
    static readonly WireCase[] WireCases =
    [
        new("wire-access-empty", "parcelOwner", 1, 7, [new("zero", 0, 1)]),
        new("wire-ban-empty", "parcelOwner", 2, 7, [new("zero", 0, 2)]),
        new("wire-access-filled", "parcelOwner", 1, 7,
            [new("agentA", 0, 1), new("agentB", 1700000000, 1)]),
        new("wire-ban-filled", "stranger", 2, 3,
            [new("banned", 1, 2), new("agentC", 2147483647, 2)]),
        new("wire-many-entries", "parcelOwner", 1, 1,
            [new("agentA", 0, 1), new("agentB", 0, 1), new("agentC", 0, 1), new("agentD", 0, 1)]),
    ];

    // ---- the ban enforcement rows (Q653, P5.4c) ----

    /// <summary>
    /// The fixture region's flat ground, in metres. Every enforcement world
    /// installs it as <c>Scene.Heightmap</c> — a public field on <c>SceneBase</c>
    /// (150), overwritten after <c>SceneHelpers.SetupScene</c>'s own
    /// <c>LoadWorldMap</c> (Scene.cs 2320-2382) has generated a PinHead island —
    /// so <c>GetGroundHeight</c> (Scene.cs 6128-6131) answers this at every
    /// sample and the enforcement ceiling <c>h</c> at 361 is
    /// <c>TerrainHeight + BanLineSafeHeight</c>, 120 at the default safe height.
    /// The height is deliberately not zero: a row recorded against a nonzero
    /// ground cannot be answered by a walk that assumed zero, which is the one
    /// thing the height gate's own numbers would otherwise hide.
    /// </summary>
    const float TerrainHeight = 20f;

    /// <summary>The two <c>ParcelFlags</c> Use bits the judgements read
    /// (LandObject.cs 892 and 923), and the group bit <c>HasGroupAccess</c>
    /// (833) reads. <see cref="BaseFlags"/> carries none of the three.</summary>
    const uint UseAccessGroup = 256;
    const uint UseAccessList = 512;
    const uint UseBanList = 1024;

    /// <summary>
    /// One ban-enforcement input (Q653, P5.4c): the parcel or two bands, the
    /// estate and the permissions world, the three <c>[LandManagement]</c> keys
    /// <c>LandManagementModule.Initialise</c> reads (143-148), the acting agent
    /// and the presence it lands, and the pin entry points the case drives in
    /// order.
    /// </summary>
    /// <remarks>
    /// <c>Drive</c> names each entry point by its own sentence:
    /// <c>enforce</c> is <c>EnforceBans</c> (358) over the parcel under the
    /// avatar, <c>judge</c> reads the three public judgements (786, 873, 904)
    /// without moving anyone, <c>line</c> is <c>SendOutNearestBanLine</c> (469)
    /// over a recording <c>IClientAPI</c>, <c>movement</c> and <c>significant</c>
    /// are the two handlers <c>CheckForSignificantMovement</c> fires
    /// (ScenePresence.cs 4736-4756), <c>entry</c> is
    /// <c>EventManagerOnAvatarEnteringNewParcel</c> (449) and <c>tick</c> is the
    /// pair in that order, which is what the tick does from the one position it
    /// read. The handlers are called directly rather than through
    /// <c>EventManager</c>'s triggers, which swallow an exception into a log
    /// line (EventManager.cs 1233-1250) and would let a harness fault read as a
    /// quiet answer.
    /// </remarks>
    record BanCase(
        string Id,
        /// <summary>The acting agent, one of <see cref="Users"/>' names.</summary>
        string Agent = "stranger",
        // The west band: its flags and seeded rows.
        uint? SeedFlags = null,
        List<Seed> Seed = null,
        string ParcelOwner = null,
        /// <summary>The parcel's group id, a <see cref="Users"/> name. Set with
        /// the <c>UseAccessGroup</c> bit it is what <c>HasGroupAccess</c>
        /// (LandObject.cs 832-871) asks the presence's client about.</summary>
        string GroupId = null,
        // The east band, x >= 128 m, for the two-parcel rows. Null flags leave
        // the region's east half unowned, which is no parcel at all.
        uint? EastFlags = null,
        List<Seed> EastSeed = null,
        string EastOwner = null,
        // The estate and the permissions world.
        bool TaxFree = false,
        bool EstateManagers = false,
        int UserLevel = 0,
        // The [LandManagement] keys (143-148). DisableParcelBans also forces
        // the show flag off through the fold at 147-148, which is Q704's.
        bool DisableParcelBans = false,
        bool ShowParcelBansLines = true,
        float BanLineSafeHeight = 100f,
        // The avatar: where it stands, what it carries and what the forced set
        // and `lastKnownAllowedPosition` hold before the drive.
        double X = 128,
        double Y = 128,
        double Z = 118,
        double[] Velocity = null,
        bool Forced = false,
        double[] LastAllowed = null,
        // The presence's kind. `NpcClientNull` drops the presence's
        // `ControllingClient` after the login, the null the NPC branch at 962
        // answers. `GroupMember` swaps the client for one that answers
        // `IsGroupMember`, which `TestClient` answers false and cannot
        // override. `ChildAgent` leaves the presence a child, which both
        // movement handlers answer at 524 and 537.
        bool Npc = false,
        string NpcOwner = null,
        bool NpcClientNull = false,
        bool GroupMember = false,
        bool ChildAgent = false,
        /// <summary>True leaves the scene with no presence at all, the
        /// `TryGetScenePresence` miss 957-958 answers.</summary>
        bool NoPresence = false,
        string[] Drive = null);

    static readonly BanCase[] BanCases =
    [
        // ---- the enforcement branches (358-432) ----
        // 372-376 and 400-406: a stranger over an access-list parcel they are
        // not on, two metres below the 120 m ceiling, is answered
        // `You do not have access to the parcel` (374) and lifted to h + 4
        // (404-405), the forced set taking it (446) and
        // `lastKnownAllowedPosition` following the lift (441-442). One
        // enforcement and no properties packet: the alert is the whole of what
        // this leg sends.
        new("restricted-alerts-and-lifts",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            Drive: ["enforce"]),
        // 378-384 and 400-406: the ban side with forceful bans on. The parcel
        // carries no access-list bit, so 921-923 answers the restricted
        // judgement false and 382's sentence is the one that fires.
        new("banned-alerts-with-forceful-bans-on",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Drive: ["enforce"]),
        // Both bits and the avatar on the ban list as well: 374's reason is
        // written first and 382's overwrites it, so the ban's sentence is the
        // one that reaches the viewer and 397-398 sends it once.
        new("ban-reason-overwrites-restricted",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Drive: ["enforce"]),
        // 385-395: forceful bans off and the avatar not restricted. The alert
        // is the forced set's (387-388), the set is cleared (389), the position
        // is taken as it stands (390) and nothing is enforced (395). The set is
        // seeded the way an earlier enforcement leaves it (446).
        new("forceful-off-alerts-the-forced-and-leaves-them",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Forced: true,
            DisableParcelBans: true,
            Drive: ["enforce"]),
        // The same avatar with the set clear takes no alert and is not enforced
        // either: 387's test is the whole of the alert's trigger, and 395 still
        // takes the position as it stands.
        new("forceful-off-without-the-forced-set-enforces-nothing",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            DisableParcelBans: true,
            Drive: ["enforce"]),
        // 361-368: above the ceiling the avatar is clear however the lists
        // stand. The forced set is removed (365), the position is taken as it
        // stands (366) and nothing is enforced (367). The avatar is already in
        // the set here, so the removal is observable.
        new("above-the-safe-height-is-cleared-and-not-enforced",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            Forced: true,
            Drive: ["enforce"]),
        // The ceiling is the config's, not a constant: `BanLineSafeHeight = 40`
        // through the ini read at 146 makes h 60, so an avatar at 58 is within
        // the 4 m the lift branch covers and goes to 64. The same avatar at the
        // default 100 would be deep below the ceiling and take the walk instead.
        new("the-ceiling-is-the-configs-safe-height",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 58,
            BanLineSafeHeight: 40f,
            Drive: ["enforce"]),

        // ---- the exemptions (873-885, 904-916), each before any list is read ----
        // `Scene.Permissions.IsGod` (883-895) and `IsAdministrator` (911-923)
        // are one fold over `OnIsAdministrator`, and `LandObject`'s
        // `m_scenePermissions` is that same instance (327, 350), so the
        // administrator the two exemptions read is the god 436 would refuse to
        // move. A grid level of 200 makes the stranger both, and the row's
        // judgement is recorded beside the enforcement so the exemption is
        // witnessed as the god's and not as a missing list.
        new("a-god-is-exempt-and-neither-alerted-nor-moved",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Forced: true,
            UserLevel: 200,
            Drive: ["judge", "enforce"]),
        // The parcel owner (881-882, 913-914). The parcel is someone else's in
        // the cases below, so this is the only exemption the owner's own
        // ownership gives.
        new("the-parcel-owner-is-exempt",
            Agent: "parcelOwner",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("parcelOwner", null, 2)],
            Z: 118,
            Forced: true,
            Drive: ["judge", "enforce"]),
        // The estate owner (879-880, 911-912), on a parcel somebody else owns.
        new("the-estate-owner-is-exempt",
            Agent: "estateOwner",
            ParcelOwner: "stranger",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("estateOwner", null, 2)],
            Z: 118,
            Forced: true,
            Drive: ["judge", "enforce"]),
        // An estate manager (879-880, 911-912) through
        // `EstateSettings.IsEstateManagerOrOwner`.
        new("the-estate-manager-is-exempt",
            Agent: "manager",
            ParcelOwner: "stranger",
            EstateManagers: true,
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("manager", null, 2)],
            Z: 118,
            Forced: true,
            Drive: ["judge", "enforce"]),
        // `TaxFree` (875-876, 906-907) answers the whole region's access
        // control, so everyone is exempt and the lists are never read.
        new("tax-free-exempts-everyone",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Forced: true,
            TaxFree: true,
            Drive: ["judge", "enforce"]),

        // ---- the expiry (897-898, 982-983) ----
        // An access row whose expiry is in the past does not keep the avatar:
        // 983's `Expires > now` refuses it, so the parcel is restricted and the
        // enforcement runs.
        new("an-expired-access-row-still-restricts",
            SeedFlags: BaseFlags | UseAccessList,
            Seed: [new("stranger", -3600, 1)],
            Z: 118,
            Drive: ["judge", "enforce"]),
        // A live one allows: no alert, no move, and the set cleared at 428.
        new("a-live-access-row-allows",
            SeedFlags: BaseFlags | UseAccessList,
            Seed: [new("stranger", 86400, 1)],
            Z: 118,
            Drive: ["judge", "enforce"]),
        // An expired ban row does not ban (898).
        new("an-expired-ban-row-does-not-ban",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", -3600, 2)],
            Z: 118,
            Drive: ["judge", "enforce"]),
        // `Expires == 0` never expires, on both sides (898, 983). The absolute
        // zero the fixture stores as a null offset.
        new("a-never-expiring-row-bans",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Drive: ["judge", "enforce"]),
        // 979-981 returns inside the loop on the first row for the agent, so an
        // expired row ahead of a live one answers as the expired one. The same
        // shape on the ban side at 895-897.
        new("the-first-access-row-decides",
            SeedFlags: BaseFlags | UseAccessList,
            Seed: [new("stranger", -3600, 1), new("stranger", 86400, 1)],
            Z: 118,
            Drive: ["judge"]),
        new("the-first-ban-row-decides",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", -3600, 2), new("stranger", 86400, 2)],
            Z: 118,
            Drive: ["judge"]),

        // ---- the owned-NPC judgement Q798 moved onto this row (955-974) ----
        // Each of these drives `judge` alone over an owned NPC presence: the
        // branch sits behind group access (947) and the NPC's own membership
        // (952), and the four answers the row names are the zero owner (968),
        // the parcel owner's own entry (971) and the owner's membership (974).
        new("npc-with-a-zero-owner-is-restricted",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            Npc: true,
            NpcOwner: "zero",
            Drive: ["judge"]),
        // 962-964: the pin's null NPC client answers restricted. The presence's
        // `ControllingClient` is dropped after the login, so the cast at 962 is
        // over a null and 964 answers before the owner is read.
        new("npc-with-a-null-client-is-restricted",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            NpcClientNull: true,
            Drive: ["judge"]),
        // 971-972: the parcel owner's own NPC is allowed.
        new("the-parcel-owners-own-npc-is-allowed",
            Agent: "npc",
            SeedFlags: BaseFlags | UseAccessList,
            ParcelOwner: "parcelOwner",
            Z: 118,
            Npc: true,
            NpcOwner: "parcelOwner",
            Drive: ["judge"]),
        // 974 with the owner off the list: restricted.
        new("an-owned-npc-off-the-list-is-restricted",
            Agent: "npc",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            Drive: ["judge"]),
        // 974 with the owner on the list: allowed. The row is the owner's, not
        // the NPC's, which is the whole of what Q798 moved here.
        new("an-owned-npc-on-the-list-is-allowed",
            Agent: "npc",
            SeedFlags: BaseFlags | UseAccessList,
            Seed: [new("npcOwner", null, 1)],
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            Drive: ["judge"]),
        // 952: the NPC itself on the list allows, ahead of the owner's branch.
        new("the-npc-itself-on-the-list-is-allowed",
            Agent: "npc",
            SeedFlags: BaseFlags | UseAccessList,
            Seed: [new("npc", null, 1)],
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            Drive: ["judge"]),
        // 947: group access allows ahead of both. The parcel carries the group
        // and the `UseAccessGroup` bit, and the presence's client answers the
        // membership.
        new("group-access-allows-ahead-of-the-npc-branch",
            Agent: "npc",
            SeedFlags: BaseFlags | UseAccessList | UseAccessGroup,
            GroupId: "parcelGroup",
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            GroupMember: true,
            Drive: ["judge"]),
        // 959-960: a presence that is not an NPC is restricted off the list.
        new("a-non-npc-off-the-list-is-restricted",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            Drive: ["judge"]),
        // 957-958: no presence at all answers restricted.
        new("a-missing-presence-is-restricted",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 118,
            NoPresence: true,
            Drive: ["judge"]),
        // 921-923: with the access-list bit off the parcel answers not
        // restricted whatever the presence is, which is why a ban-only parcel
        // never fires 374's sentence. The ban row is here so the two judgements
        // differ on the same parcel.
        new("no-access-list-flag-answers-not-restricted",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            Drive: ["judge"]),

        // ---- the deep ban's forced position (408-423) ----
        // 408-419: an avatar more than 4 m below the ceiling whose last allowed
        // position is inside the banned parcel takes the walk's answer. With
        // the region's only parcel banned the walk finds no allowed parcel and
        // answers the region edge (6196-6200, 6279-6286), at avatar height or
        // ground height and never below the avatar's own Z (6289-6302). The
        // row's teleport-home arm (412-416) is dead — `GetNearestAllowedPosition`
        // returns a non-nullable `Vector3` at both of its definitions (6156,
        // 6161) — so the forced position is always the walk's, and TB401 records
        // the arm.
        new("deep-ban-with-no-allowed-parcel-goes-to-the-region-edge",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            X: 128, Y: 128, Z: 70,
            LastAllowed: [128, 128, 70],
            Drive: ["enforce"]),
        // The same avatar with a clean parcel to the east: the walk ranks the
        // parcels that are neither banned nor restricted (6216-6248) by centre
        // distance and marches to the nearest point of it (185-320), so the
        // answer is inside the east band and not the region edge. Driven as the
        // movement leg and not `EnforceBans` alone because the answer lands the
        // avatar in another parcel, and the leg's own re-check (459-464) then
        // runs the entry handler on it — which the port's first leg does too, so
        // the row records the pair and not half of it.
        new("deep-ban-walks-to-the-nearest-allowed-parcel",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            EastFlags: 0,
            X: 100, Y: 128, Z: 70,
            LastAllowed: [100, 128, 70],
            Drive: ["movement"]),
        // 420-423: `ContainsPoint` (399-409) answers false for the west parcel
        // when the last allowed position is in the east, so the avatar is forced
        // back to that position rather than to the walk. The entry leg then
        // enforces on the clean east parcel it entered and clears the set at
        // 428, which the position field still witnesses as the last allowed one.
        new("deep-ban-outside-the-parcel-forces-back-to-the-last-allowed",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            EastFlags: 0,
            X: 100, Y: 128, Z: 70,
            LastAllowed: [200, 128, 70],
            Drive: ["movement"]),
        // 6168-6176: a velocity over 1 m long sends the walk along its reverse
        // instead of toward the centre. The bands are turned round here — the
        // east is the banned one and the west clean — so the avatar stands at
        // 200 m moving east and the reverse points west into the clean band,
        // which the march (185-320) clips to that band's AABB at 201-250 and
        // answers inside it. The case above takes the centre branch at 6178 with
        // a zero velocity, so the two answer through different branches.
        new("deep-ban-walks-along-the-reverse-velocity",
            SeedFlags: 0,
            EastFlags: BaseFlags | UseBanList,
            EastSeed: [new("stranger", null, 2)],
            X: 200, Y: 128, Z: 70,
            Velocity: [8, 0, 0],
            LastAllowed: [200, 128, 70],
            Drive: ["movement"]),

        // ---- the one line properties packet (469-489) ----
        // 478-482: the first banned parcel near the avatar's position answers
        // at `ParcelPropertiesStatus.CollisionBanned` (OpenMetaverse 1.2.9,
        // -30000) with a false snap and `ParcelResult.Single`, and the send
        // returns after one packet ("Only send one", 481). The sequence and the
        // snap are what `LandObject.SendLandProperties` (490-525) passes on: a
        // non-snap send stores its own sequence (510-519), so the status value
        // becomes the parcel's last sequence too.
        new("ban-line-packet-carries-collision-banned",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            Drive: ["line"]),
        // 483-487: the first restricted parcel answers at
        // `CollisionNotOnAccessList` (-40000). The ban test runs first within
        // one parcel, so this parcel carries no ban row.
        new("restricted-line-packet-carries-not-on-access-list",
            SeedFlags: BaseFlags | UseAccessList,
            Z: 150,
            Drive: ["line"]),
        // 478-487: the order inside one parcel — both bits, a ban row for the
        // stranger and no access row: the ban test runs first (478-482 before
        // 483-487), so the parcel that answers both sends CollisionBanned
        // (-30000) and the restricted answer never leaves on it.
        new("the-both-flags-parcel-answers-collision-banned",
            SeedFlags: BaseFlags | UseBanList | UseAccessList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            Drive: ["line"]),
        // Both bands banned: `ParcelsNearPoint` (335-355) samples -8 m to 8 m
        // at 4 m and keeps distinct parcels in sample order, and the walk
        // returns after the first answer, so one packet leaves and it names the
        // parcel the samples reach first.
        new("the-line-send-stops-after-one-packet",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            EastFlags: BaseFlags | UseBanList,
            EastSeed: [new("stranger", null, 2)],
            X: 128, Y: 128, Z: 150,
            Drive: ["line"]),
        // 472-474: no presence for the client's id answers before the walk.
        new("the-line-send-with-no-presence-sends-nothing",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            NoPresence: true,
            Drive: ["line"]),

        // ---- the lines stay off (522-529) ----
        // 528: `m_showBansLines && !m_scene.RegionInfo.EstateSettings.TaxFree`
        // answers the walk before it runs, so neither sends a packet however
        // the lists stand. The show flag is off through the ini key at 145.
        new("tax-free-sends-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            TaxFree: true,
            Drive: ["significant"]),
        new("the-show-flag-off-sends-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            ShowParcelBansLines: false,
            Drive: ["significant"]),
        // The same avatar with both on does send, so the two rows above are the
        // gates' and not the walk's.
        new("the-line-send-runs-with-both-gates-open",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            Drive: ["significant"]),

        // ---- Q704: the [LandManagement] ban keys in every combination ----
        // 143-148's three keys, in every combination the 528 gate reads. Q653's
        // three rows above cover (show, disable, tax-free) = (true, false,
        // false), (true, false, true) and (false, false, false); the five below
        // complete the 2x2x2 on the significant drive, the fold's rows included:
        // 147-148 forces the show flag off when `DisableParcelBans` is on, so
        // the (true, true, false) row's configured show key never reaches 528.
        // Each row records the flags the module read back out, and the replay
        // compares the show flag against the fold.
        // 147-148: disable on and the show key on — the fold forces the flag
        // off and the walk never runs.
        new("the-fold-forces-the-show-flag-off",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            DisableParcelBans: true,
            Drive: ["significant"]),
        // The fold and the estate gate together: neither stands alone here.
        new("the-fold-and-tax-free-together-send-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            DisableParcelBans: true,
            TaxFree: true,
            Drive: ["significant"]),
        // 145 and 528's estate gate, without the fold.
        new("the-show-flag-off-and-tax-free-together-send-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            ShowParcelBansLines: false,
            TaxFree: true,
            Drive: ["significant"]),
        // 145 and the fold, the estate on.
        new("the-show-flag-off-and-the-fold-together-send-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            ShowParcelBansLines: false,
            DisableParcelBans: true,
            Drive: ["significant"]),
        // All three off: the show key, the fold and the estate.
        new("all-three-keys-off-send-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 150,
            ShowParcelBansLines: false,
            DisableParcelBans: true,
            TaxFree: true,
            Drive: ["significant"]),
        // 146's kept-as-read write, below the dead setter's range: `10` is
        // outside (20, 5000], which the property's private setter (111-120)
        // would snap to 100 and no call site anywhere in `Source/` reaches. The
        // ini read writes the field, so the ceiling is 30 and the avatar at 40
        // is above it — cleared (363-368), the forced set removed (365), no
        // alert. The snapped 100 would put the same avatar 80 m below the
        // ceiling and enforce the ban instead.
        new("the-safe-height-below-the-range-is-kept-not-snapped",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 40,
            Forced: true,
            BanLineSafeHeight: 10f,
            Drive: ["enforce"]),
        // The same kept-as-read write above the range: `6000` keeps, so the
        // ceiling is 6020 and the avatar at 118 is deep below it — the ban's
        // walk (408-423), not the 4 m lift. The snapped 100 would make h 120
        // and the same avatar two metres below the ceiling, inside the lift
        // branch (400-406).
        new("the-safe-height-above-the-range-is-kept-not-snapped",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            LastAllowed: [128, 128, 70],
            BanLineSafeHeight: 6000f,
            Drive: ["enforce"]),

        // ---- the two movement legs and the entry (522-529, 536-554, 449-465) ----
        // 536-554 into 449-465, and the pin's own quirk the pair lands on. The
        // west band bans the avatar and the east is clean. The login left the
        // stamp naming the parcel under `TestClient.StartPos` — (128, 128, 2),
        // the east band — so the stamp disagrees with the parcel under the
        // avatar at 100 m and the leg's re-check (459-464) opens the entry
        // handler on the parcel the avatar is already in. The first enforcement
        // lifts it to h + 4, which is 4 m **above** the ceiling, so the entry
        // leg's own `EnforceBans` reads that position above the gate at 363 and
        // clears the forced set at 365 while keeping the lift 404-405 wrote. The
        // alert is sent once, at 398, and `presenceSends` carries the
        // `SendLandUpdate` the handler raises on the way (461).
        new("the-entry-leg-enforces-again-on-the-parcel-the-stamp-names",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            EastFlags: 0,
            X: 100, Y: 128, Z: 118,
            Drive: ["movement"]),
        // 524-525 is the **second** leg's gate: an NPC is answered there, so it
        // never receives a line packet, while the first leg still runs for it —
        // `EventManagerOnClientMovement` (537) checks the child flag alone. The
        // NPC lands below the ceiling over a parcel that bans it, so the first
        // leg lifts it and the second sends nothing. Its alert reaches no
        // recording: an NPC's own client is what 388 and 398 write to, and this
        // case reads the position and the set instead.
        new("an-npc-is-enforced-but-gets-no-line",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("npc", null, 2)],
            Agent: "npc",
            Z: 118,
            Npc: true,
            NpcOwner: "npcOwner",
            Drive: ["tick"]),
        // 537 and 524: a child agent is answered by both handlers, so neither
        // leg runs and the lists are never read.
        new("a-child-agent-is-enforced-by-neither-leg",
            SeedFlags: BaseFlags | UseBanList,
            Seed: [new("stranger", null, 2)],
            Z: 118,
            ChildAgent: true,
            Drive: ["tick"]),
    ];

    /// <summary>One <c>ClientParcelBuyPass</c> (LandManagementModule.cs
    /// 556-669) input. The target is always the sender: <c>HandleParcelBuyPass</c>
    /// (LLClientView.cs 8946-8956) invokes the event with the circuit's own
    /// <c>m_agentId</c>, never the packet's <c>AgentData.AgentID</c>, so the
    /// actor is both the sender and the target. <see cref="PassHours"/> and
    /// <see cref="PassPrice"/> leave the LandData default (0, 0) when null;
    /// <see cref="SeedFlags"/> leaves LandData's own default flags.
    /// <see cref="Money"/> names the region's money module: <c>"none"</c>
    /// registers nothing, <c>"shipped"</c> registers the pin's own
    /// <c>SampleMoneyModule</c> behind the recorder, <c>"not-covered"</c> and
    /// <c>"move-failed"</c> register a recorder that answers false where the
    /// shipped module always answers true (an input the shipped module never
    /// gives, which the pin's code must still handle), and
    /// <c>"disabled-module"</c> initialises the shipped module with an
    /// <c>[Economy]</c> section naming another module and runs its
    /// <c>AddRegion</c>, which registers nothing (SampleMoneyModule.cs
    /// 248-263, 130-132).</summary>
    record PassCase(
        string Id,
        string Actor = "stranger",
        float? PassHours = null,
        int? PassPrice = null,
        uint? SeedFlags = null,
        bool GroupOwned = false,
        string OwnerId = null,
        bool TaxFree = false,
        List<Seed> Seed = null,
        string Money = "none",
        int? LandLocalId = null);

    /// <summary>The pass cases. The flags of every granting case carry
    /// <c>ParcelFlags.UsePassList</c> (2048) over the base, so the unset-flag
    /// refusal has its complement; the seed offsets read from the instant the
    /// handler's own <c>Util.UnixTimeSinceEpoch()</c> (599) takes, which the
    /// run pins to one second per attempt (see <c>ObservePass</c>).</summary>
    static readonly PassCase[] PassCases =
    [
        // ---- the silent refusals (564-588): no alert, no event, no entry ----
        // PassHours 0 (571-572) before anything else that could speak.
        new("pass-hours-zero",
            PassHours: 0f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The owner buying the parcel's own pass (574-575).
        new("owner-refused",
            Actor: "owner", PassHours: 2f,
            SeedFlags: BaseFlags | 2048),
        // The estate's TaxFree (577-578).
        new("tax-free-refused",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Money: "shipped"),
        // UsePassList unset (587-588): the base flags carry no 2048 bit.
        new("use-pass-list-unset",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags,
            Money: "shipped"),
        // A missing parcel answers nothing (564-565), with no warning: the
        // update path's 726-729 log belongs to the update.
        new("unknown-parcel",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            LandLocalId: 999),
        // The check order the silent refusals fix: the owner runs before the
        // group-owned alert (574 before 581), and TaxFree before it too
        // (577 before 581).
        new("owner-group-owned-silent",
            Actor: "owner", GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("tax-free-group-owned-silent",
            GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Money: "shipped"),
        // TaxFree before the already-allowed alert (577 before 604): the
        // never-expiring row stays and nothing speaks.
        new("tax-free-already-silent",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            TaxFree: true,
            Seed: [new("stranger", null, 1)],
            Money: "shipped"),

        // ---- the alert refusals ----
        // The group-owned alert (581-585), spelling and all, asked with the
        // Use bit unset so the case also fixes the order (581 before 587).
        new("group-owned-alert",
            GroupOwned: true,
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags,
            Money: "shipped"),
        // The never-expiring row (604-608): absolute 0, not an offset.
        new("already-has-access",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", null, 1)],
            Money: "shipped"),
        // The quarter rule (610-623) in its three forms. The thresholds:
        // PassHours 1 -> expires 3600, threshold (int)(0.25*3600+0.5) = 900;
        // PassHours 3 -> expires 10800, threshold 2700; PassHours 0.05 ->
        // expires 180, threshold 45.
        new("quarter-hours",
            PassHours: 3f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 9000, 1)],
            Money: "shipped"),
        new("quarter-hours-repeating",
            PassHours: 2f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 4800, 1)],
            Money: "shipped"),
        new("quarter-minutes",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 1800, 1)],
            Money: "shipped"),
        new("quarter-minutes-boundary-over",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 901, 1)],
            Money: "shipped"),
        new("quarter-seconds",
            PassHours: 0.05f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 50, 1)],
            Money: "shipped"),
        // currenttime == threshold is not ">": the pass buys and the row's
        // remainder joins the new expiry (611, 632-633).
        new("quarter-boundary-equal-grants",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 900, 1)],
            Money: "shipped"),
        // The FindIndex predicate is flags equality with Access (592-598): a
        // Both row (3) and a Ban row (2) of the target are not matches, so
        // the purchase adds a second row for the target and keeps the stored
        // order of the others.
        new("both-row-not-access",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 3600, 3), new("agentB", 86400, 1)],
            Money: "shipped"),
        new("ban-row-not-access",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 3600, 2)],
            Money: "shipped"),

        // ---- the grants ----
        // Price 0 grants without asking the module (635: cost != 0 fails).
        new("price-zero-grants",
            PassHours: 2f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("price-zero-no-module",
            PassHours: 2f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048),
        // Fractional hours: (int)(3600.0*0.5+0.5) = 1800 (600).
        new("fractional-pass-hours-expires",
            PassHours: 0.5f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The section 5 grant: priced, no module registered (663-668).
        new("priced-no-module-grants",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048),
        // The disabled module registers nothing, so the priced pass takes the
        // same grant (AddRegion's m_enabled guard, 130-132).
        new("disabled-module-grants",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "disabled-module"),
        // The shipped module: AmountCovered true, MoveMoney true with the
        // LandPassSale type and the description's spelling, the entry stores,
        // and GetBalance stays 0 (634-661, SampleMoneyModule.cs 780-795,
        // 864-871).
        new("priced-shipped-moves-money",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        new("priced-shipped-fractional-description",
            PassHours: 1.5f, PassPrice: 100,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // A PassHours exactly on the description's rounding tie: 0.0625 is
        // binary-exact, so "0.###" must round it, and the two runtimes do
        // not always round the same way. The pin's answer, measured here,
        // is what the port reproduces.
        new("description-tie",
            PassHours: 0.0625f, PassPrice: 100,
            SeedFlags: BaseFlags | 2048,
            Money: "shipped"),
        // The remainder joins the expiry and the replaced row moves to the
        // end (656-658): the seed holds the target's row first and another
        // agent's after it.
        new("accumulate-remaining",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 300, 1), new("agentB", 86400, 1)],
            Money: "shipped"),
        // A past expiry is not "> 0": no remainder joins (632-633), and the
        // old row still goes (656-657).
        new("expired-row-no-accumulate",
            PassHours: 1f, PassPrice: 0,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", -600, 1), new("agentB", 86400, 1)],
            Money: "shipped"),
        // The two money-path alerts (642-654): both modal, both store nothing.
        new("not-covered-alert",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Seed: [new("stranger", 300, 1)],
            Money: "not-covered"),
        new("move-failed-alert",
            PassHours: 1f, PassPrice: 500,
            SeedFlags: BaseFlags | 2048,
            Money: "move-failed"),
    ];

    /// <summary>The recording stand-in for the region's <c>IMoneyModule</c>.
    /// In shipped mode every answer delegates to the pin's own
    /// <c>SampleMoneyModule</c> instance, so the recorded answers are the
    /// module's (AmountCovered true, MoveMoney true, GetBalance 0); the
    /// failure modes answer false themselves, which the shipped module never
    /// does. The calls the handler makes are recorded with their arguments;
    /// nothing else the interface declares is reached by 556-669, and a call
    /// to one of those throws.</summary>
    sealed class MoneyProbe : IMoneyModule
    {
        readonly SampleMoneyModule shipped;
        readonly bool coveredAnswer;
        readonly bool moveAnswer;

        public MoneyProbe(bool shippedMode, bool covered, bool moved)
        {
            // The shipped module's stubs read no configuration (780-795,
            // 864-871), so the instance is never initialised; the failure
            // modes answer without a delegate at all.
            shipped = shippedMode ? new SampleMoneyModule() : null;
            coveredAnswer = covered;
            moveAnswer = moved;
        }

        public List<object> Calls { get; } = [];

        public bool AmountCovered(UUID agentID, int amount)
        {
            Calls.Add(new
            {
                method = "amount_covered",
                agent = NameOf(agentID),
                amount = amount,
            });
            return shipped is not null ? shipped.AmountCovered(agentID, amount) : coveredAnswer;
        }

        public bool MoveMoney(UUID fromUser, UUID toUser, int amount, MoneyTransactionType type, string text)
        {
            Calls.Add(new
            {
                method = "move_money",
                agent = NameOf(fromUser),
                to = NameOf(toUser),
                amount = amount,
                type = (int)type,
                text = text,
            });
            return shipped is not null ? shipped.MoveMoney(fromUser, toUser, amount, type, text) : moveAnswer;
        }

        public int GetBalance(UUID agentID) => shipped is not null ? shipped.GetBalance(agentID) : 0;

        public bool ObjectGiveMoney(UUID objectID, UUID fromID, UUID toID, int amount, UUID txn, out string reason)
            => throw Unexpected(nameof(ObjectGiveMoney));

        public bool UploadCovered(UUID agentID, int amount) => throw Unexpected(nameof(UploadCovered));

        public void ApplyCharge(UUID agentID, int amount, MoneyTransactionType type, string extraData = "")
            => throw Unexpected(nameof(ApplyCharge));

        public void ApplyUploadCharge(UUID agentID, int amount, string text)
            => throw Unexpected(nameof(ApplyUploadCharge));

        public void MoveMoney(UUID fromUser, UUID toUser, int amount, string text)
            => throw Unexpected(nameof(MoveMoney));

        public int UploadCharge => shipped?.UploadCharge ?? 0;

        public int GroupCreationCharge => shipped?.GroupCreationCharge ?? 0;

        public event ObjectPaid OnObjectPaid
        {
            add { }
            remove { }
        }
    }

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    static object Observe(Case c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);
        info.EstateSettings.TaxFree = c.TaxFree;

        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope && (UUID)a[1] == actor
                ? new UserAccount { UserLevel = c.UserLevel }
                : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetMembershipData" || a.Length != 2)
                throw Unexpected(m);
            return c.Member && MemberOf(c, (UUID)a[0])
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        if (!c.NoPermissionsModule)
        {
            var module = new DefaultPermissionsModule();
            module.Initialise(config);
            module.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() != module)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // The console the module's RegisterCommands (2698+) writes to.
        var commands = new RecordingCommands();
        MainConsole.Instance = InputProxy.For<ICommandConsole>((m, a) => m switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(m),
        });

        var land = new LandData
        {
            GlobalID = Id("d1"),
            LocalID = 1,
            Name = "Your Parcel",
            Description = "",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = c.GroupId is null ? UUID.Zero : new UUID(c.GroupId),
            IsGroupOwned = c.GroupOwned,
            Flags = c.SeedFlags ?? BaseFlags,
        };
        // The seed instant every offset reads from. SendAccessList takes its
        // own reading at the call (1078); the case's offsets keep the two
        // readings' answers identical (fixtures/access-list/README.md).
        int seedNow = Util.UnixTimeSinceEpoch();
        foreach (Seed s in c.Seed ?? [])
        {
            land.ParcelAccessList.Add(new LandAccessEntry
            {
                AgentID = User(s.Agent),
                Expires = s.ExpiresOffset is { } offset
                    ? unchecked(seedNow + offset)
                    : 0,
                Flags = (AccessList)s.Flags,
            });
        }

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap("all") };
        var landModule = new LandManagementModule();
        landModule.Initialise(config);
        landModule.AddRegion(scene);
        landModule.RegionLoaded(scene);
        ILandObject added = landModule.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        int localId = added.LandData.LocalID;

        // The pin's UpdateLandObject (721-723, 252-275) swaps the land
        // object's LandData and triggers the updated event, which is the
        // added event (EventManager.cs 2057-2060). Count it from here, past
        // AddLandObject's own trigger.
        int events = 0;
        scene.EventManager.OnLandObjectAdded += _ => events++;

        var replies = new List<(List<LandAccessEntry> Entries, uint Flag, int LocalId)>();
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "SendLandAccessListData" => RecordSend(replies, a),
            "get_AgentId" => actor,
            _ => throw Unexpected(m),
        });

        object[] requestRecord = null;
        if (c.Request is { } request)
        {
            landModule.ClientOnParcelAccessListRequest(
                actor, Session, request.Flags, request.SequenceId,
                request.LandLocalId ?? localId, client);
            requestRecord = replies
                .Select(r => (object)new
                {
                    flags = r.Flag,
                    localId = r.LocalId,
                    entries = r.Entries
                        .Select(e => new
                        {
                            agent = NameOf(e.AgentID),
                            expiresOffset = e.Expires == 0
                                ? (int?)null
                                : unchecked(e.Expires - seedNow),
                            entryFlags = (uint)e.Flags,
                        })
                        .ToArray(),
                })
                .ToArray();
        }

        var steps = new List<object>();
        foreach (Update u in c.Updates ?? [])
        {
            LandData before = parcel.LandData;
            int eventsBefore = events;
            var entries = (u.Entries ?? [])
                .Select(e => new LandAccessEntry
                {
                    AgentID = User(e.Agent),
                    Expires = e.ExpiresOffset is { } offset
                        ? unchecked(seedNow + offset)
                        : 0,
                    Flags = (AccessList)e.BlockFlags,
                })
                .ToList();
            landModule.ClientOnParcelAccessListUpdateRequest(
                actor, u.Flags, TransactionId(u.Transaction), localId, entries, client);
            LandData after = parcel.LandData;
            steps.Add(new
            {
                flags = after.Flags,
                access = after.ParcelAccessList
                    .Select(e => new
                    {
                        agent = NameOf(e.AgentID),
                        expiresOffset = e.Expires == 0
                            ? (int?)null
                            : unchecked(e.Expires - seedNow),
                        flags = (uint)e.Flags,
                    })
                    .ToArray(),
                updateLandObject = !ReferenceEquals(before, after),
                landObjectUpdatedEvents = events - eventsBefore,
            });
        }

        return new
        {
            id = c.Id,
            localId,
            replies = requestRecord,
            steps = steps.ToArray(),
        };
    }

    /// <summary>One observation of <c>ClientParcelBuyPass</c> (556-669). The
    /// scene, the module and the parcel are built the way <c>Observe</c>
    /// builds them, minus the permissions module the handler never asks for.
    /// The seed offsets and every recorded expiry read from the instant the
    /// handler's own <c>Util.UnixTimeSinceEpoch()</c> (599) takes: the run
    /// reads <c>t1</c> immediately before the call and again immediately
    /// after, and retries the case while the two differ, so <c>t1</c> is the
    /// handler's reading exactly and the recording carries no
    /// second-boundary drift. The money path's thread-pool delegate (637-661)
    /// runs on the calling thread through the pin's own
    /// <c>FireAndForgetMethod.RegressionTest</c> (Util.cs 3379-3388,
    /// 3435-3437), which Main sets, so the recorded state is the state after
    /// the delegate ran.</summary>
    static object ObservePass(PassCase c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.TaxFree = c.TaxFree;

        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);

        // The console the module's RegisterCommands (2698+) writes to.
        var commands = new RecordingCommands();
        MainConsole.Instance = InputProxy.For<ICommandConsole>((m, a) => m switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(m),
        });

        var land = new LandData
        {
            GlobalID = Id("d1"),
            LocalID = 1,
            Name = "Your Parcel",
            Description = "",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = UUID.Zero,
            IsGroupOwned = c.GroupOwned,
            Flags = c.SeedFlags ?? BaseFlags,
            PassHours = c.PassHours ?? 0f,
            PassPrice = c.PassPrice ?? 0,
        };

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap("all") };
        var landModule = new LandManagementModule();
        landModule.Initialise(config);
        landModule.AddRegion(scene);
        landModule.RegionLoaded(scene);
        ILandObject added = landModule.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        int localId = added.LandData.LocalID;

        // The grant's TriggerLandObjectUpdated (659, 668) is the added event
        // (EventManager.cs 2057-2060), counted here past AddLandObject's own.
        int events = 0;
        scene.EventManager.OnLandObjectAdded += _ => events++;

        MoneyProbe money = null;
        switch (c.Money)
        {
            case "none":
                break;
            case "shipped":
                money = new MoneyProbe(shippedMode: true, covered: true, moved: true);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "not-covered":
                money = new MoneyProbe(shippedMode: false, covered: false, moved: true);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "move-failed":
                money = new MoneyProbe(shippedMode: false, covered: true, moved: false);
                scene.RegisterModuleInterface<IMoneyModule>(money);
                break;
            case "disabled-module":
                // The shipped module under a section naming another module:
                // ReadConfigAndPopulate (248-263) disables it and AddRegion's
                // guard (130-132) registers nothing, so the handler's
                // RequestModuleInterface (634) finds no module.
                var disabled = new SampleMoneyModule();
                disabled.Initialise(DisabledMoneyConfig());
                disabled.AddRegion(scene);
                break;
            default:
                throw new InvalidOperationException($"unknown money mode {c.Money}");
        }
        bool moduleRegistered = scene.RequestModuleInterface<IMoneyModule>() is not null;

        var alerts = new List<(string Text, bool Modal)>();
        var client = InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "SendAgentAlertMessage" => RecordAlert(alerts, a),
            "get_AgentId" => actor,
            _ => throw Unexpected(m),
        });

        // Retry until the call stays inside one second, so the handler's own
        // reading (599) equals the instant the seeds and the record read from.
        // The seeds go through the LandObject's own LandData: its constructor
        // copied the one handed in (LandObject.cs 325), and the handler's
        // lookup reads the copy.
        int t1;
        for (int attempt = 0;; attempt++)
        {
            if (attempt > 100)
                throw new InvalidOperationException("the call never stayed inside one second");
            parcel.LandData.ParcelAccessList.Clear();
            money?.Calls.Clear();
            alerts.Clear();
            events = 0;
            t1 = Util.UnixTimeSinceEpoch();
            foreach (Seed s in c.Seed ?? [])
            {
                parcel.LandData.ParcelAccessList.Add(new LandAccessEntry
                {
                    AgentID = User(s.Agent),
                    Expires = s.ExpiresOffset is { } offset
                        ? unchecked(t1 + offset)
                        : 0,
                    Flags = (AccessList)s.Flags,
                });
            }
            landModule.ClientParcelBuyPass(client, actor, c.LandLocalId ?? localId);
            if (Util.UnixTimeSinceEpoch() == t1)
                break;
        }

        LandData stored = parcel.LandData;
        return new
        {
            id = c.Id,
            localId,
            alerts = alerts
                .Select(a => new { text = a.Text, modal = a.Modal })
                .ToArray(),
            money = money?.Calls.ToArray(),
            module_registered = moduleRegistered,
            balance_after = money is null ? (int?)null : money.GetBalance(actor),
            access = stored.ParcelAccessList
                .Select(e => new
                {
                    agent = NameOf(e.AgentID),
                    expiresOffset = e.Expires == 0
                        ? (int?)null
                        : unchecked(e.Expires - t1),
                    flags = (uint)e.Flags,
                })
                .ToArray(),
            land_object_updated_events = events,
        };
    }

    /// <summary>An <c>[Economy]</c> section naming another module, the shape
    /// the shipped config uses to disable it (Q614's <c>None</c> row).</summary>
    static IConfigSource DisabledMoneyConfig()
    {
        var config = new IniConfigSource();
        config.AddConfig("Economy").Set("EconomyModule", "None");
        return config;
    }

    /// <summary>The recording stand-in for the alert call the handler makes
    /// (583, 606, 614-621, 644, 652): <c>SendAgentAlertMessage</c> takes the
    /// text and the modal flag and returns nothing.</summary>
    static object RecordAlert(List<(string Text, bool Modal)> alerts, object[] a)
    {
        alerts.Add(((string)a[0], (bool)a[1]));
        return null;
    }

    /// <summary>The recording stand-in for the one call
    /// <c>SendAccessList</c> makes on the client (1100, 1104, 1108, 1112):
    /// it takes the entries, the bucket's flag and the local id, and returns
    /// nothing, as <c>IClientAPI.SendLandAccessListData</c> does.</summary>
    static object RecordSend(
        List<(List<LandAccessEntry> Entries, uint Flag, int LocalId)> replies,
        object[] a)
    {
        replies.Add(((List<LandAccessEntry>)a[0], (uint)a[1], (int)a[2]));
        return null;
    }

    /// <summary>The transaction id each name stands for; the fixture never
    /// records one, the cache holds it (LandObject.cs 64).</summary>
    static UUID TransactionId(string name) => name switch
    {
        "t1" => Id("7a1"),
        "t2" => Id("7a2"),
        _ => throw new InvalidOperationException($"unknown transaction {name}"),
    };

    static bool MemberOf(Case c, UUID group)
    {
        // The parcel's own group: the membership the permission check asks
        // for is the group-owned parcel's (GenericParcelOwnerPermission
        // 1143-1144).
        UUID held = c.GroupId is { Length: > 0 } stored ? new UUID(stored) : UUID.Zero;
        return group == held;
    }

    /// <summary>The id each actor name sends. "admin" is the stranger with a
    /// grid level of 200, which <c>IsGridAdministrator</c> (PermissionsModule.cs
    /// 641-660) reads from the account service when there is no scene presence.</summary>
    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "admin" => Stranger,
        "member" => Stranger,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    static bool[,] Bitmap(string cells)
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = cells switch
                {
                    "all" => true,
                    // The enforcement rows' two bands: the west covers x < 128 m
                    // and the east x >= 128 m, the split `ContainsPoint`
                    // (LandObject.cs 399-409) and `GetLandObject` read through
                    // the 64-cell bitmap.
                    "west" => x < side / 2,
                    "east" => x >= side / 2,
                    _ => throw new InvalidOperationException($"unknown cells {cells}"),
                };
        return bitmap;
    }

    /// <summary>
    /// The wire bytes one <c>SendLandAccessListData</c> (LLClientView.cs
    /// 6895-6920) puts on the socket: the pinned OpenMetaverse packet class
    /// built the way the method builds it, serialised with the pin's
    /// <c>Packet.ToBytes</c>, then zero-coded with the pin's
    /// <c>Helpers.ZeroEncode</c> — the two calls
    /// <c>LLUDPServer.SendPacket</c> (706) and <c>SendPacketData</c>
    /// (763-794) reach. The datagram's sequence is zero here: the send path
    /// writes the client's own sequence over it at 1121-1124, and the
    /// comparison test builds with sequence zero too.
    /// </summary>
    static object ObserveWire(WireCase w)
    {
        UUID agent = User(w.Agent);
        var accessList = w.Entries
            .Select(e => new LandAccessEntry
            {
                AgentID = User(e.Agent),
                Expires = e.Time,
                Flags = (AccessList)e.BlockFlags,
            })
            .ToList();

        var replyPacket = (ParcelAccessListReplyPacket)Packet.BuildPacket(PacketType.ParcelAccessListReply);
        replyPacket.Data.AgentID = agent;
        replyPacket.Data.Flags = w.Flags;
        replyPacket.Data.LocalID = w.LocalId;
        replyPacket.Data.SequenceID = 0;
        var list = new ParcelAccessListReplyPacket.ListBlock[accessList.Count];
        for (int i = 0; i < accessList.Count; i++)
        {
            list[i] = new ParcelAccessListReplyPacket.ListBlock
            {
                Flags = w.Flags,
                ID = accessList[i].AgentID,
                Time = accessList[i].Expires,
            };
        }
        replyPacket.List = list;
        replyPacket.Header.Zerocoded = true;

        byte[] data = replyPacket.ToBytes();
        var buffer = new byte[1400];
        int zeroLength = Helpers.ZeroEncode(data, data.Length, buffer);
        return new
        {
            id = w.Id,
            agent = w.Agent,
            flags = w.Flags,
            localId = w.LocalId,
            entries = w.Entries
                .Select(e => new { agent = e.Agent, time = e.Time, blockFlags = e.BlockFlags })
                .ToArray(),
            plain = Convert.ToHexString(data),
            zero = Convert.ToHexString(buffer, 0, zeroLength),
        };
    }

    // ---- the ban enforcement world (Q653, P5.4c) ----

    /// <summary>
    /// The pin's own test harness, built once for every enforcement case: its
    /// constructor starts the six local service connectors, the physics scene
    /// and the simulation data service that each <c>SetupScene</c> call below
    /// registers on the new scene. Building it per case would start sixty-odd
    /// service connectors to answer one parcel.
    /// </summary>
    static SceneHelpers banHelpers;

    static SceneHelpers BanHelpers => banHelpers ??= new SceneHelpers();

    /// <summary><c>LandManagementModule.forcedPosition</c> (104), the pin's
    /// forced set. It is private and the row's cases read it as observable
    /// state — 365, 387, 389, 397, 414, 428 and 446 all act on it — so the
    /// reflection reaches the field the pin's own code writes and reads no
    /// state the oracle keeps.</summary>
    static readonly FieldInfo ForcedPositions =
        typeof(LandManagementModule).GetField("forcedPosition", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("LandManagementModule.forcedPosition is gone");

    /// <summary><c>m_showBansLines</c> (93), which has no public getter. Read
    /// beside <c>AllowedForcefulBans</c> so a row records the two flags the
    /// gates answer after the ini read (144-148) and its fold, not only the
    /// keys the case asked for.</summary>
    static readonly FieldInfo ShowBansLines =
        typeof(LandManagementModule).GetField("m_showBansLines", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("LandManagementModule.m_showBansLines is gone");

    static HashSet<UUID> ForcedSet(LandManagementModule module) =>
        (HashSet<UUID>)ForcedPositions.GetValue(module);

    /// <summary>
    /// The region's flat ground at <see cref="TerrainHeight"/>, the pin's own
    /// <c>TerrainChannel</c> over a <c>TerrainData</c> every cell of which is
    /// set to that height, so <c>TerrainData.GetHeight</c> (122-190)
    /// interpolates a constant at every sample and clamps the same way outside
    /// the grid.
    /// </summary>
    static ITerrainChannel FlatTerrain()
    {
        var channel = new TerrainChannel(RegionSize, RegionSize);
        for (int x = 0; x < channel.Width; x++)
            for (int y = 0; y < channel.Height; y++)
                channel[x, y] = TerrainHeight;
        return channel;
    }

    /// <summary>
    /// A presence client that is also the pin's <c>INPC</c>: the NPC branch at
    /// 962 casts <c>sp.ControllingClient</c> to it and reads <c>Owner</c> at
    /// 966. <c>TestClient</c> is the pin's own harness client and does not
    /// implement the interface, so the case's owner rides on this subclass and
    /// nothing else about the login changes.
    /// </summary>
    sealed class NpcClient : TestClient, INPC
    {
        public NpcClient(AgentCircuitData data, Scene scene, UUID owner)
            : base(data, scene)
        {
            Owner = owner;
        }

        public bool SenseAsAgent => true;
        public UUID Owner { get; }
        // `ActiveGroupId` comes from `TestClient` (409), which already carries
        // the property `INPC` declares.
        public string profileAbout { get; set; }
        public UUID profileImage { get; set; }
        public string Born { get; set; }
    }

    /// <summary>One band, added through the module's own <c>AddLandObject</c>
    /// (739-828) over the pin's <c>LandObject</c>. The band is built clean —
    /// <see cref="BaseFlags"/>, no rows — because the presence lands on it
    /// before the case's own flags and rows are applied; see
    /// <see cref="SeedBand"/>.</summary>
    static LandObject AddBand(
        LandManagementModule module,
        Scene scene,
        string ownerName,
        string groupName,
        string cells,
        UUID globalId)
    {
        var land = new LandData
        {
            GlobalID = globalId,
            LocalID = 0,
            Name = "Your Parcel",
            Description = "",
            OwnerID = ownerName is null ? ParcelOwner : User(ownerName),
            GroupID = groupName is null ? UUID.Zero : User(groupName),
            IsGroupOwned = groupName is not null,
            Flags = BaseFlags,
        };
        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap(cells) };
        if (module.AddLandObject(parcel) is null)
            throw new InvalidOperationException($"AddLandObject refused the {cells} band");
        return parcel;
    }

    /// <summary>The case's own flags and rows, written onto the band the
    /// presence already landed on.
    /// <para>
    /// The split exists because <c>Scene.NewUserConnection</c> runs
    /// <c>TestLandRestrictions</c> (Scene.cs 4593-4638) before it adds the
    /// presence, and that refuses a login over a parcel that bans or restricts
    /// the avatar when no other parcel is allowed — so a case whose own parcel
    /// bans its own avatar could never land it through the harness. Applying
    /// the rows afterwards is the pin's own story anyway: the avatar is in the
    /// region and the ban or the access list is written under them, which is
    /// the state <c>EnforceBans</c> (358) then answers.
    /// </para>
    /// <para>
    /// The seed instant every offset reads from is the caller's, taken once for
    /// both bands. The judgements take their own reading at the call (897, 982);
    /// the case's offsets keep the two readings' answers identical, as the
    /// request rows' do.
    /// </para></summary>
    static void SeedBand(
        LandObject parcel,
        uint? flags,
        List<Seed> seed,
        string ownerName,
        string groupName,
        int seedNow)
    {
        parcel.LandData.Flags = flags ?? BaseFlags;
        if (ownerName is not null)
            parcel.LandData.OwnerID = User(ownerName);
        if (groupName is not null)
            parcel.LandData.GroupID = User(groupName);
        foreach (Seed s in seed ?? [])
        {
            parcel.LandData.ParcelAccessList.Add(new LandAccessEntry
            {
                AgentID = User(s.Agent),
                Expires = s.ExpiresOffset is { } offset ? unchecked(seedNow + offset) : 0,
                Flags = (AccessList)s.Flags,
            });
        }
    }

    static object Vec(Vector3 v) => new[] { v.X, v.Y, v.Z };

    /// <summary>One band as the pin stores it. The expiry is recorded as an
    /// offset from the case's seed instant and not as the absolute stamp, the
    /// convention the request rows use: the stamp is <c>Util.UnixTimeSinceEpoch()</c>
    /// at the seed and a second run would write a different number for the same
    /// row, which <c>verify</c> compares byte for byte. The absolute 0 — the
    /// never-expiring row 898 and 983 keep — is the null offset.</summary>
    static object BandRecord(LandObject parcel, int seedNow) => parcel is null
        ? null
        : new
        {
            localId = parcel.LandData.LocalID,
            globalId = parcel.LandData.GlobalID.ToString(),
            owner = parcel.LandData.OwnerID.ToString(),
            group = parcel.LandData.GroupID.ToString(),
            flags = parcel.LandData.Flags,
            access = parcel.LandData.ParcelAccessList
                .Select(e => new
                {
                    agent = NameOf(e.AgentID),
                    expiresOffset = e.Expires == 0
                        ? (int?)null
                        : unchecked(e.Expires - seedNow),
                    entryFlags = (uint)e.Flags,
                })
                .ToArray(),
        };

    /// <summary>The eight arguments one <c>SendLandProperties</c>
    /// (LandObject.cs 490-525) hands the client at 480 and 485, recorded off the
    /// call the pin makes and not rebuilt here. The pin's <c>Invulnerable</c>
    /// write beside the send (492-495) is not recorded: no land walk writes it
    /// in Ferroan, as the port records, and a field nothing replays would be
    /// weight in the file.</summary>
    static object RecordProperties(List<object> properties, object[] a)
    {
        ILandObject land = (ILandObject)a[3];
        properties.Add(new
        {
            sequenceId = (int)a[0],
            snapSelection = (bool)a[1],
            requestResult = (int)a[2],
            landLocalId = land.LandData.LocalID,
            landGlobalId = land.LandData.GlobalID.ToString(),
            objectBonus = (float)a[4],
            parcelObjectCapacity = (int)a[5],
            simulatorObjectCapacity = (int)a[6],
            regionFlags = (uint)a[7],
        });
        return null;
    }

    static object ObserveBan(BanCase c, int index)
    {
        UUID agent = User(c.Agent);
        // Every case builds its own scene, and the harness's grid service is
        // one per `SceneHelpers` — shared by every `SetupScene` call — so two
        // regions at the same coordinates answer "Region overlaps another
        // region", and two scenes of one name answer "Duplicate region name"
        // (both Scene.cs 2425). The case's slot in the array is its name and
        // its coordinate: 300 m apart in x, a row per twenty, and clear of the
        // origin `RegisterRegionWithGrid` reserves for HG links.
        var scene = BanHelpers.SetupScene(
            $"BanFixture{index}",
            UUID.Random(),
            (uint)(1000 + 300 * (index % 20)),
            (uint)(1000 + 300 * (index / 20)));
        scene.RegionInfo.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            scene.RegionInfo.EstateSettings.AddEstateManager(Manager);
        scene.RegionInfo.EstateSettings.TaxFree = c.TaxFree;

        // The flat ground, over the PinHead island `LoadWorldMap` (2320-2382)
        // generated for the region. `Scene.Heightmap` is a public field on
        // `SceneBase` (150), so this is an assignment and not a subclass hook.
        scene.Heightmap = FlatTerrain();

        // The account service the permissions fold and the presence's own
        // constructor read (ScenePresence.cs 1204-1216): the case's grid level
        // for the acting agent and zero for everyone else, so an NPC is never a
        // god by accident and a god is the case's, not the harness's.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[1] == agent
                ? new UserAccount { UserLevel = c.UserLevel }
                : new UserAccount { UserLevel = 0 }));

        // The module's three [LandManagement] keys, read through the pin's own
        // ini read (143-148) and not through reflection: `DisableParcelBans`
        // also forces the show flag off through the fold at 147-148.
        var config = new Settings().Config();
        var landConfig = config.AddConfig("LandManagement");
        landConfig.Set("DisableParcelBans", c.DisableParcelBans);
        landConfig.Set("ShowParcelBansLines", c.ShowParcelBansLines);
        landConfig.Set(
            "BanLineSafeHeight",
            c.BanLineSafeHeight.ToString(System.Globalization.CultureInfo.InvariantCulture));

        var permissions = new DefaultPermissionsModule();
        permissions.Initialise(config);
        permissions.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        var module = new LandManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        // The bands are built clean — `BaseFlags`, no rows — and the case's own
        // flags and rows are written onto them after the presence lands
        // (`SeedBand`), because `Scene.NewUserConnection` runs
        // `TestLandRestrictions` (Scene.cs 4593-4638) before it adds the
        // presence and refuses a login over a parcel that bans or restricts the
        // avatar with no allowed parcel to move them to. A single-band case
        // covers the whole region; a two-band case splits it at x = 128 m, the
        // split the 64-cell bitmap carries.
        bool twoBands = c.EastFlags is not null;
        LandObject west = AddBand(
            module, scene, c.ParcelOwner, c.GroupId, twoBands ? "west" : "all", Id("d5"));
        LandObject east = twoBands
            ? AddBand(module, scene, c.EastOwner, null, "east", Id("d6"))
            : null;

        var alerts = new List<string>();
        var properties = new List<object>();
        var presenceSends = new List<object>();
        ScenePresence avatar = null;
        if (!c.NoPresence)
        {
            var acd = SceneHelpers.GenerateAgentData(agent);
            if (c.Npc)
            {
                // NPCModule.CreateNPC's presence sequence with the pin's own
                // TestClient as the IClientAPI: the circuit is added first, then
                // the agent under `PresenceType.Npc`, which is what sets the
                // presence's `IsNPC` (ScenePresence.cs 137).
                scene.AuthenticateHandler.AddNewCircuit(acd);
                var npc = new NpcClient(acd, scene, c.NpcOwner is null ? UUID.Zero : User(c.NpcOwner));
                scene.AddNewAgent(npc, PresenceType.Npc);
                avatar = scene.GetScenePresence(agent);
                if (avatar is null)
                    throw new InvalidOperationException($"case {c.Id}: the NPC presence was not added");
                avatar.CompleteMovement(npc, false);
                RecordAlerts(npc, alerts);
                RecordPresenceSends(npc, presenceSends);
            }
            else
            {
                var client = new TestClient(acd, scene);
                avatar = SceneHelpers.AddScenePresence(scene, client, acd);
                if (avatar is null)
                    throw new InvalidOperationException($"case {c.Id}: the presence was not added");
                RecordAlerts(client, alerts);
                RecordPresenceSends(client, presenceSends);
            }

            avatar.AbsolutePosition = new Vector3((float)c.X, (float)c.Y, (float)c.Z);
            if (c.Velocity is { Length: 3 } velocity)
                avatar.Velocity = new Vector3((float)velocity[0], (float)velocity[1], (float)velocity[2]);
            if (c.LastAllowed is { Length: 3 } last)
                avatar.lastKnownAllowedPosition = new Vector3((float)last[0], (float)last[1], (float)last[2]);
            if (c.Forced)
                ForcedSet(module).Add(agent);
            // The god level `IsGridAdministrator` reads for an agent with a
            // presence (PermissionsModule.cs 640-660): `sp.GodController.UserLevel >= 200`.
            // The constructor takes it from the account service (ScenePresence.cs
            // 1204-1216), and writing the level the service would have answered is
            // the same input reached the same way — the case's own grid level, not
            // the harness's.
            if (c.UserLevel != 0)
                avatar.GodController.UserLevel = c.UserLevel;
            if (c.ChildAgent)
                avatar.IsChildAgent = true;
            // 962-964: the pin's null NPC client. `ControllingClient` is
            // settable, so the cast at 962 is over a null and 964 answers
            // before the owner is read.
            if (c.NpcClientNull)
                avatar.ControllingClient = null;
            if (c.GroupMember)
            {
                // `HasGroupAccess` (843) asks the presence's client
                // `IsGroupMember`, which `TestClient` answers false and cannot
                // override (it is not virtual). The swap answers the parcel's
                // own group, the way a real `LLClientView` would.
                UUID group = c.GroupId is { } name ? User(name) : UUID.Zero;
                avatar.ControllingClient = InputProxy.For<IClientAPI>((m, a) => m switch
                {
                    "get_AgentId" => agent,
                    "get_SceneAgent" => avatar,
                    "IsGroupMember" => group.Equals((UUID)a[0]),
                    _ => throw Unexpected(m),
                });
            }
        }

        // The case's own flags and rows, now that the presence is in. One seed
        // instant for both bands, so the offsets the record reads back are the
        // offsets the case wrote.
        int seedNow = Util.UnixTimeSinceEpoch();
        SeedBand(west, c.SeedFlags, c.Seed, c.ParcelOwner, c.GroupId, seedNow);
        if (east is not null)
            SeedBand(east, c.EastFlags, c.EastSeed, c.EastOwner, null, seedNow);

        object State() => avatar is null
            ? null
            : new
            {
                position = Vec(avatar.AbsolutePosition),
                velocity = Vec(avatar.Velocity),
                lastAllowed = Vec(avatar.lastKnownAllowedPosition),
                forced = ForcedSet(module).Contains(agent),
                parcel = avatar.currentParcelUUID.ToString(),
            };

        LandObject Judged()
        {
            if (west is not null && west.ContainsPoint((int)c.X, (int)c.Y))
                return west;
            if (east is not null && east.ContainsPoint((int)c.X, (int)c.Y))
                return east;
            return null;
        }

        var steps = new List<object>();
        foreach (string drive in c.Drive ?? [])
        {
            object before = State();
            alerts.Clear();
            properties.Clear();
            presenceSends.Clear();
            object enforced = null;
            object judgements = null;
            LandObject judged = Judged();
            switch (drive)
            {
                case "enforce":
                    // 536-543: the parcel under the avatar, through the
                    // module's own lookup, is what `EnforceBans` judges.
                    enforced = module.EnforceBans(
                        module.GetLandObject((float)c.X, (float)c.Y), avatar);
                    break;
                case "judge":
                    if (judged is null)
                        throw new InvalidOperationException($"case {c.Id}: no parcel under {(c.X, c.Y)}");
                    judgements = new
                    {
                        banned = judged.IsBannedFromLand(agent),
                        restricted = judged.IsRestrictedFromLand(agent),
                        either = judged.IsEitherBannedOrRestricted(agent),
                    };
                    break;
                case "line":
                    module.SendOutNearestBanLine(LineClient(avatar, agent, properties));
                    break;
                case "movement":
                    module.EventManagerOnClientMovement(avatar);
                    break;
                case "significant":
                    module.EventManagerOnSignificantClientMovement(avatar);
                    break;
                // The entry handler (449-465) has no drive of its own: every
                // recorded row reaches it through the movement leg's own
                // trigger (548-551), and a row that drove the handler alone
                // would be one no replay can reproduce.
                case "tick":
                    // The pair `CheckForSignificantMovement` fires from the one
                    // position it read (ScenePresence.cs 4736-4756), in that
                    // order and with nothing between them.
                    module.EventManagerOnClientMovement(avatar);
                    module.EventManagerOnSignificantClientMovement(avatar);
                    break;
                default:
                    throw new InvalidOperationException($"case {c.Id}: unknown drive {drive}");
            }
            steps.Add(new
            {
                drive,
                enforced,
                judgements,
                alerts = alerts.ToArray(),
                properties = properties.ToArray(),
                presenceSends = presenceSends.ToArray(),
                // The state the drive started from, so a row with more than one
                // step is a chain the replay can walk step by step instead of
                // having to reproduce the case's own setup between them.
                before,
                after = State(),
            });
        }

        return new
        {
            id = c.Id,
            agent = c.Agent,
            agentId = agent.ToString(),
            npc = c.Npc,
            npcOwner = c.NpcOwner,
            terrain = TerrainHeight,
            safeHeight = module.BanLineSafeHeight,
            forcefulBans = module.AllowedForcefulBans,
            showLines = (bool)ShowBansLines.GetValue(module),
            god = scene.Permissions.IsGod(agent),
            administrator = scene.Permissions.IsAdministrator(agent),
            // The level `IsGridAdministrator` reads for an agent with a presence
            // (PermissionsModule.cs 655-657), recorded beside the two answers so a
            // row that is not exempt says which fold said so.
            godLevel = avatar?.GodController?.UserLevel ?? 0,
            taxFree = scene.RegionInfo.EstateSettings.TaxFree,
            parcels = new[] { BandRecord(west, seedNow), BandRecord(east, seedNow) },
            before = State(),
            steps = steps.ToArray(),
        };
    }

    /// <summary>The alerts one presence's client received.
    /// <c>TestClient.SendAlertMessage</c> (916-919) raises
    /// <c>OnReceivedAlertMessage</c> and nothing else, so the subscription is
    /// the recording and no decision is rebuilt.</summary>
    static void RecordAlerts(TestClient client, List<string> alerts) =>
        client.OnReceivedAlertMessage += alerts.Add;

    /// <summary>
    /// The properties sends the presence's <em>own</em> client received, which
    /// is a second channel and not a duplicate of <c>properties</c>: the two
    /// movement handlers reach <c>SendOutNearestBanLine(avatar.ControllingClient)</c>
    /// (528) and the entry leg's <c>SendLandUpdate</c> reaches
    /// <c>SendLandUpdateToClient(avatar.ControllingClient)</c>, so those sends
    /// land on the harness client and not on the recording proxy the
    /// <c>line</c> drive is handed. <c>TestClient.SendLandProperties</c> (1186-1189)
    /// raises <c>OnSentLandProperties</c> with the sequence and the land object
    /// only, so this channel carries two of the eight arguments and the
    /// <c>line</c> rows' record carries all eight.
    /// </summary>
    static void RecordPresenceSends(TestClient client, List<object> sends) =>
        client.OnSentLandProperties +=
            (sequenceId, land) => sends.Add(new
            {
                sequenceId,
                landLocalId = land.LandData.LocalID,
                landGlobalId = land.LandData.GlobalID.ToString(),
            });

    /// <summary>The recording <c>IClientAPI</c> <c>SendOutNearestBanLine</c>
    /// (469-489) is driven with: it reads the presence's id at 471 and its
    /// <c>SceneAgent</c> at 492-495 inside <c>SendLandProperties</c>, and hands
    /// every properties send to the record. The presence itself is the scene's,
    /// so the send reads a real agent and not a reconstruction.</summary>
    static IClientAPI LineClient(ScenePresence avatar, UUID agent, List<object> properties) =>
        InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => agent,
            "get_SceneAgent" => avatar,
            "SendLandProperties" => RecordProperties(properties, a),
            _ => throw Unexpected(m),
        });

    /// <summary>The console stand-in behind <c>MainConsole.Instance</c>: the
    /// module's <c>RegisterCommands</c> (2698+) only adds commands.</summary>
    sealed class RecordingCommands : ICommands
    {
        public void FromXml(System.Xml.XmlElement root, CommandDelegate fn) => throw Unexpected(nameof(FromXml));
        public List<string> GetHelp(string[] cmd) => throw Unexpected(nameof(GetHelp));
        public void AddCommand(string module, bool shared, string command, string help, string longhelp, CommandDelegate fn) { }
        public void AddCommand(string module, bool shared, string command, string help, string longhelp, string descriptivehelp, CommandDelegate fn) { }
        public bool HasCommand(string command) => throw Unexpected(nameof(HasCommand));
        public string[] FindNextOption(string[] command, bool term) => throw Unexpected(nameof(FindNextOption));
        public string[] Resolve(string[] command) => throw Unexpected(nameof(Resolve));
        public System.Xml.XmlElement GetXml(System.Xml.XmlDocument doc) => throw Unexpected(nameof(GetXml));
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: AccessListOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // The pin's own regression-test scheduling (Util.cs 94-107): the
        // money path's thread-pool delegate (LandManagementModule.cs 637)
        // runs on the calling thread, so every case's recorded state is the
        // state after the delegate ran. The delegate body is untouched.
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        // The ban rows' world is built by the pin's own `SceneHelpers`
        // (Tests.Common), whose constructor loads six service connectors
        // through `ServerUtils.LoadPlugin` — and that hands `Assembly.LoadFrom`
        // a bare file name, which .NET resolves against the current directory
        // (ServerUtils.cs 240). A connector it cannot find answers null and the
        // constructor throws. The server proper runs from its own directory, so
        // the tool does too from here on. The fixture path above is already
        // absolute, so nothing else this tool reads moves with it.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        string json;
        int count;
        int banCount;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            var wires = WireCases.Select(ObserveWire).ToArray();
            var bans = BanCases
                .Select((input, index) => new { input, observed = ObserveBan(input, index) })
                .ToArray();
            var passes = PassCases.Select(input => new { input, observed = ObservePass(input) }).ToArray();
            count = rows.Length;
            banCount = bans.Length;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                users = Users.ToDictionary(u => u.Name, u => u.Id.ToString()),
                cases = rows,
                wire = wires,
                enforcement = bans,
                buy_pass = passes,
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
            Console.Error.WriteLine($"access-list: {error}");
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
                Console.Error.WriteLine($"access-list: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("access-list: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine(
            $"access-list: {count} cases, {PassCases.Length} pass cases, {banCount} enforcement rows and " +
            $"{WireCases.Length} wire packets {args[0]} passed");
        return 0;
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
