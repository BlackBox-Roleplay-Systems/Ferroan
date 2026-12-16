// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The fixture replay: every case of `fixtures/iar-save/save.json` runs through
//! the port and compares against what the pin recorded, and every grammar line
//! compares against the parse the pin's own `NDesk.Options` answered.
//!
//! A case runs the whole `save iar` line through [`save_iar_command`] over a
//! [`MemoryInventory`] and a [`TestAccounts`] seeded from the case's `seed`
//! section, and compares the log lines, the saved event, the archive's members
//! — path, entry type, size, body and SHA-256 — and the control file's text.
//! The member bodies are the whole point: the row's "the folder walk and a
//! single item write the same member names Pin9 writes" clause is about those
//! names and those bytes, and the ten IAR sources are byte-identical at Pin9 and
//! Pin10, so a Pin10 recording answers a Pin9 clause (docs/found/Q684.md).
//!
//! The round trip the fixture records is not compared here. It is the pin loading
//! the pin's own archive, which is the load side's evidence (Q682's replay), and
//! the save side's closing clause — the pin loading an archive *Ferroan* wrote —
//! is [`super::save_crosscheck`], which runs the port's writer, the pin's
//! `load iar` and this comparison in that order.
//!
//! Two families of recorded line are not the port's to reproduce, and both are
//! named rather than skipped over silently:
//!
//! * the asset gatherer's three lines, which P5.68a (Q685) owns as the row's
//!   "Filters and assets are P5.68a" says. [`is_asset_line`] matches them and
//!   [`asset_line_count`] requires the count the case's members imply, so the
//!   allowance cannot widen by accident and a case that silently drops an
//!   unrelated line fails;
//! * the `NullReferenceException` the pin lets out of its handler when the user
//!   has no root folder. Ferroan reports the same failure as
//!   [`IarSaveError::NullRootFolder`], which is what a structured error has to
//!   be; the case's empty file and absent event still compare, and so do the log
//!   lines the pin recorded before its exception — the port's [`super::IarSaveFailure`]
//!   carries them out with the error, as the pin's console kept them, and
//!   `run_case` compares them through the same log comparison every other case
//!   gets, so a command that logged nothing cannot match the recording.

use std::collections::HashSet;

use serde_json::{Value, json};
use uuid::Uuid;

use super::save_console::{SaveIarParse, parse_save_iar};
use super::testrig::{MemoryInventory, TestAccounts};
use super::{IarFolder, IarItem, IarSaveError, IarUser, Notice, save_iar_command};

/// The revision the fixture recorded.
const REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

#[test]
fn the_iar_save_matches_the_pin10_fixture() {
    let document = fixture();
    assert_eq!(
        document["revision"].as_str(),
        Some(REVISION),
        "the fixture was recorded at another revision"
    );
    let cases = document["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture lists no cases"));
    assert!(!cases.is_empty(), "the fixture lists no cases");
    let mut seen = HashSet::new();
    for case in cases {
        let name = case["name"]
            .as_str()
            .unwrap_or_else(|| panic!("a case has no name"));
        assert!(seen.insert(name), "duplicate case {name}");
        run_case(case, name);
    }
    let grammar = document["grammar"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture lists no grammar lines"));
    assert!(!grammar.is_empty(), "the fixture lists no grammar lines");
    let mut grammar_seen = HashSet::new();
    for line in grammar {
        let name = line["name"]
            .as_str()
            .unwrap_or_else(|| panic!("a grammar line has no name"));
        assert!(grammar_seen.insert(name), "duplicate grammar line {name}");
        run_grammar(line, name);
    }
    // Both halves have to cover the cases the row names, or the recording could
    // be regenerated around a hole and still pass. Four case names are guarded and
    // each is the only case carrying something the row would otherwise lose:
    // `default-tree` is the plain walk and the default file name, `home-version` is
    // the `--home` control-file version and the `CreatorData` tail, `special-chars`
    // is the pin's content escape set — the one case whose member bodies carry `<`,
    // `>`, both quotes, a CR/LF pair and two non-ASCII characters — and
    // `noassets-skipbadassets` is the only case whose line carries `--noassets` and
    // `--skipbadassets` together, so it is the only case that tells the combined
    // `SaveAssets` derivation below apart from `!no_assets`: drop it and keying the
    // asset-line allowance to `no_assets` alone passes every test in this file.
    assert!(
        seen.contains("default-tree"),
        "the fixture lost its default case"
    );
    assert!(
        seen.contains("home-version"),
        "the fixture lost the --home version case"
    );
    assert!(
        seen.contains("special-chars"),
        "the fixture lost the escape-set case"
    );
    assert!(
        seen.contains("noassets-skipbadassets"),
        "the fixture lost the both-flags case that makes the asset allowance killable"
    );
    assert!(
        grammar_seen.contains("short-bundle-value"),
        "the fixture lost the bundled value case"
    );
}

