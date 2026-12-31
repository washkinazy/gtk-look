use gtk::{gio, glib, prelude::*};
use std::ffi::{OsStr, OsString};
use std::future::poll_fn;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

const PLAYER: &str = "canberra-gtk-play";
const PLAY_LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
struct Sample {
    label: &'static str,
    event: &'static str,
}

// XDG Sound Naming Specification event names. Each tests a different kind
// of feedback and uses the configured sound theme's normal fallback chain.
const SAMPLES: [Sample; 3] = [
    Sample {
        label: "Play event sound",
        event: "dialog-information",
    },
    Sample {
        label: "Play input feedback",
        event: "button-pressed",
    },
    Sample {
        label: "Play error bell",
        event: "bell-window-system",
    },
];

#[derive(Debug, PartialEq, Eq)]
enum Playback {
    Played,
    MissingPlayer,
    Unavailable,
    TimedOut,
}

impl Playback {
    fn message(&self) -> &'static str {
        match self {
            Self::Played => "Sound preview finished.",
            Self::MissingPlayer => "Sound previews require canberra-gtk-play.",
            Self::Unavailable => "This sample or the audio backend is unavailable.",
            Self::TimedOut => "The sound preview timed out.",
        }
    }
}

pub fn preview_panel(theme: impl Fn() -> Option<String> + 'static) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.add_css_class("dim-label");
    let player = glib::find_program_in_path(PLAYER);
    let theme = Rc::new(theme);

    for sample in SAMPLES {
        let button = gtk::Button::with_label(sample.label);
        if let Some(player) = player.clone() {
            let theme = theme.clone();
            let actions = actions.downgrade();
            let status = status.downgrade();
            button.connect_clicked(move |_| {
                let (Some(row), Some(label)) = (actions.upgrade(), status.upgrade()) else {
                    return;
                };
                if !row.is_sensitive() {
                    return;
                }
                row.set_sensitive(false);
                label.set_text("Playing sound preview…");
                let command = arguments(player.as_os_str(), sample, theme().as_deref());
                let actions = actions.clone();
                let status = status.clone();
                glib::MainContext::ref_thread_default().spawn_local(async move {
                    let argv: Vec<_> = command.iter().map(OsString::as_os_str).collect();
                    let result = play(&argv, PLAY_LIMIT).await;
                    if let Some(row) = actions.upgrade() {
                        row.set_sensitive(true);
                    }
                    if let Some(label) = status.upgrade() {
                        label.set_text(result.message());
                    }
                });
            });
        }
        actions.append(&button);
    }

    if player.is_none() {
        actions.set_sensitive(false);
        status.set_text(Playback::MissingPlayer.message());
    }
    panel.append(&actions);
    panel.append(&status);
    panel
}

fn arguments(player: &OsStr, sample: Sample, theme: Option<&str>) -> Vec<OsString> {
    let mut arguments = vec![player.to_owned(), format!("--id={}", sample.event).into()];
    if let Some(name) = theme.filter(|name| !name.is_empty() && !name.contains('\0')) {
        arguments.push(format!("--property=canberra.xdg-theme.name={name}").into());
    }
    arguments
}

async fn play(argv: &[&OsStr], limit: Duration) -> Playback {
    if argv.first().and_then(glib::find_program_in_path).is_none() {
        return Playback::MissingPlayer;
    }
    let launcher = gio::SubprocessLauncher::new(
        gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE,
    );
    // An explicit preview should still work if normal event sounds are disabled.
    launcher.setenv("CANBERRA_FORCE_EVENT_SOUNDS", "1", true);
    let child = match launcher.spawn(argv) {
        Ok(child) => child,
        Err(_) => return Playback::Unavailable,
    };

    let mut finished = child.wait_check_future();
    let mut deadline = glib::timeout_future(limit);
    let playback = poll_fn(|context| match finished.as_mut().poll(context) {
        Poll::Ready(Ok(())) => Poll::Ready(Playback::Played),
        Poll::Ready(Err(_)) => Poll::Ready(Playback::Unavailable),
        Poll::Pending if deadline.as_mut().poll(context).is_ready() => {
            Poll::Ready(Playback::TimedOut)
        }
        Poll::Pending => Poll::Pending,
    })
    .await;
    if playback == Playback::TimedOut {
        child.force_exit();
    }
    playback
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn canberra_uses_the_selected_theme_as_one_argument() {
        let player = OsStr::new(PLAYER);
        let name = "Evening theme; $(touch ignored)";
        for (sample, expected) in
            SAMPLES
                .into_iter()
                .zip(["dialog-information", "button-pressed", "bell-window-system"])
        {
            let argv = arguments(player, sample, Some(name));
            assert_eq!(argv.len(), 3);
            assert_eq!(argv[0], player);
            assert_eq!(argv[1], format!("--id={expected}").as_str());
            assert_eq!(
                argv[2],
                format!("--property=canberra.xdg-theme.name={name}").as_str()
            );
            assert_eq!(arguments(player, sample, None).len(), 2);
            assert_eq!(arguments(player, sample, Some("")).len(), 2);
        }
    }

    fn fake(arguments: &[&str], limit: Duration) -> Playback {
        let context = glib::MainContext::new();
        let argv: Vec<_> = arguments.iter().map(OsStr::new).collect();
        context.block_on(play(&argv, limit))
    }

    #[test]
    fn fake_backend_completes_and_reports_unavailability() {
        let limit = Duration::from_secs(3);
        assert_eq!(
            fake(
                &["/bin/sh", "-c", "test \"$CANBERRA_FORCE_EVENT_SOUNDS\" = 1"],
                limit,
            ),
            Playback::Played
        );
        assert_eq!(fake(&["/bin/false"], limit), Playback::Unavailable);
        assert_eq!(
            fake(&["/swatch-test-missing-canberra-gtk-play"], limit),
            Playback::MissingPlayer
        );
    }

    #[test]
    fn fake_backend_timeout_returns_before_the_child_exits_naturally() {
        let start = Instant::now();
        assert_eq!(
            fake(&["/bin/sleep", "15"], Duration::from_millis(25)),
            Playback::TimedOut
        );
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
