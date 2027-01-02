mod cli;
mod comparison;
mod compat;
mod cursor_assets;
mod cursor_preview;
mod discovery;
mod dropdown;
mod editor;
mod flatpak_override;
mod font_preview;
mod gtk3;
mod ini;
mod look_preview;
mod niri_cursor;
mod observation;
mod profile;
mod review;
mod settings;

use gtk::{gio, glib, prelude::*};

const GTK_SETTINGS_GROUP: &str = "Settings";
const GTK_APPEARANCE_KEYS: [(&str, &str); 7] = [
    ("gtk-theme-name", "Widget theme"),
    ("gtk-icon-theme-name", "Icon theme"),
    ("gtk-cursor-theme-name", "Cursor theme"),
    ("gtk-cursor-theme-size", "Cursor size"),
    ("gtk-font-name", "Interface font"),
    ("gtk-interface-color-scheme", "Interface color scheme"),
    (
        "gtk-application-prefer-dark-theme",
        "Prefer dark theme (GTK setting)",
    ),
];

fn main() -> glib::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| arg == "--preview-appearance")
    {
        let values: Vec<_> = args
            .iter()
            .skip(1)
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        return editor::preview_window(&values);
    }
    if let Some(code) = cli::run(&args) {
        return glib::ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    let app = gtk::Application::builder()
        .application_id("io.github.washkinazy.GtkLook")
        .build();
    app.connect_activate(show_window);
    app.run()
}

fn show_window(app: &gtk::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    editor::install_preview_css();
    let pages = gtk::Stack::new();
    let sources = std::array::from_fn::<_, 3, _>(|_| gtk::Box::new(gtk::Orientation::Vertical, 24));
    refresh_sources(&sources);
    let observed = sources.clone();
    let (compare_panel, comparison) = comparison::Comparison::panel();
    let (appearance, editor) = editor::panel(move || {
        refresh_sources(&observed);
        comparison.refresh();
    });
    pages.add_titled(&settings_page(&[compare_panel]), Some("compare"), "Compare");
    for ((id, label), source) in [
        ("gsettings", "GSettings"),
        ("gtk3", "GTK 3"),
        ("gtk4", "GTK 4"),
    ]
    .into_iter()
    .zip(sources)
    {
        pages.add_titled(&settings_page(&[source]), Some(id), label);
    }
    let mut compatibility = vec![observation::compatibility_panel()];
    if niri_cursor::is_niri_session() {
        compatibility.push(niri_cursor::panel());
    }
    compatibility.extend([compat::panel(), flatpak_override::panel()]);
    pages.add_titled(
        &settings_page(&compatibility),
        Some("compatibility"),
        "Compatibility",
    );

    let switcher = gtk::StackSwitcher::builder()
        .stack(&pages)
        .halign(gtk::Align::Center)
        .build();
    let diagnostic_bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .margin_top(12)
        .margin_start(16)
        .margin_end(16)
        .build();
    let back = gtk::Button::builder()
        .label("Back to settings")
        .action_name("win.look")
        .build();
    diagnostic_bar.append(&back);
    switcher.set_hexpand(true);
    diagnostic_bar.append(&switcher);
    let diagnostics = gtk::Box::new(gtk::Orientation::Vertical, 0);
    diagnostics.append(&diagnostic_bar);
    pages.set_vexpand(true);
    diagnostics.append(&pages);

    let layout = gtk::Stack::builder()
        .hhomogeneous(false)
        .vhomogeneous(false)
        .build();
    layout.add_named(&appearance, Some("look"));
    layout.add_named(&diagnostics, Some("diagnostics"));
    let menu = gio::Menu::new();
    menu.append(Some("Refresh settings"), Some("win.refresh-settings"));
    menu.append(Some("Diagnostics"), Some("win.diagnostics"));
    let tools = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("GTK Look menu")
        .menu_model(&menu)
        .build();
    tools.update_property(&[gtk::accessible::Property::Label("GTK Look menu")]);
    let header = gtk::HeaderBar::new();
    header.pack_end(&tools);
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("GTK Look")
        .default_width(880)
        .default_height(810)
        .child(&layout)
        .build();
    for page in ["look", "diagnostics"] {
        let action = gio::SimpleAction::new(page, None);
        let layout = layout.clone();
        action.connect_activate(move |_, _| layout.set_visible_child_name(page));
        window.add_action(&action);
    }
    let refresh = gio::SimpleAction::new("refresh-settings", None);
    refresh.connect_activate(move |_, _| editor.reload_settings());
    window.add_action(&refresh);
    app.set_accels_for_action("win.refresh-settings", &["<Primary>r"]);
    window.set_titlebar(Some(&header));
    window.present();
}

fn refresh_sources(sources: &[gtk::Box; 3]) {
    for source in sources {
        while let Some(child) = source.first_child() {
            source.remove(&child);
        }
    }
    sources[0].append(&desktop_preferences());
    sources[1].append(&settings_file("gtk-3.0"));
    sources[1].append(&gtk3::settings_panel());
    sources[2].append(&settings_file("gtk-4.0"));
    sources[2].append(&gtk_settings());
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
    let snapshot = settings::Snapshot::read();
    for field in settings::fields().filter(|field| field.gsettings.is_some()) {
        let value = snapshot.gsettings_value(field);
        let value = match (field.id, value.as_deref()) {
            ("color-scheme", Some(value)) => settings::color_label(value),
            (_, Some("")) => "Not set",
            (_, Some(value)) => value,
            (_, None) => "Unavailable",
        };
        add_row(&rows, field.label, value);
    }
    section
}

fn settings_file(toolkit_dir: &str) -> gtk::Box {
    let path = glib::user_config_dir()
        .join(toolkit_dir)
        .join("settings.ini");
    let (section, rows) = settings_section("User settings.ini");
    add_row(&rows, "File path", &path.to_string_lossy());

    let file = match ini::read_key_file(&path, glib::KeyFileFlags::NONE) {
        Ok(Some(file)) => file,
        Ok(None) => {
            add_row(&rows, "File status", "File not found");
            return section;
        }
        Err(error) => {
            add_row(&rows, "File error", &error);
            return section;
        }
    };

    let Ok(keys) = file.keys(GTK_SETTINGS_GROUP) else {
        add_row(&rows, "File status", "Missing [Settings] section");
        return section;
    };
    for (key, label) in GTK_APPEARANCE_KEYS {
        if toolkit_dir == "gtk-4.0"
            || key != "gtk-interface-color-scheme"
            || keys.iter().any(|item| item == key)
        {
            add_file_setting(&rows, &file, key, label);
        }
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
    let (section, rows) = settings_section("GTK 4 settings in GTK Look");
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
    if settings.has_property("gtk-interface-color-scheme") {
        let scheme = settings.property_value("gtk-interface-color-scheme");
        if let Some((_, value)) = glib::EnumValue::from_value(&scheme) {
            add_row(&rows, "Effective interface color scheme", value.nick());
        }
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
