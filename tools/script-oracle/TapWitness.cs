// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// `tapwitness`: the tool's own witness for the loss tests in EventTap (Q853).
//
// Three orderings are witnessed rather than hoped for, and each has its own probe. They run
// in this order because the second leaves the engine's ledger reset and the third needs it
// clean.
//
// The first asks the question the other two stand on: one plain post counts as exactly one.
// The ledger's count of posts is read from the hook's caller's frame, and the runtime is free
// to inline a method, so a build of the pin where `PostEvent` is not a frame would count
// nothing and neither probe below would ever declare. It says so in as many words when the
// frame is not there.
//
// The second is the review's FIX, and it is a different ordering from the third with the same
// ending: `PostEvent` puts the reply on the pending list, releases that list's lock and only
// then calls the work-arrived callback (PhloxExecutionScheduler.cs 754-759), so the scheduler
// can take the reply out and clear the list under that lock (1724-1732) before the hook scans.
// The hook's account then holds nothing, because there was nothing left to hold, and the loss
// check returns normally. The hold here is at the top of the hook and before its account —
// EventTap.HookPreHold — so the witness can let one DoWork of the execution scheduler take
// the reply, run the handler to the end and finish the event while the posting thread still
// stands in the hook, release it, and only then ask for the account. That is the moment the
// manager's ruling names: the lanes are drained and no hook call is in progress.
//
// The third is the one Q853's ruling, point 4, asked for and the review of e3ffdd833b reached
// with scheduling barriers: the reply is in the scheduler's local batch, a short DATASERVER
// handler finishes inside that pass, and the tap declares the loss instead of returning
// normally with nothing recorded. The pin gets no new seam, so the hold is inside the tool:
// EventTap.HookHold, which the work-arrived hook calls after it has accounted for the post
// and before it taps. Here the account does hold the post, and it is the account that names
// the loss. A run leaves both holds null.
//
// All three build the smallest scene a script can be rez'd into and rez one script whose
// dataserver handler says whatever the answer was, so the probes can be told apart in the
// chat log. The answers go on a thread of their own — the hook blocks the thread that posts,
// so the witness thread is the one free to run the pass — and the handler is short enough to
// finish inside the pass because ChatThrottle is off.
//
// What the witness asks for is the whole of it: the handler ran (the script said its line),
// the tap recorded no completion for the event, and the pass declared the loss from the
// account it was meant to come from. Exit 0 is that for all three. Exit 1 is any part of it
// failing, and in particular a pass that returns normally with zero completions — which is
// what the tool did before the account, and the ordering it could not see.
//
// It is dispatched from Program.Main before a run's plan is read, as `hostlock` is. It writes
// no fixture and takes no run root; the one folder it makes is the saved-state folder every
// harness of this assembly reaches for (WorkerState.cs), which outside a run it is given
// under the system's temp folder and removed at the end.

namespace Ferroan.ScriptOracle;

internal static class TapWitness
{
    /// <summary>The script whose dataserver answers are the witnesses. One handler, one
    /// chat line carrying the answer, and nothing that posts an event of its own: a syscall
    /// return would reach the hook inside the handler, the hook would tap, and TapDrained
    /// would observe the running event and pay the account before the pass was over
    /// (LSLSystemAPI.cs 1539-1544 — llSay is inline, where the deferring calls go through
    /// PhloxEngine.SysReturn at 2429-2437).</summary>
    private const string Script =
        "default\n{\n    state_entry()\n    {\n    }\n"
        + "    dataserver(key query_id, string data)\n    {\n        llSay(0, data);\n    }\n}\n";

    /// <summary>What the three probes answer, and what the script says back. Distinct strings
    /// so a line from one probe cannot stand as another's.</summary>
    private const string AnswerCount = "counted";
    private const string AnswerTake = "taken";
    private const string AnswerAccount = "accounted";

    /// <summary>The bound on the whole witness, and the bound on each wait for the hook to
    /// hold. Both are bounds on a thread switch and a reflection read, and a witness that
    /// needs more than this is not witnessing the ordering.</summary>
    private static readonly TimeSpan Cap = TimeSpan.FromSeconds(120);
    private static readonly TimeSpan HoldCap = TimeSpan.FromSeconds(30);

