use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::{gdk, gio, glib, pango, prelude::*};

use crate::cursor_preview::CursorPreview;
use crate::discovery::{self, Kind};
use crate::font_preview::FontSamples;
use crate::look_preview::LookPreview;
use crate::profile::{self, Library};
use crate::review;
use crate::settings::{self, Field, Input, Plan, Selection, Snapshot};

type Entries = BTreeMap<String, Selection>;

pub struct Editor {
    tabs: [glib::WeakRef<gtk::Box>; 4],
    footer: glib::WeakRef<gtk::Box>,
    snapshot: RefCell<Snapshot>,
    pending: RefCell<Entries>,
    last: RefCell<Option<Plan>>,
    catalog: [Vec<discovery::Entry>; 3],
    on_reload: Box<dyn Fn()>,
}

pub fn panel(on_reload: impl Fn() + 'static) -> (gtk::Box, Rc<Editor>) {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let pages = gtk::Stack::builder()
        .hhomogeneous(false)
        .vhomogeneous(false)
        .vexpand(true)
        .build();
    let tabs = [
        ("look", "Look"),
        ("font-rendering", "Font rendering"),
        ("desktop-controls", "Desktop controls"),
        ("profiles-reset", "Profiles and reset"),
    ]
    .map(|(id, name)| {
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_top(20)
            .margin_bottom(20)
            .margin_start(24)
            .margin_end(24)
            .build();
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&content)
            .build();
        pages.add_titled(&scroll, Some(id), name);
        content.downgrade()
    });
    let switcher = gtk::StackSwitcher::builder()
        .stack(&pages)
        .halign(gtk::Align::Center)
        .margin_top(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    root.append(&switcher);
    root.append(&pages);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let footer = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(24)
        .margin_end(24)
        .build();
    root.append(&footer);
    let editor = Rc::new(Editor {
        tabs,
        footer: footer.downgrade(),
        snapshot: RefCell::new(Snapshot::read()),
        pending: RefCell::default(),
        last: RefCell::default(),
        catalog: [Kind::Theme, Kind::Icon, Kind::Cursor].map(discovery::discover),
        on_reload: Box::new(on_reload),
    });
    editor.render("");
    (root, editor)
}

struct Display {
    status: gtk::Label,
    summary: gtk::Label,
    details: gtk::Button,
    apply: gtk::Button,
    discard: gtk::Button,
    preview: LookPreview,
    cursor_preview: CursorPreview,
    font_samples: FontSamples,
    toolkit_notice: gtk::Label,
}

