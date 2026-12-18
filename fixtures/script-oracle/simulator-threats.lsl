default
{
    state_entry()
    {
        llSay(0, "stats-len " + (string)llGetListLength(osGetRegionStats()));
        llSay(0, "version " + osGetSimulatorVersion());
        llSay(0, "mem " + (string)osGetSimulatorMemory());
        llSay(0, "memkb " + (string)osGetSimulatorMemoryKB());
        llSay(0, "cmd " + (string)osConsoleCommand("q545-noop"));
        llSay(0, "done");
    }
}
