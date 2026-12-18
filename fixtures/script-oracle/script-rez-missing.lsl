// Q450d: a name the prim's inventory does not hold. RezChecked 6472-6477
// shouts the not-found text and sleeps 100 ms; nothing is rezzed.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezObject("nowhere", <12.5, 40.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}