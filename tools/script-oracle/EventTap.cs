// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Pumps the harness's two schedulers by hand for the recording sets that
// need to see every event one script is posted (P4.19).

namespace Ferroan.ScriptOracle;

/// <summary>
/// Pumps the harness's two schedulers by hand and sees every event posted to one script. After the loader's DoWork
/// (which posts a fresh script's state_entry, PhloxExecutionScheduler.FinishedLoading) and before the execution
/// scheduler's, the pending posts are read and each one's Completed is wrapped. The scheduler calls Completed once,
/// when the handler finished (the event is then the script's RunningEvent, TransitionToWait) or when the event was
/// dropped. After every pass the running event is checked against what was seen, so an event that bypassed the tap
/// stops the run.
/// <para>
/// Reading the pending list between passes is not enough on its own: a timer wake posts its event inside an
/// execution-scheduler pass (CheckSleepingScripts) and ProcessEventQueue delivers it in that same pass, so the
/// handler would run unseen. The tap therefore also wraps the scheduler's work-arrived callback, which PostEvent
/// calls once the post is in the pending list, and taps there too. An event is wrapped the moment it is posted,
/// whether the post came from between passes or from inside one; the passes themselves are untouched.
/// </para>
/// <para>
/// PostEvent puts the post in the pending list under that list's lock and calls the work-arrived callback after
/// releasing it (PhloxExecutionScheduler.cs 754-759), and ProcessEventQueue copies the whole list and clears it
/// under the same lock before running anything (1724-1732). A post made on another thread can therefore be
/// consumed before the callback taps: `llRequestAgentData` dispatches its lookup on the thread pool
/// (LSLSystemAPI.cs 16780) and the reply comes back through PhloxEngine.cs 2137-2160. The tap therefore also observes
/// where a consumed post still is — the script's own queue and its running event (TapDrained).
/// </para>
/// <para>
/// The callback's own scan is not enough on its own: the take at 1724-1732 runs inside a DoWork pass, after
/// that pass's taps, so a post landing between them is in the scheduler's local batch when the callback scans —
/// in neither the pending list nor the script's state — and the review of e3ffdd833b forced that ordering with
/// scheduling barriers and stopped `agent-data` on an unseen DATASERVER. Each pump pass therefore reads the
/// hook's call count before its taps (ScanBaseline), and CheckRunning's bounded wait re-observes through
/// TapDrained whenever that count has moved since: a post since the scan is the one thing that can have been
/// consumed unseen, so the observation is synchronized with the removal. The check keeps its teeth — an event
/// that ran and cleared before any observation named it, and an event that ran with no post since the scan,
/// are still named when the wait runs out.
/// </para>
/// <para>
/// A wait cannot cover the case the ruling of 27 December 2026 names — a post the scheduler took and finished
/// inside one pass, whose <c>Completed</c> was called with no wrapper installed, leaving no running event for
/// <see cref="CheckRunning" /> to check. The tap therefore also keeps an account of its own: the hook snapshots
/// the pending list's posts for its item before it taps (<see cref="SnapshotPosts" />), and each pass end
/// checks every post it has not observed against the three places a tap reads
/// (<see cref="AccountPosts" />). A post in none of them and in no observation either was lost to the tap, and
/// that is a declared failure of the set — <see cref="LostEventException" /> — and not a result.
/// </para>
/// </summary>
internal sealed class EventTap
{
    private readonly SchedulerHarness m_h;
    private readonly UUID m_item;
    private readonly object m_loader;
    private readonly object m_exe;
    private readonly MethodInfo m_loaderWork;
    private readonly MethodInfo m_exeWork;
    private readonly FieldInfo m_pending;
    private readonly object m_pendingList;
    private readonly HashSet<PostedEvent> m_seen = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The posts the hook has accounted for and the tap has not observed, by reference: every
    /// event the hook found in the pending list for this tap's item at the start of its own
    /// call, before it tapped. An accounted post the scheduler took out of that list and disposed of —
    /// its handler run, or dropped for no handler, a script let go, a queue full — before any
    /// observation named it stays here unreachable from the pending list, the script's own queue
    /// and its running event alike, and <see cref="AccountPosts" /> names it when the pass is over.
    /// A post the hook's own tap reached leaves on the first pass, so the list holds about one
    /// pass's worth at most.
    /// </summary>
    private readonly HashSet<PostedEvent> m_posts = new(ReferenceEqualityComparer.Instance);