impl Editor {
    fn render(self: &Rc<Self>, message: &str) {
        let [
            Some(look_page),
            Some(font_page),
            Some(desktop_page),
            Some(profiles_page),
        ] = self.tabs.each_ref().map(glib::WeakRef::upgrade)
        else {
            return;
        };
        let Some(footer) = self.footer.upgrade() else {
            return;
        };
        for container in [
            &look_page,
            &font_page,
            &desktop_page,
            &profiles_page,
            &footer,
        ] {
            while let Some(child) = container.first_child() {
                container.remove(&child);
            }
        }

        let details = gtk::Button::with_label("Details…");
        let apply = gtk::Button::with_label("Apply");
        apply.add_css_class("suggested-action");
        let discard = gtk::Button::with_label("Discard");
        let undo = gtk::Button::with_label("Undo last apply");
        undo.set_visible(self.last.borrow().is_some());
        let status = paragraph(message);
        status.set_accessible_role(gtk::AccessibleRole::Status);
        status.set_visible(!message.is_empty());
        status.connect_label_notify(|label| label.set_visible(!label.text().is_empty()));
        let summary = paragraph("");
        summary.set_accessible_role(gtk::AccessibleRole::Status);
        summary.add_css_class("heading");
        summary.set_hexpand(true);
        let review_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        review_actions.append(&summary);
        review_actions.append(&undo);
        review_actions.append(&discard);
        review_actions.append(&details);
        review_actions.append(&apply);
        footer.append(&review_actions);
        footer.append(&status);
        let preview_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let preview = LookPreview::new(Some(&preview_actions));
        let toolkit_notice = paragraph("");
        toolkit_notice.add_css_class("dim-label");
        toolkit_notice.set_visible(false);

        let display = Rc::new(Display {
            status,
            summary,
            details: details.clone(),
            apply: apply.clone(),
            discard: discard.clone(),
            preview,
            cursor_preview: CursorPreview::new(),
            font_samples: FontSamples::new(),
            toolkit_notice: toolkit_notice.clone(),
        });
        let look = gtk::Grid::builder()
            .vexpand(false)
            .valign(gtk::Align::Start)
            .column_homogeneous(true)
            .column_spacing(20)
            .row_spacing(8)
            .build();
        let themes = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .homogeneous(true)
            .spacing(8)
            .css_classes(["swatch-preview-surface"])
            .build();
        for id in ["gtk-theme", "color-scheme"] {
            let field = settings::find_field(id).expect("look field");
            themes.append(&self.control(field, &display, false));
        }
        look.attach(&heading("Look settings"), 0, 0, 1, 1);
        look.attach(&heading("Widgets"), 1, 0, 1, 1);
        look.attach(&themes, 0, 1, 1, 1);
        look.attach(&display.preview.widgets, 1, 1, 1, 1);

        let gtk4_preview = gtk::Button::with_label("GTK 4");
        let editor = self.clone();
        let status = display.status.downgrade();
        gtk4_preview.connect_clicked(move |_| {
            if let Err(error) = editor.open_preview()
                && let Some(status) = status.upgrade()
            {
                status.set_text(&error);
            }
        });
        let preview_button = gtk::Button::with_label("GTK 3");
        let editor = self.clone();
        let status = display.status.downgrade();
        preview_button.connect_clicked(move |_| {
            let current = |id| settings::find_field(id).and_then(|field| editor.current(field));
            let theme = current("gtk-theme");
            if let Some(theme) = &theme
                && editor.catalog[0]
                    .iter()
                    .any(|entry| entry.id == *theme && !entry.gtk3)
            {
                report(
                    &status,
                    Err(format!(
                        "{theme} has no installed GTK 3 stylesheet to preview."
                    )),
                );
                return;
            }
            let status = status.clone();
            crate::gtk3::open_preview(
                theme.as_deref(),
                current("icon-theme").as_deref(),
                current("cursor-theme").as_deref(),
                current("cursor-size").as_deref(),
                current("font-name").as_deref(),
                current("color-scheme").as_deref(),
                move |result| report(&status, result.map(|()| "GTK 3 preview opened.".into())),
            );
        });
        preview_actions.append(&preview_button);
        preview_actions.append(&gtk4_preview);
        display.preview.widgets.append(&toolkit_notice);

        let icon_theme = settings::find_field("icon-theme").expect("icon theme field");
        let icons = self.control(icon_theme, &display, false);
        icons.add_css_class("swatch-preview-surface");
        icons.set_valign(gtk::Align::Start);
        look.attach(&heading("Icons"), 0, 2, 1, 1);
        look.attach(&heading("Icon preview"), 1, 2, 1, 1);
        look.attach(&icons, 0, 3, 1, 1);
        look.attach(&display.preview.gallery, 1, 3, 1, 1);

        let cursor = control_list();
        for id in ["cursor-theme", "cursor-size"] {
            let field = settings::find_field(id).expect("cursor field");
            append_control(&cursor, &self.control(field, &display, false));
        }
        cursor.set_valign(gtk::Align::Start);
        look.attach(&heading("Cursor"), 0, 4, 1, 1);
        look.attach(&heading("Cursor preview"), 1, 4, 1, 1);
        look.attach(&cursor, 0, 5, 1, 1);
        look.attach(&display.cursor_preview.widget, 1, 5, 1, 1);

        look_page.append(&look);

        let fonts = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(20)
            .row_spacing(8)
            .build();
        fonts.attach(&heading("Fonts"), 0, 0, 1, 1);
        fonts.attach(&heading("Font previews"), 1, 0, 1, 1);
        let font_pickers = ["font-name", "document-font-name", "monospace-font-name"].map(|id| {
            let field = settings::find_field(id).expect("font field");
            self.control(field, &display, false)
        });
        display.font_samples.attach(&fonts, 1, font_pickers);
        let scale = settings::find_field("text-scaling-factor").expect("text scaling field");
        let scale = self.control(scale, &display, false);
        scale.add_css_class("swatch-preview-surface");
        scale.add_css_class("swatch-font-row");
        fonts.attach(&scale, 0, 4, 1, 1);
        font_page.append(&fonts);

        let rendering = control_list();
        for field in settings::TYPOGRAPHY.iter().filter(|field| {
            !matches!(
                field.id,
                "document-font-name" | "monospace-font-name" | "text-scaling-factor"
            )
        }) {
            append_control(&rendering, &self.control(field, &display, true));
        }
        font_page.append(&rendering);

        let desktop = control_list();
        for field in settings::CONTROLS {
            append_control(&desktop, &self.control(field, &display, true));
        }
        desktop_page.append(&desktop);
        profiles_page.append(&self.profile_panel(&display));

        let editor = self.clone();
        let status = display.status.downgrade();
        details.connect_clicked(move |origin| {
            let Some(parent) = origin.root().and_downcast::<gtk::Window>() else {
                return;
            };
            match editor.plan() {
                Ok(plan) if !plan.is_empty() => review::show(&parent, &plan),
                Ok(_) => (),
                Err(error) => report(&status, Err(error)),
            }
        });
        let editor = self.clone();
        let status = display.status.downgrade();
        apply.connect_clicked(move |_| {
            match editor.plan().and_then(|plan| {
                plan.apply()?;
                Ok(plan)
            }) {
                Ok(plan) => editor.applied(plan),
                Err(error) => report(&status, Err(error)),
            }
        });
        let editor = self.clone();
        let status = display.status.downgrade();
        undo.connect_clicked(move |_| {
            let result = editor.last.borrow().as_ref().map(Plan::undo);
            match result {
                Some(Ok(())) => {
                    editor.last.take();
                    editor.finish_changes("Previous settings restored.");
                }
                Some(Err(error)) => {
                    if let Some(status) = status.upgrade() {
                        status.set_text(&error);
                    }
                }
                None => (),
            }
        });
        let editor = self.clone();
        discard.connect_clicked(move |_| editor.finish_changes("Staged changes discarded."));
        self.refresh(&display);
    }

