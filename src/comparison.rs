use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{glib, pango, prelude::*};

use crate::{
    observation,
    settings::{self, Field, Input, Snapshot},
};

#[derive(Clone, Copy)]
enum PortalReading {
    Pending,
    Reported(&'static str),
    Unavailable,
}

struct Row {
    field: &'static Field,
    values: [gtk::Label; 4],
    status: gtk::Label,
}

pub struct Comparison {
    snapshot: RefCell<Snapshot>,
    toolkit: Option<gtk::Settings>,
    portal: Cell<PortalReading>,
    portal_label: gtk::Label,
    rows: Vec<Row>,
}

impl Comparison {
    pub fn panel() -> (gtk::Box, Rc<Self>) {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let heading = label("Appearance sources", false);
        heading.add_css_class("title-2");
        heading.set_hexpand(true);
        let refresh = gtk::Button::with_label("Refresh");
        header.append(&heading);
        header.append(&refresh);
        panel.append(&header);

        let grid = gtk::Grid::builder()
            .column_spacing(12)
            .row_spacing(14)
            .build();
        for (column, title) in [
            "Setting",
            "GSettings",
            "GTK 3 file",
            "GTK 4 file",
            "GTK 4 in Swatch",
            "Status",
        ]
        .into_iter()
        .enumerate()
        {
            let heading = label(title, false);
            heading.add_css_class("heading");
            grid.attach(&heading, column as i32, 0, 1, 1);
        }
        let rows = std::iter::once(&settings::COLOR)
            .chain(settings::APPEARANCE)
            .enumerate()
            .map(|(index, field)| {
                let line = index as i32 + 1;
                grid.attach(&label(field.label, false), 0, line, 1, 1);
                let values = std::array::from_fn(|column| {
                    let value = label("", true);
                    value.set_hexpand(true);
                    grid.attach(&value, column as i32 + 1, line, 1, 1);
                    value
                });
                let status = label("", false);
                grid.attach(&status, 5, line, 1, 1);
                Row {
                    field,
                    values,
                    status,
                }
            })
            .collect();
        panel.append(&grid);

        let portal_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let portal_name = label("Portal color preference", false);
        portal_name.add_css_class("heading");
        let portal_label = label("", true);
        portal_row.append(&portal_name);
        portal_row.append(&portal_label);
        panel.append(&portal_row);

        let note = label(
            "Differences describe the displayed sources. GTK 3’s dark flag requests a theme variant. An unset file key lets GTK use its other sources.",
            false,
        );
        note.add_css_class("dim-label");
        panel.append(&note);

        let comparison = Rc::new(Self {
            snapshot: RefCell::new(Snapshot::read()),
            toolkit: gtk::Settings::default(),
            portal: Cell::new(PortalReading::Pending),
            portal_label,
            rows,
        });

        let refresh_target = comparison.clone();
        refresh.connect_clicked(move |_| refresh_target.refresh());

        let portal_target = Rc::downgrade(&comparison);
        observation::watch_color_preference(&panel, move |value| {
            if let Some(target) = portal_target.upgrade() {
                target
                    .portal
                    .set(value.map_or(PortalReading::Unavailable, PortalReading::Reported));
                target.render();
            }
        });

        if let Some(toolkit) = &comparison.toolkit {
            let toolkit_target = Rc::downgrade(&comparison);
            let signal = toolkit.connect_notify_local(None, move |_, property| {
                if matches!(
                    property.name(),
                    "gtk-theme-name"
                        | "gtk-icon-theme-name"
                        | "gtk-cursor-theme-name"
                        | "gtk-cursor-theme-size"
                        | "gtk-font-name"
                        | "gtk-interface-color-scheme"
                ) && let Some(target) = toolkit_target.upgrade()
                {
                    target.render();
                }
            });
            let toolkit = toolkit.clone();
            let signal = RefCell::new(Some(signal));
            panel.connect_destroy(move |_| {
                if let Some(signal) = signal.borrow_mut().take() {
                    toolkit.disconnect(signal);
                }
            });
        }

        comparison.render();
        (panel, comparison)
    }

