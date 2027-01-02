use super::*;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const GTK3: &[u8] =
    b"# Personal configuration\r\n[Settings]\r\ngtk-font-name = First 11\r\ngtk-sound-theme-name=Do Not Change\r\ncustom=keep\r\n";
const GTK4: &[u8] =
    b"# Managed elsewhere\n[Settings]\ngtk-font-name=Second 12\ngtk-enable-event-sounds=false\n\n[Extra]\nvalue=keep\n";

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let root = std::env::temp_dir().join(format!(
                "swatch-settings-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create settings fixture: {error}"),
            }
        }
    }

    fn ini(&self, gtk: u8) -> PathBuf {
        self.root.join(format!("gtk-{gtk}.0/settings.ini"))
    }

    fn write(&self, gtk: u8, bytes: &[u8]) {
        let path = self.ini(gtk);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn isolated_gsettings(&self) -> (gio::SettingsSchema, gio::Settings) {
        let schemas = self.root.join("schemas");
        fs::create_dir(&schemas).unwrap();
        fs::write(
            schemas.join("interface.gschema.xml"),
            r#"<schemalist>
  <enum id="org.gnome.desktop.GDesktopColorScheme">
    <value nick="default" value="0"/>
    <value nick="prefer-dark" value="1"/>
    <value nick="prefer-light" value="2"/>
  </enum>
  <enum id="org.gnome.desktop.GDesktopFontAntialiasingMode">
    <value nick="none" value="0"/>
    <value nick="grayscale" value="1"/>
    <value nick="rgba" value="2"/>
  </enum>
  <enum id="org.gnome.desktop.GDesktopFontRgbaOrder">
    <value nick="rgb" value="0"/>
    <value nick="bgr" value="1"/>
    <value nick="vrgb" value="2"/>
    <value nick="vbgr" value="3"/>
  </enum>
  <schema id="org.gnome.desktop.interface" path="/org/gnome/desktop/interface/">
    <key name="font-name" type="s"><default>'Sans 10'</default></key>
    <key name="color-scheme" enum="org.gnome.desktop.GDesktopColorScheme">
      <default>'default'</default>
    </key>
    <key name="font-antialiasing" enum="org.gnome.desktop.GDesktopFontAntialiasingMode">
      <default>'grayscale'</default>
    </key>
    <key name="font-rgba-order" enum="org.gnome.desktop.GDesktopFontRgbaOrder">
      <default>'rgb'</default>
    </key>
  </schema>
</schemalist>"#,
        )
        .unwrap();
        let result = Command::new("glib-compile-schemas")
            .arg("--strict")
            .arg(&schemas)
            .output()
            .expect("glib-compile-schemas is part of the development image");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let source = gio::SettingsSchemaSource::from_directory(schemas, None, false).unwrap();
        let schema = source.lookup(INTERFACE, false).unwrap();
        let backend = gio::memory_settings_backend_new();
        let settings = gio::Settings::new_full(&schema, Some(&backend), None);
        (schema, settings)
    }

    fn snapshot(&self, preferences: Option<&(gio::SettingsSchema, gio::Settings)>) -> Snapshot {
        let mut stores = BTreeMap::new();
        if let Some((schema, settings)) = preferences {
            for key in [
                "font-name",
                "color-scheme",
                FONT_ANTIALIASING.id,
                FONT_RGBA_ORDER.id,
            ] {
                stores.insert(
                    key,
                    Setting {
                        schema: schema.clone(),
                        settings: settings.clone(),
                        key,
                        name: format!("{INTERFACE} {key}"),
                        user: settings.user_value(key),
                        effective: settings.value(key),
                    },
                );
            }
        }
        Snapshot {
            settings: stores,
            files: [3, 4].map(|gtk| IniSnapshot::read(&self.ini(gtk))),
            state_dir: self.root.join("state"),
            modern_gtk: true,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn set(key: &str, value: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(key.into(), value.into())])
}

#[test]
fn changing_subpixel_order_respects_grayscale_and_disabled_antialiasing() {
    for mode in ["grayscale", "none"] {
        let fixture = Fixture::new();
        let prefs = fixture.isolated_gsettings();
        prefs.1.set_string(FONT_ANTIALIASING.id, mode).unwrap();
        let initial = b"[Settings]\ngtk-xft-rgba=rgb\ncustom=keep\n";
        fixture.write(3, initial);
        fixture.write(4, GTK4);
        let plan = fixture
            .snapshot(Some(&prefs))
            .plan(&set(FONT_RGBA_ORDER.id, "bgr"))
            .unwrap();

        plan.apply().unwrap();
        assert_eq!(prefs.1.string(FONT_RGBA_ORDER.id), "bgr");
        assert_eq!(prefs.1.string(FONT_ANTIALIASING.id), mode);
        assert_eq!(
            fs::read(fixture.ini(3)).unwrap(),
            b"[Settings]\ngtk-xft-rgba=none\ncustom=keep\n"
        );
        assert_eq!(fs::read(fixture.ini(4)).unwrap(), GTK4);

        plan.undo().unwrap();
        assert!(prefs.1.user_value(FONT_RGBA_ORDER.id).is_none());
        assert_eq!(fs::read(fixture.ini(3)).unwrap(), initial);
    }
}

#[test]
fn subpixel_order_and_antialiasing_can_be_applied_together_or_in_either_order() {
    let order = set(FONT_RGBA_ORDER.id, "vbgr");
    let mode = set(FONT_ANTIALIASING.id, "rgba");
    let combined = order.clone().into_iter().chain(mode.clone()).collect();
    for selections in [
        vec![combined],
        vec![order.clone(), mode.clone()],
        vec![mode, order],
    ] {
        let fixture = Fixture::new();
        let prefs = fixture.isolated_gsettings();
        let initial = b"[Settings]\ngtk-xft-antialias=1\ngtk-xft-rgba=none\n";
        fixture.write(3, initial);
        fixture.write(4, GTK4);
        let mut plans = Vec::new();
        for selection in selections {
            let plan = fixture.snapshot(Some(&prefs)).plan(&selection).unwrap();
            plan.apply().unwrap();
            plans.push(plan);
        }

        assert_eq!(prefs.1.string(FONT_ANTIALIASING.id), "rgba");
        assert_eq!(prefs.1.string(FONT_RGBA_ORDER.id), "vbgr");
        assert_eq!(
            fs::read(fixture.ini(3)).unwrap(),
            b"[Settings]\ngtk-xft-antialias=1\ngtk-xft-rgba=vbgr\n"
        );
        assert_eq!(
            IniSnapshot::read(&fixture.ini(4)).unwrap().value(GTK3_RGBA),
            None
        );

        for plan in plans.iter().rev() {
            plan.undo().unwrap();
        }
        assert!(prefs.1.user_value(FONT_ANTIALIASING.id).is_none());
        assert!(prefs.1.user_value(FONT_RGBA_ORDER.id).is_none());
        assert_eq!(fs::read(fixture.ini(3)).unwrap(), initial);
        assert_eq!(fs::read(fixture.ini(4)).unwrap(), GTK4);
    }
}

#[test]
fn external_antialiasing_change_invalidates_the_subpixel_write_plan() {
    let fixture = Fixture::new();
    let prefs = fixture.isolated_gsettings();
    let original = b"[Settings]\ngtk-xft-rgba=none\n";
    fixture.write(3, original);
    let plan = fixture
        .snapshot(Some(&prefs))
        .plan(&set(FONT_RGBA_ORDER.id, "bgr"))
        .unwrap();

    prefs.1.set_string(FONT_ANTIALIASING.id, "rgba").unwrap();
    let error = plan.apply().unwrap_err();
    assert!(error.contains("font-antialiasing changed"), "{error}");
    assert!(prefs.1.user_value(FONT_RGBA_ORDER.id).is_none());
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), original);
}

