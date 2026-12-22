default
{
    state_entry()
    {
        llSay(0, "before");
        osSetTerrainHeight(10, 20, 76.5);
        llSay(0, "after");
    }
}
