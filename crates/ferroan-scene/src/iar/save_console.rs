// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiverModule.cs
//     (the `save iar` registration 124-142, HandleSaveInvConsoleCommand 433-493,
//      DEFAULT_INV_BACKUP_FILENAME 59)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `save iar` as `HandleSaveInvConsoleCommand` parses it.
//!
//! The line is already split, command words included, and `mainParams` still
//! carries `save` and `iar` at positions 0 and 1. Fewer than six positions log
//! the usage line and the save does not start.
//!
//! The table is the handler's whole table, as the OAR save's is
//! (`crate::oar::save_console`): every registration at 439–458 is read into
//! [`IarSaveOptions`], and this row's writer reads `home`, `no_assets`,
//! `skip_bad_assets` and `verbose`. `skip_bad_assets` combines into `SaveAssets`
//! at `InventoryArchiveWriteRequest` 352–359, for `assets_included` and the
//! "Not saving" branch; `creators`, `exclude`, `exclude_folders` and
//! `check_permissions` arrive parsed and unread; P5.68a (Q685) reads them.
//!
//! The two boolean options are not flags in the dictionary's eyes: the delegates
//! store `v != null`, so the recorded value is a bool and a form that hands the
//! delegate null stores `false` while still putting the key in. `verbose` and
//! `creators` store the value itself, and their readers test only that the key is
//! there, so [`IarSaveOptions::verbose`] and [`IarSaveOptions::creators`] record
//! presence.
//!
//! An option the table does not register stays positional, a `--` is dropped and
//! the first one closes the options, and a required value that never arrives is
//! an `OptionException` reported at the end of the line. A single-dash token
//! whose full name the table does not register bundles from its first character:
//! a registered flag consumes one character and the walk continues, a registered
//! value option consumes the rest of the token as its value, and an unregistered
//! character after the first is the pin's `Cannot bundle unregistered option`
//! exception. Every one of those forms is recorded by the fixture's `grammar`
//! group through the pin's own `NDesk.Options` parse, so none of it is inferred
//! here.

use crate::oar::console::{Parts, option_parts};

/// `DEFAULT_INV_BACKUP_FILENAME`, used when the line names no archive.
pub const DEFAULT_SAVE_PATH: &str = "user-inventory.iar";

/// The usage line the handler logs when the line is too short (466–467).
pub const SAVE_IAR_USAGE: &str = "[INVENTORY ARCHIVER]: save iar [-h|--home=<url>] [--noassets | --skipbadassets] <first> <last> <inventory path> <password> [<IAR path>] [-c|--creators] [-e|--exclude=<name/uuid>] [-f|--excludefolder=<foldername/uuid>] [-v|--verbose]";

/// The `--home` warning the handler logs before the save starts (472–473).
pub const HOME_WARNING: &str = "[INVENTORY ARCHIVER]: Please be aware that inventory archives with creator information are not compatible with OpenSim 0.7.0.2 and earlier.  Do not use the -home option if you want to produce a compatible IAR";

#[derive(Clone, Copy)]
enum SaveValue {
    Home,
    Exclude,
    ExcludeFolder,
    Permission,
}

