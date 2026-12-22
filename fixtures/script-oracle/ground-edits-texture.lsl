default
{
    state_entry()
    {
        llSay(0, "get0 " + llGetGroundTexture(0));
        llSay(0, "get1 " + llGetGroundTexture(1));
        llSay(0, "get2 " + llGetGroundTexture(2));
        llSay(0, "get3 " + llGetGroundTexture(3));
        llSetGroundTexture("00000000-0000-0000-0000-000004580031", 0);
        llSay(0, "set_corner0 " + llGetGroundTexture(0));
        llSetGroundTexture("00000000-0000-0000-0000-000004580032", 1);
        llSay(0, "set_corner1 " + llGetGroundTexture(1));
        llSetGroundTexture("00000000-0000-0000-0000-000004580033", 2);
        llSay(0, "set_corner2 " + llGetGroundTexture(2));
        llSetGroundTexture("00000000-0000-0000-0000-000004580034", 3);
        llSay(0, "set_corner3 " + llGetGroundTexture(3));
        llSetGroundTexture("My Ground Texture", 2);
        llSay(0, "set_named " + llGetGroundTexture(2));
        llSetGroundTexture("No Such Texture", 3);
        llSay(0, "set_missing " + llGetGroundTexture(3));
        llSetGroundTexture("00000000-0000-0000-0000-000000000000", 0);
        llSay(0, "set_zero " + llGetGroundTexture(0));
        llSetGroundTexture("00000000-0000-0000-0000-000004580035", 7);
        llSay(0, "set_corner_high " + llGetGroundTexture(3));
        llSay(0, "get_corner_low " + llGetGroundTexture(-1));
        llSay(0, "get_corner_high " + llGetGroundTexture(99));
    }
}