    fn plan(&self) -> Result<Plan, String> {
        self.snapshot.borrow().plan(&self.pending.borrow())
    }

    fn applied(self: &Rc<Self>, plan: Plan) {
        let summary = review::summary(&plan.details());
        self.last.replace(Some(plan));
        self.finish_changes(&format!(
            "Applied {summary}. Running apps may need to reopen."
        ));
    }

    pub fn reload_settings(self: &Rc<Self>) {
        self.reload(if self.pending.borrow().is_empty() {
            "Current settings refreshed."
        } else {
            "Current settings refreshed. Review your staged changes before applying."
        });
    }

    fn finish_changes(self: &Rc<Self>, message: &str) {
        self.pending.borrow_mut().clear();
        self.reload(message);
    }

    fn reload(self: &Rc<Self>, message: &str) {
        self.snapshot.replace(Snapshot::read());
        (self.on_reload)();
        self.render(message);
    }

    fn current(&self, field: &Field) -> Option<String> {
        match self.pending.borrow().get(field.id) {
            Some(Selection::Set(value)) => Some(value.clone()),
            Some(Selection::Reset) => None,
            None => self.snapshot.borrow().current(field),
        }
    }

    fn set(self: &Rc<Self>, field: &Field, value: Selection, display: &Display) {
        let baseline = self.snapshot.borrow().current(field);
        let mut pending = self.pending.borrow_mut();
        if matches!(&value, Selection::Set(text) if baseline.as_ref() == Some(text)) {
            pending.remove(field.id);
        } else {
            pending.insert(field.id.into(), value);
        }
        drop(pending);
        display.status.set_text("");
        self.refresh(display);
    }

