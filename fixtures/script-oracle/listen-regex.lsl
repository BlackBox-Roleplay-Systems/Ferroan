// P4.F3.3's regex script: the four bitfields and the empty name,
// then the two bad patterns and the bad key. The tool delivers its
// nine lines inside the llSleep, so the file's order is the run's.
default
{
    state_entry()
    {
        integer a = osListenRegex(71, "Reg.*", NULL_KEY, "", 1);
        integer b = osListenRegex(72, "", NULL_KEY, "match.*", 2);
        integer c = osListenRegex(73, "Reg.*", NULL_KEY, "match.*", 3);
        integer d = osListenRegex(74, "Exact", NULL_KEY, "text", 0);
        integer e = osListenRegex(75, "", NULL_KEY, "", 1);
        llSay(0, "reg name " + (string)a);
        llSay(0, "reg msg " + (string)b);
        llSay(0, "reg both " + (string)c);
        llSay(0, "reg neither " + (string)d);
        llSay(0, "reg empty " + (string)e);
        integer f = osListenRegex(76, "(unclosed", NULL_KEY, "", 1);
        integer g = osListenRegex(77, "", NULL_KEY, "(unclosed", 2);
        integer i = osListenRegex(78, "", "not-a-key", "", 0);
        llSay(0, "reg badname " + (string)f);
        llSay(0, "reg badmsg " + (string)g);
        llSay(0, "reg badkey " + (string)i);
        llSleep(1.0);
    }
    listen(integer c, string n, key k, string m)
    {
    }
}