    /// <summary>Every post this tap's hook has accounted for over the run, observed or not:
    /// the first of the two numbers a lost event names.</summary>
    private int m_postsAccounted;
    private readonly List<Done> m_done = new();
    private readonly List<PostedEvent> m_order = new();
    private readonly List<string> m_sawLog = new();
    private int m_hookCalls;

    /// <summary>
    /// The witness's seam, null in every run: no recording set touches it and `tapwitness`
    /// installs it to hold the hook's callback once, after the
    /// account and before the tap, for the DATASERVER post it made from another thread. The
    /// ordering it forces is the one the review of `e3ffdd833b` had to reach with scheduling
    /// barriers, and the one no unmodified pin offers a place to install (Q853's ruling, point
    /// 4). It takes the hook's own account rather than a flag so the hold stays selective: the
    /// witness holds it for that one post and every other hook call of the same run — a syscall
    /// return, a listen wake — passes through it untouched.
    /// </summary>
    internal Action<List<PostedEvent>> HookHold;

    /// <summary>The hook count as the last pump pass read it before its taps: the gate
    /// <see cref="CheckRunning" /> opens its re-observation on is a post since this
    /// number (Q853's review).</summary>
    private int m_hookCallsAtScan;
    private readonly List<int> m_changedMasks = new();

    /// <summary>
    /// How long <see cref="CheckRunning" /> waits for the work-arrived callback to
    /// observe a running event this pass did not. The callback runs on the thread that
    /// posted, immediately after `PostEvent` released the queue's lock, so what it
    /// waits for is a thread switch and not work: the whole observation is a reflection
    /// read and two locks. Two seconds is some four orders of magnitude more than that
    /// costs on an idle host and still answers on one six children were recording on,
    /// and an event no post made visible stops the run when it runs out rather than
    /// ever.
    /// </summary>
    private static readonly TimeSpan UnseenGrace = TimeSpan.FromSeconds(2);

    public EventTap(SchedulerHarness h, UUID item)
    {
        m_h = h;
        m_item = item;
        m_loader = Field(h.Engine, "m_ScriptLoader");
        m_exe = Field(h.Engine, "m_ExeScheduler");
        m_loaderWork = m_loader.GetType().GetMethod("DoWork")!;
        m_exeWork = m_exe.GetType().GetMethod("DoWork")!;
        m_pending = m_exe.GetType().GetField("m_PendingEvents", BindingFlags.NonPublic | BindingFlags.Instance)!;
        m_pendingList = m_pending.GetValue(m_exe);
        HookPostedEvents();
    }

    /// <summary>
    /// Wraps the execution scheduler's work-arrived callback so <see cref="Tap" /> also runs the moment
    /// <c>PostEvent</c> has put a post in the pending list. A timer wake posts its event inside a pass
    /// (CheckSleepingScripts) and the same pass delivers it, so between-pass sampling would never see it;
    /// with the hook the timer's Completed is wrapped as it is posted, and the scheduler calls it when
    /// the handler finished or the event was dropped. The hook only observes: the original callback runs
    /// first and the passes are untouched. It also accounts for the posts the pending list holds when it
    /// is called (<see cref="SnapshotPosts" />), which is what <see cref="AccountPosts" /> checks at every
    /// pass end; that account writes nothing a recording is made from.
    /// </summary>
    private void HookPostedEvents()
    {
        FieldInfo field = m_exe.GetType().GetField("m_WorkArrived", BindingFlags.NonPublic | BindingFlags.Instance)!;
        WorkArrivedDelegate original = (WorkArrivedDelegate)field.GetValue(m_exe) ?? (() => { });
        WorkArrivedDelegate hooked = () =>
        {
            Interlocked.Increment(ref m_hookCalls);
            // The account is the hook's first act that touches anything, and it takes the
            // pending list's lock before the witness's hold can run: an event the scheduler
            // takes out of that list after this point is one no observation can name, and the
            // hold exists to force exactly that ordering. `PostEvent` releases the list's lock
            // before it calls this callback (PhloxExecutionScheduler.cs 754-759), so the window
            // between the release and the account is a thread switch and nothing else; taking
            // the lock first is what makes the account the earliest thing the tap can do.
            List<PostedEvent> accounted = SnapshotPosts();
            if (accounted is not null) HookHold?.Invoke(accounted);
            original();
            Tap();
        };
        field.SetValue(m_exe, hooked);
    }

