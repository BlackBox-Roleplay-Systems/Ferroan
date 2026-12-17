// Q450d: llRezObject rezzes the object out of this prim's task inventory.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezObject("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
    object_rez(key id)
    {
        llSay(0, "rez " + (string)(id != NULL_KEY));
    }
}