// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// email-sends.txt: Q370's three send calls on the pin's engine (P4.F3.6). The
// plan sizes this row's oracle at ten sections
// (docs/plans/PHASE4-FUNCTIONS-COMMS.md 196-200): `llEmail` with a module and
// without, the three-argument `llTargetedEmail` for target 2, target 1 with a
// matching creator, target 1 with a different creator, a group-owned target 2, a
// subject and message over 4096 characters and a missing module, and the
// four-argument form for type 2 and for types 0 and 1. Every one of them is a
// section here, and every section's observation is the same three things: the
// wake the call left on the frozen engine clock, the sends the module was asked
// for with their arguments, and the lines the script said.
//
// The wake is the number the row is about. `llEmail`'s 20000 sits in a `finally`
// (`LSLSystemAPI.cs` 15446-15449), so it is on every path including no module
// and a caught exception; the three-argument form's sits in its own `finally`
// (21608-21610) and so is on every one of its early returns too. The
// four-argument form's type 2 is the one number nothing else predicts: it calls
// `llEmail` (21651-21653), whose own `finally` has already added 20000, and then
// adds `ScriptSleep(20000)` again (21664) — 40000 on the service lane, where the
// two accumulate through `SyscallContext.DelayMs`, and 20000 run inline, where
// the second replaces the first. TB173 records the plan's own note that the
// double add was proposed rather than reproduced; the oracle uses the lane, as
// the plan says, and `RequireAuto` below is the guard that the lane is the one
// running. Types other than 2 call `Stub`, which logs a warning and shouts
// nothing (238-239), so their sections record the wake, the absence of a send and
// the absence of any line on the debug channel.
//
// Both `llTargetedEmail` forms are `Defer` with the trailing needs-service
// argument `true` (`Shim_llTargetedEmail3` `SyscallShim.cs` 6350-6356 and
// `Shim_llTargetedEmail` 7148-7155, `Defer` 1125-1150), and `llEmail` is
// `RunAsync` (2331-2343, `RunAsync` 1086-1104), so all three are the yielding
// calls Ferroan registers as lane calls. What this recording fixes is therefore
// the observable result both sides have to reach, and not the thread.
//
// The script says a line *before* the call and a line after it. The line before
// proves the script ran; the line after is never said, because a deferred call
// parks its handler and the frozen clock never reaches the wake, so its absence
// beside `state Sleeping` is the evidence that the call parked rather than ran
// inline. The `email` handler says a line too, and no section ever records it:
// none of the three calls posts an `email` event (`llEmail` 15432-15450 posts
// nothing, and the delivery of one is Q273a's recording at
// fixtures/script-oracle/service-email.txt). Its presence in the script is what
// makes that absence an observation and not an omission.
//
// The module is a hand-written class over the pin's own `IEmailModule`, as
// Q273a's stand-in is (ServiceEmail.cs 129-157), registering the way the pin
// suite registers its fake (`CrossEngineEventsTests.cs` 50) and recording the
// five arguments `SendEmail` was asked for, because the send's owner is the
// targeted form's recipient rule and `llEmail`'s is `m_host.OwnerID`. The
// targeted form's account lookup is a real one: the section stores a
// `UserAccount` with an email through the scene's own user-account service
// (`UserAccountHelpers.CreateUserWithInventory`), so `GetUserAccount` answers
// from the cache the way a region's does and not from a proxy. A section with no
// account, or with no module, records no send for the reason its name gives.
//
// Every section rezzes into a part of this set's own, built with the ids the
// pin's rules read pinned on it — `UUID` `SendPrim`, `OwnerID` `SendOwner`,
// `CreatorID` `SendCreator`, `GroupID` the zero UUID — and arranged by a lambda
// stating only the difference from those defaults, before the rez, because the
// script's `state_entry` runs inside it. The harness's own prim is not used: it
// carries a random UUID and a random owner and creator, and the pin charges every
// send to `m_host.UUID` and reads `parent.OwnerID`, `parent.GroupID` and
// `parent.RootPart.CreatorID` off that same part, so a recording taken over it
// differs between two runs of one set and the tool's own verify reads the
// difference as a change in the engine. Q369's set builds its own part for the
// same reason (InstantMessage.cs 292-301). What the arrangement decides is
// `GroupID` for the group-owned refusal (`parent.OwnerID == parent.GroupID`,
// 21587) and `CreatorID` for target 1's creator test (21593).
//
// The script item's own `CreatorID` is the other half of that test and the
// harness does not set it — `TaskInventoryHelpers.AddScript` leaves it at the
// zero UUID — so the two target-1 sections write it between the `AddScript` and
// the `OnRezScript` `RezScriptOn` calls, and the match section's root carries the
// same non-zero UUID the item does. Recording the item's creator as a line beside
// the root's, and requiring it to be the creator the section asked for rather than
// defaulting a missing lookup to zero, is what makes a change in that default a
// failure instead of a match that silently stops matching.
//
// Each section rezzes on its own asset id from the `…00000000037x` block. The
// loader's bytecode cache is a file keyed on the asset id under a folder every
// harness of this assembly shares, so a section that rezzed on an earlier
// section's key would start the earlier section's compiled script and never see
// its own source (tools/script-oracle/README.md step 1).
//
// The Rust compare is crates/ferroan-region/tests/service_email.rs beside the
// bodies' own tests in crates/ferroan-scripting/src/service.rs.

