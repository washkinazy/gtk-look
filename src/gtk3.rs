use std::{
    cell::Cell,
    ffi::OsStr,
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

const HELPER: &str = include_str!("gtk3_helper.py");
const STARTUP_TIMEOUT: Duration = Duration::from_secs(4);
const OUTPUT_LIMIT: usize = 16 * 1024;
const LABELS: [&str; 7] = [
    "Backend",
    "Widget theme",
    "Icon theme",
    "Cursor theme",
    "Cursor size",
    "Interface font",
    "Dark theme variant",
];

thread_local! {
    static PREVIEW_OPEN: Cell<bool> = const { Cell::new(false) };
}

pub fn settings_panel() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let heading = label("Effective GTK 3 settings");
    heading.add_css_class("heading");
    panel.append(&heading);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let refresh = gtk::Button::with_label("Read GTK 3 settings");
    let x11 = gtk::Button::with_label("Read GTK 3 on X11");
    actions.append(&refresh);
    if std::env::var_os("DISPLAY").is_some_and(|name| !name.is_empty()) {
        actions.append(&x11);
    }
    panel.append(&actions);
    let status = label("Reads from a separate GTK 3 process.");
    panel.append(&status);
    let values = gtk::ListBox::new();
    values.set_selection_mode(gtk::SelectionMode::None);
    values.add_css_class("boxed-list");
    values.set_show_separators(true);
    panel.append(&values);
    for (button, on_x11) in [(&refresh, false), (&x11, true)] {
        let actions = actions.downgrade();
        let status = status.clone();
        let values = values.clone();
        button.connect_clicked(move |_| {
            let Some(actions) = actions.upgrade() else {
                return;
            };
            actions.set_sensitive(false);
            status.set_text("Reading GTK 3 settings…");
            let (status, values) = (status.clone(), values.clone());
            glib::MainContext::default().spawn_local(async move {
                while let Some(row) = values.first_child() {
                    values.remove(&row);
                }
                match read_settings(on_x11).await {
                    Ok(current) => {
                        for (name, setting) in LABELS.into_iter().zip(current) {
                            values.append(&setting_row(name, &setting));
                        }
                        status.set_text(if on_x11 {
                            "Requested X11. An X11 display in a Wayland session may be XWayland."
                        } else {
                            "GTK 3 reported these values in the current session."
                        });
                    }
                    Err(error) => status.set_text(&error),
                }
                actions.set_sensitive(true);
            });
        });
    }

    let queried = Cell::new(false);
    panel.connect_map(move |_| {
        if !queried.replace(true) {
            refresh.emit_clicked();
        }
    });
    panel
}

pub fn open_preview(
    theme: Option<&str>,
    icon: Option<&str>,
    cursor: Option<&str>,
    size: Option<&str>,
    font: Option<&str>,
    color: Option<&str>,
    report: impl FnOnce(Result<(), String>) + 'static,
) {
    if PREVIEW_OPEN.with(|open| open.replace(true)) {
        report(Err("A GTK 3 preview is already open.".into()));
        return;
    }
    let arguments = [
        ("theme", theme),
        ("icon", icon),
        ("cursor", cursor),
        ("size", size),
        ("font", font),
        ("color", color),
    ];
    let mut options = Vec::new();
    for (key, value) in arguments {
        if let Some(value) = value {
            if value.len() > 1024 || value.contains('\0') {
                PREVIEW_OPEN.with(|open| open.set(false));
                report(Err(format!(
                    "The GTK 3 preview cannot use this {key} value."
                )));
                return;
            }
            options.push(format!("--{key}={value}"));
        }
    }
    options.push(format!("--owner={}", std::process::id()));
    let process = match helper("preview", &options) {
        Ok(process) => process,
        Err(error) => {
            PREVIEW_OPEN.with(|open| open.set(false));
            report(Err(error));
            return;
        }
    };
    glib::MainContext::default().spawn_local(async move {
        match startup_message(&process).await {
            Ok(message) if message.trim_end() == "ready" => {
                report(Ok(()));
                let _ = process.wait_future().await;
            }
            outcome => {
                process.force_exit();
                let error = outcome
                    .err()
                    .unwrap_or_else(|| "GTK 3 did not report a preview window.".into());
                report(Err(error));
            }
        }
        PREVIEW_OPEN.with(|open| open.set(false));
    });
}

