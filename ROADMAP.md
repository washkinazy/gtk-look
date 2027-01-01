# GTK Look roadmap

GTK Look is a desktop theme picker for Fedora and Niri. The main workflow is
to choose a look, preview it, and apply it across supported settings sources.

## Choose a look

- Put widget theme, color preference, icons, and cursor theme and size on the
  left of Look, with previews on the right.
- Keep font choices and text scaling above rendering controls in **Fonts**,
  with a live sample beside each font picker.
- Offer native GTK 3 and GTK 4 previews for widget and cursor behavior
  and indicate toolkit-specific themes.
- Keep **Look**, **Fonts**, **Desktop controls**, and **Profiles** in top
  tabs. Put source views and compatibility tools in **Diagnostics**.

## Apply and recover

- Apply selections in one action. Show the keys, destinations, and values
  in **Details**. **Discard** clears selections. **Refresh** rereads sources
  and keeps the current tab and selections.
- Verify writes across GSettings and both GTK files where a mapping exists.
  Preserve unrelated keys and CSS, refuse stale writes, and offer in-session
  Undo that restores previous values and whether keys or files existed.
- Limit this workflow to GTK 3, GTK 4, and supported GSettings keys. Preserve
  existing GTK 2 files and sound values.

## Validate on a desktop

Check a theme, icon, and cursor change on Niri with native GTK 3 and GTK 4
previews before Apply. Verify all three settings destinations, then Undo.
Keep XWayland, Niri cursor export, and Flatpak checks available on demand.
Build and test with Podman and verify the release installer and archive in CI.
