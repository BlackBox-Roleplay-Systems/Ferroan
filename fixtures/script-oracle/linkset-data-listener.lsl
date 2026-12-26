// P4.G4.1's listener: in the child prim of the same linkset, it hears
// every linkset_data the writer's calls post.
default
{
    state_entry()
    {
        llSay(0, "listener entry");
    }
    linkset_data(integer action, string name, string value)
    {
        llSay(0, "listener got " + (string)action + " " + name + " " + value);
    }
}