    fn control(
        self: &Rc<Self>,
        field: &'static Field,
        display: &Rc<Display>,
        show_sources: bool,
    ) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_valign(gtk::Align::Center);
        let description = gtk::Box::new(gtk::Orientation::Vertical, 2);
        description.set_hexpand(true);
        description.append(&paragraph(field.label));
        if show_sources {
            let sources = paragraph(&field.sources());
            sources.add_css_class("dim-label");
            sources.add_css_class("caption");
            description.append(&sources);
        }
        row.append(&description);
        row.append(&self.field_input(field, display));
        row
    }

    fn field_input(self: &Rc<Self>, field: &'static Field, display: &Rc<Display>) -> gtk::Widget {
        let current = self.current(field);
        let enabled = self.snapshot.borrow().available(field);
        let input: gtk::Widget = if !enabled {
            let missing = field.gsettings.map_or_else(
                || "Unavailable".into(),
                |(schema, key)| format!("Unavailable: {schema} has no {key} setting."),
            );
            paragraph(&missing).upcast()
        } else if let Some(catalog) = self.theme_catalog(field) {
            let mut values = Vec::new();
            let mut labels = Vec::new();
            for entry in catalog {
                values.push(entry.id.clone());
                let support = if field.id == "gtk-theme" {
                    match (entry.gtk3, entry.gtk4) {
                        (true, true) => " · GTK 3 and GTK 4",
                        (true, false) => " · GTK 3",
                        (false, true) => " · GTK 4",
                        _ => "",
                    }
                } else {
                    ""
                };
                labels.push(if entry.name == entry.id {
                    format!("{}{support}", entry.name)
                } else {
                    format!("{} ({}){support}", entry.name, entry.id)
                });
            }
            if let Some(current) = &current
                && !values.contains(current)
            {
                values.insert(0, current.clone());
                labels.insert(0, format!("{current} · current"));
            }
            if field.id == "gtk-theme" && !values.iter().any(|id| id == "Adwaita") {
                values.push("Adwaita".into());
                labels.push("Adwaita · built in".into());
            }
            self.dropdown(field, current.as_deref(), values, labels, display)
                .upcast()
        } else {
            match field.input {
                Input::Color => {
                    let choices = ["default", "prefer-light", "prefer-dark"];
                    self.dropdown(
                        field,
                        current.as_deref(),
                        choices.map(String::from).to_vec(),
                        choices
                            .map(|v| settings::color_label(v).to_owned())
                            .to_vec(),
                        display,
                    )
                    .upcast()
                }
                Input::Choice(choices) => {
                    let mut values: Vec<String> = choices.iter().map(|v| (*v).into()).collect();
                    if let Some(current) = &current
                        && !values.contains(current)
                    {
                        values.insert(0, current.clone());
                    }
                    self.dropdown(field, current.as_deref(), values.clone(), values, display)
                        .upcast()
                }
                Input::Boolean => {
                    let switch = gtk::Switch::builder()
                        .active(
                            current.as_deref() == Some("true") || current.as_deref() == Some("1"),
                        )
                        .valign(gtk::Align::Center)
                        .build();
                    let editor = self.clone();
                    let display = display.clone();
                    switch.connect_active_notify(move |value| {
                        editor.set(
                            field,
                            Selection::Set(value.is_active().to_string()),
                            &display,
                        )
                    });
                    switch.upcast()
                }
                Input::Integer(min, max) => {
                    let spin = gtk::SpinButton::with_range(f64::from(min), f64::from(max), 1.0);
                    spin.set_value(
                        current
                            .as_deref()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(f64::from(min)),
                    );
                    let editor = self.clone();
                    let display = display.clone();
                    spin.connect_value_changed(move |value| {
                        editor.set(
                            field,
                            Selection::Set(value.value_as_int().to_string()),
                            &display,
                        )
                    });
                    spin.upcast()
                }
                Input::Decimal(min, max) => {
                    let spin = gtk::SpinButton::with_range(min, max, 0.05);
                    spin.set_value(
                        current
                            .as_deref()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1.0),
                    );
                    let editor = self.clone();
                    let display = display.clone();
                    spin.connect_value_changed(move |value| {
                        editor.set(
                            field,
                            Selection::Set(format!("{:.2}", value.value())),
                            &display,
                        )
                    });
                    spin.upcast()
                }
                Input::Font => {
                    let button = gtk::FontDialogButton::new(Some(gtk::FontDialog::new()));
                    if let Some(value) = current {
                        button.set_font_desc(&pango::FontDescription::from_string(&value));
                    }
                    let editor = self.clone();
                    let display = display.clone();
                    button.connect_font_desc_notify(move |value| {
                        if let Some(font) = value.font_desc() {
                            editor.set(field, Selection::Set(font.to_string()), &display);
                        }
                    });
                    button.upcast()
                }
                Input::Text => {
                    let entry = gtk::Entry::builder()
                        .text(current.unwrap_or_default())
                        .width_chars(16)
                        .build();
                    let editor = self.clone();
                    let display = display.clone();
                    entry.connect_changed(move |value| {
                        editor.set(field, Selection::Set(value.text().to_string()), &display)
                    });
                    entry.upcast()
                }
            }
        };
        input.update_property(&[gtk::accessible::Property::Label(field.label)]);
        input
    }

    fn dropdown(
        self: &Rc<Self>,
        field: &'static Field,
        current: Option<&str>,
        values: Vec<String>,
        labels: Vec<String>,
        display: &Rc<Display>,
    ) -> gtk::DropDown {
        let titles: Vec<_> = labels.iter().map(String::as_str).collect();
        let width = match field.id {
            "gtk-theme" | "icon-theme" | "cursor-theme" => 24,
            _ => 16,
        };
        let control = crate::dropdown::new(&titles, width);
        let selected = values
            .iter()
            .position(|value| Some(value.as_str()) == current);
        control.set_selected(
            selected
                .map(|index| index as u32)
                .unwrap_or(gtk::INVALID_LIST_POSITION),
        );
        control.set_enable_search(titles.len() > 8);
        let editor = self.clone();
        let display = display.clone();
        control.connect_selected_notify(move |control| {
            if let Some(value) = values.get(control.selected() as usize) {
                editor.set(field, Selection::Set(value.clone()), &display);
            }
        });
        control
    }

    fn theme_catalog(&self, field: &Field) -> Option<&[discovery::Entry]> {
        match field.id {
            "gtk-theme" => Some(&self.catalog[0]),
            "icon-theme" => Some(&self.catalog[1]),
            "cursor-theme" => Some(&self.catalog[2]),
            _ => None,
        }
    }

    fn refresh(&self, display: &Display) {
        let changes = self.pending.borrow();
        display.discard.set_visible(!changes.is_empty());
        let result = self.snapshot.borrow().plan(&changes);
        let valid = result.as_ref().is_ok_and(|plan| !plan.is_empty());
        display.apply.set_sensitive(valid);
        display.details.set_visible(!changes.is_empty());
        display.details.set_sensitive(valid);
        match result {
            Ok(plan) if !plan.is_empty() => {
                let fields: Vec<_> = settings::fields()
                    .filter(|field| changes.contains_key(field.id))
                    .map(|field| field.label)
                    .collect();
                let summary = if fields.len() <= 3 {
                    format!("Staged {}", fields.join(" · "))
                } else {
                    format!("{} settings staged", fields.len())
                };
                display.summary.set_text(&summary);
                display
                    .summary
                    .set_tooltip_text(Some(&review::summary(&plan.details())));
                display
                    .details
                    .set_tooltip_text(plan.notes.first().map(String::as_str));
            }
            Ok(_) => display.summary.set_text("No pending changes"),
            Err(error) => display.summary.set_text(&error),
        }
        drop(changes);

        let theme = settings::find_field("gtk-theme").and_then(|field| self.current(field));
        let available = self.catalog[0]
            .iter()
            .find(|entry| Some(entry.id.as_str()) == theme.as_deref());
        let notice = match available.map(|entry| (entry.gtk3, entry.gtk4)) {
            Some((true, false)) => "GTK 4 apps may use their default widget theme.",
            Some((false, true)) => "GTK 3 apps may use their default widget theme.",
            _ => "",
        };
        display.toolkit_notice.set_text(notice);
        display.toolkit_notice.set_visible(!notice.is_empty());

        let current = |id| settings::find_field(id).and_then(|field| self.current(field));
        let scale = current("text-scaling-factor")
            .and_then(|scale| scale.parse().ok())
            .unwrap_or(1.0);
        display.preview.update(
            current("icon-theme").as_deref(),
            self.current(&settings::COLOR).as_deref(),
            current("font-name").as_deref(),
            scale,
        );
        display.cursor_preview.update(
            current("cursor-theme").as_deref(),
            current("cursor-size").and_then(|size| size.parse().ok()),
        );
        display.font_samples.update(
            [
                current("font-name").as_deref(),
                current("document-font-name").as_deref(),
                current("monospace-font-name").as_deref(),
            ],
            scale,
        );
    }

    fn open_preview(&self) -> Result<(), String> {
        let current = |id| settings::find_field(id).and_then(|field| self.current(field));
        let theme = current("gtk-theme").unwrap_or_default();
        if self.catalog[0]
            .iter()
            .any(|entry| entry.id == theme && !entry.gtk4)
        {
            return Err(format!(
                "{theme} has no installed GTK 4 stylesheet to preview."
            ));
        }
        let binary = std::env::current_exe().map_err(|error| error.to_string())?;
        let argv = [
            "--preview-appearance".to_owned(),
            current("icon-theme").unwrap_or_default(),
            current("cursor-theme").unwrap_or_default(),
            current("cursor-size").unwrap_or_default(),
            current("font-name").unwrap_or_default(),
            self.current(&settings::COLOR).unwrap_or_default(),
        ];
        let command = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        if !theme.is_empty() {
            command.setenv("GTK_THEME", &theme, true);
        }
        if let Some(cursor) = current("cursor-theme") {
            command.setenv("XCURSOR_THEME", cursor, true);
        }
        if let Some(size) = current("cursor-size") {
            command.setenv("XCURSOR_SIZE", size, true);
        }
        let arguments: Vec<&std::ffi::OsStr> = std::iter::once(binary.as_os_str())
            .chain(argv.iter().map(std::ffi::OsStr::new))
            .collect();
        let _ = command
            .spawn(&arguments)
            .map_err(|err| format!("Could not start the GTK 4 preview: {err}"))?;
        Ok(())
    }

    fn capture_profile(&self) -> Entries {
        let snapshot = self.snapshot.borrow();
        let mut entries: Entries = settings::fields()
            .filter(|field| snapshot.available(field))
            .filter_map(|field| {
                let value = snapshot.current(field)?;
                field.validate(&value).ok()?;
                Some((field.id.to_owned(), Selection::Set(value)))
            })
            .collect();
        entries.extend(self.pending.borrow().clone());
        entries
    }

    fn profile_panel(self: &Rc<Self>, display: &Rc<Display>) -> gtk::Box {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let save = gtk::Button::with_label("Save profile");
        let load = gtk::Button::with_label("Open profile");
        for button in [&save, &load] {
            actions.append(button);
        }
        panel.append(&self.named_profiles());
        panel.append(&actions);
        let editor = self.clone();
        let display_for_save = display.clone();
        save.connect_clicked(move |widget| {
            let entries = editor.capture_profile();
            let status = display_for_save.status.downgrade();
            choose_file(widget, true, move |path| {
                report(
                    &status,
                    path.and_then(|path| crate::profile::write(&path, &entries))
                        .map(|()| "Profile saved.".into()),
                );
            });
        });
        let editor = self.clone();
        let display = display.clone();
        load.connect_clicked(move |widget| {
            let editor = editor.clone();
            let status = display.status.downgrade();
            choose_file(widget, false, move |path| {
                match path.and_then(|path| crate::profile::read(&path)) {
                    Ok(loaded) => {
                        editor.stage_profile(loaded, "Profile loaded into pending changes.")
                    }
                    Err(error) => report(&status, Err(error)),
                }
            });
        });
        let maintenance = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let sync = gtk::Button::with_label("Stage sync…");
        let editor = self.clone();
        sync.connect_clicked(move |origin| editor.selection_dialog(origin, false));
        maintenance.append(&sync);
        let reset = gtk::Button::with_label("Stage resets…");
        let editor = self.clone();
        reset.connect_clicked(move |widget| editor.selection_dialog(widget, true));
        maintenance.append(&reset);
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        panel.append(&maintenance);
        panel
    }

    fn stage_profile(self: &Rc<Self>, loaded: profile::LoadedProfile, message: &str) {
        let notice = profile_notice(message, &loaded);
        self.pending.borrow_mut().extend(loaded.entries);
        self.render(&notice);
    }

    fn named_profiles(self: &Rc<Self>) -> gtk::Box {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let name = gtk::Entry::builder()
            .placeholder_text("Profile name")
            .hexpand(true)
            .build();
        let save = gtk::Button::with_label("Save named profile");
        let import = gtk::Button::with_label("Import into library");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&name);
        actions.append(&save);
        actions.append(&import);
        panel.append(&actions);

        let profiles = crate::dropdown::new(&[], 22);
        profiles.set_hexpand(true);
        let stage = gtk::Button::with_label("Stage selected profile");
        let export = gtk::Button::with_label("Export selected profile");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&profiles);
        actions.append(&stage);
        actions.append(&export);
        panel.append(&actions);
        let notice = paragraph("");
        panel.append(&notice);

        let stage_target = stage.downgrade();
        let export_target = export.downgrade();
        profiles.connect_selected_notify(move |profiles| {
            let has_profile = profiles.selected_item().is_some();
            if let Some(stage) = stage_target.upgrade() {
                stage.set_sensitive(has_profile);
            }
            if let Some(export) = export_target.upgrade() {
                export.set_sensitive(has_profile);
            }
        });
        stage.set_sensitive(false);
        export.set_sensitive(false);

        let library = Library::host();
        refresh_library(&profiles, &library, &notice, None);
        let latest = (
            profiles.clone(),
            notice.clone(),
            name.clone(),
            library.clone(),
            self.clone(),
        );
        save.connect_clicked(move |_| {
            let (profiles, notice, name, library, editor) = &latest;
            let name = name.text();
            match library.save(&name, &editor.capture_profile()) {
                Ok(_) => refresh_library(profiles, library, notice, Some(&name)),
                Err(error) => notice.set_text(&error),
            }
        });

        let library_ref = (profiles.clone(), notice.clone(), name, library.clone());
        import.connect_clicked(move |origin| {
            let (profiles, notice, name, library) = library_ref.clone();
            let name = name.text();
            choose_file(origin, false, move |path| {
                match path
                    .and_then(|path| profile::read(&path))
                    .and_then(|loaded| library.save(&name, &loaded.entries).map(|_| loaded))
                {
                    Ok(loaded) => {
                        refresh_library(&profiles, &library, &notice, Some(&name));
                        if let Some(message) = loaded.skipped_message() {
                            notice.set_text(&message);
                        }
                    }
                    Err(error) => notice.set_text(&error),
                }
            });
        });
        let editor = self.clone();
        let staged = (profiles.clone(), notice.clone(), library.clone());
        stage.connect_clicked(move |_| {
            let (profiles, notice, library) = &staged;
            let Some(name) = selected_profile(profiles) else {
                return;
            };
            match library.read(&name) {
                Ok(loaded) => editor.stage_profile(loaded, &format!("Profile “{name}” staged.")),
                Err(error) => notice.set_text(&error),
            }
        });
        export.connect_clicked(move |origin| {
            let Some(name) = selected_profile(&profiles) else {
                return;
            };
            let loaded = match library.read(&name) {
                Ok(loaded) => loaded,
                Err(error) => {
                    notice.set_text(&error);
                    return;
                }
            };
            let notice = notice.downgrade();
            choose_file(origin, true, move |path| {
                report(
                    &notice,
                    path.and_then(|path| profile::write(&path, &loaded.entries))
                        .map(|()| profile_notice("Profile exported.", &loaded)),
                );
            });
        });
        panel
    }

    fn selection_dialog(self: &Rc<Self>, origin: &gtk::Button, reset: bool) {
        let parent = origin.root().and_downcast::<gtk::Window>();
        let dialog = gtk::Window::builder()
            .title(if reset {
                "Stage preference resets"
            } else {
                "Stage settings sync"
            })
            .modal(true)
            .default_height(440)
            .build();
        dialog.set_transient_for(parent.as_ref());
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 8);
        fields.set_margin_top(16);
        fields.set_margin_bottom(16);
        fields.set_margin_start(16);
        fields.set_margin_end(16);
        if !reset {
            fields.append(&paragraph(
                "Choose which current values to copy to their matching settings files.",
            ));
        }
        let snapshot = self.snapshot.borrow();
        let selections: Vec<_> = settings::fields()
            .filter(|field| snapshot.available(field))
            .filter_map(|field| {
                let selection = if reset {
                    Selection::Reset
                } else {
                    let value = snapshot.current(field)?;
                    field.validate(&value).ok()?;
                    Selection::Set(value)
                };
                let check = gtk::CheckButton::with_label(field.label);
                fields.append(&check);
                Some((field.id, check, selection))
            })
            .collect();
        drop(snapshot);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&fields)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let actions = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .halign(gtk::Align::End)
            .margin_bottom(16)
            .margin_end(16)
            .build();
        let cancel = gtk::Button::with_label("Cancel");
        let stage = gtk::Button::with_label("Stage selected");
        stage.add_css_class("suggested-action");
        actions.append(&cancel);
        actions.append(&stage);
        content.append(&scroll);
        content.append(&actions);
        dialog.set_child(Some(&content));
        let window = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        let window = dialog.downgrade();
        let editor = self.clone();
        stage.connect_clicked(move |_| {
            for (id, check, selection) in &selections {
                if check.is_active() {
                    editor
                        .pending
                        .borrow_mut()
                        .insert((*id).to_owned(), selection.clone());
                }
            }
            editor.render(if reset {
                "Reset choices are staged."
            } else {
                "Sync choices are staged."
            });
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        dialog.present();
    }
}

