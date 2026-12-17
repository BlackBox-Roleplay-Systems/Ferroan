// P4.F3.1's speaker: this section's calls, nothing else.
default
{
    state_entry()
    {
        llWhisper(0, llGetSubString("😀", 0, 0));
        llSay(0, llGetSubString("😀", 0, 0));
        llShout(0, llGetSubString("😀", 1, 1));
        llWhisper(0, "a" + llGetSubString("😀", 0, 0) + "b");
    }
}