using OpenSim.Region.Framework.Interfaces;
using OpenSim.Services.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class EmailSendsSet : RecordingSet
    {
        public override string Name => "email-sends";

        public override string Record(string revision, bool yengine) =>
            RunEmailSends(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("email-sends.lsl", EmailSendsLsl()) };
    }

    // ── The email family's three sends (Q370) ─────────────────────────────────

    /// <summary>One `SendEmail` call as the module received it.</summary>
    private sealed record Send(UUID Object, UUID Owner, string Address, string Subject, string Body);

    /// <summary>
    /// The pin's `IEmailModule` (four members, `IEmailModule.cs` 30-47), recording
    /// every send with its five arguments and answering no mail: none of these
    /// three calls reads one back.
    /// </summary>
    private sealed class SendsEmailModule : IEmailModule
    {
        /// <summary>Every `SendEmail` call, in call order.</summary>
        public readonly List<Send> Sent = new();

        public void SendEmail(UUID objectID, UUID ownerID, string address, string subject, string body)
        {
            // The body runs on a lane worker, so the list is appended from another
            // thread than the one the run reads it on.
            lock (Sent) Sent.Add(new Send(objectID, ownerID, address, subject, body));
        }

        public Email GetNextEmail(UUID objectID, string sender, string subject) => null;

        public void AddPartMailBox(UUID objectID) { }

        public void RemovePartMailBox(UUID objectID) { }
    }

    /// <summary>
    /// A harness and the module on its scene as a pair that disposes together, as
    /// Q273a's is (ServiceEmail.cs 366-407).
    /// </summary>
    private sealed class SendRun : IDisposable
    {
        private SendRun(SchedulerHarness h, SendsEmailModule module)
        {
            H = h;
            Module = module;
        }

        public SchedulerHarness H { get; }

        /// <summary>The module on the scene, or null when the section registered none.</summary>
        public SendsEmailModule Module { get; }

        public void Dispose() => H.Dispose();

        /// <summary>
        /// The harness a send section runs on: the test scene, the chat module the
        /// scene setup needs, the chat throttle off as the service door's run has
        /// it (ServiceEmail.cs 390-396) and the listen rate cap off as the sleeps
        /// run turns it off (Sleeps.cs 190-196), the target's account when the
        /// section names and the email module when it does. A section names the
        /// recipients whose accounts the targeted form must find: the prim's owner
        /// for target 2 and the root's creator for target 1, and not one UUID for
        /// both, because the two rules send to different people.
        /// </summary>
        public static SendRun Start(bool yengine, bool withModule, params UUID[] accounts)
        {
            var h = new SchedulerHarness(
                cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
                withYEngine: yengine);
            try
            {
                RequireEngines(h, yengine);
                h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
                SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
                foreach (UUID principal in accounts)
                {
                    var stored = new UserAccount(
                        h.Scene.RegionInfo.ScopeID, principal, "Target", "User", AccountEmail);
                    UserAccountHelpers.CreateUserWithInventory(h.Scene, stored, "pw");
                    Require(h.Scene.UserAccountService?.GetUserAccount(h.Scene.RegionInfo.ScopeID, principal)
                        ?.Email == AccountEmail,
                        "the scene's account service does not answer " + principal + " with " + AccountEmail);
                }
                var module = withModule ? new SendsEmailModule() : null;
                if (module != null) h.Scene.RegisterModuleInterface<IEmailModule>(module);
                return new SendRun(h, module);
            }
            catch
            {
                h.Dispose();
                throw;
            }
        }
    }

    /// <summary>The prim's owner, the targeted form's recipient and the account's principal.</summary>
    private static readonly UUID SendOwner = new("00000000-0000-4000-8000-000000000381");

    /// <summary>A creator no item of this run carries, so a target 1 whose root bears it refuses.</summary>
    private static readonly UUID SendOtherCreator = new("00000000-0000-4000-8000-000000000383");

    /// <summary>
    /// A creator with an account of its own, which is what the target-1 sections
    /// mail: the pin's rule sends to the root part's creator, not to the owner,
    /// so the match section's recipient is this and not <see cref="SendOwner"/>.
    /// </summary>
    private static readonly UUID SendCreator = new("00000000-0000-4000-8000-000000000384");

    /// <summary>
    /// The part every section rezzes into, with its name and its position. The
    /// harness's own prim carries a random UUID and a random owner and creator,
    /// and the pin charges every send to `m_host.UUID` and reads its recipient
    /// rules off that same part, so a recording taken over it differs between two
    /// runs of one set and the tool's own verify reads the difference as a change
    /// in the engine. This set builds its own part the way Q369's does
    /// (InstantMessage.cs 292-301) and pins every id the rules read on it.
    /// </summary>
    private static readonly UUID SendPrim = new("00000000-0000-4000-8000-000000000380");

    private const string SendPrimName = "SendPrim";

    private static readonly Vector3 SendAt = new(128, 128, 30);

    /// <summary>The account's email, which is what the targeted form mails.</summary>
    private const string AccountEmail = "target@example.invalid";

    /// <summary>The address `llEmail` and the four-argument form are called with.</summary>
    private const string SendAddress = "addr@example.invalid";

    /// <summary>
    /// The seven sources, each behind a `// == &lt;name> ==` marker in
    /// `email-sends.lsl`. The target and the type are arguments, so each form and
    /// each argument value the row names has a source of its own: one three-
    /// argument source per target, one four-argument source per type, and a
    /// second three-argument source whose subject is over the pin's cap. What is
    /// shared between sections is only the shape — `email` serves the module and
    /// no-module sections, `targeted-2` the owner, group-owned and no-module ones
    /// and `targeted-1` the two creator ones, because what differs between those
    /// is the arrangement and not the call.
    /// </summary>
    private static readonly (string Name, string Source)[] SendSources =
    {
        ("email", Script("llEmail(\"" + SendAddress + "\", \"subj\", \"body\");")),
        ("targeted-2", Script("llTargetedEmail(2, \"subj\", \"body\");")),
        ("targeted-1", Script("llTargetedEmail(1, \"subj\", \"body\");")),
        ("targeted-cap", Script("llTargetedEmail(2, \"" + new string('x', 4097) + "\", \"body\");")),
        ("targeted4-0", Script("llTargetedEmail(0, \"" + SendAddress + "\", \"subj\", \"body\");")),
        ("targeted4-1", Script("llTargetedEmail(1, \"" + SendAddress + "\", \"subj\", \"body\");")),
        ("targeted4-2", Script("llTargetedEmail(2, \"" + SendAddress + "\", \"subj\", \"body\");")),
    };

    /// <summary>
    /// One script: a line before the call, the call, a line after it, and an
    /// `email` handler that says a line no section records.
    /// </summary>
    private static string Script(string call) =>
        "\ndefault {\n"
        + "    state_entry() {\n"
        + "        llSay(0, \"before\");\n"
        + "        " + call + "\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n"
        + "    email(string t, string a, string s, string m, integer n) {\n"
        + "        llSay(0, \"email event\");\n"
        + "    }\n"
        + "}\n";

    /// <summary>`email-sends.lsl`: the sources, each behind its marker line.</summary>
    private static string EmailSendsLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in SendSources)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// The eleven sections, in the plan's order. Each rezzes on its own asset id
    /// from the `…00000000037x` block, so no section starts another's compiled
    /// script.
    /// </summary>
    private static Section[] SendSections(bool yengine) => new Section[]
    {
        RunSendSection(yengine, "email-module", 0, Asset("371"), withModule: true, accounts: Array.Empty<UUID>(),
            itemCreator: null, arrange: null),
        RunSendSection(yengine, "email-no-module", 0, Asset("372"), withModule: false, accounts: Array.Empty<UUID>(),
            itemCreator: null, arrange: null),
        RunSendSection(yengine, "targeted-2-owner", 1, Asset("373"), withModule: true, accounts: new[] { SendOwner },
            itemCreator: null, arrange: null),
        // The item's creator is `SendCreator` in both, so the match section's root
        // carries the same and the differs section's carries another.
        RunSendSection(yengine, "targeted-1-creator-match", 2, Asset("374"), withModule: true,
            accounts: new[] { SendCreator }, itemCreator: SendCreator, arrange: null),
        RunSendSection(yengine, "targeted-1-creator-differs", 2, Asset("375"), withModule: true,
            accounts: new[] { SendCreator }, itemCreator: SendCreator,
            arrange: part => part.CreatorID = SendOtherCreator),
        // The pin refuses a group-owned target 2 on `parent.OwnerID ==
        // parent.GroupID` (LSLSystemAPI.cs 21587), so a group-owned part is one
        // whose group id *is* its owner id and not one whose group id differs:
        // every other section leaves `GroupID` at the zero UUID the part is built
        // with, which is what a part no group owns carries, and this one sets it
        // to the owner's.
        RunSendSection(yengine, "targeted-2-group-owned", 1, Asset("376"), withModule: true,
            accounts: new[] { SendOwner }, itemCreator: null,
            arrange: part => part.GroupID = SendOwner),
        RunSendSection(yengine, "targeted-text-over-cap", 3, Asset("377"), withModule: true,
            accounts: new[] { SendOwner }, itemCreator: null, arrange: null),
        RunSendSection(yengine, "targeted-no-module", 1, Asset("378"), withModule: false,
            accounts: new[] { SendOwner }, itemCreator: null, arrange: null),
        // The four-argument form's type 2 mails the address the caller gave and so
        // reads no recipient rule and no account; types 0 and 1 are the `Stub`'s.
        RunSendSection(yengine, "targeted4-type2", 6, Asset("379"), withModule: true, accounts: Array.Empty<UUID>(),
            itemCreator: null, arrange: null),
        RunSendSection(yengine, "targeted4-type0", 4, Asset("37A"), withModule: true, accounts: Array.Empty<UUID>(),
            itemCreator: null, arrange: null),
        RunSendSection(yengine, "targeted4-type1", 5, Asset("37B"), withModule: true, accounts: Array.Empty<UUID>(),
            itemCreator: null, arrange: null),
    };

    /// <summary>
    /// One asset id of this set's block, distinct per section: nine zeros and the
    /// three hexadecimal digits the caller gives, so the twelve a UUID's last
    /// group holds are what the result carries and the `Require` is what says so.
    /// </summary>
    private static UUID Asset(string digits)
    {
        Require(digits.Length == 3, "an asset id's last three digits are " + digits);
        return new("00000000-0000-4000-8000-000000000" + digits);
    }

    /// <summary>
    /// The harness's <c>RezScript(source, assetId)</c> (SchedulerHarness.cs
    /// 298-309), rezzed into a part of this set's own and — when
    /// <paramref name="creator"/> is given — with the item's <c>CreatorID</c>
    /// written between the <c>AddScript</c> and the <c>OnRezScript</c> it calls,
    /// because <c>TaskInventoryHelpers.AddScript</c> does not set it and target 1's
    /// creator test reads it at call time. The item id is left to
    /// <c>AddScript</c> and is not recorded; the asset id is the section's own,
    /// because the loader's bytecode cache is keyed on it.
    /// </summary>
    private static UUID RezScriptOn(
        SchedulerHarness h,
        SceneObjectPart part,
        string source,
        UUID asset,
        UUID? creator)
    {
        var item = TaskInventoryHelpers.AddScript(h.Scene.AssetService, part, UUID.Random(), asset,
            "script1", source);
        if (creator is UUID written) item.CreatorID = written;
        var rez = h.Engine.GetType().GetMethod("OnRezScript", BindingFlags.NonPublic | BindingFlags.Instance);
        Require(rez != null, "the engine no longer carries OnRezScript, so this set cannot write a creator");
        rez!.Invoke(h.Engine, new object[] { part.LocalId, item.ItemID, source, 0, false, h.Engine.Name, 0 });
        return item.ItemID;
    }

    /// <summary>
    /// The eleven sections' run: one harness each, the frozen engine clock around
    /// all of them, and the wake read back the way the sleeps run reads its own
    /// (Sleeps.cs 226-237).
    /// </summary>
    private static string RunEmailSends(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections = SendSections(yengine);
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the email-sends sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the email-sends run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in SendSources)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>
    /// One section: build the set's own pinned part, arrange it, rez the source
    /// into it on its own asset id, pump until the call has parked the script, and
    /// record the wake, the sends and the lines.
    /// <paramref name="itemCreator"/> is null for every section whose call reads no
    /// creator, and the UUID the item must carry for the two that do;
    /// <paramref name="arrange"/> is the difference from the part's pinned
    /// defaults, and null where there is none.
    /// </summary>
    private static Section RunSendSection(
        bool yengine,
        string name,
        int source,
        UUID asset,
        bool withModule,
        UUID[] accounts,
        UUID? itemCreator,
        Action<SceneObjectPart> arrange)
    {
        using var run = SendRun.Start(yengine, withModule, accounts);
        SchedulerHarness h = run.H;
        // The wake the four-argument type 2 records is 40000 only because the two
        // `ScriptSleep` calls accumulate on the service lane; run inline the
        // second replaces the first and the section would record 20000 and pass a
        // reading no region produces (Service.cs 484-486's guard).
        RequireAuto(h);
        SceneObjectPart part = new SceneObjectPart(
                SendOwner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = SendPrimName,
                UUID = SendPrim,
                CreatorID = SendCreator,
                GroupID = UUID.Zero,
            };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = SendAt;
        Require(part.AbsolutePosition.X == SendAt.X && part.AbsolutePosition.Y == SendAt.Y
                && part.AbsolutePosition.Z == SendAt.Z,
            "the section's part is not at the position it was added at: " + part.AbsolutePosition);
        // The arrangements are set before the rez, because the script's
        // `state_entry` runs inside it.
        arrange?.Invoke(part);
        UUID item = RezScriptOn(h, part, SendSources[source].Source, asset, itemCreator);

        if (!h.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException(
                "the " + name + " section's call never parked its script: " + h.Diagnose(item));
        // A window after it, so a send that landed after the wake was applied is
        // recorded too and the count below sees it.
        h.PumpFor(TimeSpan.FromMilliseconds(400));

        (string wake, string state) = SleepRead(h, item);
        Require(state == "Sleeping",
            "the " + name + " section's script ended " + state + ", not Sleeping");
        Require(h.Scene.RequestModuleInterface<IEmailModule>() != null == withModule,
            "the " + name + " section's module presence is not what the section asked for");

        Send[] sent;
        if (run.Module == null) sent = Array.Empty<Send>();
        else lock (run.Module.Sent) sent = run.Module.Sent.ToArray();

        SceneObjectPart resolved = h.Scene.GetSceneObjectPart(part.LocalId);
        Require(resolved != null, "the scene no longer resolves the script's part");
        Require(resolved.UUID == SendPrim,
            "the scene resolves the part under " + resolved.UUID + ", not the " + SendPrim
                + " it was added with, so the send would be charged to another key");
        TaskInventoryItem rezzed = part.Inventory?.GetInventoryItem(item);
        Require(rezzed != null,
            "the " + name + " section's rezzed item " + item + " is not in the prim's inventory, so its creator "
                + "cannot be read rather than reading as zero");
        UUID creatorRead = rezzed.CreatorID;
        if (itemCreator is UUID wanted)
            Require(creatorRead == wanted,
                "the " + name + " section's script item was created by " + creatorRead
                    + ", not by the " + wanted + " its arrangement wrote onto it before the rez");

        string[] lines = ScriptLines(h);
        Require(lines.SequenceEqual(new[] { "before" }),
            "the " + name + " section said [" + string.Join(", ", lines)
                + "], not the one line before the call: a deferred call parks its handler, so the line after it is not reached on a frozen clock");
        Require(h.SaidOn.Count(entry => entry.Channel == DebugChannel) == 0,
            "the " + name + " section shouted on the debug channel "
                + h.SaidOn.Count(entry => entry.Channel == DebugChannel)
                + " times, and `Stub` only logs (LSLSystemAPI.cs 238-239)");

        var sb = new StringBuilder();
        Line(sb, "section " + name);
        Line(sb, "wake " + wake);
        Line(sb, "state " + state);
        Line(sb, "sends " + sent.Length);
        Line(sb, "owner " + resolved!.OwnerID);
        Line(sb, "root-creator " + resolved.CreatorID);
        Line(sb, "item-creator " + creatorRead);
        Line(sb, "group " + resolved.GroupID);
        for (int i = 0; i < sent.Length; i++)
        {
            Require(sent[i].Object == SendPrim,
                "the " + name + " section's send " + i + " was asked for " + sent[i].Object
                    + ", not for the part the pin reads `m_host.UUID` from");
            Line(sb, "send " + i + " object " + sent[i].Object
                + " owner " + sent[i].Owner
                + " address " + TextOf(sent[i].Address)
                + " subject " + TextOf(sent[i].Subject)
                + " body " + TextOf(sent[i].Body));
        }
        foreach (string line in lines) Line(sb, "said " + line);
        Line(sb, "debug " + h.SaidOn.Count(entry => entry.Channel == DebugChannel));
        return new Section(h.Engine.Name, sb.ToString());
    }
}