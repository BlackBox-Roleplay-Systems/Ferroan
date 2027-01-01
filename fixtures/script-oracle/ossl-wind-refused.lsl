default
{
    state_entry()
    {
        osSetWindParam("SimpleRandomWind", "strength", 9.0);
        llSay(0, "set-refused");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
    }
}