    /// <summary>
    /// The hook's own account of its post: every event for this tap's item that the pending list
    /// holds and the tap has not observed, taken under that list's lock as the hook's first act.
    /// Returns null when the hook found nothing to account for, which is every wake that posts no
    /// event — a syscall return (PhloxExecutionScheduler.cs 1116), an enable or a reset (782, 789),
    /// a suspend or a resume (808, 826), an avatar arrival (2358), a parcel or a permissions check
    /// (2645, 2696), a min-delay wake (3176), a script load (596) and a <c>Wake</c> with nothing
    /// posted (747), among others. Only <c>PostEvent</c> (754-759) and <c>PostGrabUpdate</c> (769)
    /// put an event on the list, and those two are what the account counts.
    /// </summary>
    private List<PostedEvent> SnapshotPosts()
    {
        object queue = m_pendingList;
        lock (queue)
        {
            List<PostedEvent> found = null;
            foreach (object pe in (IEnumerable)queue)
            {
                var itemId = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                if (itemId != m_item) continue;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe);
                // A crossing hold's end posts a PendingEvent with no event of its own (2862).
                if (evt is null || m_seen.Contains(evt)) continue;
                if (!m_posts.Add(evt)) continue;
                m_postsAccounted++;
                (found ??= new List<PostedEvent>()).Add(evt);
            }

            return found;
        }
    }

    /// <summary>
    /// The test Q853's ruling of 27 December 2026 put in place of a count the pin cannot give.
    /// <c>m_WorkArrived</c> is called by <c>PostEvent</c> once per event (754-759) and by
    /// <c>PostGrabUpdate</c> (769), and by the twenty other sites <see cref="SnapshotPosts" />
    /// names, which post no event at all — so the hook's call count is orders of magnitude larger
    /// than the number of event posts and no comparison of the two can be made. What the hook can
    /// count exactly is the posts it has seen: the events it found in the pending list for this
    /// tap's item at the start of its own call. This is that count against the observations, and
    /// it runs at the top of <see cref="CheckRunning" />, before the early return on the running
    /// event, so a pass whose handler finished inside it — the ordering the review of
    /// `e3ffdd833b` forced — is accounted for like any other. An accounted post that is in no
    /// place a tap reads and in no observation either was taken by the scheduler and disposed of
    /// before any observation named it, and that is <see cref="LostEventException" />: a declared
    /// failure of the set, never a result such as "the answer never ran".
    /// <para>
    /// The account is read-only and observes nothing. An accounted post still in the pending list,
    /// on the script's own queue or running is not lost — the next pass's tap reaches it, and it
    /// leaves <c>m_posts</c> then — and observing it here would wrap its <c>Completed</c> a pass
    /// early and could move a recording's own <c>Done</c> lines. Only the unreachable is named.
    /// </para>
    /// </summary>
    private void AccountPosts()
    {
        object queue = m_pendingList;
        lock (queue)
        {
            m_posts.RemoveWhere(evt => m_seen.Contains(evt));
            List<PostedEvent> lost = m_posts.Where(evt => !ReachableLocked(evt, queue)).ToList();
            if (lost.Count == 0) return;
            foreach (PostedEvent evt in lost) m_posts.Remove(evt);
            throw new LostEventException(
                m_item, m_postsAccounted, m_seen.Count, lost.Count,
                lost.Select(evt => evt.EventType.ToString()).Distinct().ToArray());
        }
    }

    /// <summary>
    /// Whether one accounted post is still somewhere a tap reads: the pending list — the caller
    /// holds its lock — the script's own queue, or its running event. The two locks are taken in
    /// the order <see cref="Tap" /> takes them. <c>RunningEvent</c> is read with no lock held, as
    /// <see cref="TapDrained" /> reads it: the pin sets it with no lock held (RuntimeState.cs 468).
    /// </summary>
    private bool ReachableLocked(PostedEvent evt, object queue)
    {
        foreach (object pe in (IEnumerable)queue)
        {
            var itemId = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
            if (itemId != m_item) continue;
            if (ReferenceEquals(pe.GetType().GetField("Evt")!.GetValue(pe), evt)) return true;
        }

        object state = State();
        if (state is null) return false;
        Type stateType = state.GetType();
        object lockObj = stateType.GetField("EventQueueLock")!.GetValue(state)!;
        var queued = (IEnumerable)stateType.GetField("EventQueue")!.GetValue(state)!;
        lock (lockObj)
        {
            foreach (PostedEvent one in queued)
                if (ReferenceEquals(one, evt)) return true;
        }

        return ReferenceEquals(stateType.GetField("RunningEvent")!.GetValue(state), evt);
    }

    /// <summary>How many times the scheduler called the hooked work-arrived callback: a post the
    /// hook never saw did not go through it, a sensor failure quotes this number, and a count
    /// that has moved since the pass's baseline is what opens <see cref="CheckRunning" />'s
    /// re-observation.</summary>
    public int HookCalls => Volatile.Read(ref m_hookCalls);

    /// <summary>Every event the tap first saw in the pending list, in order, with the thread that saw it.</summary>
    public IReadOnlyList<string> Saw
    {
        get { lock (m_sawLog) return m_sawLog.ToArray(); }
    }

    /// <summary>The pending list as it stands: each post's item, event type, whether its Completed is
    /// set, and whether the tap has seen it. A sweep's event missing from here and from the done log
    /// left the list without ever being scanned.</summary>
    public string PendingDump()
    {
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            var sb = new StringBuilder();
            foreach (object pe in (IEnumerable)queue)
            {
                var itemId = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                sb.Append(" pe ").Append(itemId == m_item ? "item" : itemId.ToString())
                  .Append(' ').Append(evt.EventType)
                  .Append(evt.Completed == null ? " unwrapped" : " wrapped")
                  .Append(m_seen.Contains(evt) ? " seen" : " unseen");
            }
            return sb.Length == 0 ? " pe none" : sb.ToString();
        }
    }

    /// <summary>Completed events in order: the type, and "ran" or "dropped".</summary>
    public IEnumerable<string> Log
    {
        get { lock (m_done) return m_done.Select(d => d.Type + (d.Ran ? " ran" : " dropped")).ToArray(); }
    }

    /// <summary>
    /// The completed events in order, each with the posted event itself: its detect records and
    /// arguments, which the touch run's sections record beside the event line. The posted event
    /// is the one the scheduler completed — for a ran event, the one its handler read.
    /// </summary>
    public IReadOnlyList<Done> Dones
    {
        get { lock (m_done) return m_done.ToArray(); }
    }

    /// <summary>The masks of the changed events the tap saw, in post order — each
    /// read from the posted event's own argument, not from the recorder.</summary>
    public List<int> ChangedMasks
    {
        get { lock (m_changedMasks) return m_changedMasks.ToList(); }
    }

    /// <summary>
    /// The detect records the completed events of one type carried, in completion
    /// order. The snapshot is the posted event's own <c>DetectVars</c>, taken when
    /// the tap first saw the event — in the pending list, or on the script's own
    /// queue when the tap caught it after the scheduler had taken it out (<see
    /// cref="Tap" />): the scheduler does not change them, and a sweep's records are
    /// what the sensor run records.
    /// </summary>
    public IReadOnlyList<DetectVariables[]> DetectsOf(SupportedEventList.Events type)
    {
        lock (m_done) return m_done.Where(d => d.Type == type).Select(d => d.Detects ?? Array.Empty<DetectVariables>()).ToArray();
    }

    public bool Finished(SupportedEventList.Events type)
    {
        lock (m_done) return m_done.Any(d => d.Type == type);
    }

    /// <summary>The events the tap saw, in the order they arrived.</summary>
    public IReadOnlyList<PostedEvent> Seen()
    {
        lock (m_order) return m_order.ToArray();
    }

    public bool PumpUntil(Func<bool> done, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!PumpOnce()) Thread.Sleep(1);
        }
        return true;
    }

    public void PumpFor(TimeSpan how)
    {
        var until = DateTime.UtcNow + how;
        while (DateTime.UtcNow < until)
            if (!PumpOnce()) Thread.Sleep(1);
    }

    /// <summary>
    /// One full pass — the loader's DoWork, the tap, the execution scheduler's DoWork and the
    /// running-event check — exposed so a caller that has just moved the frozen clock past a
    /// sleeper's wake can run the pass that processes it. <see cref="PumpUntil"/> returns
    /// without a pass when its condition already holds, so a script that is asleep when a
    /// settle loop begins would never be woken by one; the caller advances the clock and runs
    /// this pass to make the wake due, then pumps the rest of the way.
    /// </summary>
    public bool Pass() => PumpOnce();

    /// <summary><see cref="PumpUntil"/> over a group of taps on one engine; false on the cap.</summary>
    public bool PumpGroupUntil(IReadOnlyList<EventTap> group, Func<bool> done, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!GroupPassOnce(group)) Thread.Sleep(1);
        }
        return true;
    }

    /// <summary><see cref="PumpFor"/> over a group of taps on one engine.</summary>
    public void PumpGroupFor(IReadOnlyList<EventTap> group, TimeSpan how)
    {
        var until = DateTime.UtcNow + how;
        while (DateTime.UtcNow < until)
            if (!GroupPassOnce(group)) Thread.Sleep(1);
    }

    /// <summary>
    /// One pass of a group of taps on one engine: the loader's DoWork once, every tap in the
    /// group wraps the pending events of its own item, the engine's object posts are waited
    /// for (<see cref="Program.LanesDrained"/>) and every tap wraps again, then the execution
    /// scheduler's DoWork once and every tap checks its item's running event, and accounts for
    /// the posts its hook took (<see cref="AccountPosts" />). A tap that
    /// pumped alone would let the other items' events run unwrapped: the scheduler would run
    /// an event the tap never saw, and the tap would miss it. The wait is what makes the
    /// second wrap enough: an object post reaches the scheduler's queue from the thread pool
    /// (PhloxEngine.PostObjectEvent and DrainPrimLane), and ObjectPostsInFlight counts the
    /// posts not yet delivered, so at zero every posted event is on the queue and no post can
    /// land between the wrap and the pass that runs it. Bounded: a post that never lands stops
    /// the run at the wait's cap.
    /// </summary>
    private bool GroupPassOnce(IReadOnlyList<EventTap> group)
    {
        object l = m_loaderWork.Invoke(m_loader, null);
        foreach (EventTap tap in group)
        {
            tap.ScanBaseline();
            tap.Tap();
        }

        Program.LanesDrained(m_h.Engine);
        foreach (EventTap tap in group)
        {
            tap.ScanBaseline();
            tap.Tap();
        }

        object e = m_exeWork.Invoke(m_exe, null);
        foreach (EventTap tap in group) tap.CheckRunning();
        return Pending(l) || Pending(e);
    }

    /// <summary>One DoWork of the execution scheduler alone.</summary>
    public void ExePass()
    {
        // No ScanBaseline here: this pass taps nothing, so the number CheckRunning's
        // gate reads is the last pump pass's, and a post this pass consumes is a post
        // since that scan — the gate opens on it, as it should.
        m_exeWork.Invoke(m_exe, null);
        CheckRunning();
    }

    private bool PumpOnce()
    {
        object l = m_loaderWork.Invoke(m_loader, null);
        ScanBaseline();
        Tap();
        // The wait `GroupPassOnce` makes, for a tap that pumps alone. An object event
        // the scene raises reaches the scheduler through a thread pool work item per
        // prim (`PhloxEngine.PostObjectEvent`, counted in `ObjectPostsInFlight`), so
        // one can land between the wrap above and the pass that runs it, and the
        // scheduler then runs an event this tap never wrapped: `CheckRunning` names it
        // and the set stops. Measured, not inferred — `attach` stopped a complete run
        // of six children with "an event ran that the tap did not see: ATTACH" and
        // recorded the same set 9 minutes later in the next run, and its ATTACH event
        // is posted by `PhloxEngine.OnAttach` (1315-1319) through that very path, with
        // no wait between the script's own call and the pump. The wait costs nothing
        // where no post is in flight, which is every pass of a set that raises none.
        Program.LanesDrained(m_h.Engine);
        ScanBaseline();
        Tap();
        object e = m_exeWork.Invoke(m_exe, null);
        CheckRunning();
        return Pending(l) || Pending(e);
    }

    /// <summary>Reads the hook's call count as the pass's baseline: from here on, a post
    /// moves the count, and <see cref="CheckRunning" />'s wait re-observes on a count that
    /// has moved — the posts a pass's taps could have consumed unseen (Q853's review).</summary>
    private void ScanBaseline() => Volatile.Write(ref m_hookCallsAtScan, Volatile.Read(ref m_hookCalls));

    private void Tap()
    {
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            foreach (object pe in (IEnumerable)queue)
            {
                var item = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                if (item != m_item || !m_seen.Add(evt)) continue;
                lock (m_order) m_order.Add(evt);
                if (evt.EventType == SupportedEventList.Events.CHANGED && evt.Args is { Length: > 0 })
                {
                    int mask = Convert.ToInt32(evt.Args[0], CultureInfo.InvariantCulture);
                    lock (m_changedMasks) m_changedMasks.Add(mask);
                }
                lock (m_sawLog) m_sawLog.Add(evt.EventType + " @ " + ThreadName());
                Wrap(evt);
            }
            // A post the scheduler has already taken out of the pending list is
            // observed here too, under this same lock so `m_seen` keeps the one
            // guard `CheckRunning` reads it under (Q853's review).
            TapDrained();
        }
    }

    /// <summary>
    /// Wraps the events of this tap's own script that the scheduler has already taken
    /// out of the pending list: those on the script's own queue
    /// (<c>RuntimeState.EventQueue</c>, which <c>ProcessEventQueue</c> puts an event
    /// for a script that is busy on — PhloxExecutionScheduler.cs 1868, under
    /// <c>EventQueueLock</c>) and the one running (<c>RuntimeState.RunningEvent</c>,
    /// set by <c>DoEvent</c> at RuntimeState.cs 468 with no lock held).
    /// <para>
    /// It adds nothing to <see cref="Saw" />, <see cref="Seen" /> or
    /// <see cref="ChangedMasks" />: those three are what a recording set writes down,
    /// and an event observed here was not in the pending list when the tap's own scan
    /// ran, so counting it there would change what the run records. What it owes is
    /// <see cref="CheckRunning" />, which answers from <c>m_seen</c>: the wait reaches
    /// this method again on every post since the pass's baseline, so a consumed post the
    /// callback's own scan missed is observed here before the run stops on it — and an
    /// event that reached neither the pending list nor this script's own state is still
    /// the one that stops the run.
    /// </para>
    /// </summary>
    private void TapDrained()
    {
        object state = State();
        if (state is null) return;
        Type stateType = state.GetType();
        object lockObj = stateType.GetField("EventQueueLock")!.GetValue(state)!;
        var queue = (IEnumerable)stateType.GetField("EventQueue")!.GetValue(state)!;
        List<PostedEvent> queued;
        lock (lockObj) queued = queue.Cast<PostedEvent>().ToList();
        foreach (PostedEvent evt in queued) Observe(evt);
        Observe((PostedEvent)stateType.GetField("RunningEvent")!.GetValue(state));
    }

    /// <summary>Records an event the tap has not seen yet, and wraps its completion.</summary>
    private void Observe(PostedEvent evt)
    {
        if (evt is null || !m_seen.Add(evt)) return;
        Wrap(evt);
    }

    /// <summary>
    /// Wraps one posted event's <c>Completed</c>, which the scheduler calls once its
    /// handler finished or the event was dropped. The caller has already added the
    /// event to <c>m_seen</c>, so the wrapper is installed at most once per event.
    /// </summary>
    private void Wrap(PostedEvent evt)
    {
        DetectVariables[] detects = evt.DetectVars;
        Action earlier = evt.Completed;
        evt.Completed = () =>
        {
            bool ran = ReferenceEquals(RunningEvent(), evt);
            lock (m_done) m_done.Add(new Done(evt.EventType, ran, evt, detects));
            earlier?.Invoke();
        };
    }

    private static string ThreadName()
        => Thread.CurrentThread.Name ?? ("tid" + Thread.CurrentThread.ManagedThreadId);

    private void CheckRunning()
    {
        // The account comes first, ahead of the early return below and not behind it: a pass
        // whose handler finished inside it leaves no running event to check, and that is
        // exactly the ordering Q853's ruling names — ProcessEventQueue takes the post out of
        // the pending list (PhloxExecutionScheduler.cs 1724-1732), the handler runs, and
        // Completed is called with no wrapper installed, so nothing the tap reads names the
        // event any more. The early return must not skip the test.
        AccountPosts();
        PostedEvent running = RunningEvent();
        if (running == null) return;
        // m_seen is written under the pending queue's lock (Tap), so read it under
        // the same lock: a post can arrive on another thread — a link message's
        // post runs on the prim's pool lane, and the work-arrived hook taps there —
        // so an unlocked Contains would be an unsynchronised read against a write.
        object queue = m_pending.GetValue(m_exe)!;
        bool seen;
        lock (queue) seen = m_seen.Contains(running);
        if (seen) return;
        // The work-arrived callback runs on the thread that posted, after PostEvent
        // released the queue's lock (PhloxExecutionScheduler.cs 754-759), so it can
        // reach the tap after this pass has consumed the post and started it — and the
        // take at 1724-1732 runs inside the pass, after its taps, so the callback's own
        // scan can complete while the post is in the scheduler's local batch, in no
        // place a tap reads (the review of e3ffdd833b, forced with scheduling barriers).
        // The wait therefore re-observes on every post since the pass's baseline: the
        // count is the one signal that a post may have been consumed unseen, and
        // TapDrained reads where a consumed post still is — the script's own queue and
        // its running event — under the same two locks in the same order Tap takes them.
        // An event with no post since the baseline keeps the gate closed, and an event
        // that ran and cleared before any observation named it is named when the wait
        // runs out: the check for a missed event stays (Q853's review).
        DateTime until = DateTime.UtcNow + UnseenGrace;
        while (DateTime.UtcNow < until)
        {
            Thread.Sleep(1);
            lock (queue)
            {
                seen = m_seen.Contains(running);
                if (!seen && Volatile.Read(ref m_hookCalls) != m_hookCallsAtScan) TapDrained();
                seen = m_seen.Contains(running);
            }

            if (seen) return;
        }
        throw new InvalidOperationException(
            "an event ran that the tap did not see: " + running.EventType
            + " (waited " + UnseenGrace.TotalMilliseconds.ToString("F0", CultureInfo.InvariantCulture)
            + " ms for the work-arrived callback, which ran "
            + HookCalls.ToString(CultureInfo.InvariantCulture) + " time(s) this run)");
    }

    private object State()
    {
        object interp = m_h.InterpreterFor(m_item);
        return interp?.GetType().GetProperty("ScriptState")?.GetValue(interp);
    }

    private PostedEvent RunningEvent()
    {
        object state = State();
        return state == null ? null : (PostedEvent)state.GetType().GetField("RunningEvent")!.GetValue(state);
    }

    /// <summary>The script's own queue (RuntimeState.EventQueue), front first.</summary>
    public List<PostedEvent> Queue()
    {
        object state = State() ?? throw new InvalidOperationException("no interpreter");
        object lockObj = state.GetType().GetField("EventQueueLock")!.GetValue(state)!;
        var queue = (IEnumerable)state.GetType().GetField("EventQueue")!.GetValue(state)!;
        lock (lockObj) return queue.Cast<PostedEvent>().ToList();
    }

    private static object Field(object o, string name)
        => o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(o)!;

    private static bool Pending(object status)
        => (bool)(status.GetType().GetField("WorkIsPending")?.GetValue(status)
                  ?? status.GetType().GetProperty("WorkIsPending")?.GetValue(status)
                  ?? false);
}

