// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! A region registered with C# Robust; login remains a grid service.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod account_drive;
pub mod admin_fetch;
pub mod alias;
pub mod appearance_save;
pub mod attachment_save;
pub mod attachment_walk;
pub mod authentication;
pub mod avatar;
pub mod buy_drive;
pub mod caps_policy;
pub mod child_drive;
pub mod children;
pub mod config;
pub mod create_region;
pub mod create_user;
pub mod currency;
pub mod email;
pub mod environment_caps;
pub mod estate;
pub mod estate_access;
pub mod estate_change_info;
pub mod estate_connector;
pub mod estate_console;
pub mod estate_experience_door;
pub mod estate_fanout;
pub mod estate_messages;
pub mod estate_restart;
pub mod estate_write;
pub mod experience;
pub mod experience_caps;
pub mod fetch_caps;
pub mod friends;
pub mod gesture_save;
pub mod give_drive;
pub mod global_pos;
pub mod grid;
pub mod grid_instant_message;
pub mod group_chat;
pub mod group_member_data;
pub mod group_powers_drive;
pub mod groups;
pub mod hg_arrival;
pub mod hg_groups;
pub mod iar_drive;
pub mod incoming_message;
pub mod instant_message;
pub mod instant_message_door;
pub mod inventory;
pub mod inventory_ops_drive;
pub mod item_delete;
pub mod land_console;
pub mod land_properties;
// Q28f moved the library loader to `ferroan-services`, unchanged, so
// `ferroan-robust` can load the same in-process tree the way Robust's login
// loads `[LoginService] LibraryService`. The region re-exports it; the fetch
// caps keep reading `crate::library`.
pub use ferroan_services::library;
pub mod landmark_drive;
pub mod light_share_push;
pub mod lsl_http;
pub mod map_upload;
pub mod mesh_upload_flag;
pub mod names;
pub mod notecard_drive;
pub mod notecard_store;
pub mod object_costs;
pub mod object_cross;
pub mod object_in;
pub mod object_media;
pub mod objects;
mod ordinal_case;
pub mod owner_name_drive;
pub mod owners;
pub mod parcel_id;
pub mod parcel_properties;
pub mod private_message;
pub mod profiles;
pub mod region_info_write;
pub mod region_lifecycle;
pub mod region_restart;
pub mod region_scripts;
pub mod region_stop;
pub mod remote_admin;
pub mod remote_asset;
pub mod remote_load_drive;
pub mod response_drive;
pub mod rez_drive;
pub mod script_http;
pub mod script_http_door;
pub mod script_outbound;
pub mod script_rez_drive;
pub mod service_door;
pub mod set_home_drive;
pub mod settings;
pub mod simulation;
pub mod simulation_client;
pub mod smtp;
pub mod source_hop;
pub mod staff;
pub mod status;
pub mod take_drive;
pub mod telehub;
pub mod teleport_console;
pub mod terrain_decode;
pub mod terrain_save;
pub mod update_user;
pub mod url_host;
pub mod viewer_bakes;
pub mod world_map;
pub mod xmlrpc;
pub mod xmlrpc_door;
