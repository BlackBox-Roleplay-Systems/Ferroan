// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// dialog.txt: P4.F3.4's dialog-family recording (Q367): llDialog, llTextBox
// and llLoadURL on the pin's Phlox engine, recorded with a recording dialog
// module installed on the scene and a capturing client seated as the dialog's
// target, so the host calls themselves are on the record.
//
// The bodies under recording are LSLSystemAPI.cs 1724-1788 (llDialog,
// llTextBox), 17539-17547 (llLoadURL) at Pin10
// (7dbaf74dd6d4c520d31875b7e37a31fade29323a). llDialog's refusals — the bad
// key (1730), over twelve buttons (1731), a blank label and a label over
// twenty-four UTF-16 units (1737-1742) — each shout "Script error: LSL
// Runtime Error: ..." on DEBUG_CHANNEL and return with no sleep; the empty
// list becomes one "OK" (1744); an absent or child avatar returns with
// neither shout nor sleep (1746-1747); and the send path takes the 1 s
// (1775) after SendDialog's nine fields (1764-1773, texture the zero key).
// llTextBox gates on the dialog module first (1779-1780, before the key is
// read), shouts the same key text — naming llDialog, Halcyon's wording kept
// (1781-1782) — sleeps 1 s without sending on the zero key (1784), cuts
// the message at 1024 UTF-16 units (1785) and sends and sleeps on the rest
// (1786-1787). llLoadURL sleeps 100 ms on every path (17547) and sends only
// when the module is present and the key parses (17541-17545).
//
// The chat throttle is off for the whole run (the ResetHarness pattern), so
// a refusal leaves no pause: the pin's ChatSleep 15 ms behind every
// ScriptShoutError (258-262) is the throttle P4.23 owns, and Ferroan's
// refusal answers carry sleep zero (docs/found/Q367.md records the pair).
//
// llDialog is the pin's Defer call (SyscallShim.cs 3531-3538): NeedsService
// (LSLSystemAPI.cs 147-153) defers it when the key parses, the target is
// present and a root agent, the owner's presence is absent and the owner's
// account is not cached. The harness holds no account cache (AccountCached
// 183-189 answers false with no IUserAccountCacheModule) and no account
// service, so the "owner absent" send section runs deferred and its body
// still answers the empty owner names the pin's null account answers — the
// recording carries both owner-name branches: the presence's split when the
// owner is seated, the empty pair when the owner is not. Ferroan has no
// service and no cache, so its handler runs the body inline; the observables
// the two paths leave are the ones this file records.
//
// Every id the bodies read is distinct from every other one they could have
// read — the part's UUID, its owner, the target, the toucher's name — so a
// body that read a different field puts a different value on the record, and
// every section Requires its fields against the scene's own values rather
// than trusting the literal. The module the tool registers is a concrete
// IDialogModule that takes the two sends the family makes and throws on
// every other member, so a body that reached the eight-argument
// SendTextBoxToUser or a SendDialogToUser fails the run; the pin's own test
// stand-in (Tests/InWorldz.Phlox.Tests/RecordingDialogs.cs) is a DispatchProxy
// and its code is not copied. The target's client is a TestClient subclass
// whose SendDialog is an explicit interface implementation keeping all nine
// fields, the pin's DialogClient (HalcyonChecksTests.cs 302-308) having kept
// the labels alone.
//
// The seventeen sections are the plan's list (PHASE4-FUNCTIONS-COMMS.md,
// P4.F3.4) plus the four its mutation witnesses need: the twelve-twenty-four
// bound section (the pin's own harness test's case — 12 labels of 24 — which
// tells a bound read at 11 or 23 from this one), the textbox bad-key section
// on a scene with no module (which tells the module gate's place ahead of
// the key parse), the loadurl bad-key section (which gates the send on the
// parse), and the absent-avatar section's no-shout shape. The YEngine
// divergences — its "Ok" and its texture key (LSL_Api.cs 8695-8754 at
// OpenSim.Region.ScriptEngine.Shared/Api), its empty and 512-byte shouts
// that fall through without sending and its zero-key error with no sleep
// (5707-5733) — are recorded in NOTICE.md and docs/found/Q367.md, which is
// what the plan's "recorded and are not a pass failure" asks of them.
//
// The fifteen scripts are the inputs; the two no-module sections reuse the
// bad-key and send scripts, as the instant-message set's no-module section
// reuses its send. The Rust compares are
// crates/ferroan-scene/src/frame/tests/dialog_replay.rs, which replays every
// section on the Ferroan frame through the region-start path with a spy door.

