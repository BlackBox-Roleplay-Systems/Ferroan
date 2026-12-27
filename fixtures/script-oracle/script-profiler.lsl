// Q509b (P4.G12.12c). Every result is one say on channel 0 as
// "label verdict". The verdicts and not the figures: the two engines
// count a script's memory differently, so only the shape of the peak
// is the same on both.

string VERD(integer x)
{
    if (x > 0) return "vpositive";
    if (x < 0) return "vnegative";
    return "vzero";
}

string CMP(integer a, integer b)
{
    if (a == b) return "vequal";
    if (a > b) return "vrose";
    return "vfell";
}

integer DEEP(integer n)
{
    integer a = n;
    if (n == 0)
    {
        return llGetSPMaxMemory();
    }
    integer r = DEEP(n - 1);
    if (a < 0)
    {
        return r - 1;
    }
    return r;
}

// The bulk the boundary witness stores: a string of some 40000 bytes,
// far above a call frame, so the two placements cannot be told apart
// by a frame's 56 bytes either way. The counter is declared beside the
// other locals and not in the walk's initializer: the pin's grammar
// takes an expression there and not a declaration: Q348's compile probe
// recorded the refusal and Q505 the fact Q476's set carries.
string BULK(integer n)
{
    string s = "";
    integer i = 0;
    for (i = 0; i < n; i += 1)
    {
        s += "0123456789";
    }
    return s;
}

// The boundary witness's two globals. KEEP is stored in state_entry and
// dropped in changed; BASE is the peak with nothing stored.
string KEEP;
integer BASE;

default
{
    state_entry()
    {
        // Before a script asks for profiling the peak is zero, and it
        // stays zero through a call that grows memory.
        llSay(0, "sp_before " + VERD(llGetSPMaxMemory()));

        // Profiling on: the peak becomes positive and rises with a
        // deeper call. Starting it resets the peak to the usage at
        // that moment, which is why sp_on is positive rather than the
        // sum of everything the script has allocated.
        llScriptProfiler(1);
        integer p1 = DEEP(8);
        llSay(0, "sp_on " + VERD(p1));
        integer p2 = DEEP(24);
        llSay(0, "sp_rise " + CMP(p2, p1));

        // Profiling off with 0: the peak is not reset, so a shallow
        // read still answers the high-water mark, and a deeper call
        // folds nothing into it. A flag cleared before the sample
        // would lose everything allocated since the last event
        // boundary, which is the order the pin's own comment names.
        llScriptProfiler(0);
        integer p3 = llGetSPMaxMemory();
        llSay(0, "sp_noreset " + CMP(p3, p2));
        integer p4 = DEEP(48);
        llSay(0, "sp_frozen " + CMP(p4, p2));

        // 3 is neither 0 nor 1. Only the low bit is read, so 3 turns
        // profiling on and the peak rises again from the reset.
        llScriptProfiler(3);
        integer p5 = DEEP(64);
        llSay(0, "sp_flag3 " + CMP(p5, p4));

        // 2 has the low bit clear, so it turns profiling off and the
        // peak freezes at what the deeper call above left it.
        llScriptProfiler(2);
        integer p6 = DEEP(80);
        llSay(0, "sp_flag2 " + CMP(p6, p5));

        // The event-boundary pair, first half. Profiling back on from
        // off resets the peak to the usage at this call, and the read
        // takes that usage as the peak, so BASE is the peak with
        // nothing stored. A large global is then stored and not read.
        llScriptProfiler(1);
        BASE = llGetSPMaxMemory();
        llSay(0, "sp_reset " + VERD(BASE));
        KEEP = BULK(4000);
    }

    // The second handler of the same start, and the witness's second
    // half. The load posts state_entry and then the arrival changed,
    // both pending before the first pass (PhloxExecutionScheduler.cs
    // 536-583 at Pin10, the start sequence's own order), so this
    // handler starts in the same drive as the one above. Measured at
    // the pin, it folds nothing before running: the peak at this read
    // is the peak with nothing stored, and the usage the read's own
    // fold sees is already the dropped one. The pin's one sampling
    // site is StartEvent (3138-3144, the call commented `// Event
    // boundary` at 3143), reached only when the event queue is popped
    // for a script whose run state is Waiting (1847-1858); an event
    // popped otherwise is queued (1866) and delivered by
    // TransitionToWait's drain (1545), which calls DoEvent and samples
    // nothing. This handler reaches the drain, so the two handlers of
    // one start carry no sample between them on either side.
    changed(integer change)
    {
        KEEP = "";
        integer after = llGetSPMaxMemory();
        llSay(0, "sp_drop " + CMP(after, BASE));
    }
}