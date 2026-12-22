default
{
    state_entry()
    {
        osSetTerrainTexture(0, "not-a-key");
        osSetTerrainTexture(1, "");
    }
}
