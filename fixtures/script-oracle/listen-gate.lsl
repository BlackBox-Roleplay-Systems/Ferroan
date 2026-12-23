// P4.F3.3's gate script: osListenRegex with a pattern that does not
// parse, under Allow_osListenRegex = false. The gate runs before the
// pattern check, so the script stops and never answers -1.
default
{
    state_entry()
    {
        llSay(0, "mark before");
        integer h = osListenRegex(81, "(unclosed", NULL_KEY, "", 1);
        llSay(0, "mark after " + (string)h);
    }
}
