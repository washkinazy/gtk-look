use std::cell::RefCell;
use std::path::Path;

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
    pub widgets: gtk::Box,
    pub gallery: gtk::Grid,
    sample: gtk::Entry,
    sample_widgets: Vec<gtk::Widget>,
    widget_theme: RefCell<Option<WidgetTheme>>,
    icon_theme: gtk::IconTheme,
    icons: Vec<(gtk::Image, &'static str, i32)>,
}

struct WidgetTheme {
    name: String,
    color: Option<&'static str>,
    provider: gtk::CssProvider,
}

impl LookPreview {
    pub fn new(actions: Option<&gtk::Box>) -> Self {
        let (widgets, sample) = widget_samples();
        let mut sample_widgets = Vec::new();
        collect_sample_widgets(widgets.upcast_ref(), &mut sample_widgets);
        if let Some(actions) = actions {
            widgets.append(actions);
        }

        let gallery = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(10)
            .row_spacing(7)
            .css_classes(["swatch-preview-surface"])
            .build();
        let icon_theme = gtk::IconTheme::new();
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
                let theme = icon_theme.clone();
                image
                    .connect_scale_factor_notify(move |image| show_icon(&theme, image, name, size));
                gallery.attach(&image, (position % 6) as i32, (position / 6) as i32, 1, 1);
                (image, name, size)
            })
            .collect();
        Self {
            widgets,
            gallery,
            sample,
            sample_widgets,
            widget_theme: RefCell::default(),
            icon_theme,
            icons,
        }
    }

    pub fn update(
        &self,
        widget_theme: Option<(&str, Option<&Path>)>,
        icon_theme: Option<&str>,
        color: Option<&str>,
        font: Option<&str>,
        scale: f64,
    ) {
        self.update_widget_theme(widget_theme, color);
        for panel in [
            self.widgets.upcast_ref::<gtk::Widget>(),
            self.gallery.upcast_ref::<gtk::Widget>(),
        ] {
            panel.remove_css_class("swatch-dark");
            panel.remove_css_class("swatch-light");
            match color {
                Some("prefer-dark") => panel.add_css_class("swatch-dark"),
                Some("prefer-light") => panel.add_css_class("swatch-light"),
                _ => (),
            }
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
        let name = icon_theme
            .filter(|name| !name.is_empty())
            .or(default_theme.as_deref());
        if self
            .icon_theme
            .property::<Option<gtk::glib::GString>>("theme-name")
            .as_deref()
            != name
        {
            self.icon_theme.set_theme_name(name);
        }
        for (image, name, size) in &self.icons {
            show_icon(&self.icon_theme, image, name, *size);
        }
    }

    // GTK 4's per-widget providers keep named theme CSS out of the settings controls.
    #[allow(deprecated)]
    fn update_widget_theme(&self, selection: Option<(&str, Option<&Path>)>, color: Option<&str>) {
        let color = match color {
            Some("prefer-dark") => Some("dark"),
            Some("prefer-light") => Some("light"),
            _ => None,
        };
        let mut current = self.widget_theme.borrow_mut();
        if current.as_ref().is_some_and(|theme| {
            Some(theme.name.as_str()) == selection.map(|(name, _)| name) && theme.color == color
        }) {
            return;
        }
        if let Some(previous) = current.take() {
            for widget in &self.sample_widgets {
                widget.style_context().remove_provider(&previous.provider);
            }
        }
        if let Some((name, path)) = selection {
            let provider = gtk::CssProvider::new();
            let variant = (color == Some("dark") && has_dark_variant(path)).then_some("dark");
            provider.load_named(name, variant);
            if let Some(color) = color
                && let Some(value) = provider
                    .find_property("prefers-color-scheme")
                    .and_then(|property| gtk::glib::EnumClass::with_type(property.value_type()))
                    .and_then(|class| class.to_value_by_nick(color))
            {
                provider.set_property_from_value("prefers-color-scheme", &value);
            }
            for widget in &self.sample_widgets {
                widget
                    .style_context()
                    .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
            *current = Some(WidgetTheme {
                name: name.to_owned(),
                color,
                provider,
            });
        }
    }
}

pub fn has_dark_variant(theme_path: Option<&Path>) -> bool {
    // Requesting a missing named variant makes GTK load its own default theme.
    theme_path.is_none_or(|path| {
        (0..=gtk::minor_version()).step_by(2).any(|minor| {
            path.join(format!("gtk-4.{minor}"))
                .join("gtk-dark.css")
                .is_file()
        })
    })
}

fn collect_sample_widgets(widget: &gtk::Widget, widgets: &mut Vec<gtk::Widget>) {
    let mut child = widget.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        collect_sample_widgets(&widget, widgets);
        widgets.push(widget);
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
    let dropdown = crate::dropdown::new(&["Standard", "Compact", "Spacious"], 10);
    dropdown.set_hexpand(true);
    dropdown.update_property(&[gtk::accessible::Property::Label("Sample choice")]);
    let count = gtk::SpinButton::with_range(0.0, 99.0, 1.0);
    count.set_value(3.0);
    count.update_property(&[gtk::accessible::Property::Label("Sample quantity")]);
    let reset = gtk::Button::from_icon_name("edit-undo-symbolic");
    reset.set_tooltip_text(Some("Restore sample controls"));
    reset.update_property(&[gtk::accessible::Property::Label("Restore sample controls")]);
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
