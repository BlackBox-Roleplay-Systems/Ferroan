default
{
    state_entry()
    {
        llSay(0, "name " + osSetPenColor("base ", "Red"));
        llSay(0, "vec " + osSetPenColor("v ", <1, 0, 0>));
        llSay(0, "alpha " + osSetPenColor("a ", <0.5, 0.25, 0>, 0.5));
        llSay(0, "thirds " + osSetPenColor("t ", <0.3, 0.7, 1.0>, 1.0));
        llSay(0, "low " + osSetPenColor("", <-0.5, 0, 0>, -0.2));
        llSay(0, "high " + osSetPenColor("", <2, 1, 0>, 1.5));
    }
}
