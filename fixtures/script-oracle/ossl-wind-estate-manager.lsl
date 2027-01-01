default
{
    state_entry()
    {
        llSay(0, "estate-manager-before");
        llSay(0, "name " + osWindActiveModelPluginName());
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        osSetWindParam("SimpleRandomWind", "strength", 3.5);
        llSay(0, "estate-manager-set");
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "estate-manager-done");
    }
}
