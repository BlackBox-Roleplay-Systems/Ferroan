// P4.19c's listen script: the filter chain Phlox applies, in order -
// channel, then distance, then name, key and message. Each listen
// adds one filter over the plain channel 11; the script's own say on
// its own channel is the self case.
default
{
    state_entry()
    {
        llListen(11, "", NULL_KEY, "");
        llListen(12, "Named", NULL_KEY, "");
        llListen(13, "", "00000000-0000-0000-0000-000000007777", "");
        llListen(14, "", NULL_KEY, "exact words");
        llSay(11, "myself");
    }
    listen(integer channel, string name, key id, string message)
    {
    }
}
