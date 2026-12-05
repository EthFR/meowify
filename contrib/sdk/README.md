# Spotifast SDK

## Preset plugins

Start with [Focus Desk](focus-desk.json) and validate the manifest against
the [v1 plugin schema](plugin.schema.json). Give the plugin a stable ID.
Each widget can appear once. Higher weights display first. An empty widget
list hides all optional widgets. Omitted settings keep their current values.

In Spotifast, open **Settings → Extensions**, paste the JSON and select
**Install plugin**. Installing another manifest with the same ID updates
the installed preset. Select **Apply preset** to copy its preferences into
your settings. The duration fields set defaults for the next timers you start.
Removing a plugin removes its preset from the list. You can edit applied
preferences in **Settings → Now Playing** and **Settings → Timers**.

Version 1 plugins are local JSON presets. The SDK exposes widget placement
and timer defaults. Its manifests contain no executable hooks or account
permissions.

## Themes

Start with [After Hours](after-hours.json). Select **Open themes folder**
in **Settings → Extensions** and copy the JSON file into that folder.
Restart Spotifast or run `spotifast reload-themes`, then select the file’s
name in **Settings → Appearance → Theme**. Use unique filenames when sharing
themes. See the [custom theme reference](../../docs/_reference/settings-and-files.md#custom-themes)
for supported colors and reload behavior.