fn profile_notice(message: &str, loaded: &profile::LoadedProfile) -> String {
    loaded.skipped_message().map_or_else(
        || message.to_owned(),
        |skipped| format!("{message} {skipped}"),
    )
}

fn selected_profile(list: &gtk::DropDown) -> Option<glib::GString> {
    list.selected_item()
        .and_downcast::<gtk::StringObject>()
        .map(|item| item.string())
}

fn refresh_library(
    list: &gtk::DropDown,
    library: &Library,
    notice: &gtk::Label,
    saved: Option<&str>,
) {
    match library.names() {
        Ok(names) => {
            let values: Vec<_> = names.iter().map(String::as_str).collect();
            list.set_model(Some(&gtk::StringList::new(&values)));
            if let Some(name) = saved {
                if let Some(index) = values.iter().position(|item| *item == name) {
                    list.set_selected(index as u32);
                }
                notice.set_text(&format!("Saved profile “{name}”."));
            } else if values.is_empty() {
                notice.set_text("No named profiles yet.");
            }
        }
        Err(error) => notice.set_text(&error),
    }
}

fn choose_file(
    parent: &gtk::Button,
    save: bool,
    callback: impl FnOnce(Result<PathBuf, String>) + 'static,
) {
    let parent = parent.root().and_downcast::<gtk::Window>();
    let title = if save {
        "Save Swatch profile"
    } else {
        "Open Swatch profile"
    };
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    let finished = move |result: Result<gio::File, glib::Error>| match result {
        Ok(file) => callback(
            file.path()
                .ok_or_else(|| "Choose a local profile file.".into()),
        ),
        Err(error)
            if error.matches(gtk::DialogError::Dismissed)
                || error.matches(gtk::DialogError::Cancelled) => {}
        Err(error) => callback(Err(error.to_string())),
    };
    if save {
        dialog.set_initial_name(Some("appearance.swatch"));
        dialog.save(parent.as_ref(), gio::Cancellable::NONE, finished);
    } else {
        dialog.open(parent.as_ref(), gio::Cancellable::NONE, finished);
    }
}