    public static int Run(string[] args)
    {
        // The assembly folder is the working directory of every run, and the pin's
        // SceneHelpers loads its service assemblies by bare dll name from there
        // (SceneHelpers.cs 102 and 220, through ServerUtils.LoadPlugin's
        // Assembly.LoadFrom at 240). Program.Main sets it for a run and not for the
        // actions it dispatches before the plan is read, so the witness sets it.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        // Every harness of this assembly reaches for a saved-state folder, and a run
        // answers that from the child's work folder; a witness has no run root, so it
        // is given one of the system's own and removed once the harness is disposed —
        // which is why the witness itself is a method of its own and not the body of
        // this one.
        string state = Path.Combine(Path.GetTempPath(), "ferroan-script-oracle-tapwitness-" + Environment.ProcessId);
        WorkerState.Give(state);
        try
        {
            return Witness();
        }
        finally
        {
            try
            {
                Directory.Delete(state, recursive: true);
            }
            catch (IOException)
            {
                Console.Error.WriteLine("script oracle: tapwitness: could not remove " + state);
            }
        }
    }

    private static int Witness()
    {
        // ChatThrottle is the pin's 15 ms pause after a chat call (PhloxEngine.cs 184-185,
        // read at 304, taken by LSLSystemAPI.ChatSleep at 258-261), and it suspends the
        // script *inside* the handler: the event is still the script's RunningEvent when
        // the pass is over, so it is reachable and not lost, and the witness would prove
        // nothing about an event that never finished. Off, the handler finishes inside the
        // pass, which is what all three probes ask for.
        using var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", false);
        });
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        UUID item = h.RezScript(Script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the witness script never settled: " + h.Diagnose(item));

        if (ProbeOnePostCountsAsOne(h, tap, item) != 0) return 1;
        if (ProbeTakeBeforeScan(h, tap, item) != 0) return 1;
        return ProbeAccountedPost(h, tap, item);
    }

    /// <summary>
    /// One plain post counts as one. The post goes on this thread and the hook runs inside
    /// it, so between the two reads of the ledger nothing else can have posted; the pass
    /// that follows delivers the answer and says the line, and the engine's gap does not
    /// grow. What this probes is the stack frame the ledger's count stands on
    /// (<c>EventTap.FromPostEvent</c>): the runtime is free to inline <c>PostEvent</c> into
    /// its caller, and a Release build of the pin is what the oracle runs. If the frame is
    /// gone the count never moves and the message says so.
    /// </summary>
    private static int ProbeOnePostCountsAsOne(SchedulerHarness h, EventTap tap, UUID item)
    {
        (long postsBefore, int seenBefore) = h.Ledger.Totals;
        long gapBefore = postsBefore - seenBefore;

        // The last step of the real reply path, and the public one: PhloxEngine.PostScriptEvent
        // builds the PostedEvent and hands it to the execution scheduler's PostEvent, which is
        // what PostDataserverToPrim calls for a dataserver answer (PhloxEngine.cs 2137-2160).
        if (!h.Engine.PostScriptEvent(item, "dataserver", new object[] { "witness", AnswerCount }))
        {
            return Fail("the engine would not post the counting answer");
        }

        (long postsAfter, int seenAfter) = h.Ledger.Totals;
        if (postsAfter != postsBefore + 1)
        {
            return Fail(
                "one plain post was counted as "
                + (postsAfter - postsBefore).ToString(CultureInfo.InvariantCulture)
                + " (the ledger reads " + postsBefore.ToString(CultureInfo.InvariantCulture) + " posts and "
                + seenBefore.ToString(CultureInfo.InvariantCulture) + " events seen before it and "
                + postsAfter.ToString(CultureInfo.InvariantCulture) + " and "
                + seenAfter.ToString(CultureInfo.InvariantCulture) + " after it), so the work-arrived hook does not read"
                + " its caller's frame — PostEvent was inlined or renamed in this build of the pin — and the engine's"
                + " ledger would never declare a loss (Q853's FIX)");
        }

        if (seenAfter < seenBefore + 1)
        {
            return Fail(
                "the post was counted but no scan named it, so the ledger's two halves do not describe the same event");
        }

        tap.Pass();
        if (!Said(h, AnswerCount))
        {
            return Fail("the dataserver handler did not run for the counting answer");
        }

        (long posts, int seen) = h.Ledger.Totals;
        if (posts - seen > gapBefore)
        {
            return Fail(
                "the pass that delivered the counting answer grew the engine's gap from "
                + gapBefore.ToString(CultureInfo.InvariantCulture) + " to "
                + (posts - seen).ToString(CultureInfo.InvariantCulture) + " without declaring a loss");
        }

        Console.WriteLine(
            "script oracle: tapwitness: one plain post counted as one ("
            + posts.ToString(CultureInfo.InvariantCulture) + " posts, "
            + seen.ToString(CultureInfo.InvariantCulture) + " events seen, gap "
            + (posts - seen).ToString(CultureInfo.InvariantCulture) + ")");
        return 0;
    }

    /// <summary>
    /// The reviewer's second probe, and the ordering the FIX names: the scheduler takes the
    /// reply before the hook scans, the handler finishes in that pass, and the declared
    /// failure must come — from the engine's ledger, because the tap's own account never held
    /// the post. The hold is at the top of the hook and before its account, so the reply is
    /// still on the pending list when the witness thread runs the pass, and gone from it,
    /// finished, by the time the hook is released and scans.
    /// </summary>
    private static int ProbeTakeBeforeScan(SchedulerHarness h, EventTap tap, UUID item)
    {
        // Armed once and disarmed on the first post: every other hook call of the witness —
        // a wake with nothing posted, a syscall return — passes through it untouched, or the
        // pass below would block on its own.
        var held = new ManualResetEventSlim(false);
        var release = new ManualResetEventSlim(false);
        int armed = 1;
        tap.HookPreHold = () =>
        {
            if (Interlocked.Exchange(ref armed, 0) != 1) return;
            held.Set();
            release.Wait();
        };

        try
        {
            Thread poster = Post(h, item, AnswerTake);
            if (!held.Wait(HoldCap))
            {
                return Fail(
                    "the work-arrived hook never held before its scan on the dataserver post, so the pass would not"
                    + " have found the reply still on the pending list");
            }

            // One DoWork of the execution scheduler, and nothing else: no tap, no baseline, no
            // account. ProcessEventQueue takes the post out of the pending list under that list's
            // lock (1724-1732), the handler runs and finishes inside the pass, and Completed is
            // called with no wrapper installed.
            tap.ExeDoWork();

            // Let the hook finish its own call: its scan now finds an empty list, so its account
            // holds nothing for this post, and the count of the post is taken in the finally after
            // its tap. Both threads are then outside the hook, which is the moment the ruling asks
            // the account to be read at.
            release.Set();
            WarnIfStuck(poster);

            return Declared(
                tap, h, AnswerTake, "the engine's ledger", expectLedger: true,
                "the account returned normally and nothing was declared — the reply the scheduler took before the"
                + " hook scanned went unwitnessed (Q853's FIX)",
                tap.Account);
        }
        finally
        {
            tap.HookPreHold = null;
        }
    }

    /// <summary>
    /// The first witness, and the ordering Q853's ruling, point 4, named: the reply is in the
    /// scheduler's local batch, the handler finishes inside that pass, and the tap declares the
    /// loss. The hold here is the one after the account, so the account does hold the post and
    /// it is the account that names the loss — which is what separates this probe from the one
    /// above, whose scan found an empty list.
    /// </summary>
    private static int ProbeAccountedPost(SchedulerHarness h, EventTap tap, UUID item)
    {
        var held = new ManualResetEventSlim(false);
        var release = new ManualResetEventSlim(false);
        int armed = 1;
        tap.HookHold = accounted =>
        {
            if (Interlocked.Exchange(ref armed, 0) != 1) return;
            if (!accounted.Any(evt => evt.EventType == SupportedEventList.Events.DATASERVER)) return;
            held.Set();
            release.Wait();
        };

        try
        {
            Thread poster = Post(h, item, AnswerAccount);
            if (!held.Wait(HoldCap))
            {
                return Fail(
                    "the work-arrived hook never held on the dataserver post, so the pass would not have found it in"
                    + " the scheduler's local batch");
            }

            try
            {
                // One pass of the execution scheduler, and nothing else: no tap, no baseline.
                return Declared(
                    tap, h, AnswerAccount, "the tap's own account", expectLedger: false,
                    "the pass returned normally and nothing was declared — the lost event went unwitnessed"
                    + " (Q853's ruling, point 4)",
                    tap.ExePass);
            }
            finally
            {
                release.Set();
                WarnIfStuck(poster);
            }
        }
        finally
        {
            tap.HookHold = null;
        }
    }

    /// <summary>
    /// Posts one dataserver answer on a thread of its own. The post goes on a thread because
    /// the hook blocks the thread that posts: `PostEvent` puts the post in the pending list,
    /// releases that list's lock and calls the work-arrived callback
    /// (PhloxExecutionScheduler.cs 754-759), so the witness thread is the one free to run the
    /// pass that takes the post out — which is the ordering a reply posted on the thread pool
    /// reaches in production (LSLSystemAPI.cs 16780 dispatches the lookup, PhloxEngine.cs
    /// 2137-2160 posts the answer back). The hold, not the return value, is the signal that
    /// the post arrived; a throw inside the thread is reported and the wait runs out.
    /// </summary>
    private static Thread Post(SchedulerHarness h, UUID item, string answer)
    {
        var poster = new Thread(() =>
        {
            try
            {
                if (!h.Engine.PostScriptEvent(item, "dataserver", new object[] { "witness", answer }))
                    Console.Error.WriteLine("script oracle: tapwitness: the engine would not post the witness dataserver answer");
            }
            catch (Exception e)
            {
                Console.Error.WriteLine("script oracle: tapwitness: the posting thread threw: " + e);
            }
        })
        { IsBackground = true, Name = "tapwitness-poster" };
        poster.Start();
        return poster;
    }

    private static void WarnIfStuck(Thread poster)
    {
        if (!poster.Join(HoldCap))
            Console.Error.WriteLine("script oracle: tapwitness: the posting thread never returned from the hook");
    }

    /// <summary>
    /// The three things every declaration probe asks, and the one that separates them: the
    /// handler ran, the tap recorded no completion for the event, and the loss was declared by
    /// the account this probe is about. `pass` is the pass and the account together, so a
    /// probe that has to release its hold between them can do so around this call.
    /// </summary>
    private static int Declared(EventTap tap, SchedulerHarness h, string answer, string from,
        bool expectLedger, string silent, Action pass)
    {
        SupportedEventList.Events type = SupportedEventList.Events.DATASERVER;
        int before = tap.Dones.Count(d => d.Type == type);
        string declared = null;
        bool ledger = false;
        string other = null;
        try
        {
            pass();
        }
        catch (LostEventException e)
        {
            declared = e.Describe("tapwitness");
            ledger = e.Ledger;
        }
        catch (Exception e)
        {
            other = e.ToString();
        }

        int after = tap.Dones.Count(d => d.Type == type);
        bool said = Said(h, answer);
        Console.WriteLine("script oracle: tapwitness: the pass ran, the script "
            + (said ? "said its line" : "said nothing")
            + ", and the tap recorded " + before.ToString(CultureInfo.InvariantCulture)
            + " dataserver completion(s) before the pass and " + after.ToString(CultureInfo.InvariantCulture) + " after it");

        // The handler ran: without that the pass proves nothing, because an event dropped
        // for no handler is also one no observation names.
        if (!said) return Fail("the dataserver handler did not run, so the witness proved nothing");

        // The tap recorded no completion for it: the loss is to the tap, and a completion
        // here would mean the tap had observed the event after all.
        if (after != before) return Fail("the tap recorded a completion for the event it was meant to lose");

        if (other is not null) return Fail("the account threw something other than a declared loss:\n" + other);

        if (declared is null) return Fail(silent);

        // And it came from the account this probe is about: the other one can hold a post
        // only where its scan found one, so a declaration from it here would mean the
        // ordering was not the one under test.
        if (ledger != expectLedger)
        {
            return Fail((expectLedger ? "the tap's own account" : "the engine's ledger")
                + " declared the loss, so this probe did not exercise the window it names (Q853's FIX)");
        }

        Console.WriteLine("script oracle: tapwitness: declared by " + from + " — " + declared);
        return 0;
    }

    private static bool Said(SchedulerHarness h, string message)
        => h.SaidOn.Any(s => s.Channel == 0 && s.Message == message);

    private static int Fail(string message)
    {
        Console.Error.WriteLine("script oracle: tapwitness: " + message);
        return 1;
    }
}