#[test]
fn apply_and_undo_synchronize_three_destinations_without_touching_custom_configuration() {
    let fixture = Fixture::new();
    fixture.write(3, GTK3);
    fixture.write(4, GTK4);
    let css = fixture.root.join("gtk-4.0/gtk.css");
    fs::write(&css, b"window { color: red; }\n").unwrap();
    let prefs = fixture.isolated_gsettings();
    let independent =
        gio::Settings::new_full(&prefs.0, Some(&gio::memory_settings_backend_new()), None);
    let (_, settings) = &prefs;
    settings.set_string("font-name", "Existing 10").unwrap();
    let selected = set("font-name", "Chosen 14");
    let plan = fixture.snapshot(Some(&prefs)).plan(&selected).unwrap();
    assert_eq!(plan.destinations().len(), 3);

    plan.apply().unwrap();
    assert_eq!(settings.string("font-name"), "Chosen 14");
    assert_eq!(independent.string("font-name"), "Sans 10");
    assert_eq!(
        fs::read(fixture.ini(3)).unwrap(),
        b"# Personal configuration\r\n[Settings]\r\ngtk-font-name = Chosen 14\r\ngtk-sound-theme-name=Do Not Change\r\ncustom=keep\r\n"
    );
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"# Managed elsewhere\n[Settings]\ngtk-font-name=Chosen 14\ngtk-enable-event-sounds=false\n\n[Extra]\nvalue=keep\n"
    );
    assert!(
        fixture
            .snapshot(Some(&prefs))
            .plan(&selected)
            .unwrap()
            .is_empty()
    );

    plan.undo().unwrap();
    assert_eq!(settings.string("font-name"), "Existing 10");
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), GTK3);
    assert_eq!(fs::read(fixture.ini(4)).unwrap(), GTK4);
    assert_eq!(fs::read(css).unwrap(), b"window { color: red; }\n");
}

