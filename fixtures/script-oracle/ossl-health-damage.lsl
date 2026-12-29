default
{
    state_entry()
    {
        osCauseDamage("00000000-0000-0000-0000-000000005321", 10.0);
        llSay(0, "damage-called");
    }
}
