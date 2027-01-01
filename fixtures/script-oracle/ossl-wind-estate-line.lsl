default
{
    state_entry()
    {
        llSay(0, "estate-line-before");
        llSay(0, "name " + osWindActiveModelPluginName());
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        osSetWindParam("SimpleRandomWind", "strength", 11.0);
        llSay(0, "estate-line-never");
    }
}
