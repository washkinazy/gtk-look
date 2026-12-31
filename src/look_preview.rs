use gtk::{pango, prelude::*};

const SAMPLE_TEXT: &str = "The quick brown fox";
const ICONS: [(&str, &str); 12] = [
    ("user-home", "Home"),
    ("folder", "Folder"),
    ("document-open", "Open document"),
    ("document-save", "Save document"),
    ("image-x-generic", "Image file"),
    ("user-trash", "Trash"),
    ("text-x-generic", "Text file"),
    ("package-x-generic", "Archive"),
    ("mail-unread", "Unread mail"),
    ("utilities-terminal", "Terminal"),
    ("edit-copy", "Copy"),
    ("system-file-manager", "File manager"),
];
const STATUS_ICONS: [(&str, &str); 6] = [
    ("network-wireless-signal-good-symbolic", "Wireless signal"),
    ("bluetooth-active-symbolic", "Bluetooth"),
    ("video-display-symbolic", "Display"),
    ("audio-volume-high-symbolic", "Volume"),
    ("battery-good-symbolic", "Battery"),
    ("dialog-warning-symbolic", "Warning"),
];

pub struct LookPreview {
    pub widget: gtk::Box,
    sample: gtk::Entry,
    theme: gtk::IconTheme,
    icons: Vec<(gtk::Image, &'static str, i32)>,
}

impl LookPreview {
    pub fn new(actions: Option<&gtk::Box>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let (controls, sample) = widget_samples();
        widget.append(&label("Widgets"));
        widget.append(&controls);
        if let Some(actions) = actions {
            widget.append(actions);
        }

        let gallery = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(10)
            .row_spacing(7)
            .css_classes(["swatch-preview-surface"])
            .build();
        let theme = gtk::IconTheme::new();
        let icons = ICONS
            .into_iter()
            .map(|(name, label)| (name, label, 32))
            .chain(
                STATUS_ICONS
                    .into_iter()
                    .map(|(name, label)| (name, label, 16)),
            )
            .enumerate()
            .map(|(position, (name, label, size))| {
                let image = gtk::Image::from_icon_name(name);
                image.set_pixel_size(size);
                image.set_tooltip_text(Some(label));
                image.update_property(&[gtk::accessible::Property::Label(label)]);
                image.set_halign(gtk::Align::Center);
                let theme = theme.clone();
                image
                    .connect_scale_factor_notify(move |image| show_icon(&theme, image, name, size));
                gallery.attach(&image, (position % 6) as i32, (position / 6) as i32, 1, 1);
                (image, name, size)
            })
            .collect();
        widget.append(&label("Icons"));
        widget.append(&gallery);

        Self {
            widget,
            sample,
            theme,
            icons,
        }
    }

    pub fn update(&self, theme: Option<&str>, color: Option<&str>, font: Option<&str>, scale: f64) {
        self.widget.remove_css_class("swatch-dark");
        self.widget.remove_css_class("swatch-light");
        match color {
            Some("prefer-dark") => self.widget.add_css_class("swatch-dark"),
            Some("prefer-light") => self.widget.add_css_class("swatch-light"),
            _ => (),
        }

        let attributes = pango::AttrList::new();
        if let Some(font) = font {
            attributes.insert(pango::AttrFontDesc::new(
                &pango::FontDescription::from_string(font),
            ));
        }
        if scale.is_finite() && scale > 0.0 && scale != 1.0 {
            attributes.insert(pango::AttrFloat::new_scale(scale));
        }
        self.sample.set_attributes(&attributes);

        let default_theme =
            gtk::Settings::default().and_then(|settings| settings.gtk_icon_theme_name());
        let name = theme
            .filter(|name| !name.is_empty())
            .or(default_theme.as_deref());
        if self
            .theme
            .property::<Option<gtk::glib::GString>>("theme-name")
            .as_deref()
            != name
        {
            self.theme.set_theme_name(name);
        }
        for (image, name, size) in &self.icons {
            show_icon(&self.theme, image, name, *size);
        }
    }
}

fn show_icon(theme: &gtk::IconTheme, image: &gtk::Image, name: &str, size: i32) {
    let fallback = format!("{name}-symbolic");
    let fallbacks: &[&str] = if name.ends_with("-symbolic") {
        &[]
    } else {
        &[&fallback]
    };
    let icon = theme.lookup_icon(
        name,
        fallbacks,
        size,
        image.scale_factor(),
        image.direction(),
        gtk::IconLookupFlags::empty(),
    );
    image.set_paintable(Some(&icon));
}

fn widget_samples() -> (gtk::Box, gtk::Entry) {
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(7)
        .css_classes(["swatch-preview-surface"])
        .build();
    let entry = gtk::Entry::builder()
        .text(SAMPLE_TEXT)
        .width_chars(14)
        .hexpand(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label("Sample text")]);
    panel.append(&entry);

    let toggles = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let check = gtk::CheckButton::with_label("Check");
    let one = gtk::CheckButton::with_label("One");
    let two = gtk::CheckButton::with_label("Two");
    two.set_group(Some(&one));
    one.set_active(true);
    for toggle in [&check, &one, &two] {
        toggles.append(toggle);
    }
    panel.append(&toggles);

    let choices = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let dropdown = gtk::DropDown::from_strings(&["Standard", "Compact", "Spacious"]);
    dropdown.set_hexpand(true);
    dropdown.update_property(&[gtk::accessible::Property::Label("Sample choice")]);
    let count = gtk::SpinButton::with_range(0.0, 99.0, 1.0);
    count.set_value(3.0);
    count.update_property(&[gtk::accessible::Property::Label("Sample quantity")]);
    let reset = gtk::Button::from_icon_name("edit-undo-symbolic");
    reset.set_tooltip_text(Some("Reset sample controls"));
    reset.update_property(&[gtk::accessible::Property::Label("Reset sample controls")]);
    choices.append(&dropdown);
    choices.append(&count);
    choices.append(&reset);
    panel.append(&choices);

    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    progress.set_fraction(0.4);
    progress.update_property(&[gtk::accessible::Property::Label("Sample progress")]);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_value(40.0);
    scale.update_property(&[gtk::accessible::Property::Label("Sample slider")]);
    let bar = progress.clone();
    scale.connect_value_changed(move |slider| bar.set_fraction(slider.value() / 100.0));
    panel.append(&scale);
    panel.append(&progress);
    let sample = entry.clone();
    reset.connect_clicked(move |_| {
        sample.set_text(SAMPLE_TEXT);
        check.set_active(false);
        one.set_active(true);
        dropdown.set_selected(0);
        count.set_value(3.0);
        scale.set_value(40.0);
    });
    (panel, entry)
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .css_classes(["heading"])
        .build()
}