#[derive(Clone, Copy)]
enum SaveSpec {
    /// A flag whose delegate stores `v != null`, and the dictionary key it fills.
    Bool(&'static str),
    /// A flag whose delegate stores the value itself, and the key it fills.
    Present(&'static str),
    Value(SaveValue),
}

struct Pending {
    display: String,
    value: SaveValue,
}

/// The dictionary `HandleSaveInvConsoleCommand` builds when the save starts.
///
/// The pin's readers ask two different questions of `home` — whether the key is
/// in the dictionary at 471, `CreateControlFile` 591 and `Serialize` 282, and
/// what its value is at 289 — and a bare `-` suffix answers the first without
/// answering the second, so [`IarSaveOptions::home`] carries both. The two
/// `v != null` delegates store a bool, so `no_assets` and `skip_bad_assets` are
/// false both when the option was not given and when a form hands their delegate
/// null. `check_permissions` stays a single `Option`: P5.68a owns it, and no
/// reader this row has asks the key's question, though the same suffix does
/// leave its key present with a null value. The two list fields carry the
/// suffix's other shape at their own docs: their delegates append the null, so
/// a bare `-` suffix leaves the pin's list one null entry, which `Vec<String>`
/// cannot hold. Those three bare-suffix forms are one divergence and one row,
/// [TB383](../../../../docs/TRANQUILLITY_BUGS.md): the pin keeps a null where
/// this parse keeps nothing, `--perm-` is the form whose reader dereferences it,
/// and P5.68a (Q685) owns all three readers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IarSaveOptions {
    /// `options["home"]`, from `-h` or `--home`. The outer `Some` is the pin's
    /// `ContainsKey("home")` and the inner one the value its delegate stored,
    /// which a bare `-` suffix hands it as null and leaves in the dictionary all
    /// the same. This row reads both: the handler's warning at 471 and
    /// `CreateControlFile` 591 test the key, and `Serialize` 289 casts the value.
    pub home: Option<Option<String>>,
    /// `options["verbose"]`'s presence, from `-v` or `--verbose`. This row reads
    /// it for the walk's two lines.
    pub verbose: bool,
    /// `options["creators"]`'s presence, from `-c` or `--creators`. P5.68a reads
    /// it, for the `CreatorData` element `Serialize` 280–281 writes.
    pub creators: bool,
    /// `options["noassets"]`, the delegate's `v != null`. This row reads it,
    /// combined with `skip_bad_assets`, for `SaveAssets` at 352–359 and so for
    /// `assets_included` and the "Not saving" branch; the `assets/` members are
    /// P5.68a's.
    pub no_assets: bool,
    /// `options["skipbadassets"]`, the delegate's `v != null`. This row reads it
    /// only to combine into `SaveAssets` — 352–359 sets it back after `noassets`
    /// cleared it — for `assets_included` and the "Not saving" branch; the
    /// gatherer's `SkipBadAssets` half is P5.68a's.
    pub skip_bad_assets: bool,
    /// `options["exclude"]`, one entry per `-e` or `--exclude`. P5.68a reads it.
    /// The pin's delegate at `InventoryArchiverModule.cs` 446–451 appends
    /// whatever NDesk hands it, so `--exclude-` leaves the pin's list one null
    /// entry; `Vec<String>` cannot carry a null and this row's parse keeps
    /// nothing for that form. The divergence is [TB383](../../../../docs/TRANQUILLITY_BUGS.md),
    /// recorded for P5.68a (Q685), which reads the list; no reader this row has
    /// asks it. A null in the pin's list filters nothing — `SaveInvItem` 172–173
    /// compares it against a name and an id — so the drop changes no member.
    pub exclude: Vec<String>,
    /// `options["excludefolders"]`, one entry per `-f` or `--excludefolder`.
    /// P5.68a reads it. The delegate at `InventoryArchiverModule.cs` 452–457
    /// appends the null too, so `--excludefolder-` leaves the pin's list one
    /// null entry that `Vec<String>` cannot carry; [TB383](../../../../docs/TRANQUILLITY_BUGS.md),
    /// for the same row. `SaveInvFolder` 280–281 reads it the same way, so the
    /// null filters nothing there either.
    pub exclude_folders: Vec<String>,
    /// `options["checkPermissions"]`, from `--perm`. P5.68a reads it. A bare
    /// `--perm-` leaves the pin's key present with a null value, which this
    /// single `Option` cannot tell from the key's absence; [TB383](../../../../docs/TRANQUILLITY_BUGS.md)
    /// records that, and the dereference it leads to at `Execute` 365–366.
    pub check_permissions: Option<String>,
}

/// The command the handler runs once the line parses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveIarCommand {
    /// `mainParams[2]`.
    pub first: String,
    /// `mainParams[3]`.
    pub last: String,
    /// `mainParams[4]`.
    pub inv_path: String,
    /// `mainParams[5]`.
    pub password: String,
    /// `mainParams[6]`, or [`DEFAULT_SAVE_PATH`].
    pub save_path: String,
    pub options: IarSaveOptions,
}

