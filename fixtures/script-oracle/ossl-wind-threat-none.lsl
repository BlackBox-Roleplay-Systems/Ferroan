default
{
    state_entry()
    {
        llSay(0, "threat-none-before");
        llSay(0, "name " + osWindActiveModelPluginName());
        osSetWindParam("SimpleRandomWind", "strength", 13.0);
        llSay(0, "threat-none-never");
    }
}
