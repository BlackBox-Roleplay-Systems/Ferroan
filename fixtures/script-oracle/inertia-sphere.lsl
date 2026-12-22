default
{
    state_entry()
    {
        osSetInertiaAsSphere(10.0, 0.5, <1.0,1.0,1.0>);
        osSetInertiaAsSphere(-1.0, 1.0, <0.0,0.0,0.0>);
    }
}
