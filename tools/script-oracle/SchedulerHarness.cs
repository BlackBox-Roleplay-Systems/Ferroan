// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The harness the recording sets build, with the worker's own saved state (Q853's
// review: a private state directory for each worker, and no shared deletion any
// more).
//
// The pin's `SchedulerHarness` is `public sealed` (`SchedulerHarness.cs` 32), so
// this is a wrapper by composition and not a subclass: it holds an inner pin
// harness and forwards the public surface, and the one thing it changes is the
// config it hands the constructor. The pin builds its config and calls the set's
// `configure` hook before the engine reads it (72-79); this passes a hook of its
// own first, which points `ScriptEnginesPath` at `WorkerState.Folder` — the
// child's own folder under the run root — and then the site's hook, so a set that
// points its engine elsewhere keeps precedence (`Sets/OsslLinkInventory.cs` does,
// for its three sections).
//
// The type keeps the pin's name and sits in the tool's own namespace on purpose:
// name resolution gives the file's own namespace precedence over the
// `global using InWorldz.Phlox.Tests` (`GlobalUsings.cs` 14), so the 199 bare
// `new SchedulerHarness(...)` sites and every `SchedulerHarness` type reference
// in the sets and helpers bind here without an edit, exactly as the pin met the
// same problem for its bytecode seam with a stack walk that asked no construction
// site to change (`SchedulerHarness.cs` 214-231).
//
// That walk stays correct through the wrapper: it names `typeof(SchedulerHarness)`
// from the pin's own file, which binds to the pin's class and the tool's assembly
// either way, and it keeps the outermost qualifying frame, so the frames between
// are the pin's constructor (skipped as its own type) and this wrapper's
// constructor (qualifying, but inner to the set's `Record` frame in `Program`,
// which wins as the outermost). The bytecode folder a set gets is the one it got
// before.

namespace Ferroan.ScriptOracle;

/// <summary>
/// A drop-in stand-in for the pin's sealed test harness: the same public surface,
/// built with this worker's own saved-state folder. See the file comment for why
/// it is a wrapper and not a subclass.
/// </summary>
internal sealed class SchedulerHarness : IDisposable
{
    /// <summary>The pin's loader-owned shared bytecode folder, forwarded as-is.</summary>
    public const string ProductionBytecodeDir = global::InWorldz.Phlox.Tests.SchedulerHarness.ProductionBytecodeDir;

    private readonly global::InWorldz.Phlox.Tests.SchedulerHarness m_inner;

    /// <summary>
    /// This engine's posts against this engine's observations, shared by every
    /// <see cref="EventTap" /> built on it (Q853's FIX). One ledger per engine and not
    /// per tap, because both halves of the comparison are engine-wide: the hook that
    /// missed a post cannot know which item it was for, and a group pump builds several
    /// taps on one engine that would otherwise count the same post several times.
    /// </summary>
    public TapLedger Ledger { get; } = new();

    public SchedulerHarness(Action<IConfigSource> configure = null, bool withYEngine = false, string bytecodeDir = null,
        bool keepMasterThread = false)
    {
        // The worker's state folder first and the site's own hook second, so a set
        // that points its engine elsewhere keeps precedence. The parameter names and
        // defaults match the pin's exactly: sites pass `bytecodeDir:` by name
        // (`Sets/OsslLinkInventory.cs` 662, 689, 726) and the rest positionally.
        m_inner = new global::InWorldz.Phlox.Tests.SchedulerHarness(cfg =>
        {
            WorkerState.Configure(cfg);
            configure?.Invoke(cfg);
        }, withYEngine, bytecodeDir, keepMasterThread);
    }

    public TestScene Scene => m_inner.Scene;

    public PhloxEngine Engine => m_inner.Engine;

    public SceneObjectPart Prim => m_inner.Prim;

    public OpenSim.Region.ScriptEngine.Yengine.Yengine YEngine => m_inner.YEngine;