    pub fn refresh(&self) {
        self.snapshot.replace(Snapshot::read());
        self.render();
    }

    fn render(&self) {
        let snapshot = self.snapshot.borrow();
        let portal = match self.portal.get() {
            PortalReading::Pending => {
                self.portal_label.set_text("Reading…");
                None
            }
            PortalReading::Reported(value) => {
                self.portal_label.set_text(settings::color_label(value));
                Some(value)
            }
            PortalReading::Unavailable => {
                self.portal_label.set_text("Unavailable");
                None
            }
        };

        for row in &self.rows {
            let values = [
                snapshot.gsettings_value(row.field),
                snapshot.file_value(row.field, 0),
                snapshot.file_value(row.field, 1),
                self.toolkit
                    .as_ref()
                    .and_then(|toolkit| toolkit_value(toolkit, row.field)),
            ];
            let inputs = values.each_ref().map(|value| value.as_deref());
            for (column, (cell, value)) in row.values.iter().zip(inputs).enumerate() {
                let problem = match column {
                    1 | 2 => snapshot.file_problem(column - 1),
                    _ => None,
                };
                let fallback = match column {
                    1 | 2 if problem.is_none() => "Unset",
                    _ => "Unavailable",
                };
                cell.set_text(&display_value(row.field.input, value, fallback));
                cell.set_tooltip_text(problem);
            }
            let portal = portal.filter(|_| matches!(row.field.input, Input::Color));
            let difference = compare(row.field.input, inputs, portal);
            row.status.set_text(difference.label());
            if difference == ComparisonStatus::Different {
                row.status.add_css_class("heading");
            } else {
                row.status.remove_css_class("heading");
            }
        }
    }
}

fn label(text: &str, selectable: bool) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .selectable(selectable)
        .build()
}