/// <summary>
/// One event the tap saw completed: its type, whether its handler ran (the event was the
/// script's RunningEvent when Completed was called), the posted event itself, whose
/// DetectVars and Args the touch run's sections record, and the snapshot of those detect
/// records taken when the tap first saw the event in the pending list, which the sensor
/// run's sweeps read through <c>DetectsOf</c>.
/// </summary>
internal sealed record Done(
    SupportedEventList.Events Type,
    bool Ran,
    PostedEvent Evt,
    DetectVariables[] Detects);

/// <summary>
/// A recording set lost an event to its tap: the hook accounted for a post, the scheduler took it
/// out of the pending list and disposed of it, and no observation named it — not the pending list,
/// not the script's own queue, not its running event. Q853's ruling of 27 December 2026 makes that
/// a declared failure of the set and not a result: the recording is incomplete, nothing is written
/// over a fixture, and the child starts the set once more before the run answers red. It is never
/// reported as "the answer never ran", which is what the lost event's own handler would have
/// produced and what makes the two indistinguishable from a handler that simply never fired.
/// </summary>
internal sealed class LostEventException : Exception
{
    public LostEventException(UUID item, int posts, int observed, int lost, IReadOnlyList<string> types)
        : base("an event post reached the work-arrived hook and no observation accounted for it")
    {
        Item = item;
        Posts = posts;
        Observed = observed;
        Lost = lost;
        Types = types;
    }

