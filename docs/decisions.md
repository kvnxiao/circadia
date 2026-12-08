# Historical decisions

Evaluated directions that affected Circadia's behavior or feasibility. The [specification](specs/SPEC.md) defines the current contract; these records preserve reasons to avoid repeating earlier evaluations.

## Settings and control

### DEC-explicit-settings-save — Draft settings with Save and Discard

**Disposition:** Superseded

**Requirement impact:** How edits affect the running schedule, persistence, and closing settings.

**Reason:** Explicit saving required users to manage a separate unsaved schedule and answer a close prompt. Watching the file for outside edits also created conflicts with that draft.

**Basis:** The earlier settings implementation used this model, including Save-dependent startup registration in the [recorded startup checks](research/sign-in-startup.md#measured-integration-checks).

**Reevaluate when:** A supported editing workflow needs multi-setting transactions or concurrent external configuration changes that cannot be handled by field validation and startup loading.

### DEC-whole-configuration-fallback — Replace all settings after one invalid value

**Disposition:** Not selected

**Requirement impact:** Recovery from a readable configuration file with invalid values.

**Reason:** Replacing the whole configuration with defaults or a backup discards valid settings because of one mistyped value. Writing replacements before the user sees the invalid fields also destroys the original input.

**Basis:** The evaluated recovery cases distinguish unreadable files from individual invalid values. [Configuration recovery](specs/application.md) defines the resulting field-level behavior and paused saving.

**Reevaluate when:** A released format introduces dependencies that make individual values impossible to recover independently; migration evidence must identify those dependencies.

### DEC-restore-native-schedule — Restore Windows' schedule after management

**Disposition:** Not selected

**Requirement impact:** Windows Night light behavior after Circadia stops managing it.

**Reason:** Restoration would require saving the native schedule at takeover and deciding whether later user changes supersede that saved state. A stale snapshot could overwrite a deliberate change in Windows Settings.

**Basis:** Night light records can be changed by other programs, and reads and writes are not atomic across writers; see [native access evidence](research/nightlight-transition-control.md).

**Reevaluate when:** A takeover-and-restoration contract can distinguish later user intent reliably, or the product explicitly offers a user-selected restoration policy.

### DEC-preview-blocked-by-suppression — Block Preview while suppression is active

**Disposition:** Superseded

**Requirement impact:** Whether users can preview the daily schedule while an application rule or manual suppression is active.

**Reason:** Preview became unavailable after focusing a listed app or starting manual suppression. Stopping playback whenever settings lost focus also prevented tray commands from being used during playback, because opening the tray menu changes focus.

**Basis:** These interactions were evaluated when replacing the earlier Preview rules. [Preview scenarios](specs/application.md#req-preview-temperature-curve--preview-a-complete-daily-cycle) cover suppression and cancellation.

**Reevaluate when:** A new suppression source must prevent every user-started color change, including an explicit Preview request.

### DEC-screen-reader-release-session — Verify screen-reader speech before each release

**Disposition:** Not selected

**Requirement impact:** How release acceptance verifies accessible names, validation messages, and status and error announcements.

**Reason:** Circadia changes the display's color for sighted users, so screen-reader support is kept but is not a release priority. The desktop harness checks UI Automation properties and events without a manual session. Release acceptance therefore does not detect a property or event that a screen reader handles differently, such as a description that Narrator reads only on request.

**Basis:** The maintainer's product preference. The [harness README](../circadia-harness/README.md) records that UI Automation checks do not establish what Narrator delivers. [Settings design support](research/settings-design-support.md) records the UI Automation events measured in Circadia and NVDA's description and live-region handling found by source inspection; it does not measure screen-reader speech.

**Reevaluate when:** Screen-reader users report that an announcement or description the harness verifies is not spoken, or the desktop harness can capture Narrator or NVDA speech without a manual session.

## Daily scheduling

### DEC-arbitrary-schedule-points — Edit arbitrary points and anchor offsets

**Disposition:** Superseded

**Requirement impact:** The schedule editor's controls, target ordering, and behavior across dates.

**Reason:** A general editor required users to resolve ordering, collisions, and which calendar date supplied each reference event that the intended daily routine does not need. The evaluation established feasible algorithms, but that flexibility added product complexity beyond three temperature levels and waking and sleeping times.

**Basis:** The evaluated model used automatically calculated morning and evening reference times, fixed clock points, and offsets from −240 through 240 minutes. Its mathematical probe checked insertion, dragging, and the calendar date used by each reference event. That established feasibility for the broader model without establishing a need for those controls in the daily routine.

**Reevaluate when:** A supported use case requires additional daily targets or arbitrary offsets that generated transitions cannot express.

### DEC-fixed-clock-at-offset-change — Keep every Wake and Bedtime at its configured clock

**Disposition:** Not selected

**Requirement impact:** Activity and sleep intervals spanning daylight-saving or other offset changes.

**Reason:** Keeping each clock occurrence aligned with a wall-clock alarm shortens or lengthens the interval that crosses the change. Omitting a nonexistent occurrence can instead prolong one temperature through the following activity or sleep period. Adjusting the first affected occurrence preserves that interval, at the cost of changing the next interval before the schedule returns to its configured clocks.

**Basis:** [Clock-change arithmetic](research/clock-change-intervals.md) compares skipped, repeated, and closely spaced times, including half-hour changes. The recorded clock probe verifies conversion, not this product policy.

**Reevaluate when:** The product prioritizes agreement with wall-clock alarms over elapsed interval preservation, or adds schedules whose intervals need a different explicit policy.

### DEC-foreground-location-consent — Request Windows location consent from foreground settings

**Disposition:** Superseded

**Requirement impact:** How a location request handles a Windows permission status that needs the user's answer.

**Reason:** On the measured Windows build, the Windows consent prompt that the request opened offered to turn location services back on after the user had turned them off. Circadia does not turn on a Windows location setting for the user, so a request that Windows does not allow fails at once and links to the Location page of Windows Settings.

**Basis:** [Measured permission statuses](research/background-location.md#measured-results-and-remaining-validation).

**Reevaluate when:** Windows offers a consent request that does not change device or user location settings, or Circadia gains package identity.

## Application matching

### DEC-required-executable-path — Require a full path for every app rule

**Disposition:** Not selected

**Requirement impact:** Whether automatic suppression continues after application updates or moves.

**Reason:** Applications installed in versioned directories would require frequent rule corrections. Full paths distinguish installations but impose that maintenance on users who only need filename matching.

**Basis:** The [executable matching comparison](research/executable-matching.md) evaluates filename and path scopes. A path also cannot distinguish two applications launched through the same Java executable.

**Reevaluate when:** Filename collisions dominate actual use and users prefer explicit installation management; shared executables would still need a separate distinction.

### DEC-process-command-line — Identify apps from another process's command line

**Disposition:** Not selected

**Requirement impact:** Distinguishing applications that share an executable without increasing process-access permissions or collecting credentials.

**Reason:** The evaluated command-line access reads another process's memory, outside Circadia's permitted process access. Minecraft launchers can also pass account access tokens on the command line.

**Basis:** The [application matching research](research/flux-behavior.md#app-identity-and-matching) records the identity problem; the [process-isolation requirement](specs/SPEC.md#req-game-process-isolation--restrict-access-to-other-processes) excludes memory reads.

**Reevaluate when:** A documented, limited-access identity API distinguishes these applications without reading process memory or exposing command-line credentials.

### DEC-user-transient-list — Let users name more apps whose windows do not change the focused app

**Disposition:** Not selected

**Requirement impact:** Which windows Circadia skips when it tracks the focused app, so that automatic suppression (the 6500 K override while an app on the suppression list has focus) continues while they have the foreground.

**Reason:** Two built-in rules cover every shell surface and separate overlay window that was observed or reported. One rule matches top-level windows with both the tool-window and topmost styles, and the other matches the windows of five shell host executables. A user-editable list of such apps, in addition to the suppression and exclusion lists, would add a settings section, tray handling, and configuration fields for cases that the built-in rules already cover.

**Basis:** The [transient foreground windows research](research/transient-foreground-windows.md#recognition-rule-and-getforegroundwindow-timing) compares the style rule, the host executables, and the observed overlays.

**Reevaluate when:** An overlay or shell surface that users open over an app on the suppression list takes the foreground without both styles and outside the five shell host executables.

### DEC-transient-desktop — Keep automatic suppression on while the desktop has focus

**Disposition:** Not selected

**Requirement impact:** Whether focusing the desktop ends automatic suppression, the 6500 K override while an app on the suppression list has focus.

**Reason:** Pressing Win+D or clicking the desktop usually means the user has left the app, which is often minimized by then. Keeping suppression only while the last app's window is not minimized would make the suppression-list match depend on whether a window is minimized.

**Basis:** The product preference is that focusing the desktop ends automatic suppression, the same as switching to an app that is not on the suppression list. The desktop window has the tool-window style without the topmost style, as the [transient foreground windows research](research/transient-foreground-windows.md#shell-surfaces) records, so the style rule treats the desktop as an ordinary focused window without an exception.

**Reevaluate when:** Users need a desktop click on another monitor to keep suppression on for a game that stays visible there, and whether a window is minimized becomes an accepted input to matching.

### DEC-listed-window-style-exemption — Exempt suppression-list apps from the window-style rule

**Disposition:** Not selected

**Requirement impact:** Whether an app on the suppression list starts automatic suppression when its own window has both the tool-window and topmost styles, which otherwise mark a window as one that never becomes the focused window.

**Reason:** Exempting windows that a suppression entry matches would make window classification depend on the configuration, a narrower form of letting list entries override classification. That direction was also not selected for the five shell host executables.

**Basis:** The one game window observed in the [transient foreground windows research](research/transient-foreground-windows.md#recognition-rule-and-getforegroundwindow-timing) has neither style.

**Reevaluate when:** A user reports an app on the suppression list whose window has both styles. The fix then amends the specification and the code together in its own change.

### DEC-store-manifest-names — Read game names from game store files

**Disposition:** Not selected

**Requirement impact:** The display name of an executable without a version description, such as `cs2.exe`.

**Reason:** Steam's `appmanifest_730.acf` has the game's name, but each store would need its own parser, and the spec would have to let Circadia read store files. The window title gives the same name once the game has had focus.

**Basis:** [Names for executables without a version description](research/executable-icons.md#names-for-executables-without-a-version-description) compares the version resource, Windows' friendly-name cache, window properties, the window title, and Steam's records.

**Reevaluate when:** Users often add games that have never had focus, so the games show their filenames.

### DEC-stable-title-names — Require the same window title at focus gain and focus loss

**Disposition:** Not selected

**Requirement impact:** Which window title becomes the display name of an executable without a version description.

**Reason:** The check would reject titles that change while the app has focus. But a game closed while it has focus would get no name, because Circadia never reads its title at focus loss. A wrong name affects only the label, not matching. The next recorded title replaces it.

**Basis:** [REQ-edit-executable-list](specs/suppression.md#req-edit-executable-list--edit-the-suppression-list) defines which title the recent-app history records.

**Reevaluate when:** Apps without a version description often get a document name or a status message as their name.

## Native code ownership

### DEC-first-party-wrappers-for-maintained-crates — Wrap Windows operations that maintained crates already provide

**Disposition:** Not selected

**Requirement impact:** Where Circadia's `unsafe` Windows calls are written and audited.

**Reason:** A first-party wrapper duplicates maintained code and adds `unsafe` code that Circadia must audit. Circadia calls a maintained public crate's safe API whenever one provides the operation with the results the caller needs, and writes a wrapper in [circadia-winsafe](../circadia-winsafe/README.md) only when none does.

**Basis:** The harness first moved all six of its `unsafe` sites into `circadia-winsafe` unchanged. Of those operations:

- `xcap` 0.9.8 captured pixel-identical screen regions, so it replaced the `GetDIBits` wrapper.
- winsafe 0.0.29's safe `ShellExecuteEx`, `EnumWindows`, and `OpenProcess` replaced the shortcut launch wrapper, which had kept the launched process handle.

**Reevaluate when:** A maintained crate fails to provide an operation the caller needs, or its defects affect harness results.

### DEC-wmi-thread-counters — Read thread context-switch counts through WMI or winprocinfo

**Disposition:** Not selected

**Requirement impact:** The resource sampler's 1 s interval and its raw per-thread context-switch counts.

**Reason:** These crates do not provide the samples the harness needs, so `circadia-winsafe` wraps `NtQuerySystemInformation` instead:

- A persistent `wmi` 0.18.4 connection returned exact counts but took about 1.9 s per query, which is longer than the sampling interval.
- `typeperf` reports rates under localized counter names instead of raw counts.
- `winprocinfo` passes the allocation size to `VirtualFree` with `MEM_RELEASE`, which [requires zero](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualfree), so it leaks its buffer on every call.

**Basis:** Scratch experiments and source inspection in November 2026.

**Reevaluate when:** A maintained crate returns per-thread context-switch counts within the sampling interval without leaking memory.
