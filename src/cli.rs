use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use crate::profile;
use crate::settings::{self, Field, Plan, Selection, Snapshot};

const HELP: &str = "\
Swatch appearance settings

Usage:
  swatch                         Open the settings window
  swatch inspect [--json]        Read current appearance settings
  swatch profiles [--json]       List named profiles
  swatch plan PROFILE [--json]   Preview a profile's changes
  swatch apply PROFILE [--json]  Apply a profile
  swatch restore PROFILE [--json]
                                 Apply a saved profile
  swatch reset FIELD... [--apply] [--json]
                                 Preview defaults for selected fields
  swatch save PROFILE [FIELD...] [--json]
                                 Save selected or all available settings
  swatch --help                  Show this help
  swatch --version               Show the version

FIELD is a setting ID from swatch inspect. Use -- before a path beginning
with a hyphen. For save, plan, apply and restore, use --named NAME to select
a profile in Swatch's library. Reset writes settings only with --apply.
";

/// Run a Swatch command. The arguments start after the executable name.
/// Return `None` when GTK should handle the invocation.
pub fn run(args: &[OsString]) -> Option<i32> {
    let first = args.first()?.to_str()?;
    if args.len() == 1 {
        match first {
            "--help" | "-h" | "help" => return Some(outcome(Ok(HELP.to_owned()), false)),
            "--version" | "-V" => {
                return Some(outcome(
                    Ok(format!("swatch {}", env!("CARGO_PKG_VERSION"))),
                    false,
                ));
            }
            _ => {}
        }
    }

    let (first, rest, leading_json) = if first == "--json" {
        (
            args.get(1)
                .and_then(|command| command.to_str())
                .unwrap_or(""),
            args.get(2..).unwrap_or_default(),
            true,
        )
    } else {
        (first, &args[1..], false)
    };
    if first.starts_with('-') && !leading_json {
        return None;
    }

    let Some(command) = Command::parse(first) else {
        let result = Err(format!("Unknown command {first:?}. See swatch --help."));
        return Some(report(result, leading_json, 2));
    };
    if rest.len() == 1 && matches!(rest[0].to_str(), Some("--help" | "-h")) {
        return Some(outcome(Ok(HELP.to_owned()), false));
    }

    let options = match Options::parse(rest, leading_json, command) {
        Ok(options) => options,
        Err(error) => {
            let json = leading_json
                || rest
                    .iter()
                    .take_while(|arg| *arg != "--")
                    .any(|arg| arg == "--json");
            return Some(report(Err(error), json, 2));
        }
    };
    let result = execute(command, &options);
    Some(outcome(result, options.json))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Profiles,
    Inspect,
    Plan,
    Apply,
    Reset,
    Save,
}

impl Command {
    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "profiles" => Self::Profiles,
            "inspect" => Self::Inspect,
            "plan" => Self::Plan,
            "apply" | "restore" => Self::Apply,
            "reset" => Self::Reset,
            "save" => Self::Save,
            _ => return None,
        })
    }
}

struct Options<'a> {
    json: bool,
    apply: bool,
    named: bool,
    positional: Vec<&'a OsStr>,
}

impl<'a> Options<'a> {
    fn parse(
        arguments: &'a [OsString],
        leading_json: bool,
        command: Command,
    ) -> Result<Self, String> {
        let mut options = Self {
            json: leading_json,
            apply: false,
            named: false,
            positional: Vec::new(),
        };
        let mut accept_flags = true;
        for argument in arguments {
            if accept_flags {
                match argument.to_str() {
                    Some("--") => {
                        accept_flags = false;
                        continue;
                    }
                    Some("--json") => {
                        options.json = true;
                        continue;
                    }
                    Some("--named")
                        if matches!(command, Command::Plan | Command::Apply | Command::Save) =>
                    {
                        options.named = true;
                        continue;
                    }
                    Some("--apply") if command == Command::Reset => {
                        options.apply = true;
                        continue;
                    }
                    _ if argument.as_encoded_bytes().starts_with(b"-") => {
                        return Err(format!("Unknown option {argument:?}. See swatch --help."));
                    }
                    _ => {}
                }
            }
            options.positional.push(argument.as_os_str());
        }
        match (command, options.positional.len()) {
            (Command::Profiles | Command::Inspect, 0) | (Command::Apply | Command::Plan, 1) => {}
            (Command::Profiles, _) => return Err("profiles takes no arguments".into()),
            (Command::Reset | Command::Save, 1..) => {}
            (Command::Inspect, _) => return Err("inspect takes no arguments".into()),
            (Command::Apply | Command::Plan, _) => {
                return Err("Supply exactly one profile path".into());
            }
            (Command::Reset, 0) => return Err("Supply at least one setting ID to reset".into()),
            (Command::Save, 0) => return Err("Supply a profile path".into()),
        }
        Ok(options)
    }
}

