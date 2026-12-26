// Q371's walk section: one message to the child at link 2.
default
{
    state_entry()
    {
        llSay(0, "walk fire 2 999");
        llMessageLinked(2, 999, "walk", NULL_KEY);
        llSay(0, "walk fired");
    }
}
