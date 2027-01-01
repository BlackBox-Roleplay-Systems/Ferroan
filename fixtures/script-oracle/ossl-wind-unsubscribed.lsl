default
{
    state_entry()
    {
        llSay(0, "unsubscribed-before");
        osSetWindParam("SimpleRandomWind", "strength", 9.0);
        llSay(0, "unsubscribed-set");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "unsubscribed-done");
    }
}
