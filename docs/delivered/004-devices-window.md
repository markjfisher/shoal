# 004 · Devices window and desktop file selection

23 December 2026 · R01–03, R12–13 · Candidate for desktop review

[Interaction conventions](../design/ui-conventions.md) · [Device guide](../virtual-audio.md) · [Delivery index](README.md)

Devices opens over the canvas with Virtual audio, Hardware and Import history tabs. The main table treats imported and newly created devices alike. History groups retained definitions by full source path. Group deactivation remains available for reversal. The preview supports selective staging and warns about unselected devices in live drop-ins. The service checks the file digest, validates selected names and rechecks the combined library before saving.

Sessions and Devices share the desktop chooser. Session Import and Export launch it directly. Save as shows the library destination and links to exporting a portable file. No migration or reimport is required for existing devices.

Six focused production tests passed, including hardware navigation at three widths, selection with an existing library entry, service selection validation and chooser cancellation, errors and spaces. The hardware test exposed a click passing through the window. It now exercises the same input guard as the graph. Production Clippy and GUI QA compilation passed. The desktop chooser and presentation still need ordinary owner use. The earlier [handover acceptance](003-virtual-audio-devices.md) covers the underlying functionality.