    public OpenSim.Region.CoreModules.Scripting.WorldComm.WorldCommModule WorldComm => m_inner.WorldComm;

    public string BytecodeDir => m_inner.BytecodeDir;

    public UUID RezScript(string source, UUID assetId, UUID itemId) => m_inner.RezScript(source, assetId, itemId);

    public UUID RezScript(string source, UUID assetId, UUID itemId, bool running) =>
        m_inner.RezScript(source, assetId, itemId, running);

    public UUID RezScript(string source, UUID assetId = default) => m_inner.RezScript(source, assetId);

    public UUID RezScriptInto(SceneObjectPart part, string source) => m_inner.RezScriptInto(part, source);

    public object StateManagerOf() => m_inner.StateManagerOf();

    public void SaveState(UUID itemId) => m_inner.SaveState(itemId);

    public void StopRegionAsTheSimulatorDoes() => m_inner.StopRegionAsTheSimulatorDoes();

    public object Loader => m_inner.Loader;

    public void ResaveScript(UUID itemId, string source) => m_inner.ResaveScript(itemId, source);

    public bool IsOnRunQueue(UUID itemId) => m_inner.IsOnRunQueue(itemId);

    public string StatusOf(UUID itemId) => m_inner.StatusOf(itemId);

    public OpenSim.Tests.Common.TestClient AddClient() => m_inner.AddClient();

    public string Diagnose(UUID itemId) => m_inner.Diagnose(itemId);

    public void Pump(int rounds = 200) => m_inner.Pump(rounds);

    public object StateOf(UUID itemId) => m_inner.StateOf(itemId);

    public int LastSyscallIndexOf(UUID itemId) => m_inner.LastSyscallIndexOf(itemId);

    public int IpOf(UUID itemId) => m_inner.IpOf(itemId);

    public string DumpFrame(UUID itemId) => m_inner.DumpFrame(itemId);

    public bool PumpOnceBusy() => m_inner.PumpOnceBusy();

    public ulong ExeWakeUpTime() => m_inner.ExeWakeUpTime();

    public void PumpOnce() => m_inner.PumpOnce();

    public void QueueEventOnScriptState(UUID itemId) => m_inner.QueueEventOnScriptState(itemId);

    public void PumpFor(TimeSpan how) => m_inner.PumpFor(how);

    public bool PumpUntilIdle(TimeSpan limit, int quietRounds = 5) => m_inner.PumpUntilIdle(limit, quietRounds);

    public bool PumpUntil(Func<bool> done, TimeSpan? cap = null) => m_inner.PumpUntil(done, cap);

    public bool PumpExeUntil(Func<bool> done, TimeSpan cap) => m_inner.PumpExeUntil(done, cap);

    public void PumpExeFor(TimeSpan how) => m_inner.PumpExeFor(how);

    public global::Phlox.ScriptEngine.LSLSystemAPI ApiFor(UUID itemId) => m_inner.ApiFor(itemId);

    public void ResetOnScheduler(UUID itemId) => m_inner.ResetOnScheduler(itemId);

    public IReadOnlyList<(int Channel, string Message, UUID Sender)> ClientChat => m_inner.ClientChat;

    public IConfigSource Config => m_inner.Config;

    public IReadOnlyList<string> Said => m_inner.Said;

    public IReadOnlyList<(int Channel, string Message)> SaidOn => m_inner.SaidOn;

    public bool SaidAnything(UUID itemId) => m_inner.SaidAnything(itemId);

    public void ClearSaid(UUID itemId) => m_inner.ClearSaid(itemId);

    public void TouchViaScene() => m_inner.TouchViaScene();

    public void PostTouch(UUID itemId) => m_inner.PostTouch(itemId);

    public object InterpreterFor(UUID itemId) => m_inner.InterpreterFor(itemId);

    public string RunStateOf(UUID itemId) => m_inner.RunStateOf(itemId);

    public void Dispose() => m_inner.Dispose();
}