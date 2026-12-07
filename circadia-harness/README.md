# Circadia harness

`circadia-harness` drives the built Circadia application on an interactive Windows 11 x64 desktop through UI Automation, window messages, and screen capture. It has three kinds of scenarios:

| Recipe | Purpose | Scenarios |
| :-- | :-- | :-- |
| `just accept <scenario>` | Check application behavior and fail on a broken contract. | `lifecycle`, `explorer`, `settings`, `picker`, `identity`, `paths`, `startup`, `shutdown`, `deployment`, `recovery`, `location` |
| `just capture <scenario>` | Save screenshots for visual review, with automated layout and text checks. | `readme`, `layout`, `about`, `translation` |
| `just measure <scenario>` | Record performance measurements as raw data. | `resources`, `output`, `activity`, `graph` |

`just accept --list`, `just capture --list`, and `just measure --list` print each scenario with its arguments. Each recipe builds the application variant and harness features the scenario needs, then runs `circadia-harness <group> <scenario>`. Run recipes from the repository root in MSYS2 Bash with Circadia closed, after installing the tools in the [development guide](../DEVELOPMENT.md). `just check` runs the harness's unit tests but no scenario.

The harness records data and the results of its automated checks. It does not judge screenshots or compare measurements with earlier runs; a person or an LLM evaluates them from the run directory.

## Run directory

Each run writes to `target/harness/<group>-<scenario>-<UTC time>/` and prints that path first:

- `result.txt` records `automated: PASS` or `automated: FAIL` with the error, and whether screenshots are pending visual review.
- `report.json` records the group, scenario, arguments, start and finish times, the automated result, the screenshot count, and every line the run printed, in order. Measurement samples and summaries are among those lines.
- `manifest.tsv` lists every screenshot in capture order with a description.
- Screenshots and scenario records, such as Preview completion samples, are stored beside these files.

Harness processes that a scenario starts, such as the location scenario's child runs, write into the same run directory. Each appends its result and printed lines to `children.log`. Most scenarios keep their temporary Circadia configuration directories outside the run directory and print a retained directory's path when a check fails. `capture readme` keeps its configuration and logs in the run directory's `data/`.

## Desktop effects and control lookup

Scenarios differ in what they change on the desktop:

- `accept lifecycle`, `accept explorer`, `accept settings`, `accept shutdown`, `accept identity`, `accept paths`, `capture translation`, and `capture readme` send mouse or keyboard input; avoid desktop input while they run.
- `accept picker`, `accept startup`, `accept deployment`, `accept recovery`, `accept location`, `capture layout`, `capture about`, and the measurement scenarios use UI Automation without moving the cursor or sending keys. Their windows can still take focus.
- Scenarios that change live Night light say so in their sections below. Temporary configuration directories do not isolate Windows Night light state.
- When a scenario opens the taskbar's hidden-icons flyout to reach the Circadia tray icon, the harness clicks the hidden-icons button again when the scenario ends, whether it passed or failed, and waits until the flyout closes. The run's report records a failure to close it without changing the scenario's result.

The checks find the settings window by its title and every settings control by the automation identifiers that `circadia_app::automation_id` lists, so they do not depend on the interface language. A unit test of the harness fails when a check names an identifier that the list does not have. UI Automation exposes a panel or border only when it has an accessible name, so the checks use the controls and text inside a settings row, the panel with one setting's label and controls, rather than the row's own identifier. The tray menu's items expose only their text, so the checks find each item by its position (Open Circadia settings, manual suppression, the recent-apps caption, the recent apps, Quit Circadia) and compare its label with the catalog text of the language under test, which is the message in that language's Fluent `.ftl` file; they find the tray icon by the text that every tooltip starts with, `Circadia:` in English. The checks find the Windows file picker by its title, which is catalog text, and its filename box and Open button by their control identifiers, because Circadia shows the picker in the interface language. The Shell's hidden-icons button lookup requires an English Windows Shell.

Most scenarios that launch `circadia.exe` accept `--language TAG`, which the harness passes to every Circadia launch. For example, `just accept settings --language qps-Ploc` uses the pseudo-locale. `accept paths` and `capture translation` select that expanded debug text automatically. `capture readme`, `accept deployment`, `accept recovery`, `accept location`, `measure output`, `measure activity`, and `measure graph` reject `--language`. The checks of `capture layout` and `measure resources` are written for English text.