fn execute(command: Command, options: &Options<'_>) -> Result<String, String> {
    let library = profile::Library::host();
    if command == Command::Profiles {
        let names = library.names()?;
        return if options.json {
            Ok(format!(
                "{{\"status\":\"ok\",\"profiles\":{}}}",
                json_array(names.iter().map(String::as_str))
            ))
        } else {
            Ok(names.join("\n"))
        };
    }
    let snapshot = Snapshot::read();
    match command {
        Command::Profiles => unreachable!(),
        Command::Inspect => Ok(inspect(&snapshot, options.json)),
        Command::Apply | Command::Plan => {
            let loaded = if options.named {
                library.read(profile_name(options.positional[0])?)?
            } else {
                profile::read(Path::new(options.positional[0]))?
            };
            change(
                &snapshot,
                &loaded.entries,
                command == Command::Apply,
                options.json,
                loaded.skipped_message(),
            )
        }
        Command::Reset => {
            let selection = select_fields(&options.positional)?
                .into_iter()
                .map(|field| (field.id.to_owned(), Selection::Reset))
                .collect();
            change(&snapshot, &selection, options.apply, options.json, None)
        }
        Command::Save => {
            let requested = &options.positional[1..];
            let (selection, skipped) = capture(&snapshot, requested)?;
            let path = if options.named {
                library.save(profile_name(options.positional[0])?, &selection)?
            } else {
                let path = Path::new(options.positional[0]);
                profile::write(path, &selection)?;
                path.to_owned()
            };
            let path = path.to_string_lossy();
            if options.json {
                Ok(format!(
                    "{{\"status\":\"saved\",\"path\":{},\"settings\":{},\"skipped\":{}}}",
                    json_string(&path),
                    selection_json(&selection),
                    json_array(skipped.iter().map(String::as_str)),
                ))
            } else {
                let mut text = format!("Saved {} settings to {path}.", selection.len());
                for note in skipped {
                    let _ = write!(text, "\n{note}");
                }
                Ok(text)
            }
        }
    }
}

fn profile_name(name: &OsStr) -> Result<&str, String> {
    name.to_str()
        .ok_or_else(|| "Named profiles require a UTF-8 name.".into())
}

fn select_fields(arguments: &[&OsStr]) -> Result<Vec<&'static Field>, String> {
    let mut fields = Vec::new();
    for argument in arguments {
        let field = argument
            .to_str()
            .and_then(settings::find_field)
            .ok_or_else(|| format!("Unknown setting ID {argument:?}. See swatch inspect."))?;
        if fields
            .iter()
            .any(|previous: &&Field| previous.id == field.id)
        {
            return Err(format!("Setting {} was listed twice", field.id));
        }
        fields.push(field);
    }
    Ok(fields)
}

