// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// phlox-envelope.txt: P4.15's recording of the Phlox carried-state envelope (Q252).
// The row refuses the `<State Engine="InWorldz.Phlox" Version="1">` protobuf
// envelope a C# Phlox region writes around a script's state; this run is the
// pin's own writer for that envelope, so the fixture carries the shape and the
// bytes the pin really produces and the Rust side refuses.
//
// The run rezzes one script on the harness's Phlox engine, lets it reach the
// idle point a carried capture is taken at (state_entry done, RunState
// Waiting, nothing queued), and asks the engine for the state exactly as a
// serialization does: `PhloxEngine.GetXMLState` (PhloxEngine.cs 1665-1689),
// whose answer is `CarriedStateXml` over the captured protobuf — the envelope
// shape below is the pin's own, attributes and `<ScriptState>` child included.
// The recording's first three lines are the pin and the SHA-256 of the script;
// the one `section envelope` then carries, keyword, tab and tab-separated
// fields:
//
//   item, asset                the run's own ends: the item and asset the
//                              script was rezzed under, pinned so the recording
//                              reproduces
//   engine, envelope-uuid,
//   envelope-asset, version,
//   child                      the real envelope's own shape, read off
//                              GetXMLState's answer: the Engine attribute
//                              (PhloxEngineHeader.PhloxName,
//                              PhloxEngineHeader.cs 69), the UUID and Asset
//                              attributes, the Version attribute
//                              (CarriedStateVersion, "1"), and the one child
//                              element's name
//   blob-decodes                the `<ScriptState>` base64 decodes to a
//                              non-empty blob that the pin's own serializer
//                              reads back as a SerializedRuntimeState
//                              (StateManager.CaptureBlob's wire form)
//   runstate, enabled,
//   globals, start-parameter,
//   timer-interval             the decoded state's own stable fields: the run
//                              state the capture was taken at, the enabled
//                              flag, the global count the script declares, and
//                              the two the script never touches
//   envelope                   the fixture's envelope: the pin's
//                              `CarriedStateXml` over the captured state with
//                              the wall-clock fields pinned (below), on one
//                              line
//   document                   the SHA-256 of that envelope line, so the Rust
//                              side can prove it extracted the line whole
//
// The fixture's blob is the run's real capture re-encoded by the pin's own
// serializer (protobuf-net, the same one StateManager.Capture uses) with the
// four fields the capture carries that move between runs pinned: the three
// DateTimes (StateCapturedOn, NextWakeup, TimerLastScheduledOn —
// SerializedRuntimeState.cs 228, 236-237) and TotalRuntime (the computed
// runtime at the capture, RuntimeState.cs 296-301). Everything else is the
// captured state's own. The pin carries no other run-varying field for an idle
// script: the permission fields are their fresh defaults (RuntimeState.cs
// 430-432), the listens and attribute dictionaries are empty for a script with
// no llListen, and BytecodeIdentity is a SHA-256 over the bytecode (
// CompiledScript.cs 45-53), the same for every compile of the same source.
// Ferroan refuses the envelope on its Engine attribute and never decodes the
// blob, so the pinned fields carry no meaning the refusal reads; they are
// pinned so the fixture regenerates byte for byte, which is what makes the
// envelope itself — the pin's writer's output — comparable across runs. The
// real envelope's shape is recorded above from the live answer, and the run
// requires the fixture's envelope to carry the same attributes as it.
//
// The script is rezzed under a pinned item and asset id no other set of this
// tool pins (the harness's asset service is shared by every run of one
// process), says one line in state_entry and declares no other handler, so
// the capture is taken at the idle point with an empty queue.

namespace Ferroan.ScriptOracle;

using InWorldz.Phlox.Serialization;

internal static partial class Program
{
    private sealed class PhloxEnvelopeSet : RecordingSet
    {
        public override string Name => "phlox-envelope";

