default
{
    state_entry()
    {
        llSay(0, "before");
        osTerrainFlush();
        llSay(0, "after");
    }
}
