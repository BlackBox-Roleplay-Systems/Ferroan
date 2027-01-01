default
{
    state_entry()
    {
        llSay(0, "get-threat-before");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "get-threat-never");
    }
}