        // The yengine flag does not reach this set: the run is Phlox's own
        // writer, so its files are the same under --yengine as without.
        public override string Record(string revision, bool yengine) => RunPhloxEnvelope(revision);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("phlox-envelope.lsl", PhloxEnvelopeScript) };
    }

    // The run's item and asset, pinned so the envelope and the recording
    // reproduce. No other set of this tool may pin one of them.
    private static readonly UUID EnvelopeItem = new("00000000-0000-0000-0000-00000000c251");
    private static readonly UUID EnvelopeAsset = new("00000000-0000-0000-0000-00000000c252");

    /// <summary>
    /// The run's script: two globals set in state_entry and one say, no other
    /// handler — the idle point the capture is taken at, with an empty queue,
    /// is the shape a carried state is captured in.
    /// </summary>
    private const string PhloxEnvelopeScript =
        "integer gi;\n"
        + "string gs;\n"
        + "\n"
        + "default\n"
        + "{\n"
        + "    state_entry()\n"
        + "    {\n"
        + "        gi = 42;\n"
        + "        gs = \"hello\";\n"
        + "        llSay(0, \"entry\");\n"
        + "    }\n"
        + "}\n";

    /// <summary>P4.15's recording: the pin's envelope writer over the pin's
    /// captured state, with the run-varying fields pinned.</summary>
    private static string RunPhloxEnvelope(string revision)
    {
        using var h = new SchedulerHarness();

        h.RezScript(PhloxEnvelopeScript, EnvelopeAsset, EnvelopeItem);
        Require(
            h.PumpUntil(() => h.Said.Contains("entry"), Cap),
            "the envelope script never finished state_entry: " + h.Diagnose(EnvelopeItem));
        Require(
            h.PumpUntil(() => h.RunStateOf(EnvelopeItem) == "Waiting", Cap),
            "the envelope script never went idle: " + h.Diagnose(EnvelopeItem));

        // The pin's own writer: the answer a serialization of the object
        // carries, GetXMLState over the loaded script.
        string xml = h.Engine.GetXMLState(EnvelopeItem);
        Require(!string.IsNullOrEmpty(xml), "GetXMLState answered empty for the loaded script");
        var doc = new System.Xml.XmlDocument();
        doc.LoadXml(xml);
        System.Xml.XmlElement state = doc.DocumentElement!;
        Require(state is not null && state.Name == "State", "the envelope's root is not <State>");
        Require(
            state.GetAttribute("Engine") == "InWorldz.Phlox",
            "the envelope's Engine attribute is " + state.GetAttribute("Engine"));
        Require(
            state.GetAttribute("UUID") == EnvelopeItem.ToString(),
            "the envelope's UUID attribute is " + state.GetAttribute("UUID"));
        Require(
            state.GetAttribute("Asset") == EnvelopeAsset.ToString(),
            "the envelope's Asset attribute is " + state.GetAttribute("Asset"));
        Require(
            state.GetAttribute("Version") == "1",
            "the envelope's Version attribute is " + state.GetAttribute("Version"));
        System.Xml.XmlElement data = state["ScriptState"]!;
        Require(data is not null, "the envelope carries no <ScriptState> child");
        byte[] blob = Convert.FromBase64String(data.InnerText);
        Require(blob.Length > 0, "the envelope's blob is empty");

        // The blob is the captured runtime state, read with the pin's own
        // serializer — the wire form StateManager.CaptureBlob writes.
        SerializedRuntimeState captured = Deserialize(blob);
        Require(
            captured.RunState == RuntimeState.Status.Waiting,
            "the captured state's run state is " + captured.RunState + ", not the idle Waiting");
        Require(captured.Enabled, "the captured state is not enabled");
        Require(
            captured.Globals is not null && captured.Globals.Length == 2,
            "the captured state carries " + (captured.Globals?.Length ?? -1)
                + " globals, not the script's two");

        // The fixture's envelope: the same writer over the captured state with
        // the four run-varying fields pinned, so the fixture regenerates byte
        // for byte. The pinned literals keep the captured values' own Kind, so
        // the serializer sees what it always sees and the date itself never
        // moves between runs.
        captured.StateCapturedOn = Pinned(captured.StateCapturedOn);
        captured.NextWakeup = Pinned(captured.NextWakeup);
        captured.TimerLastScheduledOn = Pinned(captured.TimerLastScheduledOn);
        captured.TotalRuntime = PinnedTotalRuntime;
        byte[] pinnedBlob = Serialize(captured);
        SerializedRuntimeState roundTrip = Deserialize(pinnedBlob);
        Require(
            roundTrip.RunState == captured.RunState
                && roundTrip.Enabled == captured.Enabled
                && roundTrip.Globals is not null
                && roundTrip.Globals.Length == captured.Globals!.Length,
            "the pinned blob does not decode back to the captured state");
        string envelope = PhloxEngine.CarriedStateXml(EnvelopeItem, EnvelopeAsset, pinnedBlob);
        Require(
            envelope.IndexOf('\n') < 0 && envelope.IndexOf('\r') < 0 && envelope.IndexOf('\t') < 0,
            "the fixture's envelope is not one line");
        var fixedDoc = new System.Xml.XmlDocument();
        fixedDoc.LoadXml(envelope);
        System.Xml.XmlElement fixedState = fixedDoc.DocumentElement!;
        Require(
            fixedState is not null
                && fixedState.Name == "State"
                && fixedState.GetAttribute("Engine") == state.GetAttribute("Engine")
                && fixedState.GetAttribute("UUID") == state.GetAttribute("UUID")
                && fixedState.GetAttribute("Asset") == state.GetAttribute("Asset")
                && fixedState.GetAttribute("Version") == state.GetAttribute("Version")
                && fixedState["ScriptState"] is not null,
            "the fixture's envelope does not carry the real one's shape");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PhloxEnvelopeScript))));
        Line(sb, "section envelope");
        Line(sb, "item\t" + EnvelopeItem);
        Line(sb, "asset\t" + EnvelopeAsset);
        Line(sb, "engine\t" + state.GetAttribute("Engine"));
        Line(sb, "envelope-uuid\t" + state.GetAttribute("UUID"));
        Line(sb, "envelope-asset\t" + state.GetAttribute("Asset"));
        Line(sb, "version\t" + state.GetAttribute("Version"));
        Line(sb, "child\tScriptState");
        Line(sb, "blob-decodes\ttrue");
        Line(sb, "runstate\t" + captured.RunState);
        Line(sb, "enabled\t" + (captured.Enabled ? "true" : "false"));
        Line(sb, "globals\t" + captured.Globals!.Length.ToString(CultureInfo.InvariantCulture));
        Line(sb, "start-parameter\t" + captured.StartParameter.ToString(CultureInfo.InvariantCulture));
        Line(sb, "timer-interval\t" + captured.TimerInterval.ToString(CultureInfo.InvariantCulture));
        Line(sb, "envelope\t" + envelope);
        Line(sb, "document\t" + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(envelope))));
        return sb.ToString();
    }

    /// <summary>The pinned total runtime: a fixed reading in place of the
    /// capture's computed one (RuntimeState.cs 296-301).</summary>
    private const float PinnedTotalRuntime = 0.25f;

    /// <summary>A captured wall-clock field's fixed stand-in, keeping the
    /// captured value's own kind so the serializer sees what it always sees;
    /// the date itself never moves between runs.</summary>
    private static DateTime Pinned(DateTime real) => new(2026, 1, 2, 3, 4, 5, real.Kind);

    /// <summary>The pin's own serializer, the one StateManager.Capture and
    /// StateManager.Decode run.</summary>
    private static SerializedRuntimeState Deserialize(byte[] blob)
    {
        using var ms = new MemoryStream(blob);
        return ProtoBuf.Serializer.Deserialize<SerializedRuntimeState>(ms);
    }

    private static byte[] Serialize(SerializedRuntimeState state)
    {
        using var ms = new MemoryStream();
        ProtoBuf.Serializer.Serialize(ms, state);
        return ms.ToArray();
    }
}