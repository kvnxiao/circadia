---
date: 2026-12-27
questions:
  - Which published windows-rs and Reactor versions support Circadia's settings and tray requirements?
  - Can Rust code draw and edit a temperature curve with native WinUI 3 controls?
  - Which capabilities need application code, native integration, or later Reactor releases?
  - How closely can Reactor match the native Windows 11 Settings appearance?
  - Can the graph support point insertion, reanchoring (changing the reference time that a point's signed offset is measured from), 10 K point increments, and a temperature background?
  - Which Reactor behavior at the current reference pin affects Circadia, how does its failure policy end the process, and when do its text inputs report edits?
  - Can code outside a Reactor component run a short timer on the UI thread?
observed-in:
  - Windowless Reactor application probe with Win32 timers attached to the UI thread instead of a window, windows-rs dedbc8b, on Windows 11 build 26300.9974, x86_64, on 2026-11-19
  - microsoft/windows-rs master bdb5914a4559a06d74c2a9728ed40c5b758fb91a (committed 2026-12-27); source inspection, regenerated Circadia composition bindings, and automated workspace checks on Windows 11 build 26300.10251, x86_64, Rust 1.100.0, on 2026-12-27
  - GitHub pull requests microsoft/windows-rs 5559, 5560, 5564, 5586, 5605, and 5607, and issues 4923, 4976, 5137, 5403, and 5404, retrieved 2026-12-27
  - microsoft/windows-rs master 446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1 (committed 2026-12-07); source inspection, regenerated Circadia composition bindings, the Explorer recovery desktop check with live Night light and win-nightlight-lib and win-nightlight-watch 0.5.0, and graph desktop checks with a simulated Night light backend on Windows 11 build 26300.9974, x86_64, Rust 1.100.0, on 2026-12-07
  - GitHub pull requests microsoft/windows-rs 5433, 5435, 5456, 5461, 5463, 5484, 5503, and 5505, and issue 5323, retrieved 2026-12-07
  - microsoft/windows-rs master dedbc8b2efb869cca8bd7e3635668c273a304c8e (committed 2026-11-16); source inspection on 2026-11-16
  - windows-rs runtime type name probes at 27abacf, c0297e5, dca9053, and f37e2f9, and the settings startup failure in a graph desktop check at f37e2f9, on Windows 11 build 26300.9711, x86_64, Rust 1.100.0, on 2026-11-14
  - GitHub pull requests microsoft/windows-rs 5362 and 5397 retrieved 2026-11-16
  - microsoft/windows-rs master 27abacf80e4d3e60de129d32c559b618faeb1fec (committed 2026-11-05); source inspection on 2026-11-05
  - Circadia 0.1.0 log built with windows-rs 73c74c0 on Windows 11 build 26300, panic record of 2026-11-05
  - microsoft/windows-rs master 73c74c0d79282e1295af1856e6c8987c51b7ccdd (committed 2026-11-01); automated checks of both Reactor probes and the graph/lifecycle probe's UI Automation smoke test on 2026-11-02
  - microsoft/windows-rs master 3b6bea553787d9419b3fdd29e2c5436666d7325b (retrieved 2026-10-29); Circadia responsive-layout desktop checks on Windows 11 build 26300.9711 at 100% scaling, 2026-10-29
  - microsoft/windows-rs master 0496ec19116f1dac690daf31fcb96769118d9bac (committed 2026-10-24); UI Automation observations from desktop checks of Circadia and both Reactor probes on Windows 11 build 26300.9711 at 100% scaling, 2026-10-24 and 2026-10-27
  - microsoft/windows-rs master ebc5a99d08be3f23cef4d428661357fad3d1c0db (committed 2026-10-23); source inspection and a cargo doc build
  - Circadia 4672d42 source, tray tooltip and desktop-event delivery
  - Circadia 64a2c95 source, controller cleanup and panic-hook feasibility
  - Circadia 709224c source, startup order, panic hook, and tooltip-limit test
  - Circadia 70a8778 resize comparison with and without WS_EX_COMPOSITED on Windows 11 build 26300.9711 at 100% scaling, 2026-10-31; WinUI issue 5148 and Windows App SDK release notes retrieved 2026-10-31
  - windows 0.62.2 from the Cargo registry, checked 2026-10-16
  - windows-reactor and windows-reactor-setup 0.100.0, source revision a57cc321bfdbac6bb98c488ba49f399da8fcb98a, checked 2026-10-16
  - microsoft/microsoft-ui-xaml controls/dev/NumberBox/NumberBox.cpp at 2b337b4b13f39dd6071da66dcffe4b3ae4ff4e86
  - Panic-hook probe with Rust 1.99.0, x86_64-pc-windows-msvc, 2026-10-23
  - GitHub issue states for microsoft/windows-rs retrieved 2026-11-05
  - Microsoft Learn TextBox.TextChanged and TitleBarHeightOption pages retrieved 2026-10-23; Windows App SDK file picker page retrieved 2026-10-16
recheck-when: Each bump of the reference windows-rs commit, and when Microsoft publishes a Reactor release without preview status.
---

# Windows Reactor support for Circadia's UI

The inspected Git versions of Reactor support an application-owned tray icon and settings windows that can close and reopen without ending the process. Published 0.100.0 ends its window runner when the last window closes. Earlier Git revisions also declared 0.100.0, so a 0.100.0 manifest version does not distinguish the published crate from development source.

Circadia's reference pin is `bdb5914a4559a06d74c2a9728ed40c5b758fb91a`, with Windows App SDK runtime 2.6.4. Desktop observations below apply to their stated revisions on Windows 11 build 26300; the frontmatter records each run's full build number. The [compatibility assessment](windows-compatibility.md) supports an intended build 22000 floor; execution on that minimum is unverified.

An experimental probe tested Reactor graph editing with fixed Sunrise 06:00, Sunset 18:00, and Wake 07:00 fixtures and arbitrary point editing. Its scope is controls and pointer behavior. Circadia's generated schedule, automatic saving, and Preview require application checks. Preview plays the daily schedule through Night light and animates its graph. [Settings design support](settings-design-support.md) covers the settings window design, segmented time entry, composition drawing, and finite animations. The [spec](../specs/SPEC.md) defines product behavior.

## Versions and evidence boundaries

### Reference pin `bdb5914`

**Source inspection of windows-rs `bdb5914` and Circadia call sites:** the [111-commit comparison](https://github.com/microsoft/windows-rs/compare/446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1...bdb5914a4559a06d74c2a9728ed40c5b758fb91a) includes these compatibility changes:

- Reactor derives event and window-property names from WinUI metadata ([PR #5560](https://github.com/microsoft/windows-rs/pull/5560)). `NavigationView::on_selection_changed` reports the selected item's tag, and Circadia's settings window uses it for page navigation. The same rule names event callbacks on `DatePicker`, `Image`, `ListBox`, `SelectorBar`, `TabView`, and `TimePicker`, and the `WindowVisuals` setters `is_always_on_top`, `is_maximizable`, and `is_minimizable`. Circadia does not call them.
- Reactor skips a property value that WinUI rejects as an invalid argument, unless the property is controlled, which means that Reactor reports user edits of it back to the application. [Failure policy](#failure-policy) describes the effect on Circadia.
- `InfoBar::action_button` places one button inside the banner ([PR #5564](https://github.com/microsoft/windows-rs/pull/5564)). [Settings design support](settings-design-support.md#support-for-each-design-element) compares it with Circadia's banner actions.
- `windows-registry` reads a value of up to 512 bytes with one query and reads a larger value again with a buffer of the reported size ([PR #5605](https://github.com/microsoft/windows-rs/pull/5605)). `win-nightlight-lib` uses this crate through Circadia's `[patch.crates-io]` entry.
- `VARIANT` and `PROPVARIANT` in the `windows` crate do not free their contents when dropped ([PR #5586](https://github.com/microsoft/windows-rs/pull/5586)). Circadia does not use either type.
- `windows-bindgen` 0.104.0 implements `ComposableInterface` for composable classes and their interfaces ([PR #5607](https://github.com/microsoft/windows-rs/pull/5607)). Circadia's regenerated composition bindings differ from those generated at `446e9e3` only by six of these implementations, with the same [API list](../../circadia-bindings/api.txt).
- The repository contains `windows-ui`, an experimental library that draws its own controls instead of hosting WinUI. The [contributor instructions](https://github.com/microsoft/windows-rs/blob/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/.github/copilot-instructions.md) state that Reactor remains maintained. Circadia does not depend on `windows-ui`.
- `windows-reactor`, `windows-canvas`, the setup helper, `windows`, and `windows-sys` declare 0.101.0, as they do at `446e9e3`, so the commit hash, not the package version, identifies the pin. The setup helper stages Windows App SDK runtime 2.6.4 and WebView2 1.0.4078.44.

**Automated checks at `bdb5914`:** every check in `just check` passes, including workspace and release-mode tests, Clippy, documentation, dependency checks, and composition-binding freshness. `just check-msrv` passes with Rust 1.95. Cargo audit reports four warnings that do not fail the check: the `basic-toml` crate is unmaintained, and version 1.0.229 of `serde`, `serde_core`, and `serde_derive` is yanked.

**Not rechecked at `bdb5914`:**

- Every desktop check. The checks listed under [`446e9e3`](#findings-last-checked-at-446e9e3) are the latest runs of the Explorer recovery and graph scenarios.
- The two experimental Reactor probes, one for graph editing and application lifecycle and one for the settings design, and the graph/lifecycle probe's UI Automation smoke test. They last passed at `73c74c0`. The smoke test verified native controls, curve validation, and that the tray process kept running after the graph window closed.
- The rendered size and sharpness of app icons in Circadia's settings window.

Desktop results and API findings below remain limited to their labeled revisions unless explicitly rechecked at this pin. Clean-machine deployment, hardware suspend/resume, repeated Explorer restarts while the tray tooltip changes, and the screen color that Night light actually produces require separate validation.

### Findings last checked at `446e9e3`

**Source inspection of windows-rs `446e9e3` and Circadia call sites:** the [120-commit comparison](https://github.com/microsoft/windows-rs/compare/dedbc8b2efb869cca8bd7e3635668c273a304c8e...446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1) includes these compatibility changes:

- The `windows` and `windows-sys` crates are generated from the metadata of `windows` 0.62.2 and `windows-sys` 0.61.2 ([PR #5505](https://github.com/microsoft/windows-rs/pull/5505)). Each Win32 namespace module, such as `Win32::UI::WindowsAndMessaging`, compiles only when the Cargo feature with the matching name, such as `Win32_UI_WindowsAndMessaging`, is enabled. Window-message, Win32 error, and locale constants are `u32`, and event-log and power-notification handles are `isize`. Circadia's wrappers convert a Win32 error constant to `i32` where they compare it with the code that `std::io::Error` stores.
- `windows-bindgen` 0.103.0 generates flat, minimal bindings by default ([PR #5461](https://github.com/microsoft/windows-rs/pull/5461), [PR #5463](https://github.com/microsoft/windows-rs/pull/5463)). A filter that names a class without a member list selects every member of the class. The generator then requires the metadata of every type those members reference. **Observed while regenerating Circadia's bindings:** selecting all of `Microsoft.UI.Xaml.Application` fails without the Windows App SDK resources metadata, with "type not found: Microsoft.Windows.ApplicationModel.Resources.IResourceManager". Circadia's [API list](../../circadia-bindings/api.txt) names a class either with an empty member list, such as `CompositionObject::{}`, or with only the static members that Circadia calls, such as `Application::{Current}`. Separate interface entries, such as `ICompositor::{...}`, select the interface methods Circadia calls. The bindings therefore need only the `Microsoft.UI`, `Microsoft.UI.Xaml`, `Microsoft.Graphics`, and `Windows` metadata, and they define the same public items as the bindings generated at `dedbc8b`.
- Generated struct and enum bindings define `RuntimeType::NAME`, the fully qualified WinRT type name ([PR #5397](https://github.com/microsoft/windows-rs/pull/5397)). Reactor's native bindings define names such as `Microsoft.UI.Xaml.CornerRadius`, and Circadia's composition bindings define `Windows.UI.Color` and `Microsoft.UI.Composition.CompositionStrokeCap`.
- `ViewContext` has no lifetime parameter ([PR #5456](https://github.com/microsoft/windows-rs/pull/5456)). The backdrop enum is `SystemBackdrop`, which `WindowVisuals::backdrop` and the `SystemBackdropElement` declaration accept ([PR #5484](https://github.com/microsoft/windows-rs/pull/5484)).
- COM implementations require `Send + Sync` ([PR #5503](https://github.com/microsoft/windows-rs/pull/5503)). Circadia's only COM implementation, an `IAsyncInfo` cancellation fixture in circadia-winsafe's test support, satisfies that bound.
- A refused tooltip or image update on an existing notification icon does not end the process. [Failure policy](#failure-policy) describes the retry.
- Reactor declarations that Circadia does not use include `ScrollView` observation and anchoring, `Border` double-tap and pointer cursor, `DropDownButton` flyouts, `TextBox` appearance, `Button` padding, and window maximization control.

**Desktop checks at `446e9e3`:**

- `just accept explorer` passes with `win-nightlight-lib` and `win-nightlight-watch` 0.5.0. It runs the lifecycle checks with live Night light, then restarts Explorer once. After the restart, the check verifies one usable tray icon, the tray menu's translated labels, settings activation from the tray, and reapplication of the current Night light temperature, all in the original Circadia process.
- `just measure graph` and its Preview completion check, `just measure graph --completion-only`, pass. Across 15 samples of the time from a temperature edit to the next graph rendering, the largest is 21.211 ms. Together they cover the Wake/Bedtime-only graph after a solar calculation failure and its recovery, Preview motion and progress, resume, Preview completion, Stop, page exit, minimize, and close. Both scenarios open the settings window, including its `TitleBar`, but do not test dragging the window. They use a simulated Night light backend and do not change Night light.

### Findings last checked at `dedbc8b`

**Source inspection of windows-rs `dedbc8b` and Circadia call sites:** the [57-commit comparison](https://github.com/microsoft/windows-rs/compare/27abacf80e4d3e60de129d32c559b618faeb1fec...dedbc8b2efb869cca8bd7e3635668c273a304c8e) includes these compatibility changes:

- Generated delegate constructors and event wrappers require `Send + Sync` captures. Circadia's callbacks for location-request completion and progress rendering satisfy that bound.
- `Rect` is defined by `windows-numerics` and remains re-exported by `windows-canvas`. Canvas no longer re-exports text types; Circadia does not import those types. Its graph uses the Canvas functions that draw into a composition visual, which did not change.
- An animated Canvas receives its Direct3D device through `device_factory` instead of `animated_with_device`. Circadia draws through a composition surface and does not call the removed constructor. The new frame-submission and pointer-routing APIs are not needed for its graph, which has no point editing.
- Reactor permits a component to return another component as its root view without panicking. It also fixes two defects: callbacks triggered by its own property writes, and a crash when a list row whose native control already exists changes control type. Declaration expansion uses copy-on-write to reduce copying. These changes affect framework behavior; they do not establish a measured Circadia performance improvement.
- Reactor no longer has a `test` feature, so applications cannot use its test helpers for per-frame and timer callbacks. Circadia's `graph-measurement` feature subscribes to the XAML `CompositionTarget.Rendering` event through its generated composition bindings, as Preview's progress bar does.
- A component's message queue has no fixed capacity, and a send fails only after the host closes. `ComponentTask::is_rejected` and `ComponentTimer::is_rejected` are removed; Circadia does not call them.
- WinUI theme transitions on panel children replace the per-control `exit_fade` and `exit_transition` declarations. Circadia does not declare exit transitions.
- Canvas propagates drawing-completion errors through render targets and swap chains. Changes to `windows-core` and `windows-future` repair COM ownership, delegate capture, and async-waker lifetime problems.
- When the setup helper stages runtime files for a custom Cargo profile, such as Circadia's `testrelease`, it finds that profile's output directory.

**Runtime type name probes at `27abacf`, `c0297e5`, `dca9053`, and `f37e2f9`:** revisions from `dca9053` ([PR #5362](https://github.com/microsoft/windows-rs/pull/5362)) through `f37e2f9` do not define `RuntimeType::NAME` for structs and enums. They report a struct or enum boxed in a WinRT `IReference` object as ``Windows.Foundation.IReference`1<>`` through `IPropertyValue`. At `f37e2f9`, WinUI rejects that name with `HRESULT 0x80000011`, "Typename has an invalid format". Reactor then panics at `native/winui/adapter.rs:118` while applying native UI properties, and Circadia's settings startup aborts with exit code `0xC0000409`. A pin in that range is incompatible with Circadia's settings window.
### Findings last checked at `27abacf`

**Source inspection of windows-rs `27abacf`:**

- `ComponentContext` has a lifetime parameter and an `input` accessor that returns the input passed to the current `create`, `input_changed`, or `update` call. Circadia writes `ComponentContext<'_, Self>` because the workspace warns on elided lifetimes in paths.
- `TitleBar` turns on WinUI's `AutoRefreshDragRegions` when it attaches, so its drag regions follow content updates. Circadia's settings window declares a `TitleBar`.
- A bitmap loaded from bytes decodes once its control is live, at the control's rendered size, and each image source serves one control at a time. Circadia shows app icons from PNG bytes.
- Generated Win32 buffer parameters take a pointer and a count, and generated Win32 COM implementation traits return `HRESULT`.

### Window resizing and tray menu animation

Source inspection and issue checks establish these limits:

- A supplied recording shows solid black strips inside Circadia's window during interactive resizing. This is consistent with [WinUI resize issue 5148](https://github.com/microsoft/microsoft-ui-xaml/issues/5148), which remains open, but the recording alone does not establish the cause. A Microsoft contributor explains that WinUI 3's in-process compositor does not synchronize window resizing in the same way as UWP's system compositor.
- The [Windows App SDK release notes](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/release-notes/windows-app-sdk-2-0?pivots=stable) identify 2.6.4 as the current stable release. Circadia already bundles it. Its compositor fixes do not establish that ordinary WinUI windows have synchronized resizing. The [CompositionEngine API](https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/winrt/microsoft.ui.composition.compositionengine) remains an unstable Limited Access Feature. Circadia does not opt into it or use private resize-synchronization APIs.
- Reactor's `Menu` declaration exposes items and the click callback. Its transient menu host creates a WinUI `MenuFlyout` and uses the default opening animation. WinUI's public [AreOpenCloseAnimationsEnabled property](https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/winrt/microsoft.ui.xaml.controls.primitives.flyoutbase.areopencloseanimationsenabled) can disable opening and closing animations; it does not set their duration. Reactor at `27abacf` does not expose that property for application menus. An application-specific animation toggle requires a Reactor API extension. Circadia does not change system-wide animation preferences.

Recheck these limits when Reactor adds menu animation controls or Microsoft documents general availability of synchronized WinUI resizing.

#### Resize workaround assessment

**Measured with Circadia at `70a8778` on Windows 11 build 26300.9711 at 100% scaling:** Circadia was compared with and without `WS_EX_COMPOSITED`. An isolated configuration kept Night light management and automatic updates off. Each run dragged the right edge through four expansion/contraction cycles between approximately 1000 and 1600 physical pixels, with the style applied before the drag and restored afterward. Both recordings show black strips during resizing. This test does not establish faster repainting of newly exposed window area, and it does not test the background-erasure handler or delayed layout update that a comment in issue 5148 pairs with the style. Screen recording dropped frames, so it is evidence of visible artifacts rather than a frame-timing benchmark. The scratch harness and recordings remain local.

Comments in issue 5148 suggest these workarounds, which apply to Reactor differently:

- [`WS_EX_COMPOSITED`](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles) changes descendant painting order and double buffering. The tested style alone did not remove Circadia's artifacts, so it is not enabled in the application.
- Handling [`WM_ERASEBKGND`](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-erasebkgnd) with a matching solid fill can conceal exposed background. It does not synchronize XAML rendering, and one solid color cannot reproduce Circadia's Mica backdrop and separate content surface. Returning success without painting also does not establish that newly exposed pixels are ready.
- A `DwmFlush` example in the issue owns its swap chain, draws during `WM_SIZE`, and flushes after presenting. Reactor's WinUI window owns rendering and presentation; adding a flush to Circadia's size callback would not reproduce that ordering. The example's author reports remaining flicker.
- Another example in the issue obtains a UWP `CoreWindow` and an `InteropCompositor` through an extra XAML island, then uses private synchronization APIs. It is not a verified WinUI 3/Reactor integration and is not adopted. The supported direction to recheck is general availability of the `CompositionEngine` API, which Microsoft documents as a Limited Access Feature.

### Published crates and development source

| Package or source | Observed version | Implication |
| :-- | :-- | :-- |
| `windows` | 0.62.2, latest returned by `cargo info windows` | General Windows API bindings. This is not a complete WinUI 3 widget library. |
| `windows-reactor` | 0.100.0, latest returned by `cargo info windows-reactor` | Published Component/View API; minimum Rust 1.95; MIT OR Apache-2.0. |
| `windows-reactor-setup` | 0.100.0 | Optional build helper for self-contained deployment; stages Windows App SDK runtime 2.4.0. |
| `windows-canvas` | 0.100.0 | Optional Direct2D drawing with a Reactor integration feature. The native XAML Canvas/Line probe does not need it. |

The published package's `.cargo_vcs_info.json` identifies release source `a57cc321bfdbac6bb98c488ba49f399da8fcb98a`. Spec approval and production integration remain separate from the recorded probe results.

In the inspected published versions, `windows` depends on `windows-core` 0.62.2 and Reactor depends on 0.100.0. Both compile in the same program, but their Rust COM wrappers, strings, and error types are distinct. Circadia declares the Git versions together so its own COM bindings share one core version. A published dependency built on `windows-core` 0.62 can still require separate raw Win32 bindings.

Source inspection establishes API availability. Compilation establishes that the selected calls type-check together. Native execution establishes only the interactions exercised on the recorded machine. None establishes optical Night light behavior.

## Tracking policy

The application uses one explicit Git pin while Reactor is in preview. [Dependency update instructions](../../DEVELOPMENT.md#updating-reactor) define when to update it and which checks to run. A finding that was not rechecked at the current pin names the latest revision where it was observed.

## API gaps

**Source inspection of windows-rs `27abacf`:** the generated API has no programmatic Flyout closure, no automation name for list items (`DataItem`), and no window-minimized event. The [time-picker evidence](settings-design-support.md#time-picker-flyout) explains the tested alternatives. Reactor tracks native child order during reconciliation, but repeated interactive rows need stable application keys to keep their native controls.

## UI-thread timers for code outside Reactor components

**Source inspection of windows-rs `dedbc8b`:** Reactor's public timer, `ComponentContext::set_timeout`, delivers a message to a component (a type that implements Reactor's `Component` trait, owns UI state, and receives messages) through a WinUI `DispatcherQueueTimer`. Code that runs outside a component, such as a callback that Windows calls for an event registered with `SetWinEventHook`, has no Reactor timer to call.

**Probe with windows-rs `dedbc8b` on Windows 11 build 26300.9974:** A Reactor application without windows armed two 100 ms Win32 thread timers (`SetTimer` without a window and with a timer procedure) from its `create` callback, and cancelled the first one with `KillTimer`. In three runs, the WinUI message loop that `App::run_application` starts ran the second timer's procedure 139 to 145 ms after it was armed, and never ran the cancelled timer's procedure. The probe armed the timers during application startup, so the measured delay also includes startup work on the same thread; the timer's own delay was at most that long.

**Inference:** Code outside a Reactor component can schedule a short delay on the UI thread with a Win32 timer that has no window, because the WinUI message loop runs its timer procedure and does not run it after `KillTimer`.

## Failure policy

**Observed in windows-rs `27abacf`:** the repository's [contributor instructions](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/.github/copilot-instructions.md#L178) set Reactor's failure policy:

- A contract violation, such as a duplicate window, icon, or menu key, panics.
- An internal bug panics.
- An unexpected native failure panics. Reactor does not roll back or poison state. The invalid-argument exception below applies to property writes.
- Startup through the `App::run_*` entry points returns a `Result`.
- The completion callback for an explicit operation, such as a focus request, receives an error value.
- Work that a shutting-down dispatcher rejects is dropped.

**Source inspection of windows-rs `bdb5914`:** when WinUI rejects a dependency-property value with `E_INVALIDARG`, such as a negative width, Reactor writes a message to standard error, skips the value, and continues ([PR #5559](https://github.com/microsoft/windows-rs/pull/5559)). A rejected write to a controlled property, whose edits Reactor reports back to the application, still panics, as does any other failure of a property write. When Circadia runs without a console, the message is discarded, so Circadia's log does not record a skipped value.

**Source inspection of windows-rs `bdb5914`:** the native application layer drops notification-icon events beyond its queue capacity.

**Observed in windows-rs `27abacf`:** Reactor runs reconciliation, rendering, and event dispatch on the UI thread inside COM delegate `Invoke` functions declared `unsafe extern "system"`, WinUI event handlers, and the `windows-window` [window procedure](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/window/src/window.rs#L433), which states that handlers run without `catch_unwind` so that a panic aborts at that boundary intentionally. The Reactor library outside its test support has no `catch_unwind`, `set_hook`, or thread creation. A panic therefore never unwinds back through Circadia's `Drop` implementations. Declaration-builder assertions, such as the one requiring finite `Line` coordinates, run inside Circadia's `view` and also abort.

Panic sites that Circadia can reach in windows-rs `bdb5914`, from the [application declarations](https://github.com/microsoft/windows-rs/blob/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor/src/application.rs#L124), the [menu key validation](https://github.com/microsoft/windows-rs/blob/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor/src/ir.rs#L220), the [native application layer](https://github.com/microsoft/windows-rs/blob/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor/src/native/app/application.rs#L181), and the [notification icon](https://github.com/microsoft/windows-rs/blob/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor/src/native/notifyicon/mod.rs):

- Duplicate window, icon, or menu keys, and `show_window` with an undeclared key.
- A tooltip of 128 or more UTF-16 code units, or one with a NUL character.
- A missing or unloadable `.ico` file.
- A failed `Shell_NotifyIconW` call when the first render adds the icon, or when Reactor adds it again after `TaskbarCreated`.
- A native failure while opening or activating a settings window, or while creating, showing, or hiding the tray menu host.

**Source inspection of windows-rs `bdb5914`:** when `Shell_NotifyIconW` refuses to change the tooltip or image of an existing icon, Reactor keeps the tooltip or image that the Shell last accepted and writes a message to standard error ([PR #5433](https://github.com/microsoft/windows-rs/pull/5433), [PR #5435](https://github.com/microsoft/windows-rs/pull/5435)). A refusal does not schedule a render. Reactor applies the declared tooltip or image again on the next application render, which follows each batch of application messages. [Issue #5404](https://github.com/microsoft/windows-rs/issues/5404), which remains open, tracks Shell failures for notification icons. A maintainer comment there describes refusals during initial registration and during recovery after `TaskbarCreated` as work separate from the tooltip and image fixes.

**Source inspection of Circadia `4672d42`, with inference:** Circadia's tooltip is "Circadia: " followed by the first line of its status summary, so the tooltip changes whenever that line changes. Circadia's hidden window delivers state changes from its background workers, resume, and `TaskbarCreated` to the application as messages, so the next such message retries a refused tooltip. Circadia's executable uses the Windows subsystem, so it has no console. When Explorer or sign-in startup launches it without inherited standard handles, Reactor's standard-error message is discarded. Circadia's log does not record a refusal in any launch.

**Observed in a Circadia 0.1.0 log built with windows-rs `73c74c0` on build 26300:** the Shell refused a tooltip update after a suspend. The run recorded a suspend and then a panic at Reactor's `native/app/application.rs:202`, the `unwrap` of the `NotifyIcon::set_tooltip` result, with `E_FAIL` and the message "failed to update notification-area icon". The log has no resume record between the suspend and the panic. The next launch, two minutes later, added its icon normally. `Shell_NotifyIconW` reports failure only as `FALSE`, and Reactor at that revision reported every such failure as `E_FAIL`, so the log does not identify the cause.

**Source inspection of windows-rs `27abacf` and Circadia `709224c`:** Reactor's application host calls the application's `create` before the first `render`. Circadia's `create` queues a start message instead of starting the controller, so the controller starts after the first render adds the tray icon, and a startup icon failure cannot follow Night light writes.

**Probe with Rust 1.99.0:** a probe program, run outside the repository, installed a panic hook and then panicked inside an `extern "system"` function on a thread named `ui`. The hook ran on the panicking thread, signalled a separate thread, and waited; the other thread completed a 300 ms task and replied. The hook then ran a second time with the message "panic in a function that cannot unwind", and the process ended with exit code `0xC0000409`. Code after the panicking call did not run. The same sequence occurred with `panic = "abort"`. **Observed in the Rust 1.99.0 standard library source:** on x86-64 Windows, the abort executes `__fastfail` with `FAST_FAIL_FATAL_APP_EXIT`, which bypasses exception filters, `atexit` handlers, and destructors. The panic hook is therefore the only in-process code that runs after a Reactor panic. The probe used a plain `extern "system"` function rather than a WinUI callback; the abort comes from Rust's non-unwinding ABI, so the same rule applies, but a panic inside Circadia's own Reactor process has not been observed.

**Observed in Circadia at `64a2c95`:** the controller thread owns the single Night light handle and runs exit cleanup when `request_exit` stops it; the UI thread reaches cleanup only through `Session::drop` or the session-end callback. `ControllerClient` is `Send + Sync + 'static`, so a process-wide panic hook can own a clone of it. While the UI thread's hook runs, the controller thread is still alive, so a hook that requests controller exit and waits a bounded time lets the controller perform its normal exit cleanup. That cleanup clears Night light's native preview flag, used to request temperature application during short transitions, and attempts to turn Night light off. This flag is separate from Circadia's schedule Preview; [Native Night light access](../specs/native-access.md#req-temperature-refresh--apply-temperatures-according-to-transition-duration) defines its use. This is inference from the probe and the code; Night light writes from the hook path have not been tested.

| Handling option | What it guarantees | Cost and limits |
| :-- | :-- | :-- |
| Accept the risk and document it | Nothing beyond the current behavior. | A Reactor native failure leaves Night light at the last written temperature until the user changes it or Circadia runs again. |
| Panic hook that requests controller exit and waits a bounded time (Circadia `709224c` installs one) | A best-effort preview cleanup and off request for panics on any thread other than the controller. | Must skip waiting on the controller thread, avoid UI-thread state, tolerate a second call, and chain to the previous hook. Does not cover a controller-thread panic, stack overflow, an external `__fastfail`, forced termination, or a native call that outlasts the wait. |
| Remove reachable panic paths in Circadia (Circadia `709224c` has a tooltip-limit unit test and starts the controller after the tray icon exists) | Declaration panics become test failures, and a tray-icon failure at startup occurs before any Night light write. | Shell failures during icon registration and after `TaskbarCreated`, and native menu failures, stay possible. |
| Upstream request | Reactor retries a refused tooltip or image update on an existing icon; registration and `TaskbarCreated` refusals remain open in [issue #5404](https://github.com/microsoft/windows-rs/issues/5404). | Reactor's fail-fast policy rejects rollback and error propagation in general. |
| Watchdog process or service | Not applicable. | Excluded by the spec's non-goals. |

The [panic-cleanup contract](../specs/control.md#req-panic-cleanup--turn-night-light-off-after-an-internal-error) uses bounded controller cleanup before process termination. It does not guarantee cleanup after a controller-thread panic, stack overflow, forced termination, or a native call that exceeds the wait. [Crash logging](crash-logging.md) records complementary crash evidence.

## Text input events

**Observed in windows-rs at `ebc5a99`:** [schema](https://github.com/microsoft/windows-rs/blob/ebc5a99d08be3f23cef4d428661357fad3d1c0db/crates/tools/reactor/src/schema.toml#L196) declares `TextBox` text with `controlled = "TextChanged"` and `feedback = "deferred_exact"`: after Reactor writes declared text, it suppresses `TextChanged` echoes equal to the written value and delivers the first different text. If the next render keeps the previous declared text, Reactor writes it back, which rejects the edit. A rewrite keeps the caret and selection at the same indexes, clamped to the new text. Reactor subscribes to `TextChanged`, which Microsoft documents as raised after the new text renders, so `on_text_changed` runs once per keystroke, paste, or deletion.

**Observed in WinUI `NumberBox.cpp` at `2b337b4`:** the inner text becomes `Value` only when one of these occurs:

- The control loses focus.
- The user releases Enter; presses Up, Down, Page Up, or Page Down; turns the mouse wheel; or clicks a spin button.
- The application changes `Text`.

`ValueChanged` fires only when the coerced value differs from the previous one; clearing the field produces NaN, which Reactor reports as `None`. Reactor's `NumberBox` exposes no text-change event, so a `NumberBox` value can be validated only on commit.

## Responsive layout and native control identity

**Measured at windows-rs `3b6bea5` on Windows 11 build 26300.9711 at 100% scaling:** Circadia passed navigation checks at client widths of 799 and 800 effective pixels, including overlay dismissal, page selection, and keyboard-focus restoration. Full scrolling captures covered 640×480, 700×600, and 800×600 client sizes and the initial 1200×1000 outer window. Additional window sizes reproduced the available work areas of 1280×720 and 1366×768 desktops; the actual monitor resolution stayed unchanged. Visual inspection and targeted recaptures verified complete action glyphs, aligned delete and lock icons, wrapping descriptions, sliders, transition labels, and dialogs. The [application harness instructions](../../circadia-harness/README.md) describe these checks.

`MaxWidth` alone did not give a slider a useful desired width inside a content-sized action group. A zero-height, 220 epx-wide sibling in the same Grid cell supplies that measurement while the slider stretches within the available width. The surrounding Grid reserves content-sized columns for the number field and unit. Captures verified a complete slider in the initial window and a shortened slider with a readable unit at 800 epx client width.

Keyed children preserved the native Add button and checkbox instances and their executable targets during recent-history reordering. Native checkbox focus still required an explicit focus request when its keyed row changed position. Apps selected through Browse remain in the dialog's Browse section when they also become recently focused apps; moving them to the Recent section would replace their native controls. The regression harness verifies actual fixture foreground activation before checking history; requesting focus alone did not establish that the fixture became foreground.

## UI Automation observations

**Observed at windows-rs `0496ec1`:** UI Automation reports these properties of Reactor and WinUI elements:

- A `Border`, `Grid`, or `StackPanel` appears in the UI Automation tree only when it has an accessible name; such an element is a Group. An automation identifier alone does not expose it, so a desktop check cannot find an unnamed row by its identifier. By inference, not tested with a screen reader, a live-region setting on such an element cannot announce changes either.
- Tab moves from a page's navigation item through the page's enabled controls in order and back to the navigation pane. A `NumberBox` is a Spinner whose focusable part is its inner text box, which has WinUI's identifier `InputBox` and a name made of the field's name and its range, such as "Daytime Minimum1200 Maximum6500".
- The open tray menu appears in two top-level windows of the process, `PopupHost` and `TransientMenuHost`, each with the same `MenuItem` elements. Their names are the item labels. The settings window adds a `System` menu item for its title bar.
- In the pseudo-locale, the text that Windows or WinUI supplies stays English: the title bar's Minimize, Maximize, and Close buttons, the `System` menu item, and the `Popup` window that hosts each open dialog. A time display's period, such as "AM", is a separate text element. Its value is the period of the clock time that the row's accessible name includes. WinUI's own names for parts of its controls also stay English: "Close" on an InfoBar's close button (identifier `CloseButton`), "Error icon", "Informational icon", and "Warning icon" on its icon (`StandardIcon`), "Vertical" on a scroll bar (`VerticalScrollBar`), and the "Minimum" and "Maximum" range text in a number box's name. An InfoBar's title and message (`Title`, `Message`) and a `ContentDialog`'s buttons (`PrimaryButton`, `CloseButton`) show Circadia's text under these WinUI identifiers.
- A text element's UI Automation bounding rectangle, and the line rectangles of its text pattern, end at the element's layout slot. A non-wrapping text block 120 effective pixels wide (Windows' scale-independent layout units) needed more space but reported a 120-pixel-wide rectangle from both at 100% scaling. Neither rectangle showed that its text was cut off. An element scrolled out of view reports an empty rectangle.

## Requirements and available controls

| Circadia requirement | Published 0.100.0 support | windows-rs `27abacf` and remaining work (probe results from `73c74c0`) |
| :-- | :-- | :-- |
| Archived point-editing model: add, select, edit, move, remove 1..N points | `Button`, `ComboBox`, `NumberBox`, child controls with stable identifiers, `Canvas`, `Line`, `Ellipse`, and `Border` pointer events | Application code must implement hit testing, coordinate conversion, point identity, validation, and persistence. No dedicated chart editor was found in either control surface. |
| REQ-evaluate-daily-curve: show the controller's linear curve | Native line segments can display evaluated points | Share validated Wake/Bedtime definitions and their dated instants, converted with Windows time-zone rules, with the graph. The current fixture graph does not verify this integration. |
| Wake and Bedtime clock editing | `TimePicker` emits selected-time changes but has no public selected-time setter | The inspected development schema also lacks that setter. Circadia uses segmented time entry; [settings design support](settings-design-support.md#time-picker-flyout) records its implementation constraints. |
| REQ-edit-executable-list: manual executable selection | List controls exist; `windows` exposes legacy picker and Shell dialog types. Published `WindowRef` lacks a public native handle accessor. | Development `ComponentContext::run_window` supplies a scoped `WindowHandle::as_raw`; the probe verifies a non-null handle. Neither surface supplies a complete file-picker service. The pinned probe verifies an owned Shell dialog, selection, and cancellation through safe `winsafe` APIs.  |
| Recent-app tray menu | No published first-class notification-icon application API found | Development `ApplicationView`, `NotifyIcon`, and `MenuItem` declarations with stable identifiers support replacing menu content; replacement closes an open menu. Application code implements the five-entry distinct-installation history with three tray candidates in most-recent-first order, retaining closed apps until displaced or exit. |
| REQ-on-demand-settings: controller survives settings closure | Published `App::run_component` ends with the last window | Development `Application` state and notification icons have independent window lifetimes. Closing settings drops its component; saved configuration and controller state must belong to the application. |
| REQ-single-instance: activate an existing process | No single-instance coordinator found | Development `show_window` opens or activates a window within one process. It does not provide the second-process detection or signaling required by the spec. |
| REQ-sign-in-start | Toggle control exists | Current-user startup registration and failure reporting need Windows integration. The probe toggle does not register startup. |
| Night light and configuration failures | Text, buttons, and `InfoBar` support status and errors | Text menu entries support concise control and suppression status. Settings can show detailed errors. A static icon does not itself communicate an error. |
| Keyboard and assistive technology | Native form controls, automation names and IDs, programmatic focus | Native controls do not make a custom plot accessible automatically. Retain a complete field-based editor; test Narrator, tab order, focus after insertion/removal, contrast, and scaling. **Source inspection of `446e9e3`:** every element has `automation_help_text`, `automation_full_description`, and `automation_live_setting`; Reactor raises `LiveRegionChanged` when the text of an existing live region changes, but not for a region that becomes live in the same update; and `ElementRef::request_notification` raises UI Automation notifications. [Settings design support](settings-design-support.md) records how settings announces messages that appear. |
| Temperature background and 10 K editing | Published `Brush` exposes theme and solid colors, but no gradient variant. Published 0.100.0 `NumberBox` lacks a public step-size setter. | The probe draws a sampled gradient with translucent rectangles. Temperature text entry has an explicit Apply action that rounds to 10 K, because the published API cannot configure NumberBox arrow increments. **Observed in `ebc5a99`:** `NumberBox::small_change` sets the spin and arrow step, so `small_change(10.0)` steps by 10 K. WinUI clamps a typed value to the range but does not round it to `SmallChange`, so the application still rounds committed values. It has no gradient `Brush`; `windows-canvas` provides gradients (see [Settings design support](settings-design-support.md)). |
| [REQ-event-driven-idle](../specs/SPEC.md#req-event-driven-idle--perform-background-work-only-when-needed) and [REQ-lean-background](../specs/application.md#req-lean-background--measure-the-single-processs-resource-use) | UI updates follow messages; background jobs are available | Do not use an animated drawing loop for a static graph. Measure before settings first opens, while it is open, and after it closes. A probe's memory snapshot is not conformance evidence. |

## Tray menu limits for commands and a manual-suppression countdown

**Observed in windows-rs `27abacf`:** the public `MenuItem` declaration has `Item` (key, label, enabled), `Separator`, and `Submenu` variants. It has no checked state, icon, bold default item, secondary text, or opening callback; `Menu` takes only its items and a click callback. The native builder creates `MenuFlyoutItem` for plain commands. Replacing menu content dismisses the open menu; changing only callbacks preserves it. The application interface has no menu-opening or menu-closing callback for refreshing the remaining manual-suppression time just when the menu opens. Invalid menu declarations and native failures while showing or hiding the menu panic; see [Failure policy](#failure-policy).

Tray labels that only offer to start or stop manual suppression, without a countdown, therefore fit the verified API. A live countdown in visible settings avoids periodically replacing and dismissing the tray menu. Native command activation, accessibility, and Explorer restart recovery still need application checks; source inspection does not establish them.

The maintainer tracks menu requests in open issue 5403. Issue 4923, which covers further menu item kinds including toggle items, and issue 5137, which covers accelerators, access keys, and, per the maintainer, icons, are closed, and their discussion continues in issue 5403. Issue 4976 is closed as a duplicate of issue 5137. At `bdb5914`, `MenuItem` has the same three variants.

Sources: [public menu declarations](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/reactor/src/declaration.rs#L762), [native menu items](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/reactor/src/native/transient_menu.rs#L287), and [application menu replacement](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/reactor/src/native/app/application.rs#L180).

## Native Windows Settings appearance

The selected visual direction is Windows 11 Fluent Design, with the Windows Settings app as the reference for Circadia's main window. Mica and Acrylic name materials within that design system, not complete widget themes.

| Surface | Material or controls | Application to Circadia |
| :-- | :-- | :-- |
| Main settings window | Mica | Use the user's system theme and a Mica backdrop behind settings content. Keep the root and title-bar background transparent where the material should remain visible. |
| Temporary flyouts and menus | Acrylic | Use native popup controls and their default treatments. A transient panel resembling Windows Quick Settings can use Acrylic; the Shell's exact rendering implementation is outside this research. |
| Settings sections | Themed cards and standard WinUI controls | Group related settings with native brushes, restrained borders, rounded corners, and consistent spacing. Mica alone does not reproduce the cards or layout. |
| Labels and headings | Default Windows typography | Retain the native Segoe UI Variable selection and language fallbacks; use regular body text and semibold headings. |
| Navigation and icons | Native navigation controls and Windows icons | The settings window lists its pages in a navigation pane; the [settings window design](../design/settings-window.md#navigation-pane) specifies the pane's layout. |

Microsoft recommends Mica for long-lived windows and settings. It derives a subtle, opaque tint from the wallpaper and system theme. Acrylic provides translucency for temporary surfaces. Mica Alt has stronger wallpaper tinting and is useful for tabbed window designs; ordinary Mica is the selected target here. These material distinctions follow [Microsoft's Mica guidance](https://learn.microsoft.com/en-us/windows/apps/design/style/mica) and [Acrylic guidance](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic).

Circadia's settings window uses the following configuration, which windows-rs `446e9e3` exposes. Published 0.100.0 has the same configuration with the backdrop enum named `WindowBackdrop`.

```rust
context.window_visuals(
    WindowVisuals::new()
        .theme(WindowTheme::System)
        .backdrop(SystemBackdrop::Mica),
);
```

Reactor's `ThemeBrush` has the same eight variants in published 0.100.0 and windows-rs `27abacf`: `Accent`, `AccentText`, `PrimaryText`, `SolidBackground`, `CardBackground`, `CardStroke`, `SystemCritical`, and `SystemCriticalBackground`. It has no secondary text, tertiary text, or divider brush. Use the theme brushes with native controls instead of copying dark-theme RGB values from a screenshot. **Observed in windows-rs `27abacf`:** `ViewContext::window_frame` creates a `TitleBar` with only a title, while a directly declared `TitleBar` accepts any `Icon` value through `icon` and a tall height through `preferred_height(WindowTitleBarHeight::Tall)`. Microsoft documents the tall option only as taller than the standard height based on system metrics. Match the remaining hierarchy and spacing through the layout controls; do not assume that selecting a backdrop creates a complete Settings-style page.

The MVP can use this styling now. Native launch tests exercise the Mica configuration but do not verify the visible material or fidelity to the Windows Settings visual target. Compare active and inactive windows, both system themes, and contrast themes before accepting the final design. Verify readable solid-color fallbacks when Windows disables transparency. Preserve default control feedback and animation preferences rather than adding custom movement to every edit. See Microsoft's [layering guidance](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/layering) and [typography guidance](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography).

## Sources

- [Published Reactor source at its package revision](https://github.com/microsoft/windows-rs/tree/a57cc321bfdbac6bb98c488ba49f399da8fcb98a/crates/libs/reactor): inspected Cargo package source, especially `src/app.rs`, `src/generated.rs`, `src/element.rs`, and `src/reference.rs`.
- [Reactor source at `27abacf`](https://github.com/microsoft/windows-rs/tree/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/reactor): inspected `public-api.txt`, `src/application.rs`, `src/declaration.rs`, `src/component/context.rs`, `src/native/app/application.rs`, `src/native/notifyicon/mod.rs`, `src/native/transient_menu.rs`, and `src/native/winui/`; the [setup helper](https://github.com/microsoft/windows-rs/tree/27abacf80e4d3e60de129d32c559b618faeb1fec/crates/libs/reactor-setup); and the [contributor instructions](https://github.com/microsoft/windows-rs/blob/27abacf80e4d3e60de129d32c559b618faeb1fec/.github/copilot-instructions.md).
- [Reactor source at `ebc5a99`](https://github.com/microsoft/windows-rs/tree/ebc5a99d08be3f23cef4d428661357fad3d1c0db/crates/libs/reactor): inspected public and generated declarations and the control schema.
- [Reactor source at `bdb5914`](https://github.com/microsoft/windows-rs/tree/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor): inspected `public-api.txt`, `src/application.rs`, `src/ir.rs`, `src/native/app/application.rs`, `src/native/notifyicon/mod.rs`, and `src/native/winui/objects.rs`; the [setup helper](https://github.com/microsoft/windows-rs/tree/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/reactor-setup); and [`windows-registry`](https://github.com/microsoft/windows-rs/tree/bdb5914a4559a06d74c2a9728ed40c5b758fb91a/crates/libs/registry).
- [Reactor source at `446e9e3`](https://github.com/microsoft/windows-rs/tree/446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1/crates/libs/reactor): inspected `public-api.txt`, `src/application.rs`, `src/ir.rs`, `src/component/context.rs`, `src/native/app/application.rs`, and `src/native/notifyicon/mod.rs`; the [setup helper](https://github.com/microsoft/windows-rs/tree/446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1/crates/libs/reactor-setup); and [`windows-bindgen`](https://github.com/microsoft/windows-rs/tree/446e9e3f6f4a4f70e8b7870a97406eeabfcee9a1/crates/libs/bindgen) filter documentation in `src/lib.rs`.
- windows-rs issues [4923](https://github.com/microsoft/windows-rs/issues/4923), [4976](https://github.com/microsoft/windows-rs/issues/4976), [5137](https://github.com/microsoft/windows-rs/issues/5137), [5323](https://github.com/microsoft/windows-rs/issues/5323), [5403](https://github.com/microsoft/windows-rs/issues/5403), and [5404](https://github.com/microsoft/windows-rs/issues/5404).
- WinUI [`NumberBox.cpp` at `2b337b4`](https://github.com/microsoft/microsoft-ui-xaml/blob/2b337b4b13f39dd6071da66dcffe4b3ae4ff4e86/controls/dev/NumberBox/NumberBox.cpp): value commit and coercion.
- Microsoft Learn: [TextBox.TextChanged](https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/winrt/microsoft.ui.xaml.controls.textbox.textchanged) and [TitleBarHeightOption](https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/winrt/microsoft.ui.windowing.titlebarheightoption).
- Rust 1.99.0 standard library source, `library/std/src/sys/pal/windows/mod.rs`, `abort_internal`.
- [Windows bindings 0.62.2](https://docs.rs/crate/windows/0.62.2): package metadata; version also checked with Cargo.
- [Windows App SDK file pickers](https://learn.microsoft.com/en-us/windows/apps/develop/files/using-file-folder-pickers): AppWindow ownership and the distinction from legacy HWND interop.
