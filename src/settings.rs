// SPDX-License-Identifier: MIT

//! The settings: one JSON file. Every mistake is named with its field.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::fight::{self, Way};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub field: String,
    pub text: String,
}

impl Problem {
    pub(crate) fn new(field: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            text: text.into(),
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.field, self.text)
    }
}

impl std::error::Error for Problem {}

/// Where a secret is. Never the secret itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Secret {
    Environment(String),
    File(PathBuf),
}

impl Secret {
    pub fn read(&self) -> Result<String, String> {
        let text = match self {
            Self::Environment(name) => std::env::var(name)
                .map_err(|_| format!("the environment variable {name} is not set"))?,
            Self::File(path) => std::fs::read_to_string(path)
                .map_err(|e| format!("{} cannot be read: {e}", path.display()))?,
        };
        let text = text.trim_end_matches(['\r', '\n']).to_string();
        if text.is_empty() {
            return Err("it is empty".to_string());
        }
        Ok(text)
    }
}

/// A kind of match that pilots can queue for.
#[derive(Debug, Clone)]
pub struct Mode {
    /// The name in the settings of Match Engine Server.
    pub format: String,
    /// What pilots type. The first one is shown.
    pub names: Vec<String>,
    /// How a match is won.
    pub win: Box<dyn Way>,
    /// From 1 to 8, if everybody has to fly the same.
    pub ship: Option<u8>,
    pub round_ms: Option<u64>,
    pub match_ms: Option<u64>,
}

/// A place for one match, with a team number for each side. It has one base or
/// box, or several that take turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub teams: Vec<u16>,
    pub bases: Vec<Base>,
}

/// Where each side starts, in tiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub name: String,
    pub spawns: Vec<Tile>,
    /// Where those who are out wait, if they do.
    pub waits: Option<Vec<Tile>>,
}

pub type Tile = (u16, u16);

/// The words of the zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    /// Of the league or of whatever the matches are called.
    pub name: String,
    /// To the arena when the bot opens.
    pub greeting: Option<String>,
    /// To a pilot who comes into the arena.
    pub welcome: Option<String>,
    /// What `!info` says, in place of our own lines.
    pub info: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub zone_address: String,
    pub name: String,
    pub password: Secret,
    pub arena: String,
    pub create: bool,
    pub engine_address: String,
    pub token: Secret,
    /// The server and arena of our places in Match Engine Server.
    pub place: (String, String),
    /// By the slot of the place.
    pub fields: BTreeMap<String, Field>,
    pub modes: Vec<Mode>,
    pub texts: Texts,
    /// Ask everybody whether they are ready, or take it from their queueing.
    pub ready_check: bool,
    /// Pilots who may give the bot orders, in small letters.
    pub staff: Vec<String>,
    pub countdown_s: u32,
    pub pause_ms: u64,
    /// After a death, how long until the zone lets a ship back in.
    pub respawn_ms: u64,
    /// How long a pilot may be missing.
    pub missing_ms: u64,
    /// How much chat the zone takes at once: its `QuickMessageLimit`.
    pub chat_limit: u32,
    /// Orders and lines for the arena in a second.
    pub lines_per_s: u32,
}