pub(super) fn fixture() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/iar-save/save.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} is not valid JSON: {error}", path.display()))
}

/// One save case: seed the tree, run the command, compare everything the row
/// owns.
fn run_case(case: &Value, name: &str) {
    let context = name.to_owned();
    let command = argv(case, &context);
    let (mut inventory, mut accounts) = seed(case, name);
    let written = parse_save_iar(&command.iter().map(String::as_str).collect::<Vec<_>>());
    // The allowance below counts the gatherer's lines, and the pin writes those
    // only inside `if (SaveAssets)` at `InventoryArchiveWriteRequest` 466. That
    // flag is not `!no_assets`: `Execute` 352–359 clears it on `noassets` and
    // sets it back on `skipbadassets`, over the constructor's `true` at 134, so a
    // line carrying both leaves it true and the gatherer runs. `save_iar` derives
    // the same combined value at save.rs:359 for `assets_included` and the "Not
    // saving" branch; keying the allowance to `no_assets` alone would let the port
    // and its recording disagree about when the gatherer runs, which is exactly
    // the combination no fixture case used to carry.
    let save_assets = match &written {
        SaveIarParse::Ready(command) => {
            command.options.skip_bad_assets || !command.options.no_assets
        }
        _ => false,
    };
    let mut tar = Vec::new();
    let result = save_iar_command(
        &command.iter().map(String::as_str).collect::<Vec<_>>(),
        &mut tar,
        &mut inventory,
        &mut accounts,
    );
    let members = member_rows(case);
    // The pin's `NullReferenceException` leaves the handler when the user has no
    // root folder: no event, no member, and the file the request's constructor
    // opened stays empty because its gzip stream never saw a byte.
    if let Some(thrown) = case["thrown"].as_str() {
        assert!(
            thrown.contains("NullReferenceException"),
            "{context}: the fixture records an exception this port cannot answer: {thrown}"
        );
        let Err(failure) = result else {
            panic!("{context}: the pin died on a null root folder and the port answered Ok")
        };
        assert!(
            matches!(failure.error, IarSaveError::NullRootFolder),
            "{context}: the pin died on a null root folder and the port answered {failure:?}"
        );
        // The lines the pin logged before its exception: the fixture records
        // them beside the thrown exception, and the port has to carry them out
        // with the error, or a command that logged nothing would still match.
        compare_logs(case, &failure.notices, save_assets, &members, &context);
        assert_eq!(
            case["event"],
            Value::Null,
            "{context}: a dead save fired an event"
        );
        assert!(members.is_empty(), "{context}: a dead save wrote members");
        assert!(
            case["file"].is_string(),
            "{context}: the pin left its empty file behind"
        );
        return;
    }
    let report = match result {
        Ok(report) => report,
        Err(error) => panic!("{context}: the save failed with {error}"),
    };
    compare_logs(case, &report.notices, save_assets, &members, &context);
    compare_event(case, &report, &context);
    compare_file_name(case, &written, &report, &context);
    compare_members(case, &report, &context);
    compare_control_file(case, &report, &context);
    // The tar stream itself, not only its members: the writer's header fields are
    // constants, so a faithful port produces the same bytes and the digest is the
    // cheapest whole-archive check there is. The gzip container around it is not
    // compared — the pin writes it with `GZipStream` and the port with `flate2`,
    // and the two differ in their deflate choices.
    if let Some(want) = case["tar_sha256"].as_str() {
        assert_eq!(
            want,
            digest(&tar),
            "{context}: the tar stream differs from the pin's"
        );
    }
    // The archive carries no `userprofiles/` member: `SaveUsers()` stays
    // commented out at 463–464, so the dictionary its only reader would drain is
    // never filled. Every case says so, and the one case that could have written
    // such a member — `home-version`, the only option that gathers creators — is
    // the one that proves the absence is not an artefact of the options.
    for member in &members {
        let path = member["path"].as_str().unwrap_or_default();
        assert!(
            !path.starts_with("userprofiles/"),
            "{context}: the archive carries a {path} member"
        );
    }
}

