use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{glib, prelude::*};

use crate::{
    compat::{application_ids, flatpak_query, valid_application_id},
    ini::IniSnapshot,
};

const THEME_KEY: &str = "GTK_THEME";
const OVERRIDE_FILE_LIMIT: u64 = 64 * 1024;

struct Plan {
    original: IniSnapshot,
    next: Vec<u8>,
}

struct Undo {
    written: IniSnapshot,
    previous: Option<Vec<u8>>,
}

impl Plan {
    fn apply(self) -> Result<Undo, String> {
        let previous = self.original.bytes().map(<[u8]>::to_vec);
        let written = self.original.apply(Some(&self.next))?;
        Ok(Undo { written, previous })
    }
}

impl Undo {
    fn restore(&self) -> Result<(), String> {
        self.written.apply(self.previous.as_deref())?;
        Ok(())
    }
}

fn override_path(data_directory: &Path, app_id: &str) -> Result<PathBuf, String> {
    if !valid_application_id(app_id) {
        return Err("Invalid Flatpak application ID.".into());
    }
    if !data_directory.is_absolute() {
        return Err("Flatpak’s user data directory must be absolute.".into());
    }
    Ok(data_directory.join("overrides").join(app_id))
}

fn user_data_directory() -> PathBuf {
    std::env::var_os("FLATPAK_USER_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| glib::user_data_dir().join("flatpak"))
}

fn read_override(app_id: &str) -> Result<IniSnapshot, String> {
    let path = override_path(&user_data_directory(), app_id)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.is_file() || metadata.len() > OVERRIDE_FILE_LIMIT => {
            return Err(format!(
                "{}: expected a regular override file of at most 64 KiB.",
                path.display()
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("{}: {error}", path.display())),
    }
    IniSnapshot::read(&path)
}

fn load_keyfile(bytes: Option<&[u8]>) -> Result<glib::KeyFile, String> {
    let bytes = bytes.unwrap_or_default();
    if bytes.len() > OVERRIDE_FILE_LIMIT as usize {
        return Err("Flatpak override file exceeds 64 KiB.".into());
    }
    let input = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let file = glib::KeyFile::new();
    file.load_from_data(input, glib::KeyFileFlags::NONE)
        .map_err(|error| error.to_string())?;
    Ok(file)
}

async fn inspect(app_id: &str) -> Result<(IniSnapshot, glib::KeyFile), String> {
    let snapshot = read_override(app_id)?;
    let local = load_keyfile(snapshot.bytes())?;
    let shown = flatpak_query(&["override", "--show", "--user", app_id]).await?;
    let flatpak = load_keyfile(Some(shown.as_bytes()))?;
    if local.to_data() != flatpak.to_data() {
        return Err(
            "Flatpak reported override data that differs from the file. Refresh before editing."
                .into(),
        );
    }
    Ok((snapshot, local))
}

fn explicitly_unset(file: &glib::KeyFile) -> Result<bool, String> {
    if !file
        .has_key("Context", "unset-environment")
        .unwrap_or(false)
    {
        return Ok(false);
    }
    let names = file
        .string_list("Context", "unset-environment")
        .map_err(|error| format!("Invalid unset-environment list: {error}"))?;
    Ok(names.iter().any(|name| name.as_str() == THEME_KEY))
}

fn effective_user_value(file: &glib::KeyFile) -> Result<String, String> {
    if explicitly_unset(file)? {
        return Ok("Explicitly unset".into());
    }
    match file.string("Environment", THEME_KEY) {
        Ok(value) => Ok(format!("{value:?}")),
        Err(error)
            if error.matches(glib::KeyFileError::GroupNotFound)
                || error.matches(glib::KeyFileError::KeyNotFound) =>
        {
            Ok("Inherited".into())
        }
        Err(error) => Err(format!("Invalid GTK_THEME override: {error}")),
    }
}

fn encode_theme(theme: &str) -> Result<String, String> {
    if theme.is_empty()
        || theme.len() > 512
        || theme.trim() != theme
        || theme.chars().any(char::is_control)
    {
        return Err(
            "Enter a one-line GTK theme name without leading or trailing whitespace.".into(),
        );
    }
    let file = glib::KeyFile::new();
    file.set_string("Environment", THEME_KEY, theme);
    file.value("Environment", THEME_KEY)
        .map(|value| value.to_string())
        .map_err(|error| error.to_string())
}

fn remove_unset(list: &str) -> Option<String> {
    let mut result = String::with_capacity(list.len());
    let mut escaped = false;
    let mut start = 0;
    for (index, character) in list.char_indices() {
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == ';' {
            if &list[start..index] != THEME_KEY {
                result.push_str(&list[start..=index]);
            }
            start = index + 1;
        }
    }
    if &list[start..] != THEME_KEY {
        result.push_str(&list[start..]);
    }
    (!result.is_empty()).then_some(result)
}

fn plan_bytes(snapshot: &IniSnapshot, theme: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    let file = load_keyfile(snapshot.bytes())?;
    let encoded_theme = theme.map(encode_theme).transpose()?;
    let mut edits = vec![("Environment", THEME_KEY, encoded_theme.as_deref())];
    let cleaned_unset;
    if explicitly_unset(&file)? {
        let list = file
            .value("Context", "unset-environment")
            .map_err(|error| error.to_string())?;
        cleaned_unset = remove_unset(&list);
        edits.push(("Context", "unset-environment", cleaned_unset.as_deref()));
    }
    snapshot.changes_in_groups(&edits)
}

/// Edits only the selected app's user GTK_THEME override.
pub fn panel() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let heading = label("Flatpak application appearance");
    heading.add_css_class("heading");
    panel.append(&heading);
    panel.append(&label("Change one app’s user GTK_THEME override. The app needs the selected theme available in its runtime."));

    let chooser = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let scan = gtk::Button::with_label("List installed Flatpak apps");
    let apps = gtk::DropDown::from_strings(&[]);
    apps.set_hexpand(true);
    chooser.append(&scan);
    chooser.append(&apps);
    panel.append(&chooser);

    let theme = gtk::Entry::builder()
        .placeholder_text("GTK theme name")
        .max_length(512)
        .build();
    panel.append(&theme);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let read = gtk::Button::with_label("Read override");
    let preview = gtk::Button::with_label("Preview override");
    let inherit = gtk::Button::with_label("Preview inherit");
    let apply = gtk::Button::with_label("Apply preview");
    let undo = gtk::Button::with_label("Undo last override");
    for button in [&read, &preview, &inherit, &apply, &undo] {
        actions.append(button);
    }
    apply.set_sensitive(false);
    undo.set_sensitive(false);
    panel.append(&actions);
    let status = label("List installed apps to choose an override.");
    status.set_selectable(true);
    panel.append(&status);

    let plan = Rc::new(RefCell::new(None::<Plan>));
    let last = Rc::new(RefCell::new(None::<Undo>));
    for widget in [apps.clone().upcast::<gtk::Widget>(), theme.clone().upcast()] {
        let apply = apply.downgrade();
        let plan = plan.clone();
        widget.connect_notify_local(
            Some(if widget.is::<gtk::DropDown>() {
                "selected"
            } else {
                "text"
            }),
            move |_, _| {
                if let Some(apply) = apply.upgrade()
                    && plan.borrow_mut().take().is_some()
                {
                    apply.set_sensitive(false);
                }
            },
        );
    }

    {
        let panel = panel.downgrade();
        let apps = apps.clone();
        let status = status.clone();
        scan.connect_clicked(move |_| {
            let Some(panel) = panel.upgrade() else { return };
            panel.set_sensitive(false);
            status.set_text("Listing installed apps…");
            let (apps, status) = (apps.clone(), status.clone());
            glib::MainContext::default().spawn_local(async move {
                match flatpak_query(&["list", "--app", "--columns=application:f"]).await {
                    Ok(output) => {
                        let ids = application_ids(&output);
                        let values: Vec<_> = ids.iter().copied().collect();
                        apps.set_model(Some(&gtk::StringList::new(&values)));
                        status.set_text(if values.is_empty() {
                            "No Flatpak applications were found."
                        } else {
                            "Select an app to read or preview its user override."
                        });
                    }
                    Err(error) => status.set_text(&error),
                }
                panel.set_sensitive(true);
            });
        });
    }

    for (action, button) in [
        (InspectAction::Read, read),
        (InspectAction::Set, preview),
        (InspectAction::Inherit, inherit),
    ] {
        let panel = panel.downgrade();
        let widgets = (apps.clone(), theme.clone(), status.clone(), apply.clone());
        let plan = plan.clone();
        button.connect_clicked(move |_| {
            let Some(panel) = panel.upgrade() else { return };
            let (apps, theme, status, apply) = &widgets;
            let Some(item) = apps.selected_item().and_downcast::<gtk::StringObject>() else {
                status.set_text("List installed apps and select an application first.");
                return;
            };
            let text = theme.text();
            if matches!(action, InspectAction::Set)
                && let Err(error) = encode_theme(&text)
            {
                status.set_text(&error);
                return;
            }
            plan.borrow_mut().take();
            apply.set_sensitive(false);
            panel.set_sensitive(false);
            let id = item.string();
            status.set_text("Reading the app’s user override…");
            let (status, apply, plan) = (status.clone(), apply.clone(), plan.clone());
            glib::MainContext::default().spawn_local(async move {
                match preview_text(&id, action, &text).await {
                    Ok((description, pending)) => {
                        apply.set_sensitive(pending.is_some());
                        *plan.borrow_mut() = pending;
                        status.set_text(&description);
                    }
                    Err(error) => status.set_text(&error),
                }
                panel.set_sensitive(true);
            });
        });
    }

    {
        let status = status.clone();
        let last = last.clone();
        let undo = undo.clone();
        let plan = plan.clone();
        apply.connect_clicked(move |button| {
            let Some(plan) = plan.borrow_mut().take() else {
                return;
            };
            button.set_sensitive(false);
            match plan.apply() {
                Ok(saved) => {
                    status.set_text(&format!(
                        "Wrote {}. Reopen the app to load the override.",
                        saved.written.path().display()
                    ));
                    *last.borrow_mut() = Some(saved);
                    undo.set_sensitive(true);
                }
                Err(error) => status.set_text(&error),
            }
        });
    }
    undo.connect_clicked(move |button| {
        let mut last = last.borrow_mut();
        let Some(undo) = last.as_ref() else { return };
        match undo.restore() {
            Ok(()) => {
                status.set_text(&format!(
                    "Restored {}. Reopen the app to load the override.",
                    undo.written.path().display()
                ));
                last.take();
                button.set_sensitive(false);
            }
            Err(error) => status.set_text(&error),
        }
    });
    panel
}

#[derive(Clone, Copy)]
enum InspectAction {
    Read,
    Set,
    Inherit,
}

async fn preview_text(
    id: &str,
    action: InspectAction,
    theme: &str,
) -> Result<(String, Option<Plan>), String> {
    let (original, file) = inspect(id).await?;
    let current = effective_user_value(&file)?;
    let path = original.path().display();
    if matches!(action, InspectAction::Read) {
        return Ok((format!("{path}\nCurrent user GTK_THEME: {current}"), None));
    }
    let value = matches!(action, InspectAction::Set).then_some(theme);
    let Some(next) = plan_bytes(&original, value)? else {
        return Ok((
            format!("{path}\nCurrent user GTK_THEME: {current}. No changes."),
            None,
        ));
    };
    let coming = effective_user_value(&load_keyfile(Some(&next))?)?;
    Ok((
        format!("{path}\nUser GTK_THEME: {current} → {coming}"),
        Some(Plan { original, next }),
    ))
}

fn label(value: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(value)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_cannot_be_global_or_traverse_directories() {
        for id in [
            "global",
            "../example.App.Theme",
            "com.example/Other.App",
            "--env",
            "org..App",
        ] {
            assert!(override_path(Path::new("/tmp/flatpak"), id).is_err());
        }
        assert_eq!(
            override_path(Path::new("/tmp/flatpak"), "org.example.App").unwrap(),
            Path::new("/tmp/flatpak/overrides/org.example.App")
        );
    }

    #[test]
    fn removes_only_the_target_unset_name() {
        assert_eq!(
            remove_unset(r"KEEP;GTK_THEME;escaped\;name;OTHER;").as_deref(),
            Some(r"KEEP;escaped\;name;OTHER;")
        );
        assert_eq!(remove_unset("GTK_THEME"), None);
    }

    #[test]
    fn atomic_override_and_undo_preserve_unrelated_permissions() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "swatch-flatpak-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("org.example.App");
        let original = b"# Keep this comment\n[Context]\nfilesystems=home:ro;\nunset-environment=GTK_THEME;KEEP;\n[Environment]\nOTHER=value\n";
        fs::write(&path, original).unwrap();
        let snapshot = IniSnapshot::read(&path).unwrap();
        let next = plan_bytes(&snapshot, Some("Adwaita:dark"))
            .unwrap()
            .unwrap();
        let undo = Plan {
            original: snapshot,
            next,
        }
        .apply()
        .unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Keep this comment\n[Context]\nfilesystems=home:ro;\nunset-environment=KEEP;\n[Environment]\nOTHER=value\nGTK_THEME=Adwaita:dark\n"
        );
        undo.restore().unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_dir_all(directory).unwrap();
    }
}
