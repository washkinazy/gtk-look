use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use gtk::gio::prelude::*;
use gtk::glib::variant::ToVariant;
use gtk::{gio, glib};

use crate::ini::IniSnapshot;

const INTERFACE: &str = "org.gnome.desktop.interface";
const SOUND: &str = "org.gnome.desktop.sound";
const WINDOW: &str = "org.gnome.desktop.wm.preferences";

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Color,
    Text,
    Font,
    Boolean,
    Integer(i32, i32),
    Decimal(f64, f64),
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub input: Input,
    pub gsettings: Option<(&'static str, &'static str)>,
    gtk3: Option<&'static str>,
    gtk4: Option<&'static str>,
}

macro_rules! field {
    ($id:literal, $label:literal, $input:expr, $gsettings:expr, $gtk3:expr, $gtk4:expr) => {
        Field {
            id: $id,
            label: $label,
            input: $input,
            gsettings: $gsettings,
            gtk3: $gtk3,
            gtk4: $gtk4,
        }
    };
}

pub const COLOR: Field = field!(
    "color-scheme",
    "Color preference",
    Input::Color,
    Some((INTERFACE, "color-scheme")),
    None,
    None
);

pub const APPEARANCE: &[Field] = &[
    field!(
        "gtk-theme",
        "Widget theme",
        Input::Text,
        Some((INTERFACE, "gtk-theme")),
        Some("gtk-theme-name"),
        Some("gtk-theme-name")
    ),
    field!(
        "icon-theme",
        "Icon theme",
        Input::Text,
        Some((INTERFACE, "icon-theme")),
        Some("gtk-icon-theme-name"),
        Some("gtk-icon-theme-name")
    ),
    field!(
        "cursor-theme",
        "Cursor theme",
        Input::Text,
        Some((INTERFACE, "cursor-theme")),
        Some("gtk-cursor-theme-name"),
        Some("gtk-cursor-theme-name")
    ),
    field!(
        "cursor-size",
        "Cursor size",
        Input::Integer(0, 256),
        Some((INTERFACE, "cursor-size")),
        Some("gtk-cursor-theme-size"),
        Some("gtk-cursor-theme-size")
    ),
    field!(
        "font-name",
        "Interface font",
        Input::Font,
        Some((INTERFACE, "font-name")),
        Some("gtk-font-name"),
        Some("gtk-font-name")
    ),
];

pub const TYPOGRAPHY: &[Field] = &[
    field!(
        "document-font-name",
        "Document font",
        Input::Font,
        Some((INTERFACE, "document-font-name")),
        None,
        None
    ),
    field!(
        "monospace-font-name",
        "Monospace font",
        Input::Font,
        Some((INTERFACE, "monospace-font-name")),
        None,
        None
    ),
    field!(
        "text-scaling-factor",
        "Text scaling",
        Input::Decimal(0.5, 3.0),
        Some((INTERFACE, "text-scaling-factor")),
        None,
        None
    ),
    field!(
        "font-antialiasing",
        "Font antialiasing",
        Input::Choice(&["none", "grayscale", "rgba"]),
        Some((INTERFACE, "font-antialiasing")),
        None,
        None
    ),
    field!(
        "font-hinting",
        "Font hinting",
        Input::Choice(&["none", "slight", "medium", "full"]),
        Some((INTERFACE, "font-hinting")),
        Some("gtk-xft-hintstyle"),
        Some("gtk-xft-hintstyle")
    ),
    field!(
        "font-rgba-order",
        "Subpixel order",
        Input::Choice(&["rgba", "rgb", "bgr", "vrgb", "vbgr"]),
        Some((INTERFACE, "font-rgba-order")),
        Some("gtk-xft-rgba"),
        None
    ),
];