impl Settings {
    /// Paths are relative to `folder`.
    pub fn parse(text: &str, folder: &Path) -> Result<Self, Problem> {
        let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| Problem::new("the file", format!("is not JSON: {e}")))?;
        let mut all = Fields::new(value, "")?;
        let mut zone = all.object("zone")?;
        let mut engine = all.object("match_engine")?;
        let arena = zone.text_or("arena", "")?;
        let settings = Self {
            zone_address: zone.text("address")?,
            name: zone.text("name")?,
            password: secret(&mut zone, "password", folder)?,
            create: zone.flag_or("create", false)?,
            engine_address: engine.text("address")?,
            token: secret(&mut engine, "token", folder)?,
            place: (
                engine.text("server")?,
                engine.text_or("arena", if arena.is_empty() { "public" } else { &arena })?,
            ),
            arena,
            fields: fields(&mut all)?,
            modes: modes(&mut all)?,
            texts: texts(&mut all)?,
            ready_check: all.flag_or("ready_check", true)?,
            staff: names(&mut all, "staff")?,
            countdown_s: all.number_or("countdown_s", 5, 1, 30)? as u32,
            pause_ms: all.number_or("pause_ms", 3_000, 500, 60_000)?,
            respawn_ms: all.number_or("respawn_ms", 3_000, 0, 60_000)?,
            missing_ms: all.number_or("missing_ms", 30_000, 0, 600_000)?,
            chat_limit: all.number_or("chat_limit", 8, 2, 1_000)? as u32,
            lines_per_s: all.number_or("lines_per_s", 30, 1, 200)? as u32,
        };
        zone.end()?;
        engine.end()?;
        all.end()?;
        for (name, most) in [(&settings.name, 19), (&settings.arena, 15)] {
            if name.len() > most || name.chars().any(|c| c.is_control() || !c.is_ascii()) {
                let field = if most == 19 {
                    "zone.name"
                } else {
                    "zone.arena"
                };
                return Err(Problem::new(
                    field,
                    format!("has more than {most} letters, or strange ones"),
                ));
            }
        }
        for (at, mode) in settings.modes.iter().enumerate() {
            settings.check_win(mode, &format!("modes[{at}].win"))?;
        }
        Ok(settings)
    }

    /// Whether every field has what this way to win needs.
    fn check_win(&self, mode: &Mode, path: &str) -> Result<(), Problem> {
        let needs = mode.win.needs();
        if needs.staff && mode.match_ms.is_some() {
            let text = "cannot go with \"staff\", because only staff knows who is ahead";
            return Err(Problem::new(path.replace(".win", ".match_minutes"), text));
        }
        if needs.one_field && self.fields.len() > 1 {
            return Err(Problem::new(
                path,
                "goals need an arena with one field, because the zone does not say on which one a goal was",
            ));
        }
        for (slot, field) in &self.fields {
            for base in &field.bases {
                if needs.waits && base.waits.is_none() {
                    let text = format!("who is out needs \"waits\" in every base of field {slot}");
                    return Err(Problem::new(format!("{path}.dead"), text));
                }
                let spawns = base.spawns.iter().enumerate();
                let mut pairs =
                    spawns.flat_map(|(at, a)| base.spawns[..at].iter().map(move |b| (a, b)));
                let is_near = |a: &Tile, b: &Tile| needs.reach.is_some_and(|r| near(*a, *b, r));
                if pairs.any(|(a, b)| is_near(a, b)) {
                    let text =
                        format!("two starts in field {slot} are nearer to each other than this");
                    return Err(Problem::new(format!("{path}.reach_tiles"), text));
                }
            }
        }
        Ok(())
    }

    /// The mode a pilot means.
    pub fn mode(&self, name: &str) -> Option<usize> {
        let is_it = |mode: &Mode| {
            mode.format.eq_ignore_ascii_case(name)
                || mode.names.iter().any(|n| n.eq_ignore_ascii_case(name))
        };
        self.modes.iter().position(is_it)
    }
}

/// Whether two places are at most so many tiles apart.
pub(crate) fn near(a: Tile, b: Tile, tiles: u16) -> bool {
    let apart = |a: u16, b: u16| u64::from(a.abs_diff(b)).pow(2);
    apart(a.0, b.0) + apart(a.1, b.1) <= u64::from(tiles).pow(2)
}

/// What a zone says with our mouth. It goes the way of all chat, so it cannot
/// become a command, and here it must fit in a line.
fn texts(all: &mut Fields) -> Result<Texts, Problem> {
    const MOST: usize = 200;
    if !all.has("texts") {
        all.fields
            .insert("texts".to_string(), Value::Object(Map::new()));
    }
    let mut texts = all.object("texts")?;
    let check = |path: &str, line: String| {
        let is_shown = |c: char| matches!(u32::from(c), 32..=126 | 160..=255);
        if line.chars().count() <= MOST && line.chars().all(is_shown) {
            Ok(line)
        } else {
            let text = format!("must be one line of up to {MOST} letters that the game can show");
            Err(Problem::new(path, text))
        }
    };
    let line = |texts: &mut Fields, name: &str| -> Result<Option<String>, Problem> {
        let text = texts.has(name).then(|| texts.text(name)).transpose()?;
        text.map(|text| check(&texts.path(name), text)).transpose()
    };
    let name = line(&mut texts, "name")?.unwrap_or_else(|| "Matches".to_string());
    let greeting = line(&mut texts, "greeting")?;
    let welcome = line(&mut texts, "welcome")?;
    let path = texts.path("info");
    let mut info = Vec::new();
    for value in array(
        texts.optional("info").unwrap_or(Value::Array(Vec::new())),
        &path,
    )? {
        match value {
            Value::String(text) if !text.trim().is_empty() => info.push(check(&path, text)?),
            _ => return Err(Problem::new(path, "must be a list of lines")),
        }
    }
    if info.len() > 10 {
        return Err(Problem::new(path, "has more than 10 lines"));
    }
    texts.end()?;
    Ok(Texts {
        name,
        greeting,
        welcome,
        info,
    })
}