/// What the console command does with one already-split line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveIarParse {
    /// `ArchiveInventory` runs.
    Ready(SaveIarCommand),
    /// Fewer than six positions: the usage line logs and the save does not start.
    /// The positions are carried so a replay can compare the split the pin's
    /// `OptionSet.Parse` answered, which is the only part of this variant the
    /// handler does not read.
    Usage { positionals: Vec<String> },
    /// `NDesk.Options.OptionException`. The pin lets it leave the handler.
    Option { message: String },
}

/// Parse one `save iar` line.
pub fn parse_save_iar(args: &[&str]) -> SaveIarParse {
    let mut options = IarSaveOptions::default();
    let mut pending: Option<Pending> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut options_open = true;
    for argument in args {
        if *argument == "--" {
            options_open = false;
            continue;
        }
        if !options_open {
            positionals.push((*argument).to_owned());
            continue;
        }
        if let Some(waiting) = pending.take() {
            apply(&mut options, waiting.value, Some(argument));
            continue;
        }
        let Some(parts) = option_parts(argument) else {
            positionals.push((*argument).to_owned());
            continue;
        };
        if let Some(spec) = spec(&parts.name) {
            match spec {
                SaveSpec::Bool(key) => set_bool(&mut options, key, true),
                SaveSpec::Present(key) => set_present(&mut options, key, true),
                SaveSpec::Value(value) => {
                    if let Some(inline) = parts.value.as_deref() {
                        apply(&mut options, value, Some(inline));
                    } else {
                        pending = Some(Pending {
                            display: format!("{}{}", parts.flag, parts.name),
                            value,
                        });
                    }
                }
            }
            continue;
        }
        if let Some(stem) = parts.name.strip_suffix('-')
            && let Some(spec) = spec(stem)
        {
            match spec {
                SaveSpec::Bool(key) => set_bool(&mut options, key, false),
                // A `-` suffix hands the delegate null, and the two delegates
                // that store the value itself fill the key with that null all the
                // same: the fixture's `verbose-minus` records
                // `{"verbose": null}`, and the pin's reader is
                // `options.ContainsKey("verbose")`, which is true. Only the two
                // `v != null` delegates read the suffix as off.
                SaveSpec::Present(key) => set_present(&mut options, key, true),
                SaveSpec::Value(value) => apply(&mut options, value, None),
            }
            continue;
        }
        if let Some(stem) = parts.name.strip_suffix('+')
            && let Some(spec) = spec(stem)
        {
            match spec {
                SaveSpec::Bool(key) => set_bool(&mut options, key, true),
                SaveSpec::Present(key) => set_present(&mut options, key, true),
                SaveSpec::Value(value) => apply(&mut options, value, Some(argument)),
            }
            continue;
        }
        if parts.flag == "-" {
            match bundle(&parts, &mut options, &mut pending) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(message) => return SaveIarParse::Option { message },
            }
        }
        positionals.push((*argument).to_owned());
    }
    if let Some(waiting) = pending {
        return SaveIarParse::Option {
            message: format!("Missing required value for option '{}'.", waiting.display),
        };
    }
    if positionals.len() < 6 {
        return SaveIarParse::Usage { positionals };
    }
    SaveIarParse::Ready(SaveIarCommand {
        first: positionals[2].clone(),
        last: positionals[3].clone(),
        inv_path: positionals[4].clone(),
        password: positionals[5].clone(),
        save_path: if positionals.len() > 6 {
            positionals[6].clone()
        } else {
            DEFAULT_SAVE_PATH.to_owned()
        },
        options,
    })
}

