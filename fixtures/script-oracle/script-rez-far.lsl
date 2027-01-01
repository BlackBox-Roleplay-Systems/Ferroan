// Q450f: a position more than 10 m from the calling prim. RezChecked
// 6466-6469 shouts the distance text and returns, with no sleep.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezObject("box", <12.5, 60.0, 23.0>, ZERO_VECTOR, ZERO_ROTATION, 7);
    }
}