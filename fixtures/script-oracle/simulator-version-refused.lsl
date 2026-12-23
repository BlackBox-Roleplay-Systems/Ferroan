default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "version=[" + osGetSimulatorVersion() + "]");
    }
}
