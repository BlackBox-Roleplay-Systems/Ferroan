default
{
    state_entry()
    {
        llSay(0, "name " + osWindActiveModelPluginName());
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        osSetWindParam("SimpleRandomWind", "strength", 3.5);
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        osSetWindParam("SimpleRandomWind", "no-such-param", 9.0);
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "get unknown-param " + (string)((integer)osGetWindParam("SimpleRandomWind", "no-such-param")));
        llSay(0, "get case " + (string)((integer)osGetWindParam("SimpleRandomWind", "STRENGTH")));
        llSay(0, "get unknown-model " + (string)((integer)osGetWindParam("FerroanRecordingHasNoWindModel", "strength")));
        osSetWindParam("FerroanRecordingHasNoWindModel", "strength", 1.0);
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "get empty-plugin " + (string)((integer)osGetWindParam("", "strength")));
        llSay(0, "get empty-param " + (string)((integer)osGetWindParam("SimpleRandomWind", "")));
        osSetWindParam("", "", 2.0);
        llSay(0, "name " + osWindActiveModelPluginName());
        llSay(0, "get strength " + (string)((integer)osGetWindParam("SimpleRandomWind", "strength")));
        llSay(0, "params-done");
    }
}
