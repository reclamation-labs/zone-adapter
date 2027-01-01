// SPDX-License-Identifier: MIT

//! A mistake in the settings is named with its field, before the bot starts.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use zone_adapter::settings::{Secret, Settings};

fn example() -> Value {
    serde_json::from_str(include_str!("../examples/adapter.json")).unwrap()
}

fn parse(value: &Value) -> Result<Settings, String> {
    Settings::parse(&value.to_string(), Path::new("/etc/zone")).map_err(|e| e.to_string())
}

/// Each adapter.json has a match-engine.json beside it.
#[test]
fn the_examples_are_right_and_belong_together() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut count = 0;
    for entry in std::fs::read_dir(&examples).unwrap() {
        let folder = entry.unwrap().path();
        if folder.is_dir() {
            belong_together(&folder);
            count += 1;
        }
    }
    assert_eq!(count, 6);
    belong_together(&examples);
    assert_eq!(parse(&example()).unwrap().modes[1].win.lives(), 5);
}

fn belong_together(folder: &Path) {
    println!("{}", folder.display());
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let ours = Settings::parse(&read("adapter.json"), folder).unwrap();
    assert!(ours.ready_check);
    let theirs = read("match-engine.json");
    match_engine_server::settings::Settings::parse(&theirs, Path::new("")).unwrap();
    let theirs: Value = serde_json::from_str(&theirs).unwrap();
    assert_eq!(theirs["address"], json!(ours.engine_address));
    for place in theirs["places"].as_array().unwrap() {
        assert_eq!(
            (&place["server"], &place["arena"]),
            (&json!(ours.place.0), &json!(ours.place.1))
        );
        assert!(ours.fields.contains_key(place["slot"].as_str().unwrap()));
    }
    for (format, mode) in theirs["formats"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&ours.modes)
    {
        let name = format.get("mode").unwrap_or(&format["name"]);
        assert_eq!(*name, json!(mode.format));
    }
}

#[test]
fn mistakes_are_named() {
    let cases: [(&str, Value, &str); 17] = [
        ("/colour", json!(1), "colour: is not a setting"),
        (
            "/zone/password",
            json!("secret"),
            "zone.password: must not be in this file",
        ),
        ("/zone/password", json!({}), "zone.password: must be"),
        (
            "/zone/name",
            json!("A name that is far too long"),
            "zone.name: has more than",
        ),
        ("/zone/name", json!("Bot\n"), "zone.name: has more than"),
        ("/zone/prot", json!(1), "zone.prot: is not a setting"),
        ("/fields", json!({}), "fields: is empty"),
        (
            "/fields/2/teams",
            json!([100, 201]),
            "fields.2.teams: team 100 is there twice",
        ),
        (
            "/fields/2/teams",
            json!([200]),
            "fields.2: needs two or more teams",
        ),
        (
            "/fields/1/spawns",
            json!([[0, 5], [6, 7]]),
            "fields.1.spawns[0]: must be [x, y]",
        ),
        ("/modes", json!([]), "modes: is empty"),
        (
            "/modes/1/names",
            json!(["bd"]),
            "modes[1].names: \"bd\" has a space, or is another",
        ),
        (
            "/modes/1/format",
            json!("eg-baseduel-4v4"),
            "modes[1].format: \"eg-baseduel-4v4\" is another mode",
        ),
        ("/modes/0/win", json!({}), "modes[0].win: must have"),
        (
            "/modes/0/win",
            json!({ "goals": 5 }),
            "modes[0].win: goals need an arena with one field",
        ),
        (
            "/modes/0/ship",
            json!(9),
            "modes[0].ship: must be a whole number from 1 to 8",
        ),
        (
            "/countdown_s",
            json!("5"),
            "countdown_s: must be a whole number from 1 to 30",
        ),
    ];
    for (path, value, expected) in cases {
        let mut settings = example();
        let (parent, field) = path.rsplit_once('/').unwrap();
        settings.pointer_mut(parent).unwrap()[field] = value;
        let why = parse(&settings).unwrap_err();
        assert!(why.starts_with(expected), "{why}");
        assert!(!why.contains("secret\""), "{why}");
    }
    assert!(Settings::parse("{", Path::new("")).is_err());
}