/// `HandleSaveInvConsoleCommand`'s eight registrations (439–458), each mapped to
/// the dictionary key its delegate fills. The short spellings carry the same key
/// as the long ones: `-v` and `--verbose` both fill `verbose`, and the bundle walk
/// reads the key off the spec rather than off the character it matched.
fn spec(name: &str) -> Option<SaveSpec> {
    Some(match name {
        "h" | "home" => SaveSpec::Value(SaveValue::Home),
        "v" | "verbose" => SaveSpec::Present("verbose"),
        "c" | "creators" => SaveSpec::Present("creators"),
        "noassets" => SaveSpec::Bool("noassets"),
        "skipbadassets" => SaveSpec::Bool("skipbadassets"),
        "e" | "exclude" => SaveSpec::Value(SaveValue::Exclude),
        "f" | "excludefolder" => SaveSpec::Value(SaveValue::ExcludeFolder),
        "perm" => SaveSpec::Value(SaveValue::Permission),
        _ => return None,
    })
}

fn set_bool(options: &mut IarSaveOptions, name: &str, enabled: bool) {
    match name {
        "noassets" => options.no_assets = enabled,
        "skipbadassets" => options.skip_bad_assets = enabled,
        _ => {}
    }
}

fn set_present(options: &mut IarSaveOptions, name: &str, present: bool) {
    match name {
        "verbose" => options.verbose = present,
        "creators" => options.creators = present,
        _ => {}
    }
}

fn apply(options: &mut IarSaveOptions, value: SaveValue, raw: Option<&str>) {
    match value {
        // The key goes in whatever the delegate was handed, null included: 441
        // stores `v`, and NDesk hands a `-`-suffixed token null, so the pin's
        // `ContainsKey("home")` is true for `--home-` and `CreateControlFile`
        // 591 writes version 1.2. The fixture's `home-dash` records it.
        SaveValue::Home => options.home = Some(raw.map(str::to_owned)),
        SaveValue::Exclude => {
            if let Some(raw) = raw {
                options.exclude.push(raw.to_owned());
            }
        }
        SaveValue::ExcludeFolder => {
            if let Some(raw) = raw {
                options.exclude_folders.push(raw.to_owned());
            }
        }
        SaveValue::Permission => options.check_permissions = raw.map(str::to_owned),
    }
}

/// A single-dash token whose full name the table does not register. `Ok(true)`
/// means the token was consumed and the walk moves on; `Ok(false)` means the
/// token is not a bundle at all and stays positional; `Err` is the pin's bundle
/// exception, which leaves the handler as an `OptionException`.
///
/// This table registers short flags as well as short value options, so the walk
/// continues past a flag: `-cv` sets both, and `-vh` sets verbose and gives `home`
/// the rest of the token. When that rest is empty the value is the *next*
/// argument, so the walk hands [`Pending`] back to the caller instead of the
/// dictionary; the fixture's `short-bundle-value` line records NDesk doing exactly
/// that, and `bundle-value-pending` records what it reports when no argument ever
/// arrives. The OAR save's table registers no short flag, so its walk stops at its
/// first character and the two differ there for that reason alone.
fn bundle(
    parts: &Parts,
    options: &mut IarSaveOptions,
    pending: &mut Option<Pending>,
) -> Result<bool, String> {
    let body = match (parts.separator, parts.value.as_deref()) {
        (Some(separator), Some(value)) => format!("{}{separator}{value}", parts.name),
        _ => parts.name.clone(),
    };
    let characters: Vec<char> = body.chars().collect();
    let mut index = 0usize;
    while index < characters.len() {
        let mut buffer = [0u8; 4];
        let ch = characters[index];
        let text = ch.encode_utf8(&mut buffer);
        match spec(text) {
            Some(SaveSpec::Bool(key)) => {
                set_bool(options, key, true);
                index += 1;
            }
            Some(SaveSpec::Present(key)) => {
                set_present(options, key, true);
                index += 1;
            }
            Some(SaveSpec::Value(value)) => {
                let tail: String = characters[index + 1..].iter().collect();
                if tail.is_empty() {
                    *pending = Some(Pending {
                        display: format!("-{ch}"),
                        value,
                    });
                } else {
                    apply(options, value, Some(&tail));
                }
                return Ok(true);
            }
            None if index == 0 => {
                // Not a bundle at all: the whole token stays positional.
                return Ok(false);
            }
            None => return Err(format!("Cannot bundle unregistered option '-{ch}'.")),
        }
    }
    Ok(true)
}
