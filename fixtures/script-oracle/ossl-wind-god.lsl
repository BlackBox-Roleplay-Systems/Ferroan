default
{
    state_entry()
    {
        osSetWindParam("SimpleRandomWind", "strength", 5.25);
        llSay(0, "god-set");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
    }
}