fn inspect(snapshot: &Snapshot, json: bool) -> String {
    if json {
        let settings = settings::fields()
            .map(|field| {
                let current = snapshot.current(field);
                let gsettings = snapshot.gsettings_value(field);
                format!(
                    concat!(
                        "{{\"id\":{},\"label\":{},\"available\":{},\"value\":{},",
                        "\"sources\":{},\"gsettings\":{},\"gtk3\":{},\"gtk4\":{}}}",
                    ),
                    json_string(field.id),
                    json_string(field.label),
                    snapshot.available(field),
                    json_optional(current.as_deref()),
                    json_string(&field.sources()),
                    json_optional(gsettings.as_deref()),
                    json_optional(snapshot.file_value(field, 0).as_deref()),
                    json_optional(snapshot.file_value(field, 1).as_deref()),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!("{{\"status\":\"ok\",\"settings\":[{settings}]}}")
    } else {
        settings::fields()
            .map(|field| {
                let value = snapshot.current(field).unwrap_or_else(|| {
                    if snapshot.available(field) {
                        "(unset)"
                    } else {
                        "(unavailable)"
                    }
                    .into()
                });
                let mut line = format!("{} = {}", field.id, value);
                for (toolkit, label) in [(0, "GTK 3"), (1, "GTK 4")] {
                    if let Some(value) = snapshot.file_value(field, toolkit) {
                        let _ = write!(line, "  {label}: {value}");
                    }
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn capture(
    snapshot: &Snapshot,
    requested: &[&OsStr],
) -> Result<(profile::Entries, Vec<String>), String> {
    let fields = if requested.is_empty() {
        settings::fields().collect()
    } else {
        select_fields(requested)?
    };
    let mut selection = BTreeMap::new();
    let mut skipped = Vec::new();
    for field in fields {
        let value = snapshot
            .current(field)
            .ok_or_else(|| format!("{} has no value to save.", field.id))
            .and_then(|value| {
                field.validate(&value)?;
                Ok(value)
            });
        match value {
            Ok(value) => {
                selection.insert(field.id.to_owned(), Selection::Set(value));
            }
            Err(error) if requested.is_empty() => skipped.push(error),
            Err(error) => return Err(error),
        }
    }
    if selection.is_empty() {
        return Err("No settings could be saved".into());
    }
    Ok((selection, skipped))
}

fn change(
    snapshot: &Snapshot,
    selection: &BTreeMap<String, Selection>,
    apply: bool,
    json: bool,
    skipped: Option<String>,
) -> Result<String, String> {
    let mut plan = snapshot.plan(selection)?;
    plan.notes.extend(skipped);
    if apply {
        plan.apply()?;
    }
    let status = if plan.is_empty() {
        "unchanged"
    } else if apply {
        "applied"
    } else {
        "planned"
    };
    if json {
        Ok(format!(
            "{{\"status\":\"{status}\",\"settings\":{},\"changes\":{},\"notes\":{}}}",
            selection_json(selection),
            change_json(&plan),
            json_array(plan.notes.iter().map(String::as_str)),
        ))
    } else {
        let mut text = match status {
            "unchanged" => "No changes.".to_owned(),
            "applied" => "Changes applied.".to_owned(),
            _ => "Planned changes".to_owned(),
        };
        for destination in plan.destinations() {
            let _ = write!(text, "\n  {destination}");
        }
        for note in &plan.notes {
            let _ = write!(text, "\n{note}");
        }
        Ok(text)
    }
}

fn change_json(plan: &Plan) -> String {
    let changes = plan
        .details()
        .iter()
        .map(|change| {
            format!(
                "{{\"destination\":{},\"key\":{},\"before\":{},\"after\":{}}}",
                json_string(&change.destination),
                json_string(&change.key),
                json_optional(change.before.as_deref()),
                json_optional(change.after.as_deref()),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("[{changes}]")
}

fn selection_json(selection: &BTreeMap<String, Selection>) -> String {
    let entries = selection
        .iter()
        .map(|(key, selection)| {
            let value = match selection {
                Selection::Set(value) => Some(value.as_str()),
                Selection::Reset => None,
            };
            format!("{}:{}", json_string(key), json_optional(value))
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{entries}}}")
}

fn json_optional(value: Option<&str>) -> String {
    value.map_or_else(|| "null".into(), json_string)
}

fn json_array<'a>(values: impl Iterator<Item = &'a str>) -> String {
    format!(
        "[{}]",
        values.map(json_string).collect::<Vec<_>>().join(",")
    )
}

fn json_string(value: &str) -> String {
    let mut result = String::with_capacity(value.len() + 2);
    result.push('"');
    for character in value.chars() {
        match character {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\u{0000}'..='\u{001f}' => {
                let _ = write!(result, "\\u{:04x}", u32::from(character));
            }
            _ => result.push(character),
        }
    }
    result.push('"');
    result
}

fn outcome(result: Result<String, String>, json: bool) -> i32 {
    report(result, json, 1)
}

fn report(result: Result<String, String>, json: bool, error_code: i32) -> i32 {
    let (text, code) = match result {
        Ok(text) => (text, 0),
        Err(error) if json => (
            format!("{{\"status\":\"error\",\"error\":{}}}", json_string(&error)),
            error_code,
        ),
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "swatch: {error}");
            return error_code;
        }
    };
    match writeln!(io::stdout().lock(), "{}", text.trim_end_matches('\n')) {
        Ok(()) => code,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => code,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "swatch: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reset_as_preview_by_default_and_accepts_apply_explicitly() {
        let arguments = ["cursor-size", "--json"].map(OsString::from);
        let parsed = Options::parse(&arguments, false, Command::Reset).unwrap();
        assert!(parsed.json);
        assert!(!parsed.apply);
        assert_eq!(parsed.positional, [OsStr::new("cursor-size")]);

        let arguments = ["cursor-size", "--apply"].map(OsString::from);
        assert!(
            Options::parse(&arguments, false, Command::Reset)
                .unwrap()
                .apply
        );
        assert!(Options::parse(&arguments, false, Command::Inspect).is_err());
    }

    #[test]
    fn preserves_positional_paths_after_the_option_terminator() {
        let arguments = ["--json", "--", "-night"].map(OsString::from);
        let parsed = Options::parse(&arguments, false, Command::Plan).unwrap();
        assert!(parsed.json);
        assert_eq!(parsed.positional, [OsStr::new("-night")]);
    }

    #[test]
    fn escapes_json_and_distinguishes_a_reset_from_a_string() {
        assert_eq!(json_string("a\"\\\n\0雪"), "\"a\\\"\\\\\\u000a\\u0000雪\"");
        let selection = BTreeMap::from([
            ("cursor-size".into(), Selection::Reset),
            ("gtk-theme".into(), Selection::Set("Adwaita".into())),
        ]);
        assert_eq!(
            selection_json(&selection),
            r#"{"cursor-size":null,"gtk-theme":"Adwaita"}"#
        );
        assert_eq!(
            json_array(["blue", "green"].into_iter()),
            r#"["blue","green"]"#
        );
    }
}