fn secret(from: &mut Fields, name: &str, folder: &Path) -> Result<Secret, Problem> {
    let path = from.path(name);
    if from.fields.get(name).is_some_and(Value::is_string) {
        return Err(Problem::new(
            path,
            "must not be in this file. Use {\"env\": \"NAME\"} or {\"file\": \"PATH\"}",
        ));
    }
    let mut object = from.object(name)?;
    let secret = match (object.optional("env"), object.optional("file")) {
        (Some(Value::String(env)), None) if !env.is_empty() => Secret::Environment(env),
        (None, Some(Value::String(file))) if !file.is_empty() => Secret::File(folder.join(file)),
        _ => {
            return Err(Problem::new(
                path,
                "must be {\"env\": \"NAME\"} or {\"file\": \"PATH\"}",
            ));
        }
    };
    object.end()?;
    Ok(secret)
}

fn fields(all: &mut Fields) -> Result<BTreeMap<String, Field>, Problem> {
    let object = all.object("fields")?;
    let mut fields = BTreeMap::new();
    let mut taken: Vec<u16> = Vec::new();
    for (slot, value) in object.fields {
        let mut field = Fields::new(value, &format!("fields.{slot}"))?;
        let path = field.path("teams");
        let teams = numbers(field.needed("teams")?, &path, 9_999)?;
        for team in &teams {
            if taken.contains(team) {
                return Err(Problem::new(path, format!("team {team} is there twice")));
            }
            taken.push(*team);
        }
        let bases = bases(&mut field)?;
        if teams.len() < 2 || bases.iter().any(|base| base.spawns.len() != teams.len()) {
            return Err(Problem::new(
                format!("fields.{slot}"),
                "needs two or more teams, and a spawn for each",
            ));
        }
        field.end()?;
        fields.insert(slot, Field { teams, bases });
    }
    if fields.is_empty() {
        return Err(Problem::new("fields", "is empty"));
    }
    Ok(fields)
}

/// Either a list of bases, or the places of a single one.
fn bases(field: &mut Fields) -> Result<Vec<Base>, Problem> {
    if !field.has("bases") {
        return Ok(vec![base(field, String::new())?]);
    }
    let path = field.path("bases");
    let mut bases = Vec::new();
    for (at, value) in array(field.needed("bases")?, &path)?
        .into_iter()
        .enumerate()
    {
        let mut one = Fields::new(value, &format!("{path}[{at}]"))?;
        let name = one.text_or("name", &format!("base {}", at + 1))?;
        if name.len() > 24 || !name.chars().all(|c| matches!(c, ' '..='~')) {
            let text = "has more than 24 letters, or strange ones";
            return Err(Problem::new(one.path("name"), text));
        }
        bases.push(base(&mut one, name)?);
        one.end()?;
    }
    if bases.is_empty() {
        return Err(Problem::new(path, "is empty"));
    }
    Ok(bases)
}

fn base(from: &mut Fields, name: String) -> Result<Base, Problem> {
    let spawns = tiles(from, "spawns")?;
    let waits = from
        .has("waits")
        .then(|| tiles(from, "waits"))
        .transpose()?;
    if waits.as_ref().is_some_and(|w| w.len() != spawns.len()) {
        let text = "must have a place for each spawn";
        return Err(Problem::new(from.path("waits"), text));
    }
    Ok(Base {
        name,
        spawns,
        waits,
    })
}

fn tiles(from: &mut Fields, name: &str) -> Result<Vec<Tile>, Problem> {
    let path = from.path(name);
    let mut tiles = Vec::new();
    for (at, tile) in array(from.needed(name)?, &path)?.into_iter().enumerate() {
        let path = format!("{path}[{at}]");
        match numbers(tile, &path, 1_022)?.as_slice() {
            &[x, y] if x > 0 && y > 0 => tiles.push((x, y)),
            _ => return Err(Problem::new(path, "must be [x, y] in tiles from 1 to 1022")),
        }
    }
    Ok(tiles)
}

