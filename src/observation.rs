use std::{cell::Cell, cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gtk::{gdk, gio, glib, prelude::*};

const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS_INTERFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
const TIMEOUT_MS: i32 = 2000;

type PortalSettings = HashMap<String, HashMap<String, glib::Variant>>;

#[derive(Clone, Copy)]
enum PortalSetting {
    ColorScheme,
    Contrast,
    ReducedMotion,
    AccentColor,
}

impl PortalSetting {
    fn key(self) -> &'static str {
        match self {
            Self::ColorScheme => "color-scheme",
            Self::Contrast => "contrast",
            Self::ReducedMotion => "reduced-motion",
            Self::AccentColor => "accent-color",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::ColorScheme => "Portal color preference",
            Self::Contrast => "Portal contrast preference",
            Self::ReducedMotion => "Portal motion preference",
            Self::AccentColor => "Portal accent color",
        }
    }

    fn display(self, value: &glib::Variant) -> Option<String> {
        match self {
            Self::ColorScheme => {
                color_preference(value).map(|value| crate::settings::color_label(value).to_owned())
            }
            Self::Contrast => Some(
                if value.get::<u32>()? == 1 {
                    "Prefer higher contrast"
                } else {
                    "No preference"
                }
                .into(),
            ),
            Self::ReducedMotion => Some(
                if value.get::<u32>()? == 1 {
                    "Prefer reduced motion"
                } else {
                    "No preference"
                }
                .into(),
            ),
            Self::AccentColor => {
                let (red, green, blue) = value.get::<(f64, f64, f64)>()?;
                let rgb = [red, green, blue];
                if rgb.iter().all(|value| (0.0..=1.0).contains(value)) {
                    let [red, green, blue] = rgb.map(|value| (value * 255.0).round() as u8);
                    Some(format!("#{red:02X}{green:02X}{blue:02X}"))
                } else {
                    Some("Unset".into())
                }
            }
        }
    }
}

fn color_preference(value: &glib::Variant) -> Option<&'static str> {
    Some(match value.get::<u32>()? {
        1 => "prefer-dark",
        2 => "prefer-light",
        _ => "default",
    })
}

type PortalUpdate = Box<dyn Fn(Option<&glib::Variant>)>;

struct PortalRow {
    setting: PortalSetting,
    update: PortalUpdate,
    received_signal: Cell<bool>,
}

pub fn watch_color_preference(widget: &gtk::Box, update: impl Fn(Option<&'static str>) + 'static) {
    watch_portal(
        widget,
        vec![PortalRow {
            setting: PortalSetting::ColorScheme,
            update: Box::new(move |value| update(value.and_then(color_preference))),
            received_signal: Cell::new(false),
        }],
    );
}

/// Exposes the color preference reported by the session's Settings portal.
pub fn portal_color_row() -> gtk::Box {
    let (row, value) = diagnostic_row(PortalSetting::ColorScheme.label(), "Reading…");
    watch_portal(&row, vec![portal_row(PortalSetting::ColorScheme, &value)]);
    row
}

/// Shows observed session and portal settings without modifying the desktop.
pub fn compatibility_panel() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let heading = gtk::Label::builder()
        .label("Session diagnostics")
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    panel.append(&heading);

    let backend = gdk::Display::default().map(|display| {
        let type_name = display.type_().name();
        match type_name {
            "GdkWaylandDisplay" => "Wayland",
            "GdkX11Display" => "X11",
            "GdkBroadwayDisplay" => "Broadway",
            name => name,
        }
        .to_owned()
    });
    let (row, _) = diagnostic_row(
        "Swatch display backend",
        backend.as_deref().unwrap_or("Unavailable"),
    );
    panel.append(&row);
    for (key, label) in [
        ("XDG_SESSION_TYPE", "Session type environment"),
        ("XCURSOR_THEME", "XCursor theme environment"),
        ("XCURSOR_SIZE", "XCursor size environment"),
    ] {
        let value = std::env::var(key).ok().filter(|value| !value.is_empty());
        let (row, _) = diagnostic_row(label, value.as_deref().unwrap_or("Unset"));
        panel.append(&row);
    }

    let mut rows = Vec::new();
    for setting in [
        PortalSetting::ColorScheme,
        PortalSetting::Contrast,
        PortalSetting::ReducedMotion,
        PortalSetting::AccentColor,
    ] {
        let (row, value) = diagnostic_row(setting.label(), "Reading…");
        panel.append(&row);
        rows.push(portal_row(setting, &value));
    }
    watch_portal(&panel, rows);
    panel
}

