// P4.F3.1's speaker: this section's calls, nothing else.
default
{
    state_entry()
    {
        llWhisper(0, "😀");
        llSay(0, "😀");
        llShout(0, "😀");
        llWhisper(0, llGetSubString("😀", 0, 1));
    }
}