    /// <summary>The script whose events the tap accounted for.</summary>
    public UUID Item { get; }

    /// <summary>Posts that reached the work-arrived hook for that script over the run.</summary>
    public int Posts { get; }

    /// <summary>Distinct events observed for it — in the pending list, on its own queue or running.</summary>
    public int Observed { get; }

    /// <summary>How many of those posts no observation accounted for.</summary>
    public int Lost { get; }

    /// <summary>The distinct event types among them.</summary>
    public IReadOnlyList<string> Types { get; }

    /// <summary>
    /// The declared failure, naming the set: the two numbers, the types that were lost, and that the
    /// recording is incomplete. The child records this beside the set's name and writes nothing over
    /// its fixture.
    /// </summary>
    public string Describe(string set)
        => "the set " + set + " lost " + Lost + (Lost == 1 ? " event post" : " event posts")
            + " to its tap: " + Posts + (Posts == 1 ? " post reached" : " posts reached")
            + " the work-arrived hook for " + Item + " and " + Observed
            + " distinct events were observed for it — in the pending list, on its own queue or running — and "
            + string.Join(" and ", Types) + (Lost == 1 ? " was" : " were")
            + " taken by the scheduler and disposed of before any observation named them"
            + " (PhloxExecutionScheduler.cs 1724-1732 takes the post, the handler runs, Completed is called"
            + " with no wrapper installed). The recording is incomplete; nothing was written over a fixture.";
}
