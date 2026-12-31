use gtk::{gio, glib, prelude::*};

const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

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

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    content.append(&desktop_preferences());
    content.append(&gtk_settings());

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Swatch")
        .default_width(600)
        .default_height(680)
        .child(&scroll)
        .build();
    window.set_titlebar(Some(&gtk::HeaderBar::new()));
    window.present();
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
    let name = gtk::Label::builder().label(label).xalign(0.0).build();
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