using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DialogSet : RecordingSet
    {
        public override string Name => "dialog";

        public override string Record(string revision, bool yengine) => RunDialog(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("dialog-bad-key.lsl", DlgBadKeyScript),
                ("dialog-13.lsl", DlgThirteenScript),
                ("dialog-blank.lsl", DlgBlankScript),
                ("dialog-25.lsl", DlgTwentyFiveScript),
                ("dialog-absent.lsl", DlgAbsentScript),
                ("dialog-present.lsl", DlgPresentScript),
                ("dialog-bound.lsl", DlgBoundScript),
                ("dialog-empty.lsl", DlgEmptyScript),
                ("textbox-send.lsl", TboxSendScript),
                ("textbox-bad-key.lsl", TboxBadKeyScript),
                ("textbox-null-key.lsl", TboxNullScript),
                ("textbox-1024.lsl", Tbox1024Script),
                ("textbox-1025.lsl", Tbox1025Script),
                ("loadurl-send.lsl", UrlSendScript),
                ("loadurl-bad-key.lsl", UrlBadKeyScript),
            };
    }

    // ── The ids and the scene of the recording (Q367) ────────────────────────

    // The dialog's target and an avatar the region does not hold, beside the
    // shared prim (Source) and owner (Owner). Each is distinct from the
    // others and from every id the bodies could have read, so a field read
    // from the wrong one reads differently here.
    private static readonly UUID DlgTarget = new("00000000-0000-0000-0000-000036700001");
    private static readonly UUID DlgAbsent = new("00000000-0000-0000-0000-000036700002");
    private const string DlgBadKey = "not-a-key";
    private const string DlgZeroKey = "00000000-0000-0000-0000-000000000000";
    private const string DlgPrimName = "DlgPrim";

    // The names SceneHelpers.GenerateAgentData gives every presence, which is
    // what the owner's presence Name (ScenePresence.cs 1202) and so the
    // dialog's owner-first and owner-last fields read when the owner is here.
    private const string DlgFirstName = "testfirstname";
    private const string DlgLastName = "testlastname";

    private const int DlgChannel = 5;
    private const int TboxChannel = 7;

    // ── The texts ────────────────────────────────────────────────────────────

    private const string DlgSendText = "Two buttons";
    private const string DlgBoundText = "Twelve of twenty-four";
    private const string DlgEmptyText = "The empty list";
    private const string TboxSendText = "hello from the text box";
    private const string UrlMessage = "The message";
    private const string UrlTarget = "https://example.invalid/page";

    // The four refusal shouts, composed the way the pin composes them: the
    // LSLError message (1732, 1739, 1742), the "LSL Runtime Error: " wrapper
    // (277) and the "Script error: " prefix with its 1024-byte cut (658-662).
    private const string DlgKeyShout =
        "Script error: LSL Runtime Error: First parameter to llDialog needs to be a key";
    private const string DlgManyShout =
        "Script error: LSL Runtime Error: No more than 12 buttons can be shown";
    private const string DlgBlankShout = "Script error: LSL Runtime Error: button label cannot be blank";
    private const string DlgLongShout =
        "Script error: LSL Runtime Error: button label cannot be longer than 24 characters";

    /// Exactly the label bound (1741): twenty-four units, whole on the record.
    private static string DlgBoundLabel => new string('y', 24);

    private static string[] DlgBoundLabels =>
        Enumerable.Range(1, 12).Select(_ => DlgBoundLabel).ToArray();

    private static string[] DlgThirteenLabels =>
        Enumerable.Range(1, 13).Select(i => "Button " + i.ToString(CultureInfo.InvariantCulture)).ToArray();

    private static string DlgTwentyFiveLabel => new string('x', 25);

    // A non-empty text at or under this many UTF-8 bytes is recorded whole in
    // hex; a longer one is recorded as its byte count and its SHA-256, so the
    // kilobyte message stays small and the comparison stays exact, as the
    // instant-message recording's limit is.
    private const int DlgMessageHexLimit = 64;

    private static string Tbox1024Text => new string('a', 1024);
    private static string Tbox1025Text => new string('a', 1025);

    // ── The scripts ──────────────────────────────────────────────────────────

    private static string DlgScript(string key, string message, string[] labels, int channel)
        => "default {\n"
           + "    state_entry() {\n"
           + "        llDialog(\"" + key + "\", \"" + message + "\", ["
           + string.Join(", ", labels.Select(label => "\"" + label + "\""))
           + "], " + channel.ToString(CultureInfo.InvariantCulture) + ");\n"
           + "    }\n"
           + "}\n";

    private static string DlgBadKeyScript => DlgScript(DlgBadKey, "The bad key", ["One"], DlgChannel);
    private static string DlgThirteenScript => DlgScript(DlgTarget.ToString(), "Thirteen", DlgThirteenLabels, DlgChannel);
    private static string DlgBlankScript => DlgScript(DlgTarget.ToString(), "A blank one", ["One", ""], DlgChannel);
    private static string DlgTwentyFiveScript => DlgScript(DlgTarget.ToString(), "Twenty-five", [DlgTwentyFiveLabel], DlgChannel);
    private static string DlgAbsentScript => DlgScript(DlgAbsent.ToString(), "Nobody home", ["One"], DlgChannel);
    private static string DlgPresentScript => DlgScript(DlgTarget.ToString(), DlgSendText, ["One", "Two"], DlgChannel);
    private static string DlgBoundScript => DlgScript(DlgTarget.ToString(), DlgBoundText, DlgBoundLabels, DlgChannel);
    private static string DlgEmptyScript => DlgScript(DlgTarget.ToString(), DlgEmptyText, [], DlgChannel);

    private static string TboxScript(string key, string message)
        => "default {\n"
           + "    state_entry() {\n"
           + "        llTextBox(\"" + key + "\", \"" + message + "\", "
           + TboxChannel.ToString(CultureInfo.InvariantCulture) + ");\n"
           + "    }\n"
           + "}\n";

    private static string TboxSendScript => TboxScript(DlgTarget.ToString(), TboxSendText);
    private static string TboxBadKeyScript => TboxScript(DlgBadKey, "The bad key");
    private static string TboxNullScript => TboxScript(DlgZeroKey, "The zero key");
    private static string Tbox1024Script => TboxScript(DlgTarget.ToString(), Tbox1024Text);
    private static string Tbox1025Script => TboxScript(DlgTarget.ToString(), Tbox1025Text);

    private static string LoadUrlScript(string key, string message)
        => "default {\n"
           + "    state_entry() {\n"
           + "        llLoadURL(\"" + key + "\", \"" + message + "\", \"" + UrlTarget + "\");\n"
           + "    }\n"
           + "}\n";

    private static string UrlSendScript => LoadUrlScript(DlgTarget.ToString(), UrlMessage);
    private static string UrlBadKeyScript => LoadUrlScript(DlgBadKey, "The bad key");

    // ── The module and the client recorders ──────────────────────────────────

    /// <summary>One text box the body handed the module: the six-argument
    /// SendTextBoxToUser's fields (IDialogModule.cs 201-202 at Pin10).</summary>
    private sealed record TextBoxSend(UUID Avatar, string Message, int Channel, string Name, UUID ObjectId, UUID OwnerId);

    /// <summary>One URL the body handed the module: SendUrlToUser's fields
    /// (IDialogModule.cs 165-166 at Pin10).</summary>
    private sealed record UrlSend(UUID Avatar, string ObjectName, UUID ObjectId, UUID OwnerId, bool GroupOwned, string Message, string Url);

    /// <summary>One dialog the body sent through the target's client:
    /// SendDialog's nine fields (IClientAPI.cs 1259-1260 at Pin10).</summary>
    private sealed record DialogSend(
        string ObjectName, UUID ObjectId, UUID OwnerId, string OwnerFirstName, string OwnerLastName,
        string Message, UUID Texture, int Channel, string[] Buttons);

    /// <summary>
    /// The scene's IDialogModule for the recording: it takes the two sends the
    /// family's bodies make and throws on every other member, because a body
    /// that reached one of them — the eight-argument SendTextBoxToUser, either
    /// SendDialogToUser, an alert — is not the body under recording, and the
    /// throw stops the run where it happened. The pin's own harness stand-in
    /// (Tests/InWorldz.Phlox.Tests/RecordingDialogs.cs) is a DispatchProxy;
    /// this implements the interface directly, as the instant-message set's
    /// RecordingTransfer does.
    /// </summary>
    private sealed class RecordingDialog : IDialogModule
    {
        private readonly List<TextBoxSend> m_textBoxes = [];
        private readonly List<UrlSend> m_urls = [];

        public IReadOnlyList<TextBoxSend> TextBoxes
        {
            get { lock (m_textBoxes) return m_textBoxes.ToArray(); }
        }

        public IReadOnlyList<UrlSend> Urls
        {
            get { lock (m_urls) return m_urls.ToArray(); }
        }

        public void SendTextBoxToUser(UUID avatarid, string message, int chatChannel,
            string name, UUID objectid, UUID ownerid)
        {
            lock (m_textBoxes)
            {
                m_textBoxes.Add(new TextBoxSend(avatarid, message, chatChannel, name, objectid, ownerid));
            }
        }

        public void SendUrlToUser(UUID avatarID, string objectName, UUID objectID,
            UUID ownerID, bool groupOwned, string message, string url)
        {
            lock (m_urls)
            {
                m_urls.Add(new UrlSend(avatarID, objectName, objectID, ownerID, groupOwned, message, url));
            }
        }

        public void SendTextBoxToUser(UUID avatarid, string message, int chatChannel, string name,
            UUID objectid, string ownerFirstName, string ownerLastName, UUID ownerID)
            => throw Unexpected("the eight-argument SendTextBoxToUser");

        public void SendDialogToUser(UUID avatarID, string objectName, UUID objectID, UUID ownerID,
            string message, UUID textureID, int ch, string[] buttonlabels)
            => throw Unexpected("SendDialogToUser");

        public void SendDialogToUser(UUID avatarID, string objectName, UUID objectID, UUID ownerID,
            string ownerFirstName, string ownerLastName, string message, UUID textureID, int ch,
            string[] buttonlabels)
            => throw Unexpected("the ten-argument SendDialogToUser");

        public void SendAlertToUser(IClientAPI client, string message)
            => throw Unexpected("SendAlertToUser");

        public void SendAlertToUser(IClientAPI client, string message, bool modal)
            => throw Unexpected("SendAlertToUser");

        public void SendAlertToUser(UUID agentID, string message)
            => throw Unexpected("SendAlertToUser");

        public void SendAlertToUser(UUID agentID, string message, bool modal)
            => throw Unexpected("SendAlertToUser");

        public void SendAlertToUser(string firstName, string lastName, string message, bool modal)
            => throw Unexpected("SendAlertToUser");

        public void SendGeneralAlert(string message)
            => throw Unexpected("SendGeneralAlert");

        public void SendNotificationToUsersInRegion(UUID fromAvatarID, string fromAvatarName, string message)
            => throw Unexpected("SendNotificationToUsersInRegion");

        private static InvalidOperationException Unexpected(string what)
            => new("the body reached " + what + ", which no llDialog, llTextBox or llLoadURL path calls");
    }

    /// <summary>
    /// The seated target's client for the recording: it takes the SendDialog
    /// the llDialog body makes through IClientAPI and keeps all nine fields.
    /// The capture is an explicit interface implementation because the body
    /// calls through the interface, as the pin's own DialogClient stand-in
    /// (HalcyonChecksTests.cs 302-308) has it.
    /// </summary>
    private sealed class DialogClient : TestClient, IClientAPI
    {
        private readonly List<DialogSend> m_dialogs = [];

        public DialogClient(AgentCircuitData a, Scene s) : base(a, s) { }

        void IClientAPI.SendDialog(string objectname, UUID objectID, UUID ownerID,
            string ownerFirstName, string ownerLastName, string msg, UUID textureID, int ch,
            string[] buttonlabels)
        {
            lock (m_dialogs)
            {
                m_dialogs.Add(new DialogSend(objectname, objectID, ownerID, ownerFirstName,
                    ownerLastName, msg, textureID, ch, (string[])buttonlabels.Clone()));
            }
        }

        public IReadOnlyList<DialogSend> Sent
        {
            get { lock (m_dialogs) return m_dialogs.ToArray(); }
        }
    }

    // ── The rig ──────────────────────────────────────────────────────────────

    /// <summary>One group of sections' harness: the module when the group
    /// installs one, the part every section rezzes into, and the seated
    /// presences the group's sections need.</summary>
    private sealed class DlgRig : IDisposable
    {
        private readonly SchedulerHarness m_harness;

        public DlgRig(SchedulerHarness harness, RecordingDialog? module, SceneObjectPart part,
            DialogClient? target, bool seatOwner)
        {
            m_harness = harness;
            Harness = harness;
            Module = module;
            Part = part;
            Target = target;
            SeatOwner = seatOwner;
        }

        public SchedulerHarness Harness { get; }
        public RecordingDialog? Module { get; }
        public SceneObjectPart Part { get; }
        public DialogClient? Target { get; }
        public bool SeatOwner { get; }

        public void Dispose() => m_harness.Dispose();
    }

    /// <summary>
    /// A harness for one group of sections: the chat throttle off, so a
    /// refusal leaves no pause (the pin's ChatSleep 15 ms is P4.23's), the
    /// dialog module when the group installs one and a Requires that none is
    /// installed when it does not, the one part every section rezzes into,
    /// and the seated presences. Each group builds its own, because
    /// SceneBase.RegisterModuleInterface (SceneBase.cs 407-419) keeps the
    /// first registration and replaces none, and the presences differ.
    /// </summary>
    private static DlgRig DlgRigCreate(bool yengine, bool withModule, bool seatTarget, bool seatOwner)
    {
        var harness = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"),
            withYEngine: yengine);
        RequireEngines(harness, yengine);
        Require(harness.Engine.Name == "InWorldz.Phlox", "the engine is " + harness.Engine.Name);

        Require(
            harness.Scene.RequestModuleInterface<IDialogModule>() is null,
            "the scene already carries a dialog module, so the section cannot say which side of the lookup it ran on");
        RecordingDialog? module = null;
        if (withModule)
        {
            module = new RecordingDialog();
            harness.Scene.RegisterModuleInterface<IDialogModule>(module);
            Require(
                harness.Scene.RequestModuleInterface<IDialogModule>() is not null,
                "the dialog module did not register, so the section would record the no-module path");
        }

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = DlgPrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        harness.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        Require(
            part.UUID == Source && part.OwnerID == Owner && part.Name == DlgPrimName
                && SamePosition(part.AbsolutePosition, PrimAt),
            "the part is not what the recording says it is: " + part.AbsolutePosition);

        DialogClient? target = null;
        if (seatTarget)
        {
            var acd = SceneHelpers.GenerateAgentData(DlgTarget);
            target = new DialogClient(acd, harness.Scene);
            SceneHelpers.AddScenePresence(harness.Scene, target, acd);
            ScenePresence sp = harness.Scene.GetScenePresence(DlgTarget);
            Require(
                sp is not null && !sp.IsChildAgent && ReferenceEquals(sp.ControllingClient, target),
                "the target did not seat as a root agent behind the recording's client");
        }
        if (seatOwner)
        {
            SceneHelpers.AddScenePresence(harness.Scene, Owner);
            Require(
                harness.Scene.GetScenePresence(Owner) is not null,
                "the owner presence did not seat");
        }
        return new DlgRig(harness, module, part, target, seatOwner);
    }

    // ── The recording ────────────────────────────────────────────────────────

    private static string RunDialog(string revision, bool yengine)
    {
        // The frozen clock the wake is read against, as the instant-message
        // recording runs it: NextWakeup minus the clock is the wake, never a
        // raw value.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        var sb = new StringBuilder();
        try
        {
            Line(sb, "pin " + revision);

            // The refusals and the absent avatar: no module, no presences.
            using (var rig = DlgRigCreate(yengine, withModule: false, seatTarget: false, seatOwner: false))
            {
                DlgSection(sb, rig, "dialog-bad-key", DlgBadKeyScript, null, null, DlgKeyShout);
                DlgSection(sb, rig, "dialog-13-buttons", DlgThirteenScript, null, null, DlgManyShout);
                DlgSection(sb, rig, "dialog-blank-label", DlgBlankScript, null, null, DlgBlankShout);
                DlgSection(sb, rig, "dialog-25-label", DlgTwentyFiveScript, null, null, DlgLongShout);
                DlgSection(sb, rig, "dialog-absent-avatar", DlgAbsentScript, null, null, null);
            }

            // The two inline sends: the target and the owner seated, so the
            // body runs without the service and the owner names read from the
            // owner's presence.
            using (var rig = DlgRigCreate(yengine, withModule: true, seatTarget: true, seatOwner: true))
            {
                DlgSection(sb, rig, "dialog-present", DlgPresentScript, ["One", "Two"], DlgSendText, null);
                DlgSection(sb, rig, "dialog-bound", DlgBoundScript, DlgBoundLabels, DlgBoundText, null);
            }

            // The deferred send: the target seated and the owner not, so
            // NeedsService defers the call and the body's null account answers
            // the empty owner names.
            using (var rig = DlgRigCreate(yengine, withModule: true, seatTarget: true, seatOwner: false))
            {
                DlgSection(sb, rig, "dialog-empty-list", DlgEmptyScript, ["OK"], DlgEmptyText, null);
            }

            // The module sections: the text boxes and the URLs, no presences —
            // neither body reads one.
            using (var rig = DlgRigCreate(yengine, withModule: true, seatTarget: false, seatOwner: false))
            {
                TboxSection(sb, rig, "textbox-send", TboxSendScript, true, 1, TboxSendText, null);
                TboxSection(sb, rig, "textbox-bad-key", TboxBadKeyScript, false, 0, null, DlgKeyShout);
                TboxSection(sb, rig, "textbox-null-key", TboxNullScript, true, 0, null, null);
                TboxSection(sb, rig, "textbox-1024", Tbox1024Script, true, 1, Tbox1024Text, null);
                TboxSection(sb, rig, "textbox-1025", Tbox1025Script, true, 1, Tbox1024Text, null);
                UrlSection(sb, rig, "loadurl-send", UrlSendScript, 1, UrlMessage);
                UrlSection(sb, rig, "loadurl-bad-key", UrlBadKeyScript, 0, null);
            }

            // The no-module sections: the bad-key text box shouts nothing,
            // which is the module gate's place ahead of the key parse
            // (1778-1780), and the URL sleeps its 100 ms without sending.
            using (var rig = DlgRigCreate(yengine, withModule: false, seatTarget: false, seatOwner: false))
            {
                TboxSection(sb, rig, "textbox-no-module", TboxBadKeyScript, false, 0, null, null);
                UrlSection(sb, rig, "loadurl-no-module", UrlSendScript, 0, null);
            }
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }

        return sb.ToString();
    }

    /// <summary>
    /// One llDialog section: the run, the pump to the state the plan's case
    /// leaves, the delta of the target's captured dialogs and of the run's
    /// said lines, every field of the one dialog Required against the scene's
    /// own values, and the recording. The run fails loudly unless the section
    /// is what the plan says it is, so a send where a refusal belongs — or the
    /// reverse, or a wrong shout text — stops the recording.
    /// </summary>
    /// <param name="expectedLabels">
    /// The buttons the body must send, and null on a section that sends none.
    /// </param>
    /// <param name="expectedShout">
    /// The exact DEBUG_CHANNEL text the refusal shouts, and null on a section
    /// that shouts nothing.
    /// </param>
    private static void DlgSection(
        StringBuilder sb,
        DlgRig rig,
        string name,
        string script,
        string[]? expectedLabels,
        string? expectedMessage,
        string? expectedShout)
    {
        bool sends = expectedLabels is not null;
        int dialogsBefore = rig.Target?.Sent.Count ?? 0;
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        if (sends)
        {
            // The send path parks the script in its 1 s; the deferred
            // empty-list section's body runs on the service lane and parks
            // there the same, so the pump waits on the run state either way.
            Require(
                tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
                "llDialog never slept in the " + name + " section: " + h.Diagnose(item));
        }
        else
        {
            Require(
                tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.RunStateOf(item) == "Waiting", Cap),
                "the " + name + " section left the script neither asleep nor Waiting: " + h.Diagnose(item));
        }
        // A fixed window after it, so a send that the engine's async lane lands
        // late — the deferred body's, above all — is still counted.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = DlgSleepRead(h, item);
        Require(state == (sends ? "Sleeping" : "Waiting"),
            $"the {name} section left the script {state}, not {(sends ? "Sleeping" : "Waiting")}");
        Require(wake == (sends ? "1000" : "none"),
            $"the {name} section left wake {wake}, not {(sends ? "1000" : "none")}");

        int dialogs = (rig.Target?.Sent.Count ?? 0) - dialogsBefore;
        Require(dialogs == (sends ? 1 : 0),
            $"the {name} section sent {dialogs} dialogs, not {(sends ? 1 : 0)}");

        (int Channel, string Message)[] said = rig.Harness.SaidOn.Skip(saidBefore).ToArray();
        Require(said.Length == (expectedShout is null ? 0 : 1),
            $"the {name} section said {said.Length} lines, not {(expectedShout is null ? 0 : 1)}");
        if (expectedShout is not null)
        {
            Require(said[0].Channel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL,
                $"the {name} section's shout is on channel {said[0].Channel}, not DEBUG_CHANNEL");
            Require(said[0].Message == expectedShout,
                $"the {name} section's shout is \"{said[0].Message}\", not \"{expectedShout}\"");
        }

        Line(sb, "section " + name);
        DlgSceneLine(sb, rig);
        Line(sb, "module " + (rig.Module is null ? "no" : "yes"));
        Line(sb, "target " + (rig.Target is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends " + dialogs.ToString(CultureInfo.InvariantCulture));
        if (dialogs == 1)
        {
            Require(expectedMessage is not null, $"the {name} section sends and names no message text");
            DialogSend send = rig.Target!.Sent[dialogsBefore];
            string first = rig.SeatOwner ? DlgFirstName : string.Empty;
            string last = rig.SeatOwner ? DlgLastName : string.Empty;
            Require(send.ObjectName == rig.Part.Name,
                $"the {name} section's object-name is {send.ObjectName}, not the prim's");
            Require(send.ObjectId == rig.Part.UUID,
                $"the {name} section's object-id is {send.ObjectId}, not the prim's");
            Require(send.OwnerId == rig.Part.OwnerID,
                $"the {name} section's owner-id is {send.OwnerId}, not the part's owner");
            Require(send.OwnerFirstName == first,
                $"the {name} section's owner-first is \"{send.OwnerFirstName}\", not \"{first}\"");
            Require(send.OwnerLastName == last,
                $"the {name} section's owner-last is \"{send.OwnerLastName}\", not \"{last}\"");
            Require(send.Message == expectedMessage,
                $"the {name} section's message is {send.Message}, not the script's own");
            Require(send.Texture == UUID.Zero,
                $"the {name} section's texture is {send.Texture}, not the body's UUID.Zero");
            Require(send.Channel == DlgChannel,
                $"the {name} section's channel is {send.Channel}, not the script's");
            Require(send.Buttons.SequenceEqual(expectedLabels!),
                $"the {name} section's buttons are [{string.Join(", ", send.Buttons)}], not the script's own");
            DlgDialogLines(sb, send);
        }
        else
        {
            Require(expectedMessage is null, $"the {name} section sends nothing and names a message text");
        }
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel.ToString(CultureInfo.InvariantCulture) + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// One llTextBox section. The module's captures and the run's said lines
    /// count by delta, the rig carrying the group's sections; the send fields
    /// are Required against the scene's own values, and the message against
    /// the cut's output where the section is one of the two over-cap cases.
    /// </summary>
    /// <param name="sleeps">
    /// Whether the section leaves the script parked: the send, the zero key
    /// and the two cut sections take their 1 s, and the bad key and the
    /// no-module section take nothing.
    /// </param>
    private static void TboxSection(
        StringBuilder sb,
        DlgRig rig,
        string name,
        string script,
        bool sleeps,
        int expectedSends,
        string? expectedMessage,
        string? expectedShout)
    {
        int boxesBefore = rig.Module?.TextBoxes.Count ?? 0;
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        if (sleeps)
        {
            Require(
                tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
                "llTextBox never slept in the " + name + " section: " + h.Diagnose(item));
        }
        else
        {
            Require(
                tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.RunStateOf(item) == "Waiting", Cap),
                "the " + name + " section left the script neither asleep nor Waiting: " + h.Diagnose(item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = DlgSleepRead(h, item);
        Require(state == (sleeps ? "Sleeping" : "Waiting"),
            $"the {name} section left the script {state}, not {(sleeps ? "Sleeping" : "Waiting")}");
        Require(wake == (sleeps ? "1000" : "none"),
            $"the {name} section left wake {wake}, not {(sleeps ? "1000" : "none")}");

        int boxes = (rig.Module?.TextBoxes.Count ?? 0) - boxesBefore;
        Require(boxes == expectedSends, $"the {name} section sent {boxes} text boxes, not {expectedSends}");
        if (boxes == 1)
        {
            Require(expectedMessage is not null, $"the {name} section sends and names no message text");
            TextBoxSend box = rig.Module!.TextBoxes[boxesBefore];
            Require(box.Avatar == DlgTarget, $"the {name} section's avatar is {box.Avatar}, not the key the script named");
            Require(box.Message == expectedMessage,
                $"the {name} section's message is {box.Message.Length} characters and not the {expectedMessage!.Length} the cut leaves");
            Require(box.Channel == TboxChannel, $"the {name} section's channel is {box.Channel}, not the script's");
            Require(box.Name == rig.Part.Name, $"the {name} section's name is {box.Name}, not the prim's");
            Require(box.ObjectId == rig.Part.UUID, $"the {name} section's object-id is {box.ObjectId}, not the prim's");
            Require(box.OwnerId == rig.Part.OwnerID, $"the {name} section's owner-id is {box.OwnerId}, not the part's owner");
        }
        else
        {
            Require(expectedMessage is null, $"the {name} section sends nothing and names a message text");
        }

        (int Channel, string Message)[] said = rig.Harness.SaidOn.Skip(saidBefore).ToArray();
        Require(said.Length == (expectedShout is null ? 0 : 1),
            $"the {name} section said {said.Length} lines, not {(expectedShout is null ? 0 : 1)}");
        if (expectedShout is not null)
        {
            Require(said[0].Channel == global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL,
                $"the {name} section's shout is on channel {said[0].Channel}, not DEBUG_CHANNEL");
            Require(said[0].Message == expectedShout,
                $"the {name} section's shout is \"{said[0].Message}\", not \"{expectedShout}\"");
        }

        Line(sb, "section " + name);
        DlgSceneLine(sb, rig);
        Line(sb, "module " + (rig.Module is null ? "no" : "yes"));
        Line(sb, "target " + (rig.Target is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends " + boxes.ToString(CultureInfo.InvariantCulture));
        if (boxes == 1)
        {
            TextBoxSend box = rig.Module!.TextBoxes[boxesBefore];
            Line(sb, "tbox avatar " + box.Avatar);
            TboxMessageLines(sb, box.Message ?? string.Empty);
            Line(sb, "tbox channel " + box.Channel.ToString(CultureInfo.InvariantCulture));
            Line(sb, "tbox name " + Hex(Encoding.UTF8.GetBytes(box.Name ?? string.Empty)));
            Line(sb, "tbox object-id " + box.ObjectId);
            Line(sb, "tbox owner-id " + box.OwnerId);
        }
        foreach (var (channel, message) in said)
        {
            Line(sb, "said " + channel.ToString(CultureInfo.InvariantCulture) + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// One llLoadURL section. The 100 ms runs on every path, so every section
    /// parks and the pump waits on the sleep; the send fields are Required
    /// against the scene's own values, and no path shouts.
    /// </summary>
    private static void UrlSection(
        StringBuilder sb,
        DlgRig rig,
        string name,
        string script,
        int expectedSends,
        string? expectedMessage)
    {
        int urlsBefore = rig.Module?.Urls.Count ?? 0;
        int saidBefore = rig.Harness.SaidOn.Count;

        SchedulerHarness h = rig.Harness;
        UUID item = h.RezScriptInto(rig.Part, script);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap),
            "llLoadURL never slept in the " + name + " section: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));

        (string wake, string state) = DlgSleepRead(h, item);
        Require(state == "Sleeping", $"the {name} section left the script {state}, not Sleeping");
        Require(wake == "100", $"the {name} section left wake {wake}, not 100");

        int urls = (rig.Module?.Urls.Count ?? 0) - urlsBefore;
        Require(urls == expectedSends, $"the {name} section sent {urls} URLs, not {expectedSends}");
        if (urls == 1)
        {
            Require(expectedMessage is not null, $"the {name} section sends and names no message text");
            UrlSend url = rig.Module!.Urls[urlsBefore];
            Require(url.Avatar == DlgTarget, $"the {name} section's avatar is {url.Avatar}, not the key the script named");
            Require(url.ObjectName == rig.Part.Name, $"the {name} section's object-name is {url.ObjectName}, not the prim's");
            Require(url.ObjectId == rig.Part.UUID, $"the {name} section's object-id is {url.ObjectId}, not the prim's");
            Require(url.OwnerId == rig.Part.OwnerID, $"the {name} section's owner-id is {url.OwnerId}, not the part's owner");
            Require(!url.GroupOwned, $"the {name} section's group-owned is set, and the body passes false");
            Require(url.Message == expectedMessage, $"the {name} section's message is {url.Message}, not the script's own");
            Require(url.Url == UrlTarget, $"the {name} section's url is {url.Url}, not the script's own");
        }
        else
        {
            Require(expectedMessage is null, $"the {name} section sends nothing and names a message text");
        }

        int saidCount = rig.Harness.SaidOn.Count - saidBefore;
        Require(saidCount == 0, $"the {name} section said {saidCount} lines, and llLoadURL shouts on none");

        Line(sb, "section " + name);
        DlgSceneLine(sb, rig);
        Line(sb, "module " + (rig.Module is null ? "no" : "yes"));
        Line(sb, "target " + (rig.Target is null ? "no" : "yes"));
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sends " + urls.ToString(CultureInfo.InvariantCulture));
        if (urls == 1)
        {
            UrlSend url = rig.Module!.Urls[urlsBefore];
            Line(sb, "url avatar " + url.Avatar);
            Line(sb, "url object-name " + Hex(Encoding.UTF8.GetBytes(url.ObjectName ?? string.Empty)));
            Line(sb, "url object-id " + url.ObjectId);
            Line(sb, "url owner-id " + url.OwnerId);
            Line(sb, "url group-owned " + (url.GroupOwned ? "true" : "false"));
            TboxMessageLines(sb, url.Message ?? string.Empty, "url message");
            Line(sb, "url url " + Hex(Encoding.UTF8.GetBytes(url.Url ?? string.Empty)));
        }
        Line(sb, "wake " + wake);
        Line(sb, "run-state " + state);
        Line(sb, "queue " + tap.Queue().Count.ToString(CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// The scene's own values one section ran against, read from the run rather
    /// than written down: the prim, its owner, its name and its position, the
    /// four the send fields copy.
    /// </summary>
    private static void DlgSceneLine(StringBuilder sb, DlgRig rig)
    {
        Line(sb, "scene prim " + rig.Part.UUID
             + " owner " + rig.Part.OwnerID
             + " name " + Hex(Encoding.UTF8.GetBytes(rig.Part.Name ?? string.Empty))
             + " at " + V(rig.Part.AbsolutePosition));
    }

    /// <summary>One captured dialog, every field the body sent, each one
    /// Required before this runs.</summary>
    private static void DlgDialogLines(StringBuilder sb, DialogSend send)
    {
        Line(sb, "dlg object-name " + Hex(Encoding.UTF8.GetBytes(send.ObjectName ?? string.Empty)));
        Line(sb, "dlg object-id " + send.ObjectId);
        Line(sb, "dlg owner-id " + send.OwnerId);
        Line(sb, "dlg owner-first " + Hex(Encoding.UTF8.GetBytes(send.OwnerFirstName ?? string.Empty)));
        Line(sb, "dlg owner-last " + Hex(Encoding.UTF8.GetBytes(send.OwnerLastName ?? string.Empty)));
        TboxMessageLines(sb, send.Message ?? string.Empty, "dlg message");
        Line(sb, "dlg texture " + send.Texture);
        Line(sb, "dlg channel " + send.Channel.ToString(CultureInfo.InvariantCulture));
        Line(sb, "dlg buttons " + send.Buttons.Length.ToString(CultureInfo.InvariantCulture));
        for (int i = 0; i < send.Buttons.Length; i++)
        {
            Line(sb, "dlg button " + i.ToString(CultureInfo.InvariantCulture)
                 + " " + Hex(Encoding.UTF8.GetBytes(send.Buttons[i])));
        }
    }

    /// <summary>
    /// A message's text under the recording's prefix: whole in hex under the
    /// limit, and as a byte count and a SHA-256 above it or empty, as the
    /// instant-message recording's own form is — so the cut sections stay
    /// exact without a kilobyte of hex on the record.
    /// </summary>
    private static void TboxMessageLines(StringBuilder sb, string message, string? prefix = null)
    {
        prefix ??= "tbox message";
        byte[] bytes = Encoding.UTF8.GetBytes(message);
        if (bytes.Length > 0 && bytes.Length <= DlgMessageHexLimit)
        {
            Line(sb, prefix + " " + Hex(bytes));
            return;
        }
        Line(sb, prefix + "-bytes " + bytes.Length.ToString(CultureInfo.InvariantCulture));
        Line(sb, prefix + "-sha " + Hex(SHA256.HashData(bytes)));
    }

    /// <summary>
    /// The script's wake and run state, as the instant-message recording reads
    /// them: the wake is NextWakeup over the frozen clock, never a raw value,
    /// and "none" is the state that is not Sleeping.
    /// </summary>
    private static (string Wake, string State) DlgSleepRead(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        if (state != "Sleeping") return ("none", state);
        var rs = (RuntimeState)h.StateOf(item)!;
        return ((rs.NextWakeup - InWorldz.Phlox.Util.Clock.Now).ToString(CultureInfo.InvariantCulture), state);
    }
}