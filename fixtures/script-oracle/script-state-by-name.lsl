// Q509a (P4.G12.12b). Every answer is one say on channel 0 as
// "label figure". The figures are the three calls' own answers and not
// verdicts, because 0 and 1 are what both engines answer.

string CALLEE = "script1";
string MISSING = "nosuch";

default
{
    state_entry()
    {
        // A second script that is running answers 1, and the caller's
        // own name answers 1 through the same scan (2934-2935).
        llSay(0, "ss_run " + (string)llGetScriptState(CALLEE));
        llSay(0, "ss_self " + (string)llGetScriptState("script2"));

        // The stop, and the read inside the same drive. The pending
        // entry answers the state asked for and not the applied one, so
        // this is 0 where the engine's own flag is still on.
        llSetScriptState(CALLEE, FALSE);
        llSay(0, "ss_pending_stop " + (string)llGetScriptState(CALLEE));

        // The reset of a script just stopped. The gate at 2852 reads
        // the same figure and returns, so nothing is queued and the
        // script is not restarted: the SL wiki's caveat the pin carries
        // in its own comment above the body.
        llResetOtherScript(CALLEE);
        llSay(0, "ss_gate " + (string)llGetScriptState(CALLEE));

        // The same figure after the engine has taken the request up.
        llSleep(0.5);
        llSay(0, "ss_applied_stop " + (string)llGetScriptState(CALLEE));

        // The start, its pending figure, and the applied one.
        llSetScriptState(CALLEE, TRUE);
        llSay(0, "ss_pending_start " + (string)llGetScriptState(CALLEE));
        llSleep(0.5);
        llSay(0, "ss_applied_start " + (string)llGetScriptState(CALLEE));

        // The three misses. The read answers 0 and shouts; the other
        // two shout and answer nothing. Each shout stands where its
        // call stood, on DEBUG_CHANNEL.
        llSay(0, "ss_miss_read " + (string)llGetScriptState(MISSING));
        llResetOtherScript(MISSING);
        llSetScriptState(MISSING, TRUE);
        llSay(0, "ss_miss_done");

        // The reset that is not gated. The target is running here, so
        // 2852 lets it through and the engine restarts it: the caller's
        // own figure is 1 after the sleep, and the target's entry has
        // run a second time on channel 1 with its global back at 1.
        // The gate above declined the same call on the same script once
        // it was stopped, so the pair is the gate and not the call.
        llResetOtherScript(CALLEE);
        llSleep(0.5);
        llSay(0, "ss_reset_running " + (string)llGetScriptState(CALLEE));
    }
}