pub const CONTROLS: &[Field] = &[
    field!(
        "enable-animations",
        "Animations",
        Input::Boolean,
        Some((INTERFACE, "enable-animations")),
        Some("gtk-enable-animations"),
        Some("gtk-enable-animations")
    ),
    field!(
        "cursor-blink",
        "Blink insertion cursor",
        Input::Boolean,
        Some((INTERFACE, "cursor-blink")),
        Some("gtk-cursor-blink"),
        Some("gtk-cursor-blink")
    ),
    field!(
        "cursor-blink-time",
        "Cursor blink duration (ms)",
        Input::Integer(100, 10000),
        Some((INTERFACE, "cursor-blink-time")),
        Some("gtk-cursor-blink-time"),
        Some("gtk-cursor-blink-time")
    ),
    field!(
        "cursor-blink-timeout",
        "Stop blinking after (seconds)",
        Input::Integer(1, 3600),
        Some((INTERFACE, "cursor-blink-timeout")),
        Some("gtk-cursor-blink-timeout"),
        Some("gtk-cursor-blink-timeout")
    ),
    field!(
        "button-layout",
        "Titlebar button layout",
        Input::Text,
        Some((WINDOW, "button-layout")),
        Some("gtk-decoration-layout"),
        Some("gtk-decoration-layout")
    ),
    field!(
        "primary-button-warps-slider",
        "Click moves sliders to pointer",
        Input::Boolean,
        None,
        Some("gtk-primary-button-warps-slider"),
        Some("gtk-primary-button-warps-slider")
    ),
    field!(
        "error-bell",
        "GTK error bell",
        Input::Boolean,
        None,
        Some("gtk-error-bell"),
        Some("gtk-error-bell")
    ),
    field!(
        "button-images",
        "Icons in GTK 3 buttons",
        Input::Boolean,
        None,
        Some("gtk-button-images"),
        None
    ),
    field!(
        "menu-images",
        "Icons in GTK 3 menus",
        Input::Boolean,
        None,
        Some("gtk-menu-images"),
        None
    ),
    field!(
        "toolbar-style",
        "GTK 3 toolbar style",
        Input::Choice(&["icons", "text", "both", "both-horiz"]),
        None,
        Some("gtk-toolbar-style"),
        None
    ),
    field!(
        "gtk3-dpi",
        "GTK 3 font DPI",
        Input::Integer(50, 400),
        None,
        Some("gtk-xft-dpi"),
        None
    ),
    field!(
        "gtk4-dpi",
        "GTK 4 font DPI",
        Input::Integer(50, 400),
        None,
        None,
        Some("gtk-xft-dpi")
    ),
];

pub const SOUNDS: &[Field] = &[
    field!(
        "sound-theme",
        "Sound theme",
        Input::Text,
        Some((SOUND, "theme-name")),
        Some("gtk-sound-theme-name"),
        Some("gtk-sound-theme-name")
    ),
    field!(
        "event-sounds",
        "Event sounds",
        Input::Boolean,
        Some((SOUND, "event-sounds")),
        Some("gtk-enable-event-sounds"),
        Some("gtk-enable-event-sounds")
    ),
    field!(
        "input-feedback-sounds",
        "Input feedback sounds",
        Input::Boolean,
        Some((SOUND, "input-feedback-sounds")),
        Some("gtk-enable-input-feedback-sounds"),
        Some("gtk-enable-input-feedback-sounds")
    ),
    field!(
        "audible-bell",
        "Window system bell",
        Input::Boolean,
        Some((WINDOW, "audible-bell")),
        None,
        None
    ),
];

pub fn fields() -> impl Iterator<Item = &'static Field> {
    std::iter::once(&COLOR)
        .chain(APPEARANCE)
        .chain(TYPOGRAPHY)
        .chain(CONTROLS)
        .chain(SOUNDS)
}

pub fn find_field(id: &str) -> Option<&'static Field> {
    fields().find(|field| field.id == id)
}

