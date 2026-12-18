default
{
    state_entry()
    {
        llSay(0, "five " + osDrawLine("", 0, 0, 10, 20));
        llSay(0, "three " + osDrawLine("base ", 5, 6));
        llSay(0, "chain " + osDrawLine(osDrawLine("", 1, 2, 3, 4), 5, 6));
        llSay(0, "negative " + osDrawLine("", -12, -34, -56, -78));
        llSay(0, "large " + osDrawLine("", 2147483647, -2147483647, 1000000, 2000000));
    }
}
