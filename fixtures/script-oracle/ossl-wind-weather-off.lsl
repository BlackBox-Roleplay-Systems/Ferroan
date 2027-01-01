default
{
    state_entry()
    {
        osSetWindParam("SimpleRandomWind", "strength", 7.5);
        llSay(0, "weather-off-set");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
    }
}