fn toolkit_value(toolkit: &gtk::Settings, field: &Field) -> Option<String> {
    match field.id {
        "gtk-theme" => toolkit.gtk_theme_name().map(|v| v.to_string()),
        "icon-theme" => toolkit.gtk_icon_theme_name().map(|v| v.to_string()),
        "cursor-theme" => toolkit.gtk_cursor_theme_name().map(|v| v.to_string()),
        "cursor-size" => Some(toolkit.gtk_cursor_theme_size().to_string()),
        "font-name" => toolkit.gtk_font_name().map(|v| v.to_string()),
        "color-scheme" if toolkit.has_property("gtk-interface-color-scheme") => {
            let property = toolkit.property_value("gtk-interface-color-scheme");
            let (_, value) = glib::EnumValue::from_value(&property)?;
            match value.nick() {
                "dark" => Some("prefer-dark".into()),
                "light" => Some("prefer-light".into()),
                "default" => Some("default".into()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn display_value(kind: Input, value: Option<&str>, fallback: &str) -> String {
    match (kind, value) {
        (_, None | Some("")) => fallback.into(),
        (Input::Color, Some("true" | "1")) => "Dark variant".into(),
        (Input::Color, Some("false" | "0")) => "Default variant".into(),
        (Input::Color, Some(value)) => settings::color_label(value).into(),
        (Input::Integer(..), Some("0")) => "Default".into(),
        (_, Some(value)) => value.into(),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ComparisonStatus {
    Different,
    Match,
    Limited,
}

impl ComparisonStatus {
    fn label(&self) -> &'static str {
        match self {
            Self::Different => "Differs",
            Self::Match => "Match",
            Self::Limited => "Limited",
        }
    }
}

fn comparable(kind: Input, value: &str) -> Option<String> {
    match kind {
        Input::Color => match value {
            "default" | "prefer-dark" | "prefer-light" => Some(value.into()),
            _ => None,
        },
        // Zero lets the toolkit choose its cursor size instead of setting a pixel size.
        Input::Integer(..) => value
            .parse::<i32>()
            .ok()
            .filter(|size| *size > 0)
            .map(|size| size.to_string()),
        Input::Font if !value.is_empty() => {
            Some(pango::FontDescription::from_string(value).to_string())
        }
        _ if !value.is_empty() => Some(value.into()),
        _ => None,
    }
}

fn compare(kind: Input, values: [Option<&str>; 4], portal: Option<&str>) -> ComparisonStatus {
    let mut comparable = values
        .into_iter()
        .flatten()
        .chain(portal)
        .filter_map(|value| comparable(kind, value));
    let Some(reference) = comparable.next() else {
        return ComparisonStatus::Limited;
    };

    let mut has_comparison = false;
    for value in comparable {
        if value != reference {
            return ComparisonStatus::Different;
        }
        has_comparison = true;
    }
    if matches!(kind, Input::Color) {
        let expected_dark = match reference.as_str() {
            "prefer-dark" => Some(true),
            "prefer-light" => Some(false),
            _ => None,
        };
        if let Some(expected) = expected_dark {
            for variant in [values[1], values[2]].into_iter().flatten() {
                let prefers_dark = match variant {
                    "true" | "1" => true,
                    "false" | "0" => false,
                    _ => continue,
                };
                if prefers_dark != expected {
                    return ComparisonStatus::Different;
                }
                has_comparison = true;
            }
        }
    }
    if has_comparison {
        ComparisonStatus::Match
    } else {
        ComparisonStatus::Limited
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_real_differences_and_ignores_unset_keys() {
        assert_eq!(
            compare(
                Input::Text,
                [Some("Breeze"), None, None, Some("Adwaita")],
                None
            ),
            ComparisonStatus::Different
        );
        assert_eq!(
            compare(
                Input::Text,
                [Some("Adwaita"), None, None, Some("Adwaita")],
                None
            ),
            ComparisonStatus::Match
        );
        assert_eq!(
            compare(Input::Text, [Some("Adwaita"), None, None, None], None),
            ComparisonStatus::Limited
        );
    }

    #[test]
    fn compares_font_descriptions_instead_of_whitespace() {
        assert_eq!(
            compare(
                Input::Font,
                [Some("Inter  10"), Some("Inter 10"), None, None],
                None
            ),
            ComparisonStatus::Match
        );
        assert_eq!(
            compare(
                Input::Font,
                [Some("Inter 10"), Some("Inter 12"), None, None],
                None
            ),
            ComparisonStatus::Different
        );
    }

    #[test]
    fn skips_toolkit_selected_cursor_size() {
        let size = Input::Integer(0, 256);
        assert_eq!(
            compare(size, [Some("24"), Some("0"), Some("024"), Some("24")], None),
            ComparisonStatus::Match
        );
        assert_eq!(
            compare(size, [Some("24"), None, Some("0"), Some("48")], None),
            ComparisonStatus::Different
        );
    }

    #[test]
    fn compares_legacy_dark_flags_only_with_explicit_preferences() {
        assert_eq!(
            compare(
                Input::Color,
                [Some("default"), Some("true"), None, None],
                None
            ),
            ComparisonStatus::Limited
        );
        assert_eq!(
            compare(
                Input::Color,
                [Some("prefer-dark"), Some("1"), Some("prefer-dark"), None],
                Some("prefer-dark")
            ),
            ComparisonStatus::Match
        );
        assert_eq!(
            compare(
                Input::Color,
                [Some("prefer-light"), Some("true"), None, None],
                None
            ),
            ComparisonStatus::Different
        );
        assert_eq!(
            compare(
                Input::Color,
                [Some("prefer-dark"), None, Some("prefer-dark"), None],
                Some("prefer-light")
            ),
            ComparisonStatus::Different
        );
        assert_eq!(
            compare(
                Input::Color,
                [Some("default"), Some("false"), None, Some("default")],
                Some("default")
            ),
            ComparisonStatus::Match
        );
    }
}