pub fn color_label(value: &str) -> &str {
    match value {
        "default" => "No preference",
        "prefer-dark" => "Prefer dark",
        "prefer-light" => "Prefer light",
        _ => value,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Set(String),
    Reset,
}

impl Field {
    fn typed(&self, value: &str) -> Result<glib::Variant, String> {
        let invalid = || format!("{}: invalid value {value:?}", self.label);
        if value.len() > 512 || value.chars().any(char::is_control) || value.trim() != value {
            return Err(invalid());
        }
        match self.input {
            Input::Color => match value {
                "default" | "prefer-dark" | "prefer-light" => Ok(value.to_variant()),
                _ => Err(invalid()),
            },
            Input::Text | Input::Font => (!value.is_empty())
                .then(|| value.to_variant())
                .ok_or_else(invalid),
            Input::Boolean => value
                .parse::<bool>()
                .map(|v| v.to_variant())
                .map_err(|_| invalid()),
            Input::Integer(min, max) => value
                .parse::<i32>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .map(|v| v.to_variant())
                .ok_or_else(invalid),
            Input::Decimal(min, max) => value
                .parse::<f64>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .map(|v| v.to_variant())
                .ok_or_else(invalid),
            Input::Choice(choices) => choices
                .contains(&value)
                .then(|| value.to_variant())
                .ok_or_else(invalid),
        }
    }

    pub fn validate(&self, value: &str) -> Result<(), String> {
        self.typed(value).map(|_| ())
    }

    fn file_value(&self, value: &str) -> String {
        match self.id {
            "gtk3-dpi" | "gtk4-dpi" => {
                (value.parse::<i32>().expect("validated DPI") * 1024).to_string()
            }
            "font-hinting" => format!("hint{value}"),
            "font-rgba-order" if value == "rgba" => "rgb".into(),
            _ if matches!(self.input, Input::Text | Input::Font) => {
                let file = glib::KeyFile::new();
                file.set_string("Settings", "value", value);
                file.value("Settings", "value")
                    .expect("string was set")
                    .to_string()
            }
            _ => value.to_owned(),
        }
    }

    fn read_file_value(self, value: &str) -> String {
        match self.id {
            _ if matches!(self.input, Input::Boolean) && value == "1" => "true".into(),
            _ if matches!(self.input, Input::Boolean) && value == "0" => "false".into(),
            "toolbar-style" => match value {
                "0" => "icons".into(),
                "1" => "text".into(),
                "2" => "both".into(),
                "3" => "both-horiz".into(),
                _ => value.to_owned(),
            },
            "gtk3-dpi" | "gtk4-dpi" => value
                .parse::<i32>()
                .map(|v| (v / 1024).to_string())
                .unwrap_or_else(|_| value.to_owned()),
            "font-hinting" => value.strip_prefix("hint").unwrap_or(value).to_owned(),
            _ if matches!(self.input, Input::Text | Input::Font) => {
                let file = glib::KeyFile::new();
                file.set_value("Settings", "value", value);
                file.string("Settings", "value")
                    .map(|value| value.to_string())
                    .unwrap_or_else(|_| value.into())
            }
            _ => value.to_owned(),
        }
    }

    pub fn sources(&self) -> String {
        match (
            self.gsettings.is_some(),
            self.gtk3.is_some(),
            self.gtk4.is_some(),
        ) {
            (_, _, _) if matches!(self.input, Input::Color) => {
                "GSettings, GTK 3 dark variant, GTK 4 color scheme".into()
            }
            (true, true, true) => "GSettings, GTK 3, GTK 4".into(),
            (true, _, _) if self.id == "font-antialiasing" => {
                "GSettings, GTK 3 and GTK 4 antialiasing flag".into()
            }
            (true, true, false) => "GSettings, GTK 3".into(),
            (true, _, _) => "GSettings".into(),
            (false, true, true) => "GTK 3 and GTK 4 settings files".into(),
            (false, true, false) => "GTK 3 settings file".into(),
            (false, false, true) => "GTK 4 settings file".into(),
            _ => "Unavailable".into(),
        }
    }
}

#[derive(Clone)]
struct Setting {
    schema: gio::SettingsSchema,
    settings: gio::Settings,
    key: &'static str,
    name: String,
    user: Option<glib::Variant>,
    effective: glib::Variant,
}

impl Setting {
    fn read(schema_id: &'static str, key: &'static str) -> Option<Self> {
        let schema = gio::SettingsSchemaSource::default()?.lookup(schema_id, true)?;
        if !schema.has_key(key) {
            return None;
        }
        let settings = gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, None);
        Some(Self {
            schema,
            user: settings.user_value(key),
            effective: settings.value(key),
            settings,
            key,
            name: format!("{schema_id} {key}"),
        })
    }

    fn replace(
        &self,
        expected: Option<&glib::Variant>,
        next: Option<&glib::Variant>,
    ) -> Result<(), String> {
        if self.settings.user_value(self.key).as_ref() != expected {
            return Err(format!("{} changed since the preview", self.name));
        }
        if !self.settings.is_writable(self.key) {
            return Err(format!("{} is locked", self.name));
        }
        if let Some(next) = next {
            self.settings
                .set_value(self.key, next)
                .map_err(|error| format!("{}: {error}", self.name))?;
        } else {
            self.settings.reset(self.key);
        }
        gio::Settings::sync();
        if self.settings.user_value(self.key).as_ref() != next {
            return Err(format!("{} did not retain the requested value", self.name));
        }
        Ok(())
    }
}