/// One grammar line: the split the pin's own `OptionSet.Parse` answered, against
/// the port's.
///
/// The port does not carry the whole positional list out of [`parse_save_iar`],
/// so the comparison is rebuilt from what it does carry and from the fixture's
/// own list: the first two positions are the command words, positions two to six
/// are the four the handler reads, position seven is the file name a
/// [`SaveIarParse::Ready`] answers with the default when there is no seventh, and
/// the recorded count is the list's own length. A parser that took an option for a
/// position or dropped one lands somewhere else in that list and fails here.
fn run_grammar(line: &Value, name: &str) {
    let context = format!("{name}: grammar");
    let command = argv(line, &context);
    let recorded = &line["parse"];
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    // An `OptionException` leaves the pin's `Parse` before it answers, so a line
    // that raised records no split. The port has to raise the same exception and
    // nothing else.
    if let Some(exception) = recorded["exception"].as_str() {
        assert!(
            recorded["positional"].is_null() && recorded["main_params_count"].is_null(),
            "{context}: the pin raised and still recorded a split"
        );
        match parse_save_iar(&args) {
            SaveIarParse::Option { message } => assert_eq!(
                exception,
                format!("NDesk.Options.OptionException: {message}"),
                "{context}: the option exception differs"
            ),
            other => {
                panic!("{context}: the pin raised {exception} and the port answered {other:?}")
            }
        }
        return;
    }
    let positional = string_array(recorded.get("positional"))
        .unwrap_or_else(|| panic!("{context}: the parse recorded no positional list"));
    assert_eq!(
        recorded["main_params_count"].as_u64(),
        Some(positional.len() as u64),
        "{context}: the recorded count is not the recorded split"
    );
    assert!(
        positional.len() >= 2 && positional[0] == "save" && positional[1] == "iar",
        "{context}: the command words are not the first two positions: {positional:?}"
    );
    match parse_save_iar(&args) {
        SaveIarParse::Usage { positionals } => {
            assert_eq!(
                recorded["exception"],
                Value::Null,
                "{context}: the parse raised"
            );
            assert_eq!(
                positional,
                positionas(&positionals),
                "{context}: the split differs"
            );
            assert!(
                positional.len() < 6,
                "{context}: {positional:?} is long enough to save"
            );
        }
        SaveIarParse::Option { message } => {
            let exception = recorded["exception"]
                .as_str()
                .unwrap_or_else(|| panic!("{context}: the parse raised nothing"));
            assert_eq!(
                exception,
                format!("NDesk.Options.OptionException: {message}"),
                "{context}: the option exception differs"
            );
        }
        SaveIarParse::Ready(command) => {
            assert_eq!(
                recorded["exception"],
                Value::Null,
                "{context}: the parse raised"
            );
            assert_eq!(
                positional.len(),
                command_position_count(&command),
                "{context}: the split differs"
            );
            assert_eq!(
                recorded["first"].as_str(),
                Some(command.first.as_str()),
                "{context}"
            );
            assert_eq!(
                recorded["last"].as_str(),
                Some(command.last.as_str()),
                "{context}"
            );
            assert_eq!(
                recorded["inv_path"].as_str(),
                Some(command.inv_path.as_str()),
                "{context}"
            );
            assert_eq!(
                recorded["pass"].as_str(),
                Some(command.password.as_str()),
                "{context}"
            );
            match recorded["save_path"].as_str() {
                // The pin answers null when the line named no file, which is the
                // same six positions the port's default answers.
                None => {
                    assert_eq!(
                        command.save_path,
                        super::save_console::DEFAULT_SAVE_PATH,
                        "{context}: the default file name differs"
                    );
                    assert_eq!(
                        positional.len(),
                        6,
                        "{context}: the split has a file the parse missed"
                    );
                }
                Some(recorded) => {
                    assert_eq!(
                        command.save_path, recorded,
                        "{context}: the file name differs"
                    );
                    assert_eq!(positional.len(), 7, "{context}: the split lost a position");
                }
            }
            compare_options(recorded.get("options"), &command.options, &context);
        }
    }
}

