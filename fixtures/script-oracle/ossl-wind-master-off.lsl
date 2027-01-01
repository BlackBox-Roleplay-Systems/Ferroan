default
{
    state_entry()
    {
        llSay(0, "master-off-before");
        osWindActiveModelPluginName();
        llSay(0, "master-off-never");
    }
}