pub struct Snapshot {
    settings: BTreeMap<&'static str, Setting>,
    files: [Result<IniSnapshot, String>; 2],
    state_dir: PathBuf,
    modern_gtk: bool,
}

impl Snapshot {
    pub fn read() -> Self {
        let state_home = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| glib::home_dir().join(".local/state"));
        Self::from_dirs(
            &glib::user_config_dir(),
            state_home.join("swatch"),
            gtk::minor_version() >= 20,
        )
    }

    fn from_dirs(config: &Path, state_dir: PathBuf, modern_gtk: bool) -> Self {
        Self {
            settings: fields()
                .filter_map(|field| {
                    let (schema, key) = field.gsettings?;
                    Some((field.id, Setting::read(schema, key)?))
                })
                .collect(),
            files: ["gtk-3.0", "gtk-4.0"]
                .map(|directory| IniSnapshot::read(&config.join(directory).join("settings.ini"))),
            state_dir,
            modern_gtk,
        }
    }

    pub fn current(&self, field: &Field) -> Option<String> {
        self.gsettings_value(field)
            .or_else(|| (0..2).find_map(|toolkit| self.file_value(field, toolkit)))
    }

    pub fn gsettings_value(&self, field: &Field) -> Option<String> {
        self.settings
            .get(field.id)
            .map(|setting| variant_text(&setting.effective))
    }

    pub fn file_problem(&self, toolkit: usize) -> Option<&str> {
        self.files.get(toolkit)?.as_ref().err().map(String::as_str)
    }

    pub fn file_value(&self, field: &Field, toolkit: usize) -> Option<String> {
        let file = self.files.get(toolkit)?.as_ref().ok()?;
        if matches!(field.input, Input::Color) {
            if toolkit == 1
                && let Some(value) = file.value("gtk-interface-color-scheme")
            {
                return Some(match value {
                    "dark" => "prefer-dark".into(),
                    "light" => "prefer-light".into(),
                    value => value.into(),
                });
            }
            return file
                .value("gtk-application-prefer-dark-theme")
                .map(str::to_owned);
        }
        let key = [field.gtk3, field.gtk4][toolkit]?;
        file.value(key).map(|value| field.read_file_value(value))
    }

    pub fn available(&self, field: &Field) -> bool {
        self.settings.contains_key(field.id) || field.gsettings.is_none()
    }

    fn validate_theme(
        &self,
        field: &Field,
        value: &str,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        use crate::discovery::{Kind, discover};
        let (kind, defaults): (Kind, &[&str]) = match field.id {
            "gtk-theme" => (Kind::Theme, &["Adwaita", "Default", "HighContrast"]),
            "icon-theme" => (Kind::Icon, &["Adwaita", "hicolor"]),
            "cursor-theme" => (Kind::Cursor, &["default", "Adwaita"]),
            "sound-theme" => (Kind::Sound, &["freedesktop"]),
            _ => return Ok(()),
        };
        if matches!(value, "." | "..") || value.contains(['/', '\\']) {
            return Err(format!(
                "{} requires a theme ID without path components",
                field.label
            ));
        }
        if defaults.contains(&value) {
            return Ok(());
        }
        if let Some(selected) = discover(kind).into_iter().find(|entry| entry.id == value) {
            if field.id == "gtk-theme" {
                if !selected.gtk3 {
                    notes.push(format!(
                        "{value} has no GTK 3 stylesheet. GTK 3 may use its default theme."
                    ));
                }
                if !selected.gtk4 {
                    notes.push(format!(
                        "{value} has no GTK 4 stylesheet. GTK 4 may use its default theme."
                    ));
                }
            }
            return Ok(());
        }
        if self.current(field).as_deref() == Some(value) {
            notes.push(format!(
                "{} {value:?} is configured but was not found in the theme search paths.",
                field.label
            ));
            return Ok(());
        }
        Err(format!(
            "{} {value:?} is not installed in the theme search paths",
            field.label
        ))
    }

    pub fn plan(&self, selection: &BTreeMap<String, Selection>) -> Result<Plan, String> {
        let mut changes = Vec::new();
        let mut file_edits: [Vec<(&str, Option<String>)>; 2] = [Vec::new(), Vec::new()];
        let mut notes = Vec::new();

        for (id, selection) in selection {
            let field = find_field(id).ok_or_else(|| format!("Unknown setting {id}"))?;
            let (value, typed) = match selection {
                Selection::Set(value) => (Some(value.as_str()), Some(field.typed(value)?)),
                Selection::Reset => (None, None),
            };
            if let Some(value) = value {
                self.validate_theme(field, value, &mut notes)?;
            }
            if let Some((schema, key)) = field.gsettings {
                let store = self
                    .settings
                    .get(id.as_str())
                    .ok_or_else(|| format!("{schema} {key} is unavailable"))?;
                if let Some(value) = &typed
                    && !store.schema.key(store.key).range_check(value)
                {
                    return Err(format!("{} is outside the supported range", field.label));
                }
                let already_set = match &typed {
                    Some(value) => store.effective == *value,
                    None => store.user.is_none(),
                };
                if !already_set {
                    if !store.settings.is_writable(store.key) {
                        return Err(format!("{} is locked", store.name));
                    }
                    changes.push(Change::GSettings {
                        start: store.clone(),
                        end: typed,
                    });
                }
            }
            if matches!(field.input, Input::Color) {
                let legacy = match value {
                    Some("prefer-dark") => Some("true".to_owned()),
                    Some("prefer-light") => Some("false".to_owned()),
                    _ => None,
                };
                file_edits[0].push(("gtk-application-prefer-dark-theme", legacy.clone()));
                if self.modern_gtk {
                    let variant = value
                        .map(|value| value.strip_prefix("prefer-").unwrap_or(value).to_owned());
                    file_edits[1].push(("gtk-interface-color-scheme", variant));
                    if self.files[1]
                        .as_ref()
                        .ok()
                        .and_then(|file| file.value("gtk-application-prefer-dark-theme"))
                        .is_some()
                    {
                        file_edits[1].push(("gtk-application-prefer-dark-theme", legacy));
                    }
                } else {
                    file_edits[1].push(("gtk-application-prefer-dark-theme", legacy));
                }
                notes.push("The legacy dark flag selects a theme variant when one exists.".into());
            } else {
                if field.id == "font-antialiasing" || field.id == "font-hinting" {
                    let key = if field.id == "font-antialiasing" {
                        "gtk-xft-antialias"
                    } else {
                        "gtk-xft-hinting"
                    };
                    for edits in &mut file_edits {
                        edits.push((
                            key,
                            value.map(|value| {
                                if value == "none" {
                                    "0".into()
                                } else {
                                    "1".into()
                                }
                            }),
                        ));
                    }
                    if field.id == "font-antialiasing" {
                        notes.push(
                            "Subpixel order is a separate preference under Typography.".into(),
                        );
                    }
                }
                for (key, edits) in [field.gtk3, field.gtk4].into_iter().zip(&mut file_edits) {
                    if let Some(key) = key {
                        edits.push((key, value.map(|v| field.file_value(v))));
                    }
                }
            }
        }

        if let Some(antialiasing) = selection.get("font-antialiasing") {
            let subpixel = find_field("font-rgba-order").expect("subpixel order is defined");
            let order = selection.get(subpixel.id);
            let value = match antialiasing {
                Selection::Set(value) if value == "rgba" => match order {
                    Some(Selection::Set(value)) => Some(subpixel.file_value(value)),
                    Some(Selection::Reset) => None,
                    None => Some(
                        subpixel
                            .file_value(&self.current(subpixel).unwrap_or_else(|| "rgb".into())),
                    ),
                },
                Selection::Set(_) => Some("none".into()),
                Selection::Reset => match order {
                    Some(Selection::Set(value)) => Some(subpixel.file_value(value)),
                    _ => None,
                },
            };
            file_edits[0].retain(|(key, _)| *key != "gtk-xft-rgba");
            file_edits[0].push(("gtk-xft-rgba", value));
        }

        for (edits, file) in file_edits.into_iter().zip(&self.files) {
            if edits.is_empty() {
                continue;
            }
            let file = file.as_ref().map_err(Clone::clone)?;
            let patch: Vec<_> = edits
                .iter()
                .map(|(key, value)| (*key, value.as_deref()))
                .collect();
            if let Some(end) = file.changes(&patch)? {
                let descriptions = edits
                    .iter()
                    .filter(|(key, value)| file.value(key) != value.as_deref())
                    .map(|(key, value)| DestinationChange {
                        destination: file.path().display().to_string(),
                        key: (*key).to_owned(),
                        before: file.value(key).map(str::to_owned),
                        after: value.clone(),
                    })
                    .collect();
                changes.push(Change::File {
                    start: file.clone(),
                    end,
                    descriptions,
                });
            }
        }
        Ok(Plan {
            changes,
            notes,
            state_dir: self.state_dir.clone(),
        })
    }
}