#[test]
fn color_preference_and_no_preference_update_their_toolkit_specific_keys() {
    let fixture = Fixture::new();
    fixture.write(3, b"[Settings]\ngtk-application-prefer-dark-theme=false\n");
    let prefs = fixture.isolated_gsettings();
    let (_, settings) = &prefs;

    let plan = fixture
        .snapshot(Some(&prefs))
        .plan(&set("color-scheme", "prefer-dark"))
        .unwrap();
    plan.apply().unwrap();
    assert_eq!(settings.string("color-scheme"), "prefer-dark");
    assert_eq!(
        fs::read(fixture.ini(3)).unwrap(),
        b"[Settings]\ngtk-application-prefer-dark-theme=true\n"
    );
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"[Settings]\ngtk-interface-color-scheme=dark\n"
    );

    let no_preference = fixture
        .snapshot(Some(&prefs))
        .plan(&set("color-scheme", "default"))
        .unwrap();
    no_preference.apply().unwrap();
    assert!(settings.user_value("color-scheme").is_some());
    assert_eq!(settings.string("color-scheme"), "default");
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), b"[Settings]\n");
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"[Settings]\ngtk-interface-color-scheme=default\n"
    );

    no_preference.undo().unwrap();
    assert_eq!(settings.string("color-scheme"), "prefer-dark");
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"[Settings]\ngtk-interface-color-scheme=dark\n"
    );
    plan.undo().unwrap();
    assert!(settings.user_value("color-scheme").is_none());
    assert_eq!(
        fs::read(fixture.ini(3)).unwrap(),
        b"[Settings]\ngtk-application-prefer-dark-theme=false\n"
    );
    assert!(!fixture.ini(4).exists());
}

#[test]
fn concurrent_file_change_blocks_apply_and_undo_before_any_destination_is_written() {
    let fixture = Fixture::new();
    let original = b"[Settings]\ngtk-error-bell=true\n";
    let changed = b"[Settings]\ngtk-error-bell=true\ncustom=later\n";
    fixture.write(3, original);
    fixture.write(4, original);
    let selection = set("error-bell", "false");
    let plan = fixture.snapshot(None).plan(&selection).unwrap();

    fixture.write(4, changed);
    assert!(
        plan.apply()
            .unwrap_err()
            .contains("changed since the preview")
    );
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), original);

    let plan = fixture.snapshot(None).plan(&selection).unwrap();
    plan.apply().unwrap();
    fixture.write(3, changed);
    assert!(
        plan.undo()
            .unwrap_err()
            .contains("changed since the preview")
    );
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"[Settings]\ngtk-error-bell=false\ncustom=later\n"
    );
}

