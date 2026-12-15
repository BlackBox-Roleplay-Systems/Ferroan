// == env ==
default {
    state_entry() {
        llSay(0, "agent_limit " + llGetEnv("agent_limit"));
        llSay(0, "dynamic_pathfinding " + llGetEnv("dynamic_pathfinding"));
        llSay(0, "estate_id " + llGetEnv("estate_id"));
        llSay(0, "estate_name " + llGetEnv("estate_name"));
        llSay(0, "frame_number " + llGetEnv("frame_number"));
        llSay(0, "region_cpu_ratio " + llGetEnv("region_cpu_ratio"));
        llSay(0, "region_idle " + llGetEnv("region_idle"));
        llSay(0, "region_product_name " + llGetEnv("region_product_name"));
        llSay(0, "region_product_sku " + llGetEnv("region_product_sku"));
        llSay(0, "region_start_time " + llGetEnv("region_start_time"));
        llSay(0, "region_up_time " + llGetEnv("region_up_time"));
        llSay(0, "sim_channel " + llGetEnv("sim_channel"));
        llSay(0, "sim_version " + llGetEnv("sim_version"));
        llSay(0, "simulator_hostname " + llGetEnv("simulator_hostname"));
        llSay(0, "region_max_prims " + llGetEnv("region_max_prims"));
        llSay(0, "region_object_bonus " + llGetEnv("region_object_bonus"));
        llSay(0, "whisper_range " + llGetEnv("whisper_range"));
        llSay(0, "chat_range " + llGetEnv("chat_range"));
        llSay(0, "shout_range " + llGetEnv("shout_range"));
        llSay(0, "grid " + llGetEnv("grid"));
        llSay(0, "script_engine " + llGetEnv("script_engine"));
        llSay(0, "region_size_x " + llGetEnv("region_size_x"));
        llSay(0, "region_size_y " + llGetEnv("region_size_y"));
        llSay(0, "region_size_z " + llGetEnv("region_size_z"));
        llSay(0, "short_version " + llGetEnv("short_version"));
        llSay(0, "long_version " + llGetEnv("long_version"));
        llSay(0, "platform " + llGetEnv("platform"));
        llSay(0, "grid_management " + llGetEnv("grid_management"));
        llSay(0, "grid_nick " + llGetEnv("grid_nick"));
        llSay(0, "grid_name " + llGetEnv("grid_name"));
        llSay(0, "no_such_key " + llGetEnv("no_such_key"));
        llSay(0, "AGENT_LIMIT " + llGetEnv("AGENT_LIMIT"));
        llSay(0, "env done");
    }
}
// == pos-local ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("Unit test region", DATA_SIM_POS);
        if (gQ != NULL_KEY) llSay(0, "pos-local key");
        else llSay(0, "pos-local null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "pos-local ds " + data);
    }
}
// == status-local ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("Unit test region", DATA_SIM_STATUS);
        if (gQ != NULL_KEY) llSay(0, "status-local key");
        else llSay(0, "status-local null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "status-local ds " + data);
    }
}
// == rating-local ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("Unit test region", DATA_SIM_RATING);
        if (gQ != NULL_KEY) llSay(0, "rating-local key");
        else llSay(0, "rating-local null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "rating-local ds " + data);
    }
}
// == release-local ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("Unit test region", 128);
        if (gQ != NULL_KEY) llSay(0, "release-local key");
        else llSay(0, "release-local null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "release-local ds " + data);
    }
}
// == code99 ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("Unit test region", 99);
        if (gQ != NULL_KEY) llSay(0, "code99 key");
        else llSay(0, "code99 null");
    }
}
// == case-local ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("UNIT TEST REGION", DATA_SIM_STATUS);
        if (gQ != NULL_KEY) llSay(0, "case-local key");
        else llSay(0, "case-local null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "case-local ds " + data);
    }
}
// == pos-neighbour ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NeighbourRegion", DATA_SIM_POS);
        if (gQ != NULL_KEY) llSay(0, "pos-neighbour key");
        else llSay(0, "pos-neighbour null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "pos-neighbour ds " + data);
    }
}
// == status-neighbour ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NeighbourRegion", DATA_SIM_STATUS);
        if (gQ != NULL_KEY) llSay(0, "status-neighbour key");
        else llSay(0, "status-neighbour null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "status-neighbour ds " + data);
    }
}
// == rating-neighbour ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NeighbourRegion", DATA_SIM_RATING);
        if (gQ != NULL_KEY) llSay(0, "rating-neighbour key");
        else llSay(0, "rating-neighbour null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "rating-neighbour ds " + data);
    }
}
// == release-neighbour ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NeighbourRegion", 128);
        if (gQ != NULL_KEY) llSay(0, "release-neighbour key");
        else llSay(0, "release-neighbour null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "release-neighbour ds " + data);
    }
}
// == pos-hypergrid ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("HypergridNeighbour", DATA_SIM_POS);
        if (gQ != NULL_KEY) llSay(0, "pos-hypergrid key");
        else llSay(0, "pos-hypergrid null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "pos-hypergrid ds " + data);
    }
}
// == rating-hypergrid ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("HypergridNeighbour", DATA_SIM_RATING);
        if (gQ != NULL_KEY) llSay(0, "rating-hypergrid key");
        else llSay(0, "rating-hypergrid null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "rating-hypergrid ds " + data);
    }
}
// == status-missing ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NoSuchRegionAnywhere", DATA_SIM_STATUS);
        if (gQ != NULL_KEY) llSay(0, "status-missing key");
        else llSay(0, "status-missing null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "status-missing ds " + data);
    }
}
// == rating-missing ==
key gQ = NULL_KEY;
default {
    state_entry() {
        gQ = llRequestSimulatorData("NoSuchRegionAnywhere", DATA_SIM_RATING);
        if (gQ != NULL_KEY) llSay(0, "rating-missing key");
        else llSay(0, "rating-missing null");
    }
    dataserver(key query_id, string data) {
        if (query_id == gQ) llSay(0, "rating-missing ds " + data);
    }
}