async fn read_settings(on_x11: bool) -> Result<[String; LABELS.len()], String> {
    let options = on_x11.then(|| "--backend=x11".to_owned());
    let process = helper("probe", options.as_slice())?;
    match startup_message(&process).await {
        Ok(message) => parse_settings(&message),
        Err(error) => {
            process.force_exit();
            Err(error)
        }
    }
}

fn parse_settings(message: &str) -> Result<[String; LABELS.len()], String> {
    let invalid = || "GTK 3 returned unexpected settings data.".to_owned();
    glib::Variant::parse(None, message)
        .ok()
        .and_then(|value| value.get::<Vec<String>>())
        .and_then(|settings| settings.try_into().ok())
        .ok_or_else(invalid)
}

fn helper(mode: &str, options: &[String]) -> Result<gio::Subprocess, String> {
    let argv: Vec<_> = ["python3", "-I", "-c", HELPER, mode]
        .into_iter()
        .chain(options.iter().map(String::as_str))
        .map(OsStr::new)
        .collect();
    gio::Subprocess::newv(
        &argv,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    )
    .map_err(|error| format!("Could not start GTK 3 helper: {error}"))
}

async fn startup_message(process: &gio::Subprocess) -> Result<String, String> {
    let Some(stdout) = process.stdout_pipe() else {
        return Err("Could not read GTK 3 helper output.".into());
    };
    let mut deadline = pin!(glib::timeout_future(STARTUP_TIMEOUT));
    let mut read = pin!(async {
        let mut output = Vec::new();
        loop {
            let bytes = stdout
                .read_bytes_future(4096, glib::Priority::DEFAULT)
                .await
                .map_err(|error| format!("Could not read GTK 3 helper: {error}"))?;
            if bytes.is_empty() {
                return Err("GTK 3 observation and preview need Python 3, PyGObject, GTK 3 introspection, and a reachable display.".into());
            }
            if output.len() + bytes.len() > OUTPUT_LIMIT {
                return Err("GTK 3 helper output is too large.".into());
            }
            output.extend_from_slice(bytes.as_ref());
            if output.contains(&b'\n') {
                return String::from_utf8(output)
                    .map_err(|_| "GTK 3 returned invalid text.".into());
            }
        }
    });
    poll_fn(|context| {
        if let Poll::Ready(result) = read.as_mut().poll(context) {
            Poll::Ready(result)
        } else if deadline.as_mut().poll(context).is_ready() {
            Poll::Ready(Err("GTK 3 did not respond in time.".into()))
        } else {
            Poll::Pending
        }
    })
    .await
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

fn setting_row(name: &str, setting: &str) -> gtk::ListBoxRow {
    let fields = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    fields.set_margin_top(10);
    fields.set_margin_bottom(10);
    fields.set_margin_start(14);
    fields.set_margin_end(14);
    fields.append(&label(name));
    let value = label(setting);
    value.set_hexpand(true);
    value.set_xalign(1.0);
    value.set_selectable(true);
    value.add_css_class("dim-label");
    fields.append(&value);
    gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .child(&fields)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bounded_gtk3_output_including_empty_values() {
        let values = parse_settings(
            "['X11', 'Adwaita', 'Breeze', 'Default', '24', 'Inter 11', 'Disabled']\n",
        )
        .unwrap();
        assert_eq!(values[0], "X11");
        assert_eq!(values[5], "Inter 11");
        assert!(parse_settings("['X11']").is_err());
        assert!(parse_settings("42").is_err());
    }
}