#[test]
fn read_only_second_file_rolls_back_the_first_file_and_memory_gsettings() {
    let fixture = Fixture::new();
    fixture.write(3, GTK3);
    fixture.write(4, GTK4);
    fs::set_permissions(fixture.ini(4), fs::Permissions::from_mode(0o444)).unwrap();
    let prefs = fixture.isolated_gsettings();
    let plan = fixture
        .snapshot(Some(&prefs))
        .plan(&set("font-name", "Chosen 14"))
        .unwrap();

    let error = plan.apply().unwrap_err();
    assert!(error.contains("read-only"), "{error}");
    assert!(error.contains("Earlier changes were restored"), "{error}");
    assert!(prefs.1.user_value("font-name").is_none());
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), GTK3);
    assert_eq!(fs::read(fixture.ini(4)).unwrap(), GTK4);
}

#[test]
fn missing_schema_and_malformed_files_prevent_planning_without_creating_files() {
    let fixture = Fixture::new();
    fixture.write(4, b"[broken");
    let snapshot = fixture.snapshot(None);
    let error = snapshot.plan(&set("font-name", "Chosen 14")).err().unwrap();
    assert!(error.contains("is unavailable"), "{error}");

    let error = snapshot.plan(&set("error-bell", "false")).err().unwrap();
    assert!(error.contains("gtk-4.0/settings.ini"), "{error}");
    assert!(!fixture.ini(3).exists());
    assert_eq!(fs::read(fixture.ini(4)).unwrap(), b"[broken");
}

#[test]
fn synchronizing_the_configured_value_repairs_file_drift_only() {
    let fixture = Fixture::new();
    let prefs = fixture.isolated_gsettings();
    let (_, settings) = &prefs;
    settings.set_string("font-name", "Sans 14").unwrap();
    let original_gtk3 = b"[Settings]\ngtk-font-name=Sans 11\nother-key=keep\n";
    let original_gtk4 = b"[Settings]\ngtk-font-name=Sans 12\n";
    fixture.write(3, original_gtk3);
    fixture.write(4, original_gtk4);

    let plan = fixture
        .snapshot(Some(&prefs))
        .plan(&set("font-name", "Sans 14"))
        .unwrap();

    let details = plan.details();
    assert_eq!(details.len(), 2);
    assert!(details.iter().all(|change| change.key == "gtk-font-name"));
    plan.apply().unwrap();
    assert_eq!(
        settings
            .user_value("font-name")
            .and_then(|v| v.str().map(str::to_owned))
            .as_deref(),
        Some("Sans 14")
    );
    assert_eq!(
        fs::read(fixture.ini(3)).unwrap(),
        b"[Settings]\ngtk-font-name=Sans 14\nother-key=keep\n"
    );
    assert_eq!(
        fs::read(fixture.ini(4)).unwrap(),
        b"[Settings]\ngtk-font-name=Sans 14\n"
    );
    plan.undo().unwrap();
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), original_gtk3);
    assert_eq!(fs::read(fixture.ini(4)).unwrap(), original_gtk4);
}

#[test]
fn partial_undo_reapplies_files_restored_before_a_failure() {
    let fixture = Fixture::new();
    let original = b"[Settings]\ngtk-error-bell=true\n";
    let applied = b"[Settings]\ngtk-error-bell=false\n";
    fixture.write(3, original);
    fixture.write(4, original);

    let plan = fixture
        .snapshot(None)
        .plan(&set("error-bell", "false"))
        .unwrap();
    plan.apply().unwrap();
    fs::set_permissions(fixture.ini(3), fs::Permissions::from_mode(0o444)).unwrap();

    let error = plan.undo().unwrap_err();
    assert!(error.contains("Earlier changes were restored."), "{error}");
    assert_eq!(fs::read(fixture.ini(3)).unwrap(), applied);
    assert_eq!(fs::read(fixture.ini(4)).unwrap(), applied);
}

#[test]
fn literal_backslashes_round_trip_through_gtk_keyfiles() {
    let fixture = Fixture::new();
    let prefs = fixture.isolated_gsettings();
    let (_, settings) = &prefs;
    let wanted = r"Family\sName 11";
    fixture
        .snapshot(Some(&prefs))
        .plan(&set("font-name", wanted))
        .unwrap()
        .apply()
        .unwrap();
    assert_eq!(settings.string("font-name"), wanted);
    for gtk in [3, 4] {
        let file = glib::KeyFile::new();
        file.load_from_file(fixture.ini(gtk), glib::KeyFileFlags::NONE)
            .unwrap();
        assert_eq!(file.string("Settings", "gtk-font-name").unwrap(), wanted);
    }
}
