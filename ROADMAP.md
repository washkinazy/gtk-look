# Swatch roadmap

Swatch is a desktop appearance editor for Fedora and Niri. Its job is to show
what is configured, make deliberate changes, and explain what the running
desktop actually picked up.

## Behavior shared by every editing phase

- Keep the GSettings, GTK 3, and GTK 4 views. Show the value from each source,
  the observed value when available, and the exact file or key involved.
- Stage edits until **Apply**. Write each changed setting to GSettings and
  both user `settings.ini` files wherever a compatible key exists. Show which
  sources will receive each change and which have no equivalent.
- Preserve unknown keys, comments, CSS, and assets. Respect XDG paths and
  existing file ownership. Report files managed through symlinks or by another
  tool before offering to modify them.
- Check for changes made since the snapshot before writing. Replace each edited
  INI file atomically and keep the previous values needed to recover from
  partial failure. Offer **Undo** for the last successful change, with a
  conflict message if a newer edit would be overwritten.
- Report success per destination. Distinguish stored preferences from portal
  values, toolkit behavior, and compositor settings. Show when an app may
  need to reopen.

## 0.1.0 · Inspect desktop settings

**Scope.** Display shared GSettings preferences, the user GTK 3 and GTK 4
INI files, and the effective GTK 4 settings in Swatch. Ship a Podman-backed
development loop and a local installer with a desktop entry.

**Acceptance.** Swatch opens in Niri, shows conflicting values as separate
sources, and handles missing or malformed configuration files. The development
and release binaries build from the same Containerfile.

## 0.2.0 · Apply and undo color preferences

**Scope.** Add a selector for supported system color preferences and live
preview inside Swatch. Build the shared settings engine around a read snapshot,
a change plan, and Apply/Undo. Add the portal's reported preference when
available. Keep toolkit-specific dark-theme flags distinct from the system
preference and document the supported mapping.

**Acceptance.** Preview changes only as part of the current view. Apply shows
exactly which keys and files changed. Undo restores previous values, including
whether a key or file existed. Tests cover missing schemas, unwritable or
malformed files, a concurrent edit, and a failure after a partial write. Verify
the result in native GTK 3, GTK 4, and a libadwaita app on Niri.

## 0.3.0 · Choose themes, icons, cursors, and fonts

**Scope.** Discover installed GTK themes, icon themes, and cursor themes from
XDG and common legacy directories. Keep selection IDs distinct from display
names and identify which toolkits each theme supports. Provide widget, icon,
cursor, and text previews. Add cursor size, a visually useful font picker,
and the interface font setting.

**Acceptance.** Discovery handles duplicate names, hidden icon themes, missing
assets, symlinks, and themes supporting only one GTK version. Applying a change
uses the shared engine. Cross-check GTK cursor settings against Niri's and show
which source controls each. Existing user CSS and theme assets survive Apply
and Undo byte for byte.

## 0.4.0 · Tune fonts, controls, and sounds

**Scope.** Add document and monospace fonts where supported, and expose text
scaling, rendering options, and DPI only where the backend consumes them.
Group supported controls for animations, cursor blink, titlebar button layout,
and slider behavior. Add sound theme selection and playback previews for
event sounds, input feedback, and the error bell where available. Put
GTK-version-specific controls such as toolbar styles and menu/button images
in the toolkit section where they belong.

**Acceptance.** Each control shows where it applies. Unsupported options are
unavailable with a reason. Test that changing one group preserves all settings
in the other groups. Verify sound previews with and without a working sound
backend.

## 0.5.0 · Save, apply, and restore profiles

**Scope.** Save named, versioned profiles and import/export them as readable
files. Add CLI commands to inspect settings, preview a plan, apply or restore
a profile, and reset selected preferences. Use the same validation, plan,
and write code as the GUI. Provide machine-readable plan and result output
for scripts and dotfiles.

**Acceptance.** A profile exported from one session can be dry-run and applied
in another. Missing themes or keys are reported before writing. Applying the
same profile twice is a no-op on the second run. GUI and CLI produce identical
plans from the same inputs. Reset previews all affected destinations first.

## 0.6.0 · Extend desktop and app compatibility

**Scope.** Add diagnostics for XWayland, Flatpak settings, and portal reporting.
Offer explicit XSettings, GTK 2, and XCursor exports where they solve a verified
compatibility gap. Add per-app Flatpak overrides where needed and show existing
override values before changing them. Evaluate Niri cursor export as an
explicit integration with a preview of the proposed configuration change.

**Acceptance.** Each integration is opt-in, independently testable, and
reversible. Verify with a native GTK 3 app, a GTK 4 or libadwaita app, an
XWayland GTK app, and a Flatpak app. Display each result using the backend and
session that produced it. Preserve existing overrides and user-managed files
outside the selected change.

## Execution order

1. Start 0.2.0 together on the settings model, destination mapping, and the
   Apply/Undo contract. Keep one integration owner for the write path.
2. Once that contract is stable, split work across independent branches for
   the GTK UI and previews, host and toolkit observation, and storage fixtures.
   Verify each path against the same acceptance checks before integration.
3. Theme discovery, widget previews, and typography can run in parallel in
   0.3.0. Keep sound and advanced controls separate in 0.4.0.
4. Profile storage and CLI work can proceed in parallel once the plan format
   is stable. Start compatibility diagnostics independently and build each
   export on the shared change engine.
5. Open one reviewable PR per workstream. Run the Podman checks for each PR
   and keep host smoke tests read-only or backed by isolated settings until
   testing Apply on the real session is explicitly in scope.
