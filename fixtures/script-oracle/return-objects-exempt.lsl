default
{
    state_entry()
    {
        llSay(0, "exempt_by_owner_script_owner=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004560", 1)));
        llSay(0, "exempt_by_owner_estate_owner=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004563", 1)));
        llSay(0, "exempt_by_owner_manager=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004564", 1)));
        llSay(0, "exempt_by_owner_group=" + (string)(llReturnObjectsByOwner("00000000-0000-0000-0000-000000004565", 1)));
        llSay(0, "exempt_by_id_all=" + (string)(llReturnObjectsByID(["00000000-0000-0000-0000-000000004573", "00000000-0000-0000-0000-000000004575", "00000000-0000-0000-0000-000000004574", "00000000-0000-0000-0000-000000004576"])));
    }
}
