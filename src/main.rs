use gtk::{gio, glib, prelude::*};

const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const GTK_SETTINGS_GROUP: &str = "Settings";
const GTK_APPEARANCE_KEYS: [(&str, &str); 6] = [
    ("gtk-theme-name", "Widget theme"),
    ("gtk-icon-theme-name", "Icon theme"),
    ("gtk-cursor-theme-name", "Cursor theme"),
    ("gtk-cursor-theme-size", "Cursor size"),
    ("gtk-font-name", "Interface font"),
    (
        "gtk-application-prefer-dark-theme",
        "Prefer dark theme (GTK setting)",
    ),
];

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("io.github.washkinazy.Swatch")
        .build();
    app.connect_activate(show_window);
    app.run()
}

fn show_window(app: &gtk::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let pages = gtk::Stack::new();
    pages.add_titled(
        &settings_page(&[desktop_preferences()]),
        Some("gsettings"),
        "GSettings",
    );
    pages.add_titled(
        &settings_page(&[settings_file("gtk-3.0")]),
        Some("gtk3"),
        "GTK 3",
    );
    pages.add_titled(
        &settings_page(&[settings_file("gtk-4.0"), gtk_settings()]),
        Some("gtk4"),
        "GTK 4",
    );

    let switcher = gtk::StackSwitcher::builder().stack(&pages).build();
    let header = gtk::HeaderBar::builder().title_widget(&switcher).build();
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Swatch")
        .default_width(660)
        .default_height(680)
        .child(&pages)
        .build();
    window.set_titlebar(Some(&header));
    window.present();
}

fn settings_page(sections: &[gtk::Box]) -> gtk::ScrolledWindow {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    for section in sections {
        content.append(section);
    }

    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build()
}

fn desktop_preferences() -> gtk::Box {
    let (section, rows) = settings_section("Desktop preferences (GSettings)");
    let Some(schema) = gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(INTERFACE_SCHEMA, true))
    else {
        add_row(&rows, "GNOME interface settings", "Schema unavailable");
        return section;
    };

    let settings = gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, None);
    for (key, label) in [
        ("color-scheme", "Color preference"),
        ("gtk-theme", "Widget theme"),
        ("icon-theme", "Icon theme"),
        ("cursor-theme", "Cursor theme"),
        ("cursor-size", "Cursor size"),
        ("font-name", "Interface font"),
    ] {
        let value = if schema.has_key(key) {
            let raw = settings.value(key);
            match (key, raw.str()) {
                ("color-scheme", Some("default")) => "No preference".into(),
                ("color-scheme", Some("prefer-dark")) => "Prefer dark".into(),
                ("color-scheme", Some("prefer-light")) => "Prefer light".into(),
                (_, Some("")) => "Not set".into(),
                (_, Some(value)) => value.into(),
                _ => raw.print(false),
            }
        } else {
            "Unavailable".into()
        };
        add_row(&rows, label, &value);
    }
    section
}

fn settings_file(toolkit_dir: &str) -> gtk::Box {
    let path = glib::user_config_dir()
        .join(toolkit_dir)
        .join("settings.ini");
    let (section, rows) = settings_section("User settings.ini");
    add_row(&rows, "File path", &path.to_string_lossy());

    let file = glib::KeyFile::new();
    if let Err(error) = file.load_from_file(&path, glib::KeyFileFlags::NONE) {
        if error.matches(glib::FileError::Noent) {
            add_row(&rows, "File status", "File not found");
        } else {
            add_row(&rows, "File error", error.message());
        }
        return section;
    }

    let Ok(keys) = file.keys(GTK_SETTINGS_GROUP) else {
        add_row(&rows, "File status", "Missing [Settings] section");
        return section;
    };
    for (key, label) in GTK_APPEARANCE_KEYS {
        add_file_setting(&rows, &file, key, label);
    }
    for key in &keys {
        if !GTK_APPEARANCE_KEYS
            .iter()
            .any(|(known, _)| *known == key.as_str())
        {
            add_file_setting(&rows, &file, key, key);
        }
    }
    section
}

fn add_file_setting(rows: &gtk::ListBox, file: &glib::KeyFile, key: &str, label: &str) {
    let value = match file.value(GTK_SETTINGS_GROUP, key) {
        Ok(value) if value.is_empty() => "Empty value".into(),
        Ok(value) => value,
        Err(error) if error.matches(glib::KeyFileError::KeyNotFound) => {
            "Not set in this file".into()
        }
        Err(error) => error.message().into(),
    };
    add_row(rows, label, &value);
}

fn gtk_settings() -> gtk::Box {
    let (section, rows) = settings_section("GTK 4 settings in Swatch");
    let Some(settings) = gtk::Settings::default() else {
        add_row(&rows, "GTK settings", "Unavailable");
        return section;
    };
    for (label, value) in [
        ("Widget theme", settings.gtk_theme_name()),
        ("Icon theme", settings.gtk_icon_theme_name()),
        ("Cursor theme", settings.gtk_cursor_theme_name()),
        ("Interface font", settings.gtk_font_name()),
    ] {
        add_row(&rows, label, value.as_deref().unwrap_or("Not set"));
    }
    let size = settings.gtk_cursor_theme_size();
    let value = if size == 0 {
        "Default".to_owned()
    } else {
        size.to_string()
    };
    add_row(&rows, "Cursor size", &value);
    section
}

fn settings_section(title: &str) -> (gtk::Box, gtk::ListBox) {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let heading = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .show_separators(true)
        .build();
    section.append(&heading);
    section.append(&rows);
    (section, rows)
}

fn add_row(rows: &gtk::ListBox, label: &str, value: &str) {
    let fields = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(16)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(14)
        .margin_end(14)
        .build();
    let name = gtk::Label::builder()
        .label(label)
        .xalign(0.0)
        .max_width_chars(30)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    let value = gtk::Label::builder()
        .label(value)
        .hexpand(true)
        .xalign(1.0)
        .justify(gtk::Justification::Right)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["dim-label"])
        .build();
    fields.append(&name);
    fields.append(&value);
    rows.append(
        &gtk::ListBoxRow::builder()
            .activatable(false)
            .selectable(false)
            .child(&fields)
            .build(),
    );
}