fn variant_text(value: &glib::Variant) -> String {
    value
        .str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.print(false).to_string())
}

#[derive(Clone)]
enum Change {
    GSettings {
        start: Setting,
        end: Option<glib::Variant>,
    },
    File {
        start: IniSnapshot,
        end: Vec<u8>,
        descriptions: Vec<DestinationChange>,
    },
}

impl Change {
    fn check(&self, undo: bool) -> Result<(), String> {
        match self {
            Self::GSettings { start, end } => {
                let expected = if undo { end } else { &start.user };
                if start.settings.user_value(start.key).as_ref() != expected.as_ref()
                    || !undo && start.settings.value(start.key) != start.effective
                {
                    Err(format!("{} changed since the preview", start.name))
                } else if !start.settings.is_writable(start.key) {
                    Err(format!("{} is locked", start.name))
                } else {
                    Ok(())
                }
            }
            Self::File { start, end, .. } => {
                let current = IniSnapshot::read(start.path())?;
                let expected = if undo {
                    Some(end.as_slice())
                } else {
                    start.bytes()
                };
                if current.bytes() != expected {
                    Err(format!(
                        "{} changed since the preview",
                        start.path().display()
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }

    fn execute(
        &self,
        undo: bool,
        file_version: Option<&IniSnapshot>,
    ) -> Result<Option<IniSnapshot>, String> {
        self.check(undo)?;
        match self {
            Self::GSettings { start, end } => {
                let (expected, next) = if undo {
                    (end, &start.user)
                } else {
                    (&start.user, end)
                };
                start.replace(expected.as_ref(), next.as_ref())?;
                Ok(None)
            }
            Self::File { start, end, .. } => {
                let read_snapshot;
                let current = match file_version {
                    Some(snapshot) => snapshot,
                    None if undo => {
                        read_snapshot = IniSnapshot::read(start.path())?;
                        if read_snapshot.bytes() != Some(end.as_slice()) {
                            return Err(format!("{} changed since Apply", start.path().display()));
                        }
                        &read_snapshot
                    }
                    None => start,
                };
                let next = if undo {
                    start.bytes()
                } else {
                    Some(end.as_slice())
                };
                current.apply(next).map(Some)
            }
        }
    }

    fn describe(&self) -> Vec<DestinationChange> {
        match self {
            Self::GSettings { start, end } => vec![DestinationChange {
                destination: start
                    .name
                    .strip_suffix(start.key)
                    .unwrap_or(&start.name)
                    .trim_end()
                    .to_owned(),
                key: start.key.to_owned(),
                before: Some(variant_text(&start.effective)),
                after: end.as_ref().map(variant_text),
            }],
            Self::File { descriptions, .. } => descriptions.clone(),
        }
    }
}

#[derive(Clone)]
pub struct DestinationChange {
    pub destination: String,
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

struct SettingsLock(fs::File);

impl Drop for SettingsLock {
    fn drop(&mut self) {
        // Unlock explicitly even if a newly forked child briefly inherited the descriptor.
        let _ = self.0.unlock();
    }
}

pub struct Plan {
    changes: Vec<Change>,
    pub notes: Vec<String>,
    state_dir: PathBuf,
}

impl Plan {
    pub fn destinations(&self) -> Vec<String> {
        self.details()
            .into_iter()
            .map(|change| {
                format!(
                    "{} · {}: {} → {}",
                    change.destination,
                    change.key,
                    change.before.as_deref().unwrap_or("(unset)"),
                    change.after.as_deref().unwrap_or("(reset)"),
                )
            })
            .collect()
    }

    pub fn details(&self) -> Vec<DestinationChange> {
        self.changes.iter().flat_map(Change::describe).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn apply(&self) -> Result<(), String> {
        self.run(false)
    }

    pub fn undo(&self) -> Result<(), String> {
        self.run(true)
    }

    fn run(&self, undo: bool) -> Result<(), String> {
        if self.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(&self.state_dir)
            .map_err(|err| format!("{}: {err}", self.state_dir.display()))?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.state_dir.join("settings.lock"))
            .map_err(|err| format!("Could not open the settings lock: {err}"))?;
        lock.try_lock()
            .map_err(|err| format!("Could not lock settings: {err}"))?;
        let _lock = SettingsLock(lock);

        let mut ordered: Vec<_> = (0..self.changes.len()).collect();
        if undo {
            ordered.reverse();
        }
        for &index in &ordered {
            self.changes[index].check(undo)?;
        }
        let mut applied = Vec::new();
        for index in ordered {
            match self.changes[index].execute(undo, None) {
                Ok(receipt) => applied.push((index, receipt)),
                Err(error) => {
                    let failures: Vec<_> = applied
                        .into_iter()
                        .rev()
                        .filter_map(|(index, receipt)| {
                            self.changes[index].execute(!undo, receipt.as_ref()).err()
                        })
                        .collect();
                    return if failures.is_empty() {
                        Err(format!("{error}. Earlier changes were restored."))
                    } else {
                        Err(format!(
                            "{error}. Recovery also failed: {}",
                            failures.join("; ")
                        ))
                    };
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