fn positionas(values: &[String]) -> Vec<String> {
    values.to_vec()
}

/// The positions a [`SaveIarParse::Ready`] accounts for: the two command words,
/// the four the handler reads, and the file name when there is one.
fn command_position_count(command: &super::save_console::SaveIarCommand) -> usize {
    if command.save_path == super::save_console::DEFAULT_SAVE_PATH {
        6
    } else {
        7
    }
}

fn drop_key(remaining: &mut Vec<&str>, key: &str) {
    if let Some(position) = remaining.iter().position(|name| *name == key) {
        remaining.remove(position);
    }
}

/// The dictionary the pin's delegates fill, against the struct the port's table
/// fills.
///
/// The comparison is on what each side can act on, because the two tables store
/// different things. The pin's readers are `options.ContainsKey(key)` for
/// `verbose` and `creators` — the value they store is the matched text, which
/// varies between `-v`, `--verbose` and `-cv`, and the port carries presence
/// alone — and `ContainsKey(key) && (bool)options[key]` for the two `v != null`
/// delegates, so a form that hands one of them null stores `false` with the key
/// still in. Both reduce to a conjunction the port's bool carries. `home`,
/// `checkPermissions`, `exclude` and `excludefolders` store what the line said and
/// compare exactly, in the order the pin appended them.
fn compare_options(
    recorded: Option<&Value>,
    options: &super::save_console::IarSaveOptions,
    context: &str,
) {
    let Some(recorded) = recorded else {
        panic!("{context}: the parse node has no options");
    };
    let object = recorded
        .as_object()
        .unwrap_or_else(|| panic!("{context}: the recorded options are not an object"));
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();

    let mut remaining: Vec<&str> = keys.clone();

    // `home`: the pin asks two questions of it — `ContainsKey("home")` at 471,
    // `CreateControlFile` 591 and `Serialize` 282, and `(string)options["home"]`
    // at 289 — so the comparison has three answers: no key, the key with a null
    // value, and the key with a string. `home-dash` and `home-dash-short` record
    // the middle one, and `home-null` records what the save then writes.
    drop_key(&mut remaining, "home");
    match (options.home.as_ref(), object.get("home")) {
        (None, None) => {}
        (Some(None), Some(Value::Null)) => {}
        (Some(Some(want)), Some(Value::String(text))) => {
            assert_eq!(text, want, "{context}: home differs")
        }
        (want, other) => {
            panic!("{context}: home is recorded as {other:?} and the port holds {want:?}")
        }
    }
    // `checkPermissions`: the value the line gave, or nothing at all.
    drop_key(&mut remaining, "checkPermissions");
    match (
        options.check_permissions.as_deref(),
        object.get("checkPermissions"),
    ) {
        (None, None) => {}
        (Some(want), Some(Value::String(text))) => {
            assert_eq!(text, want, "{context}: checkPermissions differs")
        }
        (None, other) => panic!("{context}: checkPermissions is recorded as {other:?}"),
        (Some(_), None) => panic!("{context}: checkPermissions was not recorded"),
        (Some(_), Some(other)) => panic!("{context}: checkPermissions is recorded as {other:?}"),
    }
    // `exclude` and `excludefolders`: one entry per option, in order.
    for (key, want) in [
        ("exclude", &options.exclude),
        ("excludefolders", &options.exclude_folders),
    ] {
        drop_key(&mut remaining, key);
        let got = object.get(key);
        if want.is_empty() {
            assert!(
                got.is_none(),
                "{context}: {key} was recorded as {got:?} with nothing to exclude"
            );
            continue;
        }
        let Value::Array(items) = got.unwrap_or_else(|| panic!("{context}: {key} is not an array"))
        else {
            panic!("{context}: {key} is not an array");
        };
        let got: Vec<&str> = items
            .iter()
            .map(|item| item.as_str().unwrap_or_default())
            .collect();
        let want: Vec<&str> = want.iter().map(String::as_str).collect();
        assert_eq!(got, want, "{context}: {key} differs");
    }
    // The two `v != null` delegates: the conjunction their readers test.
    for (key, flag) in [
        ("noassets", options.no_assets),
        ("skipbadassets", options.skip_bad_assets),
    ] {
        drop_key(&mut remaining, key);
        let stored = match object.get(key) {
            None => false,
            Some(Value::Bool(stored)) => *stored,
            Some(other) => panic!("{context}: {key} is recorded as {other:?}"),
        };
        assert_eq!(
            stored, flag,
            "{context}: {key} stores {stored} and the port read {flag}"
        );
    }
    // The two that store the value itself: presence is all their reader tests.
    for (key, flag) in [("verbose", options.verbose), ("creators", options.creators)] {
        drop_key(&mut remaining, key);
        let recorded_key = object.contains_key(key);
        assert_eq!(
            recorded_key, flag,
            "{context}: {key} is recorded {recorded_key} and the port read {flag}"
        );
    }
    assert!(
        remaining.is_empty(),
        "{context}: the parse recorded {remaining:?}, which the port's table has no field for"
    );
}