fn diagnostic_row(name: &str, value: &str) -> (gtk::Box, gtk::Label) {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(16)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(14)
        .margin_end(14)
        .build();
    let name = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .wrap(true)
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
    row.append(&name);
    row.append(&value);
    (row, value)
}

fn portal_row(setting: PortalSetting, label: &gtk::Label) -> PortalRow {
    let label = label.downgrade();
    PortalRow {
        setting,
        update: Box::new(move |value| {
            if let Some(label) = label.upgrade() {
                let display = value.and_then(|value| setting.display(value));
                label.set_text(display.as_deref().unwrap_or("Unavailable"));
            }
        }),
        received_signal: Cell::new(false),
    }
}

fn watch_portal(widget: &gtk::Box, rows: Vec<PortalRow>) {
    let rows = Rc::new(rows);
    let cancellation = gio::Cancellable::new();
    let subscription = Rc::new(RefCell::new(None::<gio::SignalSubscription>));
    let widget_cancellation = cancellation.clone();
    let widget_subscription = subscription.clone();
    widget.connect_destroy(move |_| {
        widget_cancellation.cancel();
        widget_subscription.borrow_mut().take();
    });

    let bus_cancellation = cancellation.clone();
    let deadline = glib::timeout_source_new(
        Duration::from_millis(TIMEOUT_MS as u64),
        None,
        glib::Priority::DEFAULT,
        move || {
            bus_cancellation.cancel();
            glib::ControlFlow::Break
        },
    );
    deadline.attach(Some(&glib::MainContext::ref_thread_default()));

    let request_cancellation = cancellation.clone();
    gio::bus_get(gio::BusType::Session, Some(&cancellation), move |result| {
        deadline.destroy();
        let Ok(connection) = result else {
            for row in rows.iter() {
                (row.update)(None);
            }
            return;
        };
        if request_cancellation.is_cancelled() {
            return;
        }

        let live_rows = rows.clone();
        let signal = connection.subscribe_to_signal(
            Some(PORTAL_NAME),
            Some(SETTINGS_INTERFACE),
            Some("SettingChanged"),
            Some(PORTAL_PATH),
            Some(APPEARANCE_NAMESPACE),
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if let Some((_, key, value)) =
                    signal.parameters.get::<(String, String, glib::Variant)>()
                    && let Some(row) = live_rows.iter().find(|row| row.setting.key() == key)
                {
                    row.received_signal.set(true);
                    (row.update)(Some(&value));
                }
            },
        );
        *subscription.borrow_mut() = Some(signal);

        // ReadAll is available even on version 1 of the Settings portal.
        let parameters = (vec![APPEARANCE_NAMESPACE],).to_variant();
        connection.call(
            Some(PORTAL_NAME),
            PORTAL_PATH,
            SETTINGS_INTERFACE,
            "ReadAll",
            Some(&parameters),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            Some(&request_cancellation),
            move |result| {
                let appearance = result
                    .ok()
                    .and_then(|reply| reply.get::<(PortalSettings,)>())
                    .and_then(|(mut settings,)| settings.remove(APPEARANCE_NAMESPACE));
                for row in rows.iter().filter(|row| !row.received_signal.get()) {
                    let value = appearance
                        .as_ref()
                        .and_then(|settings| settings.get(row.setting.key()));
                    (row.update)(value);
                }
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_standard_portal_color_values() {
        let scheme = PortalSetting::ColorScheme;
        assert_eq!(
            scheme.display(&1u32.to_variant()).as_deref(),
            Some("Prefer dark")
        );
        assert_eq!(
            scheme.display(&2u32.to_variant()).as_deref(),
            Some("Prefer light")
        );
        assert_eq!(
            scheme.display(&99u32.to_variant()).as_deref(),
            Some("No preference")
        );
        assert_eq!(scheme.display(&"dark".to_variant()), None);
    }

    #[test]
    fn accepts_only_valid_srgb_triplets() {
        let accent = PortalSetting::AccentColor;
        assert_eq!(
            accent.display(&(1.0, 0.5, 0.0).to_variant()).as_deref(),
            Some("#FF8000")
        );
        assert_eq!(
            accent.display(&(1.1, 0.5, 0.0).to_variant()).as_deref(),
            Some("Unset")
        );
    }
}
