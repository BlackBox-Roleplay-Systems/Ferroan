default
{
    state_entry()
    {
        llSay(0, "before");
        float f = osPerlinNoise2D(0.5, 0.5, 2, 0.5);
        llSay(0, "after " + (string)f);
    }
}
