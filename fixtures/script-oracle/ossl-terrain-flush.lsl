default
{
    state_entry()
    {
        llSay(0, "flush-before");
        osTerrainFlush();
        llSay(0, "flush-between");
        osTerrainFlush();
        llSay(0, "flush-after");
    }
}