/// The same for the settings of 0.2.0.
#[test]
fn mistakes_in_bases_and_words_are_named() {
    let base = |waits: Value| json!({ "spawns": [[300, 300], [360, 300]], "waits": waits });
    let waits = json!([[10, 10], [20, 10]]);
    let cases: [(&str, Value, &str); 15] = [
        (
            "/modes",
            json!([{ "format": "race", "win": "staff", "match_minutes": 5 }]),
            "modes[0].match_minutes: cannot go with \"staff\"",
        ),
        (
            "/modes/0/win",
            json!("flags"),
            "modes[0].win: must have one of",
        ),
        (
            "/modes/0/win",
            json!({ "rounds": 1, "dead": "gone" }),
            "modes[0].win.dead: must be \"watch\" or \"wait\"",
        ),
        (
            "/modes/0/win",
            json!({ "rounds": 1, "dead": "wait" }),
            "modes[0].win.dead: who is out needs \"waits\" in every base of field 1",
        ),
        (
            "/modes/0/win",
            json!({ "rounds": 1, "reach_tiles": 60 }),
            "modes[0].win.reach_tiles: two starts in field 1",
        ),
        (
            "/modes/0/win",
            json!({ "rounds": 1, "decide_ms": 10_001 }),
            "modes[0].win.decide_ms: must be a whole number from 0 to 10000",
        ),
        (
            "/modes/0/win",
            json!({ "elimination": 3, "safe_is_out": true }),
            "modes[0].win.safe_is_out: is not a setting",
        ),
        (
            "/modes/0/win",
            json!({ "kills": 0 }),
            "modes[0].win.kills: must be a whole number",
        ),
        (
            "/fields/1",
            json!({ "teams": [1, 2], "bases": [] }),
            "fields.1.bases: is empty",
        ),
        (
            "/fields/1",
            json!({ "teams": [1, 2], "bases": [base(json!([[1, 1]]))] }),
            "fields.1.bases[0].waits: must have a place for each spawn",
        ),
        (
            "/fields/1",
            json!({ "teams": [1, 2, 3], "bases": [base(waits.clone())] }),
            "fields.1: needs two or more teams, and a spawn for each",
        ),
        (
            "/fields/1",
            json!({ "teams": [1, 2], "bases": [base(waits)], "spawns": [[1, 1], [9, 9]] }),
            "fields.1.spawns: is not a setting",
        ),
        (
            "/texts",
            json!({ "name": "a\nb" }),
            "texts.name: must be one line",
        ),
        (
            "/texts",
            json!({ "welcome": "x".repeat(201) }),
            "texts.welcome: must be one line of up to 200",
        ),
        (
            "/texts",
            json!({ "info": vec!["a"; 11] }),
            "texts.info: has more than 10 lines",
        ),
    ];
    for (path, value, expected) in cases {
        let mut settings = example();
        let (parent, field) = path.rsplit_once('/').unwrap();
        settings.pointer_mut(parent).unwrap()[field] = value;
        let why = parse(&settings).unwrap_err();
        assert!(why.starts_with(expected), "{why}");
    }
}

#[test]
fn a_secret_comes_from_a_file_beside_the_settings() {
    let mut settings = example();
    settings["zone"]["password"] = json!({ "file": "password.txt" });
    let expected = Secret::File("/etc/zone/password.txt".into());
    assert_eq!(parse(&settings).unwrap().password, expected);
}

#[test]
fn check_reads_everything_and_tells_no_secret() {
    let run = |secret: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_zone-adapter"));
        command.args(["--config", "examples/adapter.json", "--check"]);
        command.current_dir(env!("CARGO_MANIFEST_DIR"));
        command
            .env("MATCH_ENGINE_TOKEN", "hidden-token")
            .env_remove("ZONE_PASSWORD");
        if let Some(secret) = secret {
            command.env("ZONE_PASSWORD", secret);
        }
        let output = command.output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8(text).unwrap())
    };
    let (is_ok, text) = run(Some("hidden-password"));
    assert!(is_ok && !text.contains("hidden"), "{text}");
    let (is_ok, text) = run(None);
    assert!(!is_ok);
    assert!(text.contains("zone.password: the environment variable ZONE_PASSWORD is not set"));
}