fn report(label: &glib::WeakRef<gtk::Label>, result: Result<String, String>) {
    if let Some(label) = label.upgrade() {
        label.set_text(&match result {
            Ok(message) | Err(message) => message,
        });
    }
}

fn control_list() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(true)
        .css_classes(["boxed-list"])
        .build()
}

fn append_control(list: &gtk::ListBox, content: &gtk::Box) {
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    let row = gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .child(content)
        .build();
    list.append(&row);
}

fn paragraph(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .xalign(0.0)
        .build()
}

fn heading(text: &str) -> gtk::Label {
    let label = paragraph(text);
    label.add_css_class("heading");
    label
}

pub fn install_preview_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        ".swatch-preview-surface { padding: 12px; border: 1px solid alpha(currentColor, 0.22); border-radius: 8px; background: alpha(currentColor, 0.045); }
         .swatch-font-row { padding: 7px 12px; }
         .swatch-preview-surface.swatch-dark { background: #24262a; color: #f3f3f3; }
         .swatch-preview-surface.swatch-light { background: #f5f5f5; color: #202124; }
         .swatch-review-grid { padding: 12px; border-radius: 8px; background: alpha(currentColor, 0.06); }",
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub fn preview_window(args: &[String]) -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("io.github.washkinazy.Swatch.Preview")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let args = args.to_owned();
    app.connect_activate(move |app| {
        if let Some(settings) = gtk::Settings::default() {
            for (property, value) in [
                "gtk-icon-theme-name",
                "gtk-cursor-theme-name",
                "",
                "gtk-font-name",
            ]
            .into_iter()
            .zip(&args)
            {
                if !property.is_empty() && !value.is_empty() {
                    settings.set_property(property, value);
                }
            }
            if let Some(size) = args.get(2).and_then(|value| value.parse::<i32>().ok())
                && size >= 0
            {
                settings.set_property("gtk-cursor-theme-size", size);
            }
            if let Some(preference) = args.get(4) {
                let property = "gtk-interface-color-scheme";
                let modern = settings
                    .find_property(property)
                    .and_then(|spec| glib::EnumClass::with_type(spec.value_type()))
                    .and_then(|class| {
                        class.to_value_by_nick(
                            preference.strip_prefix("prefer-").unwrap_or(preference),
                        )
                    });
                if let Some(value) = modern {
                    settings.set_property_from_value(property, &value);
                } else if matches!(preference.as_str(), "prefer-dark" | "prefer-light") {
                    settings.set_property(
                        "gtk-application-prefer-dark-theme",
                        preference == "prefer-dark",
                    );
                }
            }
        }
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();
        content.append(&heading("Widget and cursor preview"));
        content.append(&paragraph(
            "Hover over the controls to see their cursor shapes.",
        ));
        install_preview_css();
        let preview = LookPreview::new(None);
        preview.update(None, None, None, 1.0);
        content.append(&preview.widgets);
        content.append(&heading("Icons"));
        content.append(&preview.gallery);
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Swatch GTK 4 Preview")
            .default_width(440)
            .child(&content)
            .build();
        window.present();
    });
    app.run_with_args::<&str>(&[])
}
