// Q371's os-body section: the found prim, the invalid key and the
// missing key, in that order; the script goes on through both shouts.
default
{
    state_entry()
    {
        llSay(0, "os entry");
        llSay(0, "good fire");
        osMessageObject("00000000-0000-0000-0000-000003710005", "hello ds");
        llSay(0, "good done");
        llSay(0, "bad fire");
        osMessageObject("not-a-uuid", "x");
        llSay(0, "bad done");
        llSay(0, "missing fire");
        osMessageObject("00000000-0000-0000-0000-00000371000f", "x");
        llSay(0, "missing done");
    }
}