fn string_array(value: Option<&Value>) -> Option<Vec<String>> {
    let Some(Value::Array(items)) = value else {
        return None;
    };
    Some(
        items
            .iter()
            .map(|item| item.as_str().unwrap_or_default().to_owned())
            .collect(),
    )
}

pub(super) fn argv(node: &Value, context: &str) -> Vec<String> {
    node["command"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: the row lists no command"))
        .iter()
        .map(|argument| text_field(argument, context).to_owned())
        .collect()
}

/// The case's tree: its accounts, its folders and its items, seeded the way the
/// pin's oracle seeds them.
pub(super) fn seed(case: &Value, name: &str) -> (MemoryInventory, TestAccounts) {
    let context = format!("{name}: seed");
    let mut inventory = MemoryInventory::new();
    let mut users = Vec::new();
    let mut passwords = Vec::new();
    let accounts = case["seed"]["accounts"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: the seed lists no accounts"));
    for account in accounts {
        let id = uuid_field(&account["id"], &context);
        let first = text_field(&account["first"], &context).to_owned();
        let last = text_field(&account["last"], &context).to_owned();
        let password = text_field(&account["password"], &context).to_owned();
        inventory.seed_account(IarUser {
            id,
            first: first.clone(),
            last: last.clone(),
        });
        users.push(IarUser { id, first, last });
        passwords.push((id, password));
    }
    let folders = case["seed"]["folders"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: the seed lists no folders"));
    for folder in folders {
        inventory.seed_folder(IarFolder {
            id: uuid_field(&folder["id"], &context),
            name: text_field(&folder["name"], &context).to_owned(),
            owner: uuid_field(&folder["owner"], &context),
            folder_type: i16::try_from(number_field(&folder["type"], &context))
                .unwrap_or_else(|error| panic!("{context}: type {error}")),
            parent: uuid_field(&folder["parent"], &context),
            version: u16::try_from(number_field(&folder["version"], &context))
                .unwrap_or_else(|error| panic!("{context}: version {error}")),
        });
    }
    let items = case["seed"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: the seed lists no items"));
    for item in items {
        inventory.seed_item(IarItem {
            id: uuid_field(&item["id"], &context),
            folder: uuid_field(&item["folder"], &context),
            owner: uuid_field(&item["owner"], &context),
            name: text_field(&item["name"], &context).to_owned(),
            description: text_field(&item["description"], &context).to_owned(),
            inv_type: i32::try_from(number_field(&item["inv_type"], &context))
                .unwrap_or_else(|error| panic!("{context}: inv_type {error}")),
            asset_id: uuid_field(&item["asset_id"], &context),
            asset_type: i32::try_from(number_field(&item["asset_type"], &context))
                .unwrap_or_else(|error| panic!("{context}: asset_type {error}")),
            sale_type: u8::try_from(number_field(&item["sale_type"], &context))
                .unwrap_or_else(|error| panic!("{context}: sale type {error}")),
            sale_price: i32::try_from(number_field(&item["sale_price"], &context))
                .unwrap_or_else(|error| panic!("{context}: sale_price {error}")),
            base_permissions: u32::try_from(number_field(&item["base_permissions"], &context))
                .unwrap_or_else(|error| panic!("{context}: base permissions {error}")),
            current_permissions: u32::try_from(number_field(
                &item["current_permissions"],
                &context,
            ))
            .unwrap_or_else(|error| panic!("{context}: current permissions {error}")),
            everyone_permissions: u32::try_from(number_field(
                &item["everyone_permissions"],
                &context,
            ))
            .unwrap_or_else(|error| panic!("{context}: everyone permissions {error}")),
            next_permissions: u32::try_from(number_field(&item["next_permissions"], &context))
                .unwrap_or_else(|error| panic!("{context}: next permissions {error}")),
            group_permissions: u32::try_from(number_field(&item["group_permissions"], &context))
                .unwrap_or_else(|error| panic!("{context}: group permissions {error}")),
            group_id: uuid_field(&item["group_id"], &context),
            group_owned: item["group_owned"]
                .as_bool()
                .unwrap_or_else(|| panic!("{context}: group owned is missing")),
            flags: u32::try_from(number_field(&item["flags"], &context))
                .unwrap_or_else(|error| panic!("{context}: flags {error}")),
            creation_date: i32::try_from(number_field(&item["creation_date"], &context))
                .unwrap_or_else(|error| panic!("{context}: creation_date {error}")),
            experience_id: uuid_field(&item["experience_id"], &context),
            creator_id: match item.get("creator_id") {
                Some(Value::Null) | None => None,
                Some(Value::String(id)) => Some(id.clone()),
                Some(other) => panic!("{context}: creator_id is {other}"),
            },
            creator_data: text_field(&item["creator_data"], &context).to_owned(),
        });
    }
    (inventory, TestAccounts::new(users, passwords))
}

fn compare_logs(
    case: &Value,
    notices: &[Notice],
    save_assets: bool,
    members: &[Value],
    context: &str,
) {
    let recorded: Vec<Value> = case["logs"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: logs is not an array"))
        .to_vec();
    // The allowance: the asset gatherer's lines, which the port does not write.
    let (asset, recorded): (Vec<Value>, Vec<Value>) = recorded
        .into_iter()
        .partition(|row| is_asset_line(row["message"].as_str().unwrap_or_default()));
    assert_eq!(
        asset.len(),
        asset_line_count(save_assets, members),
        "{context}: the asset gatherer's lines are not the ones the members imply"
    );
    let got: Vec<Value> = notices
        .iter()
        .map(|notice| json!({"level": notice.level.as_str(), "message": notice.message}))
        .collect();
    assert_eq!(
        recorded.len(),
        got.len(),
        "{context}: log line count differs\n  recorded {:?}\n  port     {:?}",
        recorded
            .iter()
            .map(|row| row["message"].as_str())
            .collect::<Vec<_>>(),
        got.iter()
            .map(|row| row["message"].as_str())
            .collect::<Vec<_>>()
    );
    for (index, (want, got_row)) in recorded.iter().zip(&got).enumerate() {
        assert_eq!(
            want["level"].as_str(),
            got_row["level"].as_str(),
            "{context}: log {index} level differs"
        );
        assert_eq!(
            want["message"].as_str(),
            got_row["message"].as_str(),
            "{context}: log {index} differs"
        );
    }
}

/// The three lines the pin's asset gatherer writes and P5.68a (Q685) owns.
///
/// `SaveInvItem` 233–253 logs the per-item line for every item whose asset the
/// gatherer could not fetch, and `Execute` 468–477 logs the two summaries over
/// the whole walk. Reproducing them needs the `AssetType` names the per-item line
/// prints, the gatherer's 167-entry `ToSkip` table (`UuidGatherer.cs` 53–222) and an
/// asset service to fail against; this row has none of the three, and the row
/// itself puts assets in P5.68a. The fixture records all three for every case
/// that saves an item with assets on.
fn is_asset_line(message: &str) -> bool {
    (message.starts_with("[INVENTORY ARCHIVER Warning]: item ")
        && message.contains("references to  missing or damaged assets"))
        || message.starts_with("[INVENTORY ARCHIVER]: The items to save reference ")
        || message.ends_with(" of these have problems or are not assets and will be ignored")
}

/// How many of those lines the case's members imply: one per item saved when
/// the pin's `SaveAssets` is true and something was written, the "possible
/// assets" summary always when something was written, and the "of these"
/// summary only when at least one item was saved.
///
/// The first argument is that combined flag and not `no_assets` alone: `Execute`
/// 466 gates the whole block on `SaveAssets`, which 352–359 leaves true when a
/// line carries both `--noassets` and `--skipbadassets`, so the gatherer runs and
/// writes its lines there too.
fn asset_line_count(save_assets: bool, members: &[Value]) -> usize {
    if !save_assets || members.is_empty() {
        return 0;
    }
    let items = members
        .iter()
        .filter(|member| is_item_member(member))
        .count();
    1 + items + usize::from(items > 0)
}

fn is_item_member(member: &Value) -> bool {
    let path = member["path"].as_str().unwrap_or_default();
    member["kind"].as_str() != Some("TYPE_DIRECTORY") && path != "archive.xml"
}

fn compare_event(case: &Value, report: &super::IarSaveReport, context: &str) {
    let recorded = &case["event"];
    let Some(outcome) = &report.outcome else {
        assert_eq!(
            *recorded,
            Value::Null,
            "{context}: the run fired an event the fixture does not record"
        );
        return;
    };
    let event = recorded
        .as_object()
        .unwrap_or_else(|| panic!("{context}: the event is not an object"));
    assert_eq!(
        event["succeeded"].as_bool(),
        Some(outcome.succeeded),
        "{context}: the succeeded flag differs"
    );
    assert_eq!(
        event["save_count"].as_u64(),
        u64::try_from(outcome.save_count).ok(),
        "{context}: the save count differs"
    );
    assert_eq!(
        event["filter_count"].as_u64(),
        u64::try_from(outcome.filter_count).ok(),
        "{context}: the filter count differs"
    );
    match (&event["exception"], &outcome.exception) {
        (Value::Null, None) => {}
        (Value::String(want), Some(got)) => {
            assert_eq!(want, got, "{context}: the exception differs")
        }
        (want, got) => {
            panic!("{context}: the event's exception is {want} and the run's is {got:?}")
        }
    }
}

fn compare_file_name(
    case: &Value,
    written: &SaveIarParse,
    report: &super::IarSaveReport,
    context: &str,
) {
    let recorded = case["file"].as_str();
    let SaveIarParse::Ready(command) = written else {
        assert_eq!(
            recorded, None,
            "{context}: the run named a file for a line that did not parse"
        );
        return;
    };
    match recorded {
        // The usage line, an unknown user and a wrong password leave no file
        // behind, and neither may the port leave a member.
        None => assert!(
            report.members.is_empty(),
            "{context}: the pin wrote no file and the port wrote {} members",
            report.members.len()
        ),
        Some(recorded) => assert_eq!(
            recorded,
            command.save_path.as_str(),
            "{context}: the file name differs"
        ),
    }
}

fn compare_members(case: &Value, report: &super::IarSaveReport, context: &str) {
    let members = member_rows(case);
    assert_eq!(
        members.len(),
        report.members.len(),
        "{context}: the member count differs"
    );
    for (index, (recorded, written)) in members.iter().zip(&report.members).enumerate() {
        let at = format!("{context}: member {index}");
        assert_eq!(
            recorded["path"].as_str(),
            Some(written.path.as_str()),
            "{at}: the path differs"
        );
        let kind = recorded["kind"].as_str().unwrap_or_default();
        let expected = match written.kind {
            super::MemberKind::Directory => "TYPE_DIRECTORY",
            super::MemberKind::Control | super::MemberKind::Item => "TYPE_NORMAL_FILE",
        };
        assert_eq!(kind, expected, "{at}: the entry type differs");
        assert_eq!(
            recorded["size"].as_u64(),
            Some(written.body.len() as u64),
            "{at}: the size differs"
        );
        let body = recorded["body"].as_str().unwrap_or_default();
        assert_eq!(
            body,
            String::from_utf8_lossy(&written.body),
            "{at}: the body differs"
        );
        assert_eq!(
            recorded["sha256"].as_str(),
            Some(digest(&written.body).as_str()),
            "{at}: the body digest differs"
        );
    }
}

fn compare_control_file(case: &Value, report: &super::IarSaveReport, context: &str) {
    let members = member_rows(case);
    let Some(first) = members.first() else {
        assert!(
            report.control_file.is_empty(),
            "{context}: the run wrote a control file for an archive with no members"
        );
        return;
    };
    assert_eq!(
        first["path"].as_str(),
        Some("archive.xml"),
        "{context}: the control file is not the first member"
    );
    assert_eq!(
        first["body"].as_str().unwrap_or_default(),
        report.control_file.as_str(),
        "{context}: the control file differs"
    );
}

fn member_rows(case: &Value) -> Vec<Value> {
    // A case that wrote no file records no members at all, so the list is absent
    // rather than empty. Both sides then have nothing to compare, and a run that
    // writes a member for a case the pin left a file-less failure fails on the
    // count below.
    case["members"].as_array().cloned().unwrap_or_default()
}

/// `Encoding.UTF8.GetString` over the member's bytes, then SHA-256 of those
/// bytes: the fixture's `sha256` is over the body the tar carries, not over the
/// JSON text.
fn digest(body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(body);
    let sum = hasher.finalize();
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn uuid_field(value: &Value, context: &str) -> Uuid {
    let text = text_field(value, context);
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{context}: {text} is not a uuid: {error}"))
}

fn text_field<'a>(value: &'a Value, context: &str) -> &'a str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("{context}: {value} is not a string"))
}

fn number_field(value: &Value, context: &str) -> i64 {
    value
        .as_i64()
        .unwrap_or_else(|| panic!("{context}: {value} is not an integer"))
}
