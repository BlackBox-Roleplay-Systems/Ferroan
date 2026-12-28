// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// `tapwitness`: the tool's own witness for the loss test in EventTap (Q853).
//
// Q853's ruling, point 4, asks for one ordering to be witnessed rather than hoped
// for: the reply is in the scheduler's local batch, a short DATASERVER handler
// finishes inside that pass, and the tap declares the loss instead of returning
// normally with nothing recorded. The review of e3ffdd833b reached that ordering
// against the pin with scheduling barriers, and the pin gets no new seam, so the
// hold is inside the tool: EventTap.HookHold, which the work-arrived hook calls
// after it has accounted for the post and before it taps. A run leaves it null.
//
// The witness builds the smallest scene a script can be rez'd into, rez's one
// script whose dataserver handler says a single line, posts the answer from a
// second thread — the posting thread blocks in the hook, so the witness thread is
// the one free to run the pass — and runs one pass of the execution scheduler.
// The handler finishes inside it, the event's Completed is called with no wrapper
// installed, and nothing the tap reads names it any more, so AccountPosts names
// the post.
//
// What the witness asks for is the whole of it: the handler ran (the script said
// its line), the tap recorded no completion for the event, and the pass declared
// the loss. Exit 0 is that. Exit 1 is any part of it failing, and in particular a
// pass that returns normally with zero completions — which is what the tool did
// before the account, and the ordering it could not see.
//
// It is dispatched from Program.Main before a run's plan is read, as `hostlock`
// is. It writes no fixture and takes no run root; the one folder it makes is the
// saved-state folder every harness of this assembly reaches for (WorkerState.cs),
// which outside a run it is given under the system's temp folder and removed at
// the end.

namespace Ferroan.ScriptOracle;

internal static class TapWitness
{
    /// <summary>The script whose dataserver answer is the witness. One handler, one
    /// chat line, and nothing that posts an event of its own: a syscall return would
    /// reach the hook inside the handler, the hook would tap, and TapDrained would
    /// observe the running event and pay the account before the pass was over
    /// (LSLSystemAPI.cs 1539-1544 — llSay is inline, where the deferring calls go
    /// through PhloxEngine.SysReturn at 2429-2437).</summary>
    private const string Script =
        "default\n{\n    state_entry()\n    {\n    }\n"
        + "    dataserver(key query_id, string data)\n    {\n        llSay(0, \"ds\");\n    }\n}\n";

    private const string Said = "ds";

    /// <summary>The bound on the whole witness, and the bound on the wait for the
    /// hook to hold. Both are bounds on a thread switch and a reflection read, and
    /// a witness that needs more than this is not witnessing the ordering.</summary>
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
        // pass, which is what the ruling's probe asks for.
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

        // The hold, armed once and disarmed on the first DATASERVER post: every other
        // hook call of the witness — a wake with nothing posted, a syscall return —
        // passes through it untouched, or the pass below would block on its own.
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
            // The post goes on a thread of its own because the hook blocks the thread
            // that posts: PostEvent puts the post in the pending list, releases that
            // list's lock and calls the work-arrived callback (PhloxExecutionScheduler.cs
            // 754-759), so the witness thread is the one free to run the pass that
            // takes the post out — which is the ordering the ruling names, and the one
            // a reply posted on the thread pool reaches in production
            // (LSLSystemAPI.cs 16780 dispatches the lookup, PhloxEngine.cs 2137-2160
            // posts the answer back).
            var poster = new Thread(() =>
            {
                // The last step of the real reply path, and the public one:
                // PhloxEngine.PostScriptEvent builds the PostedEvent and hands it to
                // the execution scheduler's PostEvent, which is what
                // PostDataserverToPrim calls for a dataserver answer.
                if (!h.Engine.PostScriptEvent(item, "dataserver", new object[] { "witness", Said }))
                    throw new InvalidOperationException("the engine would not post the witness dataserver answer");
            })
            { IsBackground = true, Name = "tapwitness-poster" };
            poster.Start();
            if (!held.Wait(HoldCap))
                throw new TimeoutException(
                    "the work-arrived hook never held on the dataserver post, so the pass would not have found it in the scheduler's local batch");

            // One pass of the execution scheduler, and nothing else: no tap, no baseline.
            // ProcessEventQueue takes the post out of the pending list under that list's
            // lock (1724-1732), the handler runs and finishes inside the pass, and
            // Completed is called with no wrapper installed.
            int before = tap.Dones.Count(d => d.Type == SupportedEventList.Events.DATASERVER);
            string declared = null;
            try
            {
                tap.ExePass();
            }
            catch (LostEventException e)
            {
                declared = e.Describe("tapwitness");
            }
            finally
            {
                release.Set();
                if (!poster.Join(HoldCap))
                    Console.Error.WriteLine("script oracle: tapwitness: the posting thread never returned from the hook");
            }

            bool said = h.SaidOn.Any(s => s.Channel == 0 && s.Message == Said);
            int after = tap.Dones.Count(d => d.Type == SupportedEventList.Events.DATASERVER);
            Console.WriteLine("script oracle: tapwitness: the pass ran, the script "
                + (said ? "said its line" : "said nothing")
                + ", and the tap recorded " + before.ToString(CultureInfo.InvariantCulture)
                + " dataserver completion(s) before the pass and " + after.ToString(CultureInfo.InvariantCulture) + " after it");

            // The handler ran: without that the pass proves nothing, because an event
            // dropped for no handler is also one no observation names.
            if (!said)
            {
                Console.Error.WriteLine("script oracle: tapwitness: the dataserver handler did not run, so the witness proved nothing");
                return 1;
            }

            // The tap recorded no completion for it: the loss is to the tap, and a
            // completion here would mean the tap had observed the event after all.
            if (after != before)
            {
                Console.Error.WriteLine("script oracle: tapwitness: the tap recorded a completion for the event it was meant to lose");
                return 1;
            }

            if (declared is null)
            {
                Console.Error.WriteLine(
                    "script oracle: tapwitness: the pass returned normally and nothing was declared — the lost event went unwitnessed (Q853's ruling, point 4)");
                return 1;
            }

            Console.WriteLine("script oracle: tapwitness: declared — " + declared);
            return 0;
        }
        finally
        {
            tap.HookHold = null;
        }
    }
}