fn modes(all: &mut Fields) -> Result<Vec<Mode>, Problem> {
    let mut modes: Vec<Mode> = Vec::new();
    for (at, value) in array(all.needed("modes")?, "modes")?
        .into_iter()
        .enumerate()
    {
        let mut mode = Fields::new(value, &format!("modes[{at}]"))?;
        let format = mode.text("format")?;
        let mut names = names(&mut mode, "names")?;
        if names.is_empty() {
            names.push(format.to_lowercase());
        }
        for name in &names {
            let is_known = |m: &Mode| m.names.contains(name);
            if name.contains(char::is_whitespace) || modes.iter().any(is_known) {
                return Err(Problem::new(
                    mode.path("names"),
                    format!("{name:?} has a space, or is another mode already"),
                ));
            }
        }
        if modes.iter().any(|m| m.format == format) {
            return Err(Problem::new(
                mode.path("format"),
                format!("{format:?} is another mode already"),
            ));
        }
        let win = fight::read(mode.needed("win")?, &mode.path("win"))?;
        let minutes = |mode: &mut Fields, name: &str| -> Result<Option<u64>, Problem> {
            let path = mode.path(name);
            let value = mode.optional(name);
            let ms = |v: Value| Ok(number(&v, &path, 1, 600)? * 60_000);
            value.map(ms).transpose()
        };
        let ship = match mode.optional("ship") {
            None => None,
            Some(v) => Some(number(&v, &mode.path("ship"), 1, 8)? as u8),
        };
        modes.push(Mode {
            format,
            names,
            win,
            ship,
            round_ms: minutes(&mut mode, "round_minutes")?,
            match_ms: minutes(&mut mode, "match_minutes")?,
        });
        mode.end()?;
    }
    if modes.is_empty() {
        return Err(Problem::new("modes", "is empty"));
    }
    Ok(modes)
}

fn names(from: &mut Fields, name: &str) -> Result<Vec<String>, Problem> {
    let path = from.path(name);
    let Some(value) = from.optional(name) else {
        return Ok(Vec::new());
    };
    array(value, &path)?
        .into_iter()
        .map(|v| match v {
            Value::String(s) if !s.trim().is_empty() => Ok(s.trim().to_lowercase()),
            _ => Err(Problem::new(&path, "must be a list of names")),
        })
        .collect()
}

fn array(value: Value, path: &str) -> Result<Vec<Value>, Problem> {
    match value {
        Value::Array(list) => Ok(list),
        _ => Err(Problem::new(path, "must be a list")),
    }
}

fn numbers(value: Value, path: &str, max: u64) -> Result<Vec<u16>, Problem> {
    let one = |v: Value| Ok(number(&v, path, 0, max)? as u16);
    array(value, path)?.into_iter().map(one).collect()
}

fn number(value: &Value, path: &str, min: u64, max: u64) -> Result<u64, Problem> {
    let found = value.as_u64().filter(|n| (min..=max).contains(n));
    found.ok_or_else(|| Problem::new(path, format!("must be a whole number from {min} to {max}")))
}

/// The fields of an object, each to be taken once.
pub(crate) struct Fields {
    fields: Map<String, Value>,
    path: String,
}

impl Fields {
    pub fn new(value: Value, path: &str) -> Result<Self, Problem> {
        match value {
            Value::Object(fields) => Ok(Self {
                fields,
                path: path.to_string(),
            }),
            _ => {
                let path = if path.is_empty() { "the file" } else { path };
                Err(Problem::new(path, "must be an object"))
            }
        }
    }

    pub fn path(&self, name: &str) -> String {
        if self.path.is_empty() {
            name.to_string()
        } else {
            format!("{}.{name}", self.path)
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.fields.contains_key(name)
    }

    fn optional(&mut self, name: &str) -> Option<Value> {
        self.fields.remove(name)
    }

    fn needed(&mut self, name: &str) -> Result<Value, Problem> {
        let missing = Problem::new(self.path(name), "is missing");
        self.optional(name).ok_or(missing)
    }

    fn object(&mut self, name: &str) -> Result<Self, Problem> {
        let path = self.path(name);
        Self::new(self.needed(name)?, &path)
    }

    fn text(&mut self, name: &str) -> Result<String, Problem> {
        match self.needed(name)? {
            Value::String(text) if !text.trim().is_empty() => Ok(text),
            _ => Err(Problem::new(self.path(name), "must be a text")),
        }
    }

    pub fn text_or(&mut self, name: &str, other: &str) -> Result<String, Problem> {
        if self.has(name) {
            self.text(name)
        } else {
            Ok(other.to_string())
        }
    }

    pub fn flag_or(&mut self, name: &str, other: bool) -> Result<bool, Problem> {
        match self.optional(name) {
            None => Ok(other),
            Some(Value::Bool(flag)) => Ok(flag),
            Some(_) => Err(Problem::new(self.path(name), "must be true or false")),
        }
    }

    pub fn number(&mut self, name: &str, min: u64, max: u64) -> Result<u64, Problem> {
        number(&self.needed(name)?, &self.path(name), min, max)
    }

    pub fn number_or(
        &mut self,
        name: &str,
        other: u64,
        min: u64,
        max: u64,
    ) -> Result<u64, Problem> {
        match self.optional(name) {
            None => Ok(other),
            Some(value) => number(&value, &self.path(name), min, max),
        }
    }

    pub fn end(self) -> Result<(), Problem> {
        match self.fields.keys().next() {
            None => Ok(()),
            Some(name) => Err(Problem::new(self.path(name), "is not a setting")),
        }
    }
}