`accept settings` and `accept shutdown` start Circadia with `-V` (`--verbose`), which adds detailed records to its log in the temporary data directory, including state transitions and the steps Circadia takes to turn Night light off when it exits. The [user guide](../docs/user-guide.md#logs-and-crash-reports) lists those records. The checks read `circadia.1.log` and `circadia.log` in that order and compare the names in those records (the activity, such as Preview, and its state and step names), which Circadia writes the same in every interface language. Run these recipes with and without `--language qps-Ploc` to check that the names do not change with the language. A second launch that only opens settings in the running process does not pass `-V`, because the flag does not change the log detail of a process that is already running.

Each recipe that changes Night light starts Circadia with `manage_night_light = true` in its configuration file, which Circadia reads at startup, so Circadia controls Night light without first asking the user to allow it. The startup and picker recipes start with management off and do not change Night light. Circadia reads its configuration file only at startup, so the checks change settings through the settings controls and read the file to confirm each write.

## Acceptance scenarios

Acceptance scenarios pass or fail on application behavior. Most launch `target/debug/circadia.exe` from a self-contained debug build as a child process. `accept recovery` and `accept location` instead run the application inside a release harness process with a simulated Night light backend and the bundled Windows App SDK runtime, which need the harness's `graph-measurement` and `self-contained` features; the recipes enable them.

### Application lifecycle (`accept lifecycle`)

Close any running Circadia instance before running:

```bash
just accept lifecycle
```

The recipe builds the application with its bundled Windows App SDK runtime, then runs the Rust harness against that executable. Native Night light settings and state must already be readable through `win-nightlight-lib`.

The harness creates temporary configuration directories and checks both Start minimized preferences. It exercises:

- Tray-icon mouse activation and the tray's Open Circadia settings item through keyboard menu activation and a mouse click. Both must bring settings to the foreground in the original process. The menu's items must have the catalog's labels in order.
- Second-launch settings opening, restoration after minimizing, and unchanged Night light settings and state timestamps.
- Settings closure and reopening in the same process.
- Manual suppression, a temporary 6500 K override, and restoration of the configured temperature.
- Quit Circadia on the Settings page through UI Automation.
- A resume notification without a preceding suspend notification, then a suspend/resume pair, then a taskbar-recreation notification. Each case reapplies the current temperature once. Repeated notifications within each case preserve native timestamps.
- Session-end query, cancellation, and confirmed cleanup through messages sent directly to the child application's hidden window.

The second-launch check verifies reuse and restoration of the existing window. A programmatic launcher without foreground permission cannot require Windows to foreground that window. The actual Shell activation checks separately verify foreground behavior.

The harness changes live Night light temperatures, disables the native Night light schedule, moves focus, and sends mouse and keyboard input. It leaves the cursor at its last click position. At each startup, the library dates its first successful settings write at least 699 seconds after the previous stored timestamp. This can place native timestamps ahead of the current time.

Successful cleanup clears Windows' native preview flag, used to request immediate application of changing temperatures, and requests Night light off. It does not restore the schedule or temperature from before the test. Configuration isolation does not isolate these Windows settings.

On failure, the harness attempts graceful cleanup of its child. If the child cannot exit, the harness forcibly terminates it and reports that Night light may retain its state at termination. The harness prints the retained temporary directory for inspection.

UI Automation runs on the harness's COM multithreaded apartment. Searches are restricted to process-verified application windows, the Shell taskbar, and its visible hidden-icons area. The harness crate depends on `uiautomation` 0.25.1 and its published `windows` 0.62.2 bindings; the application crate does not depend on either, and it uses the workspace windows-rs revision.

Power, session, and taskbar messages sent directly to the application are synthetic. `just accept lifecycle` does not restart Explorer, suspend Windows, sign out, or shut down the machine. These messages verify application handling, not delivery during an actual power or session transition. Successful library readback establishes native settings, not displayed color or smooth transitions.

### Explorer recovery (`accept explorer`)

Close any running Circadia instance, then run:

```bash
just accept explorer
```

This recipe runs the lifecycle checks and restarts the current Explorer Shell once. The taskbar briefly disappears, and File Explorer windows may close. Before termination, the harness checks the Shell window's process identity and confirms that its executable is the Windows `explorer.exe`. It waits for automatic restart and launches that verified executable if the Shell has not returned after five seconds.

After restart, the harness verifies one usable Circadia tray icon, the tray menu's labels, foreground settings activation, and reapplication of the current Night light temperature in the original Circadia process. This recipe does not suspend Windows, sign out, or shut down the machine.

### Settings editing (`accept settings`)

Close any running Circadia instance, then run:

```bash
just accept settings
```

Preview plays the schedule from the current time through the same local time on the next date, compressed into a configured duration. It animates the graph and requests the corresponding Night light temperatures.

A schedule target specifies a temperature to reach by a clock or solar-event time. Sleep is the temperature reached at Bedtime. Daytime is the highest configured temperature; Morning/Evening is the shared middle temperature used with solar timing. Accepted values satisfy Daytime >= Morning/Evening >= Sleep.

Automatic suppression requests 6500 K while a listed, non-excluded application has foreground focus. The focus delay is the configured wait before a changed foreground match starts or ends automatic suppression.

This recipe runs the lifecycle checks and exercises the settings controls with both Start minimized preferences. It verifies:

- The navigation pane has the picture of the current schedule phase, the status line, and the Schedule, App suppression, Transitions, Settings, and About items in order. Each page shows its content in the order the specification requires, by automation identifier, and its title matches its navigation item. Solar timing, turned on for the check and then off, shows Sunrise, Sunset, their times today, Use my Windows location, latitude, and longitude in order. The Add app dialog's Add command is unavailable while no app is chosen.
- Pressing Tab from each page's navigation item reaches every enabled control of the page, including each number field through its text box, and every focused control has an accessible name. The harness prints each page's focus order.
- Browse in the Add app and Add exclusion dialogs opens the Windows file picker owned by the settings window. Cancellation, including after folder navigation, returns to the dialog. Browsing to `ApplicationFrameHost.exe` shows the dialog's message instead of a choice. A selected file becomes a chosen entry with its lowercase file name, and the dialog's Add command writes it to the list. The fixed exclusions, `ApplicationFrameHost.exe` and the running Circadia executable, are listed. Remove writes each removal at once.
- Turning solar timing on without coordinates shows the coordinates message and writes nothing. The latitude and longitude text boxes have the message as their accessible description until valid coordinates clear it. Typed latitude and longitude apply when the field loses focus, and the file then has solar timing and both coordinates. Turning solar timing off keeps the coordinates. The check does not turn on Use my Windows location, so it does not request a Windows position or show a Windows permission prompt.
- Valid temperature edits change Night light and are written to the configuration file and its backup without a Save command. Entering 1.5 Hz as the maximum update rate saves 2 Hz.
- A Daytime value below Morning/Evening keeps its error at the field and blocks Preview. It does not change output or the file until it is corrected. While the error shows, the Daytime number box and slider have it as their accessible description, and they have none after the correction.
- The schedule graph is shown. Preview disables schedule edits while manual suppression and the management setting stay available; Stop and natural completion restore editing, and Preview does not write the configuration. Manual suppression started during Preview does not stop it; after Stop, output fades to 6500 K.
- A changing Preview stores many distinct temperatures, including the 2200 K and 6200 K levels.
- A focused test window appears under Recently focused; its Add command writes a suppression entry. Focusing that window during Preview keeps Preview running until completion, then requests automatic 6500 K suppression. Returning focus to settings restores the schedule after the focus delay, and Remove writes the removal.
- Stop, synthetic clock changes, and synthetic session lock end Preview and restore the schedule. Synthetic suspend stops Preview, and resume does not restart it.
- Quit and confirmed session end during a changing Preview clear the native preview flag and turn Night light off.
- The verbose log's first Preview transition is from `Start`, the name the log uses before Preview has a state, to `Not previewing`. Every later Preview transition is one of the transitions in [the specification's Preview state diagram](../docs/specs/application.md#req-preview-temperature-curve--preview-a-complete-daily-cycle). The log has the transitions from Not previewing to Starting, from Starting to Playing, and from Playing to Not previewing.
- The verbose log records the start and outcome of each exit step, and each step succeeds. Quit, in the run that starts minimized, records the exit fade, preview cleanup, and the off attempt in that order; confirmed session end, in the run that does not start minimized, records preview cleanup and the off attempt.

These checks use live Night light and the same cleanup behavior as `accept lifecycle`.

The focus case starts a separate harness process with a blank native window. That process does not control Night light. The harness closes it after the check; Circadia still uses one application process.

The picker cases create an isolated temporary folder with copies of the harness executable. The test sets the filename field to that folder and invokes Open, then verifies that the address bar shows the requested directory. It selects the exact fixture file and invokes Open again. All actions use UI Automation without a foreground-focus requirement. The test does not execute the selected copies or depend on files in Documents.

The cases use both constant and changing schedules. Registry readback verifies requested temperatures and cleanup, not displayed color or smoothness.

### Executable picker without desktop input (`accept picker`)

Close any running Circadia instance, then run:

```bash
just accept picker
```

This recipe runs the Browse cases of the Add app and Add exclusion dialogs separately from the lifecycle checks. It does not move the cursor, send keys, or require the picker to retain foreground focus. You can use another application during these checks, although the settings and picker windows can take focus when they open.

It uses isolated configuration with management off, so it does not change Night light. On failure, the harness attempts graceful exit and prints the retained temporary directory.

### Recent-app action identity (`accept identity`)

Close any running Circadia instance, then run:

```bash
just accept identity
just accept identity --language qps-Ploc
```

The check opens two temporary test windows and switches between them and Settings. It changes the recent-app order while an app's Add button or checkbox has keyboard focus. The same control must still target that app and preserve focus and selection. Invoking Add must save the intended executable. The test windows close when the run ends, including on failure.

After Add saves the first test app (app A), the check activates app A and then the second test app (app B), presses Alt+Tab, releases Tab, holds Alt for two seconds while the Windows Alt+Tab switcher is open, and releases Alt so that Windows returns to app A. App A's recent entry must then be first and app B's second, and no recent entry may name `explorer.exe`, the executable of the switcher. The check saves `recent-after-alt-tab.png` after it activates Settings again. Circadia starts with `-V` (`--verbose`) in this scenario. After Circadia exits, the check requires a `transient window` log record with `executable="explorer.exe"` and reports the executable and window class of every `transient window` record.

This check sends desktop input, including the held Alt+Tab on the live desktop, and requires 100% scaling; leave the desktop idle. If another app takes the foreground during the run, rerun it with an idle desktop. It uses isolated configuration with Night light management off and saves screenshots in the run directory.

### Installation restrictions (`accept paths`)

Close any running Circadia instance, then run:

```bash
just accept paths
```

This recipe checks filename-only rules and the optional **Only this installation** restriction with copies of one fixture executable in separate folders. It activates both windows and checks additions, overlapping inclusions and exclusions, rule edits, and actions after recent history reorders. Moving a fixture checks that a saved path restriction requires an explicit update.

The recipe uses expanded debug text and captures app rows and dialogs at narrow and expanded navigation widths, including the 640×480 minimum client size. It sends mouse and keyboard input at the current 100% display scale; leave the desktop idle. Night light management stays off. The fixture windows and processes close when the run ends, including on failure.

### Sign-in startup (`accept startup`)

Close any running Circadia instance, then run:

```bash
just accept startup
```

This recipe builds the application and uses isolated configuration with management off to test startup registration. The Windows Run registry value stores the command to launch at sign-in; a separate StartupApproved registry value records whether Windows permits that startup entry to run. If the current user's Circadia Run value already starts a `circadia.exe`, the recipe reports that command, passes, and skips the registration checks so that registration is preserved. Any other existing Circadia Run or approval value fails the precondition.

The test checks:

- Opening settings does not register startup. Turning Start at sign-in on registers at once and writes the preference.
- The registered command selects the tested executable and isolated data directory.
- Settings reads Windows' approval each time it opens. An injected Windows-disabled approval shows a message without Retry and the switch off; turning the switch on again registers the same command and leaves the approval unchanged.
- An injected enabled approval clears the message and shows the switch on. Turning Start at sign-in off removes the Run command at once and writes the preference.
- A command longer than Windows' limit fails registration: the preference is still written, the switch shows off with an error and Retry, a retry fails the same way, and no Run command is written.

The harness removes its temporary Run and approval values after checking their ownership. If either value changed externally, cleanup reports the conflict and preserves that value. Production Circadia never writes the Windows approval value. These checks inject approval records; they do not exercise Task Manager or an actual sign-in.

This recipe controls Circadia through UI Automation without moving the cursor or sending keyboard input. Its windows can take focus. It does not change Night light.

### Shutdown with an open dialog (`accept shutdown`)

Close any running Circadia instance, then run:

```bash
just accept shutdown
```

The recipe runs five application instances in sequence with isolated configuration. Except in the case that ends the session during startup, it changes Sleep to 3000 K before the exit, then opens the Add app dialog, the Windows file picker from that dialog's Browse, or the Wake time flyout:

- Confirmed session end with the Add app dialog open.
- Quit Circadia from the tray menu with the Add app dialog open.
- Confirmed session end as soon as the settings window is detected, without waiting for editable controls.
- Confirmed session end with the file picker open.
- Confirmed session end with the Wake time flyout open.

Each case requires that the child process exits successfully and that native readback shows the preview flag cleared and Night light off. Each other case also requires that the configuration file has the Sleep edit. Each case requires that the verbose log records the start and success of preview cleanup and then of the off attempt; Quit records the exit fade first. Session end during startup can arrive before Circadia begins Night light access, and exit then makes neither attempt, so that case also accepts a log without exit steps. The recipe runs every case and then reports the failed ones. The startup case exercises early shutdown but does not force every ordering of Windows events. The recipe does not check Quit with the file picker open.

Session end uses synthetic messages; the recipe does not sign out or shut down Windows. The tray case sends keyboard and mouse input to open the tray menu and choose Quit Circadia; the other cases use UI Automation without input. Its windows can take focus, and it changes live Night light with the same cleanup behavior as the lifecycle checks. On failure, it prints the retained temporary configuration directory.

### Copied runtime deployment (`accept deployment`)

Run `just build-self-contained`, which stages the Windows App SDK runtime beside the executable. From `target/debug`, copy `circadia.exe`, `circadia.ico`, `Microsoft.Web.WebView2.Core.dll`, and the files listed in the [pinned runtime manifest](https://github.com/microsoft/windows-rs/blob/446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1/crates/libs/reactor-setup/assets/runtime.txt) to a separate directory. Preserve their relative paths, including resource subdirectories. Close any running Circadia instance and pass the copied executable to:

```bash
just accept deployment "path/to/copied/Circadia/circadia.exe"
```

The recipe uses isolated configuration at constant 3400 K with Start minimized and management on. It runs English only. It checks direct launch, shortcut activation of settings in the existing process, and a launch through a shortcut while Circadia is not running. The shortcut's working directory differs from the runtime directory. The tool verifies the launched executable, editable settings, native temperature, successful process exit, preview cleanup, and Night light off. The harness owns the process handle returned by each shortcut launch. When a shortcut starts the primary instance, the harness looks for the receiver window by that process’s ID. If the process exits first, the harness reports its exit code.

This recipe uses UI Automation without mouse or keyboard input. Settings can take focus. It changes live Night light and uses the lifecycle harness's cleanup behavior, including forced termination if graceful exit fails. It does not restore the prior native schedule or temperature. Failures during the direct or shortcut application checks retain the temporary configuration directory.

A successful run establishes launch behavior for the supplied layout on the tested machine. Verify deployment separately on clean machines without an installed compatible runtime, including Windows 11 build 22000, the minimum supported build.

### Native failure recovery (`accept recovery`)

Close any running Circadia instance, then run:

```bash
just accept recovery
```

The recipe runs Circadia's release build with its bundled runtime, isolated configuration with management on, and a simulated Night light backend. UI Automation operates the real settings controls without moving the cursor, sending keys, or requiring foreground focus. Settings can take focus when it opens. The recipe does not change Windows Night light.

Observation registration subscribes to changes in Windows Night light settings and state. The checks verify:

- Failed observation registration still permits live edits and output, and the status line reports it. Retry in the Night light failure banner restores observation, and repeated failures produce one failure record before the recovery record in the `logs/circadia.log` of the run's temporary data directory.
- UI Automation reports one status text configured to announce changes without interrupting current screen-reader speech. This accessible text belongs to the app name in the navigation pane. The visible numerical summaries have automatic announcements off, and the Preview footer's caption, which states whether Preview is starting, playing, ready, or blocked, announces its changes without interrupting current speech. The accessible status text changes when observation fails and recovers.
- Failed settings reads prevent temperature, schedule, and on/off writes while Preview advances on the graph. Recovery applies the current 6500 K position instead of earlier playback steps.
- Stop and natural Preview completion restore editing while access still fails. Automatic recovery selects the current schedule without replaying obsolete temperatures.
- A simulated temperature operation stays blocked past a three-second Preview deadline while Settings is selected. Editing becomes available there and on the other settings pages before the operation is released. Release restores the current schedule without replaying obsolete Preview steps.
- A new Preview is submitted after the old run's deadline while its native call remains blocked. The check waits for the controller queue to accept the new request before releasing the old call. The new run’s deadline is the selection time plus its configured duration.
- A temperature operation reports failure after storing 2300 K, and its subsequent preview cleanup also fails. The stored temperature and enabled state are preserved, settings shows the failure banner, and the log records both failures.
- Retry replaces a pending 800 ms delay and requests application of the current target even when the stored temperature already equals it. Successful recovery clears the banner.
- Recorded simulated public operations execute without overlap.

Wake and Bedtime are configured relative to the current local clock so Preview moves from a 2200 K Sleep period to 6500 K Daytime. A separate live edit to 2300 K exercises partial storage. The tool prints each completed operation's start, duration, request, failure, and resulting simulated state. Capture is bounded; overflow fails the check. On failure, the tool retains and prints the temporary configuration directory.

These checks establish application behavior after controlled failures at the native adapter boundary. They do not establish Windows access permissions, delivery of actual Night light subscription failures, or displayed color. UI Automation verifies accessible names and live-region properties; it does not establish Narrator delivery. The existing live native recipes exercise successful Windows operations separately.

### Windows location consent and startup (`accept location`)

```bash
just accept location
```

This recipe uses simulated Night light and location outcomes to check Circadia's location consent dialog, which opens when Use my Windows location is turned on, and how position requests start, are reused, and complete. Close any running Circadia instance first. It uses UI Automation, opens and closes Settings, and can take focus. It does not move the cursor or send keys.

Four separate processes share one temporary configuration directory:

- Cancelling the location consent dialog leaves the setting off and does not request a position. Choosing Turn on saves the setting as on. While the position is pending, a caption reads "Finding your location…", and the accessible name of the progress indicator beside the Use my Windows location switch ends with that text; WinUI adds "Busy" before it. A delayed position received after Settings closes is saved.
- The next process starts with only its tray icon and requests one position. Opening Settings reuses the pending request; page changes do not add requests.
- When Windows denies location access and Circadia starts with only its tray icon, the request fails and keeps the saved preference and coordinates. Opening Settings checks permission again and fails at once without a position request: the failure appears with an "Open Windows location settings" link, which the check does not select, and the progress indicator does not appear.
- A process that starts with Settings open and the saved preference requests once, even with solar timing off, without repeating Circadia's location consent dialog.

The recipe also checks Windows permission silently. When access is already allowed, a fifth process starts with only its tray icon and requests one real Windows position. It verifies that the position is saved without printing coordinates. Otherwise, it reports that this real-position check did not run. It does not change Windows privacy settings or answer a Windows permission prompt. A failed check retains the temporary directory for inspection.

The first process saves `location-finding.png` while its position request is pending, and the third process saves `location-denied.png` while the failure is visible. `location-finding.png` shows the Settings window scrolled until the coordinate fields below the Use my Windows location row are visible, and `location-denied.png` shows it scrolled to the failure's link; the run directory has them and `manifest.tsv` lists them. Inspect `location-finding.png` for the "Finding your location…" caption below the location description and `location-denied.png` for the location failure message and its link in the Follow sunrise and sunset card, each with no clipped text and the rows below the location row aligned. `children.log` records each screenshot's path.

## Capture scenarios

Capture scenarios save screenshots for visual review and also run automated layout and text checks. A passing run still needs a person or an LLM to inspect every screenshot listed in `manifest.tsv`; `result.txt` reports that review as pending.

### README screenshot (`capture readme`)

Close any running Circadia instance, then run:

```bash
just capture readme
just capture readme target/readme-candidate.png
```

The recipe builds the self-contained debug application with `CIRCADIA_CHANNEL=preview` and captures the real Schedule page at 1280×800 physical pixels (16:10). The scenario checks that the build reports a preview version, that Night light management is active, that no banner is visible, and that Sunrise and Sunset show times before it captures. It finds controls by automation identifier, so edits to the English catalog do not require updating it. After capture and graceful exit succeed, it copies the image to `assets/screenshots/schedule.png`, or to the path given after the scenario name. A failed run does not replace the destination. The run directory keeps `schedule.png`, the scenario's configuration, and its logs under `data/`.

Use 100% display scaling and a work area of at least 1320×840 pixels, and avoid mouse or keyboard input during capture. The scenario shows a solid backdrop window behind the application so other windows do not show through its rounded corners. It sizes the visible window frame from DWM bounds, clicks an empty area to clear keyboard focus indicators, moves the pointer outside the window, and captures the displayed pixels. It closes the backdrop and restores the pointer afterward. Inspect the PNG for complete text, correct graph targets, clean edges, and focus rings before committing it. Other windows or desktop input can still interfere with a capture.

The fixture uses New York City coordinates, a 05:00 Wake time, a 23:00 Bedtime, and 6500/3400/2400 K temperatures, with automatic updates and Windows location requests off and English text. The early Wake time keeps a separate Sunrise target through New York's seasons. Solar events use the current date and system time zone; use an Eastern time zone for this fixture. The scenario does not change the clock, time zone, Windows theme, or display scaling.

**This scenario changes live Windows Night light.** It enables management without a consent dialog, disables Windows' own Night light schedule, and applies the fixture's current temperature. On graceful exit, Circadia requests Night light off; it does not restore the previous native schedule or temperature. If graceful exit fails, the harness ends the session of its own child process and then terminates it, and reports that Night light may still be active. Your saved Circadia configuration is not changed. The capture does not establish multi-monitor behavior, other display scales, other themes, or optical calibration behavior.

### Page width and centering without Night light changes (`capture layout`)

Run `just capture layout` with Circadia closed and the desktop available at 100% scaling. The check uses isolated configuration with Night light management and automatic update checks off. It opens and resizes settings, invokes navigation and expansion controls through UI Automation, and scrolls each page. It does not move the pointer or send keyboard input.

The Schedule page is checked at client widths of 640, 799, 800, 1120, 1280, 1366, and 1620 epx. The check requires a centered content column that fills the page between 40 epx side margins up to a 1000 epx limit. It captures Schedule with solar options collapsed and expanded, and checks the other four pages at 640 and 1620 epx. It verifies that the Report a bug, Settings file, and Logs buttons span their full cards and match the standard card height when their text fits without wrapping. Captures at the top, middle, and bottom of each page are saved in the run directory; inspect them for complete glyphs, wrapping, and reachable actions. The monitor work area must be at least 1676×848 physical pixels. These static captures do not verify interactive resize smoothness.

### About page without Night light changes (`capture about`)

Run `just capture about` or `just capture about --language qps-Ploc` with Circadia closed. The check opens an isolated configuration with management and automatic update checks off. It resizes the window to 1200, 1000, 800, and 640 effective pixels, saves screenshots in the run directory, invokes a manual check, and dismisses its result. It verifies that navigation preserves dismissal, starts another check when the button is enabled, and exits through Settings. A rate-limit cooldown prevents the second check. The harness does not click external links, move the cursor, or send keyboard input. The windows can take focus. Inspect the screenshots for wrapping, complete glyphs, and reachable actions at 100% scaling. A development build reports that it has no distribution channel; a packaged-channel build makes public GitHub metadata requests.

### Pseudo-locale (`capture translation`)

Close any running Circadia instance, then run:

```bash
just capture translation
```

This recipe builds the debug application and starts it in the `qps-Ploc` pseudo-locale, an artificial language with expanded test text, with management off. It does not change Night light. Release builds exclude the test-text generator and reject the developer language option. The fixture configuration has an invalid focus delay, an unknown key, two suppression entries, an exclusion, and a saved crash notice. One suppression entry uses the literal title substring “Minecraft”. Those fixtures exercise validation messages and banners.

The recipe inspects and captures every page through overlapping scroll positions at the default size, 640×480, 700×600, and 800×600 client sizes. It also sizes the window to work areas equivalent to 1280×720 and 1366×768 desktops with taskbar space excluded, without changing the monitor resolution. It exercises the hamburger overlay and dismissal, tests navigation at 799 and 800 effective pixels, and checks that an existing number-field value survives resizing.

The run also visits expanded exclusions, consent dialogs, both Add dialogs, the title-condition editor, both time flyouts, the language popup and restart message, and the tray menu. It opens and cancels the Windows file picker and verifies the tray tooltip's accessible text. It sends mouse and keyboard input for those interactions; leave the desktop idle. Cancelling location consent does not request a Windows position. The fixture's selected language can change, but Windows' language and other host settings do not.

In each view the recipe reads the text of every element and reports:

- Text that has letters outside the pseudo-locale's brackets. Values that a message inserts between Unicode isolation marks, and each word of such a value, are exempt, as are executable names, absolute executable paths and folders, and text that has a digit and no run of more than two letters, such as `10:30 PM` and `6500 K`. Absolute-path lines are omitted before checking multi-line app details.
- Text that extends horizontally past its parent element, or vertically past a parent that is not a pane. A scrolling pane moves text past its edges.

Windows' caption buttons, the system menu, and WinUI's popup hosts show Windows' text and are not checked. WinUI's own names for parts of its controls are exempt only on the corresponding native part: an InfoBar's close button and icons, popup dismissal controls and their Close tooltip, scroll bars, and the range text appended to number-field names. Other text inside WinUI parts, including InfoBar titles and messages and dialog buttons, is checked. Windows file-picker chrome can follow Windows' language.

UI Automation reports a text element's rectangle clipped to its layout slot, so it cannot establish that a glyph or text fits inside that slot. The recipe scrolls through content and records PNG captures in the run directory, listed in order in `manifest.tsv`. `findings.txt` lists text findings and `summary.txt` counts views and texts. Unexpected automation failures fail the run. Automated success still requires visual inspection of the complete screenshot set; `result.txt` records that distinction. This acceptance recipe requires 100% scaling. Checks at 150% and 200% are [post-MVP work](../docs/specs/SPEC.md#future-work). Failure retains the temporary configuration directory.

## Measurement scenarios

Measurement scenarios build release binaries and record raw samples and summaries. Some also fail on fixed bounds that the scenario documents, such as a 100 ms graph-latency limit. Evaluate the recorded data against the machine and build in `report.json`; results from another machine or source revision are not comparable baselines.

### CPU and memory (`measure resources`)

Close any running Circadia instance, then run:

```bash
just measure resources
```

The recipe builds the ordinary release application with its bundled runtime. A separate Rust harness samples that application's process once per second. The application's resource totals exclude the harness. The full run takes roughly 15 minutes and measures:

| Scenario | Sample duration | Configuration |
| :-- | :-- | :-- |
| Idle, settings initially closed | 600 seconds | Constant 3400 K |
| Idle, settings open | 60 seconds | Same process and configuration |
| Idle, settings closed again | 60 seconds | Same process and configuration |
| Preview, settings open | 45 seconds | 60-second playback, 2200–6200 K, four-hour scheduled transitions |
| Scheduled transition, settings closed | 45 seconds | One-minute transition from 2200 K to 6200 K |
| Fade into manual suppression, settings open | 8 seconds | Ten-second fade from 2400 K to 6500 K |
| Fade out of manual suppression, settings open | 8 seconds | Ten-second fade from 6500 K to 2400 K |

All scenarios use the default ceiling of 60 changing Night light output steps or automatic correction attempts per second. The three idle observations each start after a five-second settling period. Preview and the first manual fade also start after settings has settled for five seconds. Preview and scheduled transitions use clocks chosen relative to the run's start; the harness prints the complete configuration. Each active scenario checks that sampling finishes while the operation remains active. Preview and the scheduled-transition check also require native temperature to change during sampling.

The tool prints raw samples and summary rows with CPU seconds, CPU percentage, working set, private bytes, and sampled context-switch counts. Each sample also reads native temperature; the summary counts changes between observations. A run fails if the `logs/circadia.log` in the run's temporary data directory has a failure or crash record, which use the `WARN` and `ERROR` levels. CPU percentage divides process CPU time by elapsed wall time and logical processor count: 100% represents all logical processors busy. Memory summaries give the median and peak of the observed values; they do not capture peaks between samples. CPU accounting resolution can produce zero CPU time for a short observation.

Context-switch deltas come from thread snapshots matched by thread ID and creation time. If a thread exits between samples, its activity after the last observation is omitted. These counts are a sampled lower bound, not an exact total across the process lifetime. The [counter method and compatibility limits](../docs/research/resource-measurement.md) describe the Windows APIs.

Use `just measure resources --quick` for a harness check with two-second observations and no settling periods. Those short results are not release baselines. The tool prints the executable, source revision, build profile, processor, logical processor count, physical memory, Windows build, connected display modes, and settings DPI and dimensions. Keep the raw output alongside any published results; measurements are specific to that machine and workload.

This recipe changes live Night light and uses UI Automation without moving the cursor or sending keyboard input. Settings can take focus. Each application run ends through graceful cleanup, which clears native preview and requests Night light off without restoring the prior schedule or temperature. Failure retains the temporary configuration directory. It does not invoke actual sleep, sign-out, or shutdown.

### Native output timing (`measure output`)

Close any running Circadia instance, then run:

```bash
just measure output
```

The recipe builds Circadia in the release profile with its bundled runtime and the `output-measurement` feature. A driver thread edits the real settings controls through UI Automation. The time entry has no UI Automation value pattern, so the starting configuration sets Wake about two minutes after launch and Bedtime twelve hours later, and the run changes only number fields. The run fails if the `logs/circadia.log` in the run's temporary data directory has a failure or crash record, which use the `WARN` and `ERROR` levels. The run takes roughly four minutes and exercises, in order:

- A one-minute scheduled transition from 2400 K to 6200 K at 60 Hz that ends at Wake, with the settings window closed. The harness then opens settings in the running process.
- Ten-second fades into and out of manual suppression at 1, 60, and 240 Hz, between 2400 K and 6500 K.
- Half-second fades in both directions at 60 and 240 Hz to exercise the rate ceiling during faster changes.
- A ten-second Preview at 240 Hz, with 2400–6200 K temperatures and four-hour scheduled transitions, which returns to the current 6200 K.

The trace preserves each output's original due time before a delayed wake or synchronous native call. Eligibility also accounts for the configured attempt-rate ceiling and completion of the preceding native call. Startup, native preview setup/cleanup, immediate Preview entry/exit, explicit recovery, resume/taskbar refresh, and shutdown remain serialized but bypass the rate interval. Explicit recovery means a retry requested by a Retry button in settings, a valid Preview request, or a manual-suppression command.

Each temperature-call record includes the attempt start, public-call start, and public-call completion. Reading current Night light settings and state after starting an attempt counts toward its temperature-call start delay. Call duration is reported separately. Automatic correction attempts restore Circadia's intended native values after Windows or another application changes them; they share the output-rate ceiling.

The tool requires at least 95% of temperature calls in each scenario to start within 20 ms of eligibility. It also checks final temperatures and Preview restoration, rejects native errors or incomplete traces, and verifies cleanup through native readback. The raw trace and scenario summaries print after the application exits. Ordinary builds exclude the instrumentation; measured call timings include its overhead and do not establish displayed color or smoothness.

This recipe changes live Night light without moving the cursor or sending keyboard input. Settings can take focus. Graceful exit clears native preview and requests Night light off without restoring the previous native schedule or temperature. Failure retains the temporary configuration directory. The tool prints the source revision, executable, build profile, hardware, Windows build, display modes, and settings window dimensions; preserve those details with the raw results.

### Worker activity and idle behavior (`measure activity`)

Close any running Circadia instance, then run:

```bash
just measure activity
```

The recipe runs the complete release application with a simulated Night light backend and isolated configuration. The harness sends later configurations to the controller thread as `Configure` commands, the same messages that settings edits send; it does not write them to the configuration file. It records worker wakeups, foreground events and queries, temperature-curve evaluations, schedule calculation requests, native work, selected deadlines, and updates to the settings window. It does not change Windows Night light or the Windows clock. Ordinary application builds exclude the instrumentation.

The first phase observes constant 3400 K output for ten minutes with settings closed, using real clocks and Windows waits. Any native call or update to the settings window fails the check. Foreground queries and deadline wakeups must correspond to foreground or date events. A strict stable-focus result additionally requires no foreground changes or date boundary during the observation. Desktop activity can prevent that result; the tool prints the event counts and reports the limitation.

Later phases use controlled application clocks and explicit worker wakeups. They check:

- A one-hour 6500 K to 2400 K transition emits exactly 410 distinct 10 K steps at independently calculated deadlines.
- Automatic suppression removes underlying temperature deadlines while preserving one recalculation when the local date changes.
- With manual suppression active, the open settings window on the Schedule page updates only for the graph's current-time marker, once per whole minute. An observation across one minute boundary must record exactly one timer tick and at most two view updates. After settings closes, an observation across the next minute boundary must record none, and manual suppression still expires after exactly one hour.
- Persistent native read failures use 100, 200, 400, and then 800 ms retry delays. Successful recovery stops retries.

These phases verify controller deadline selection and handling, not Windows timeout delivery or foreground events from actual games. The manual-suppression phase waits for minute boundaries of the real clock, so it takes up to about three minutes. It opens and closes settings through UI Automation without mouse or keyboard input; the window can take focus. The tool prints the raw activity and simulated-operation traces after exit. Capture overflow fails the check.

Use `just measure activity --quick` to shorten the real idle observation to two seconds. It runs the same controlled phases, including the minute-boundary observations, but cannot establish ten-minute idleness. This instrumentation run does not replace the ordinary-build resource measurements below.

### Graph rendering (`measure graph`)

Close any running Circadia instance, then run:

```bash
just measure graph
```

The recipe builds an optimized application with its bundled runtime and measurement instrumentation. It opens the real settings window with isolated configuration and a simulated Night light backend. It sets the temperature number fields through their UI Automation range-value pattern, selects pages through the selection pattern of the navigation items, and scrolls the graph into view. It does not change Windows Night light.

The fixture uses latitude 40 and longitude -74, a 05:00 Wake time, and a 23:00 Bedtime. The graph shows a Sunrise target only when sunrise falls at or after Wake; at these coordinates in an Eastern time zone, sunrise is after 05:00 in every season. Solar events use the current date and system time zone; use an Eastern time zone for this fixture.

Each sample starts when settings applies the edit of a number field. It ends at the first XAML `CompositionTarget.Rendering` callback after settings draws the graph surface from a calculation of the edited configuration. The graph must be visible. This measures application rendering readiness, not physical display presentation or visible Night light response.

The tool records 15 graph-latency samples:

- Twelve alternate Sleep and Daytime temperature edits, six with solar timing off and six with Sunrise and Sunset targets.
- Two Sleep-temperature edits test solar calculation failure and recovery. The failure case also requires the Retry button on the Follow sunrise and sunset card and no Sunrise label on the graph.
- The last edit follows the resume check below.

The tool fails if any sample exceeds 100 ms. A simulated temperature operation for manual suppression remains blocked during the first 14 edits, so these samples show that the graph does not wait for Night light output. Wake and Bedtime edits are not measured, because the time picker does not expose a UI Automation value pattern.

Preview motion is checked from captured screen pixels. The harness identifies changes in the rendered time line and dot, and keeps its test window on top during capture. A two-second Preview must advance through at least eight changed rendered positions while its native output call remains blocked. Editing must return at the logical deadline before the harness releases that call.

A separate Preview uses a 1 Hz native rate limit. The capture must observe more than ten changed positions in about 900 ms. The harness also checks these lifecycle transitions:

- Navigating away and minimizing stop the animation; returning and restoring resume it.
- Resizing rebuilds the time line and dot at the current playback position.
- Stop restores editing while a native call remains blocked.
- In completed, stopped, hidden, and closed states, settings does not start an animation during a 600 ms observation.

After Stop, the harness plays a complete five-second Preview with the 1 Hz rate limit, so it always covers every transition in the day. Each temperature write that the rate limit governs must start at least one second after the preceding temperature write. The limit does not govern these writes:

- The write that starts Preview and other application refreshes, which make Windows apply a temperature even when its stored value already matches.
- The first write of each transition, which turns on the native preview flag.

The check fails if the Preview makes no governed write.

The captures are saved as `preview-motion-blocked.png` and `preview-motion-one-hz.png` in the run directory. Their sampling rate depends on screen capture and harness overhead. They establish visible movement between native calls, not the monitor's presentation rate or frame-time distribution.

The same recipe checks the Preview bar, phase ring, and dot color while a simulated native call is blocked. The phase ring shows the elapsed fraction of the current scheduled transition, using the playback clock during Preview. It captures intermediate fill lengths, arc lengths, and RGB colors for 900 ms and reads the native progress controls' accessible ranges. The navigation ring and its accessible percentage must keep advancing on the Settings page; minimizing settings must stop every progress animation. Stop must restore editing before the native call is released. The captures are saved as `preview-progress-bar.png`, `preview-progress-ring.png`, and `preview-progress-color.png` in the run directory.

Run `just measure graph --completion-only` for the one-second bar completion check, or add `10` to check the default ten-second duration. Both sample the bar's rendered pixels while native output remains blocked. They reject jumps larger than elapsed-time interpolation permits, allowing 16 ms for presentation timing and two pixels for rounding. They require full width and an accessible value of 100% with editing still locked, first observed 50–120 ms before the actual deadline. This sampling tolerance checks the intended 100 ms full-width interval; it does not change playback. Both check editing unlock and bar removal at completion. Both then start another Preview and capture the graph's time line and dot until its deadline. Over the longest captured interval in which the graph shows one day's view, the time line's least-squares speed must equal the graph's width divided by the Preview duration. The allowed difference is the speed error that 16 ms of presentation timing and two pixels of rounding produce over that interval, so the ten-second case detects smaller timing errors. The speed check assumes 24-hour days, so it fails within about a day of a clock change in the system time zone. The one-second case also checks another Preview, Stop, page exit, minimize, and close. In the run directory, `completion-<seconds>s-samples.tsv` has the bar samples with separate capture-start, capture-end, and accessibility-read timestamps, and `completion-<seconds>s-marker.tsv` has each captured time-line position in pixels with its seconds since Preview selection.

The resume check sets the Preview length to 60 seconds on the Transitions page, starts Preview, and sends a synthetic resume notification without a preceding suspend notification. Editing must become available within the harness's 20-second timeout, before playback could finish naturally. A Sleep-temperature edit then must update the graph while a manual-suppression output operation remains blocked. This check does not put Windows to sleep or verify hardware resume delivery.

The tool prints the processor, logical processor count, Windows build, primary display mode, settings DPI, build profile, source revision, and individual results. Uncommitted source changes are included in the build.

The application's `graph-measurement` feature, which the harness feature of the same name enables, adds the simulated backend, controlled solar and native failures, and rendering instrumentation. Its graph-latency subscription runs a test callback on each XAML frame while settings is open; the activity counters exclude that callback. Ordinary application builds exclude these hooks. `just check` compiles the feature but does not launch this interactive run.

## Code layout

- `src/main.rs` parses `<group> <scenario>`, lists scenarios, starts the run directory, and writes its results.
- `src/accept/`, `src/capture/`, and `src/measure/` have one module per scenario. Shared steps of a scenario stay in its module; for example, the settings scenario's helpers in `accept/settings.rs` also serve other scenarios.
- `src/support/` has the shared launch, cleanup, and wait helpers (`app.rs`), UI Automation access (`automation.rs`), screen capture (`capture.rs`), window sizing (`responsive.rs`), the tray (`tray.rs`), environment reports (`environment.rs`), reading Circadia's log records (`log.rs`), and the run directory (`run.rs`).

The `graph-measurement` and `output-measurement` features enable the application features of the same names. The `self-contained` feature stages the bundled Windows App SDK runtime and embeds its deployment manifest in the harness executable, which scenarios that run the application inside the harness process need; the application crate's build script embeds that manifest only in `circadia.exe`. A scenario reports the required feature when the harness was built without it.

## Unsafe code

The harness forbids `unsafe` code. It captures screen pixels with `xcap` and launches shortcuts and opens processes with `winsafe`. It sends lifecycle and close messages and reads process and thread records through [circadia-winsafe](../circadia-winsafe/README.md), because no maintained crate provides those operations through a safe API; that crate's README lists its `unsafe` sites.

## Research and limitations

The [Reactor research](../docs/research/windows-reactor-ui.md#responsive-layout-and-native-control-identity) describes responsive layout and control identity. [Resource and rendering research](../docs/research/resource-measurement.md) records CPU, memory, graph latency, Preview pixels, and native output timing. [Location](../docs/research/background-location.md) and [startup registration](../docs/research/sign-in-startup.md) have separate evidence and limitations.

Screen captures are clipped to the monitor that contains the captured window's center, so a menu or shadow that extends past the screen edge is cut at that edge. They use `xcap` 0.9.8's GDI backend, which calls `GetDIBits` while the bitmap is still selected into a memory device context; the [GetDIBits documentation](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getdibits) prohibits that. In a November 2026 comparison, its captures matched the earlier direct `GetDIBits` implementation pixel for pixel.

Synthetic lifecycle messages do not establish delivery during hardware power or session transitions. UI Automation and screen captures do not establish Narrator delivery or optical Night light behavior. Clean-machine deployment and higher display scales need their own validation.
