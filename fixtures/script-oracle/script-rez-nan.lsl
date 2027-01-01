// Q450f: a rotation holding one NaN component. RezChecked 6463 tests the
// rotation before the 10 m rule at 6466 and the lookup at 6472, and
// RezRotationIsNaN 6530-6535 shouts the invalid-position text and
// returns with no sleep.
default
{
    state_entry()
    {
        llSay(0, "start");
        llRezObject("box", <12.5, 40.0, 23.0>, ZERO_VECTOR, <llSqrt(-1.0), 0.0, 0.0, 1.0>, 7);
    }
}