// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// One engine's event posts against one engine's observations (Q853's FIX).
//
// A tap's own account can only name a post the hook's scan found in the pending
// list, so a post the scheduler took out of that list first — `PostEvent` releases
// the list's lock and then calls the work-arrived callback (PhloxExecutionScheduler.cs
// 754-759), and `ProcessEventQueue` copies the list and clears it under that lock
// before running anything (1724-1732) — is a post the account never held and the
// loss check therefore never sees. The review of 27 December 2026 names that window
// and gives the count the pin does allow: the hook runs on the posting thread inside
// the call, so it can tell who called it, and a stack walk shows whether `PostEvent`
// or `PostGrabUpdate` is the caller. That count is exact whether or not the
// scheduler has already taken the post.
//
// Beside it stands the other half of the comparison, and it is not a count of this
// tap's item: the hook that missed a post cannot know which item it was for, so the
// observations are every event any scan of any tap on this engine ever named — in
// the pending list (all items, not only the scanning tap's), on a script's own queue
// or running. Events are compared by reference, so an event the pin re-posts —
// `InjectDeferredEvents` hands the same `PostedEvent` back to `PostEvent` at 3525-3532
// — is one event seen once, and the count the pin keeps of what it dropped for an
// unloaded item rides along in the declaration as a diagnostic rather than being
// subtracted from the test.
//
// The ledger is per engine and not per tap because both halves of the comparison are
// engine-wide, and it is shared through `SchedulerHarness.Ledger` so the taps of one
// engine — a group pump builds several — read one pair of numbers. It observes
// nothing and wraps nothing: like `EventTap`'s account it writes no recording.

namespace Ferroan.ScriptOracle;

/// <summary>
/// Two numbers over the whole life of one engine's taps: how many event posts the
/// work-arrived hook has counted, and how many distinct events any tap's scan has
/// named. More posts than observations at the end of a pass means a post was taken
/// and disposed of before any scan named it, which is <see cref="LostEventException" />
/// and not a recording result.
/// </summary>
internal sealed class TapLedger
{
    private readonly object m_lock = new();
    private readonly HashSet<PostedEvent> m_seen = new(ReferenceEqualityComparer.Instance);
    private long m_posts;

    /// <summary>
    /// The tap whose hook is the outermost one on this engine, and so the one whose
    /// hook call is the first thing <c>PostEvent</c>'s callback reaches. Installing a
    /// hook wraps whatever the field held, so the tap built last is the outermost; the
    /// inner taps of a group pump each run their own scan and tap inside the same
    /// callback, and only the outermost counts the post. Without this a group of n taps
    /// would count n posts for one, and the ledger would declare a loss on every set
    /// that pumps a group.
    /// </summary>
    internal EventTap Outermost;

    /// <summary>Counts one event post, once its hook call has finished observing.</summary>
    public void NotePost()
    {
        lock (m_lock) m_posts++;
    }

    /// <summary>
    /// Records one event as seen, by reference. Called for every entry of the pending
    /// list whatever item it belongs to, and for every event a tap finds on a script's
    /// own queue or running.
    /// </summary>
    public void NoteSeen(PostedEvent evt)
    {
        if (evt is null) return;
        lock (m_lock) m_seen.Add(evt);
    }

    /// <summary>The two numbers, read together so the difference is one of one instant.</summary>
    public (long Posts, int Seen) Totals
    {
        get
        {
            lock (m_lock) return (m_posts, m_seen.Count);
        }
    }

    /// <summary>
    /// Forgets both numbers. A declared loss ends the attempt that declared it — the
    /// child starts the set once more on a fresh harness and ledger — but the manager's
    /// ruling of 27 December 2026 asks for the reset beside the declaration, so a loss
    /// that is ever caught and carried past keeps the count from drifting.
    /// </summary>
    public void Reset()
    {
        lock (m_lock)
        {
            m_posts = 0;
            m_seen.Clear();
        }
    }
}