default
{
    state_entry()
    {
        osSetInertiaAsCylinder(12.0, 2.0, 4.0, <9.0,9.0,9.0>, <0.0,0.0,0.0,1.0>);
        osSetInertiaAsCylinder(-1.0, 1.0, 1.0, <0.0,0.0,0.0>, <0.0,0.0,0.0,1.0>);
    }
}
