use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use gtk::{pango, prelude::*};

use crate::settings::{DestinationChange, Plan};

pub fn summary(changes: &[DestinationChange]) -> String {
    if changes.is_empty() {
        return "No pending changes".into();
    }
    let destinations: BTreeSet<_> = changes.iter().map(|change| &change.destination).collect();
    let count = changes.len();
    let writes = if count == 1 { "change" } else { "changes" };
    let targets = if destinations.len() == 1 {
        "destination"
    } else {
        "destinations"
    };
    format!("{count} {writes} across {} {targets}", destinations.len())
}

pub fn show(parent: &gtk::Window, plan: Plan, applied: impl Fn(Plan) + 'static) {
    let details = plan.details();
    let dialog = gtk::Window::builder()
        .title("Review changes")
        .transient_for(parent)
        .destroy_with_parent(true)
        .modal(true)
        .default_width(680)
        .default_height(580)
        .build();
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for change in &details {
        let (order, label, _) = destination(&change.destination);
        groups
            .entry((order, change.destination.as_str(), label))
            .or_default()
            .push(change);
    }

    let rows = panel(18, 20);
    for note in &plan.notes {
        rows.append(&text(note));
    }
    for ((_, target, label), changes) in groups {
        let group = panel(6, 0);
        let title = text(label);
        title.add_css_class("heading");
        group.append(&title);
        let path = value(target);
        path.add_css_class("dim-label");
        group.append(&path);

        let grid = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(12)
            .row_spacing(8)
            .hexpand(true)
            .css_classes(["swatch-review-grid"])
            .build();
        for (column, title) in ["Key", "Current value", "After Apply"]
            .into_iter()
            .enumerate()
        {
            let heading = text(title);
            heading.add_css_class("heading");
            grid.attach(&heading, column as i32, 0, 1, 1);
        }
        let (_, _, reset) = destination(target);
        for (i, change) in changes.into_iter().enumerate() {
            let row = i as i32 * 2 + 1;
            grid.attach(
                &gtk::Separator::new(gtk::Orientation::Horizontal),
                0,
                row,
                3,
                1,
            );
            for (column, cell) in [
                value(&change.key),
                change_value(change.before.as_deref(), "Unset"),
                change_value(change.after.as_deref(), reset),
            ]
            .into_iter()
            .enumerate()
            {
                grid.attach(&cell, column as i32, row + 1, 1, 1);
            }
        }
        group.append(&grid);
        rows.append(&group);
    }

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = panel(0, 16);
    let count = text(&summary(&details));
    count.add_css_class("title-3");
    header.append(&count);
    content.append(&header);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&rows)
            .build(),
    );
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let footer = panel(8, 16);
    let status = text("");
    status.set_accessible_role(gtk::AccessibleRole::Status);
    status.set_visible(false);
    footer.append(&status);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    let back = gtk::Button::with_label("Back to editing");
    let apply = gtk::Button::with_label("Apply changes");
    apply.add_css_class("suggested-action");
    actions.append(&back);
    actions.append(&apply);
    footer.append(&actions);
    content.append(&footer);
    dialog.set_child(Some(&content));

    let window = dialog.downgrade();
    back.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.close();
        }
    });
    let window = dialog.downgrade();
    let plan = RefCell::new(Some(plan));
    apply.connect_clicked(move |_| {
        let (Some(window), Some(reviewed)) = (window.upgrade(), plan.take()) else {
            return;
        };
        match reviewed.apply() {
            Ok(()) => {
                window.close();
                applied(reviewed);
            }
            Err(error) => {
                status.set_text(&error);
                status.set_visible(true);
                plan.replace(Some(reviewed));
            }
        }
    });
    GtkWindowExt::set_focus(&dialog, Some(&back));
    dialog.present();
}

fn destination(path: &str) -> (u8, &'static str, &'static str) {
    let path = Path::new(path);
    if path.ends_with("gtk-3.0/settings.ini") {
        (1, "GTK 3 settings.ini", "Remove key")
    } else if path.ends_with("gtk-4.0/settings.ini") {
        (2, "GTK 4 settings.ini", "Remove key")
    } else {
        (0, "GSettings", "Reset to default")
    }
}

fn panel(spacing: i32, margin: i32) -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(spacing)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build()
}

fn text(value: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(value)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .xalign(0.0)
        .yalign(0.0)
        .build()
}

fn value(content: &str) -> gtk::Label {
    let label = text(content);
    label.set_selectable(true);
    label
}

fn change_value(content: Option<&str>, absent: &str) -> gtk::Label {
    match content {
        Some(content) if !content.is_empty() => value(content),
        _ => {
            let label = value(if content.is_some() {
                "Empty string"
            } else {
                absent
            });
            label.add_css_class("dim-label");
            label
        }
    }
}
