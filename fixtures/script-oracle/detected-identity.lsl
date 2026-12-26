IdentityRead(string tag, integer n)
{
    llSay(0, tag + " name " + llDetectedName(n));
    llSay(0, tag + " key " + (string)llDetectedKey(n));
    llSay(0, tag + " owner " + (string)llDetectedOwner(n));
    llSay(0, tag + " type " + (string)llDetectedType(n));
    llSay(0, tag + " group " + (string)llDetectedGroup(n));
    llSay(0, tag + " linknum " + (string)llDetectedLinkNumber(n));
    llSay(0, tag + " rezzer " + (string)llDetectedRezzer(n));
    list dmg = llDetectedDamage(n);
    integer dn = llGetListLength(dmg);
    llSay(0, tag + " damage n " + (string)dn);
    if (dn > 0)
    {
        llSay(0, tag + " damage 0 " + (string)llList2Float(dmg, 0));
        llSay(0, tag + " damage 1 " + (string)llList2Integer(dmg, 1));
        llSay(0, tag + " damage 2 " + (string)llList2Float(dmg, 2));
    }
}

default
{
    state_entry()
    {
        IdentityRead("start", 0);
    }
    touch_start(integer num_detected)
    {
        llSay(0, "touch n " + (string)num_detected);
        IdentityRead("touch", 0);
        IdentityRead("far", 1);
    }
    collision_start(integer num_detected)
    {
        llSay(0, "collide n " + (string)num_detected);
        IdentityRead("collide", 0);
        IdentityRead("one", 1);
        IdentityRead("far", 2);
    }
}
