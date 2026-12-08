---
spec: SPEC.md
---

# Localization

Read the shared terms and invariants in [SPEC.md](SPEC.md) before this area. Interface text is every string that settings, its dialogs, the tray menu, and the tray tooltip show, plus every accessible name, description, and announcement text that UI Automation exposes. The interface language is the language of that text.

The validation scenarios use pseudo-localization: a developer-only artificial test language with expanded strings that expose layout and missing-translation defects. It is an acceptance-test technique, not a user-facing translation.

## Text

### REQ-localizable-text — Present all interface text from translations

Every piece of interface text comes from a translation resource for the interface language: labels, descriptions, buttons, status lines, phase names (such as Daytime or Suppressed), graph labels, event names (Wake, Sunrise, Sunset, and Bedtime), validation and error messages, dialog text, tray menu items, the tray tooltip, and accessible names and descriptions. English is the source language and the fallback: a message missing from a translation uses its English text. Messages that include values use named placeholders, so a translation can reorder them, and counts use the plural rules of the interface language. Error explanations are translated; technical error codes appear unchanged. Log records are not interface text.

Shared translatable terms are names or complete phrases reused across interface messages. They follow the same translation and pseudo-localization rules as other message text.

Product and service brand names, such as Circadia and GitHub, retain their spelling in every language, including the pseudo-locale. Windows feature and settings names use the target language's official Windows terminology.

The first release ships English. Adding a language requires only its translation resource; additional translated languages are post-MVP work under [Future work](SPEC.md#future-work).

**Intent:** Let translators localize Circadia completely, and keep everything a user sees or hears in one language.

**Scenarios:**

- The interface language is the pseudo-locale: every label, message, tray item, tooltip, and accessible name shows pseudo-localized text, including text from shared translatable terms. Invariant brand names, technical codes, and values supplied through placeholders are not transformed.
- A translation of "Morning and evening (1900 K) can't be lower than Bedtime (2400 K)." places the second value, the Sleep temperature labeled Bedtime, first: both values appear in the translation's order with the correct numbers.
- The suppression list has 1 entry, then 3 entries: its heading uses the language's singular form, then its plural form.
- A translated message mentions Circadia, GitHub, and Night light: the brand names retain their spelling, and Night light uses the official Windows term for that language.
- A translation lacks one message: that message appears in English, and the rest stay translated.
- A native access error occurs: settings shows a translated explanation and the error code, such as 0x80070005, without the underlying library's English message.

### REQ-translation-layout — Fit translated text

Settings, its dialogs, and the tray menu show translated text without clipping or overlap at 100% scaling. Text wraps or the layout grows instead. Verification at 150% and 200% is post-MVP work under [Future work](SPEC.md#future-work). Every translation of every tray tooltip is shorter than 128 UTF-16 code units, the Windows notification-area limit.

**Validation:** Use test-language strings at least 40% longer than English.

**Scenarios:**

- Pseudo-localized text at 100% scaling: the navigation pane labels, settings group titles, and the Wake, Sunrise, Sunset, and Bedtime summary show their complete text.
- Pseudo-localized settings runs on the smaller displays and in the narrow navigation mode of REQ-on-demand-settings: descriptions wrap, action groups remain reachable, and dialogs fit without clipping their translated commands.
- Every tooltip text in every shipped language, with its longest values filled in, is shorter than 128 UTF-16 code units.

## Language

### REQ-interface-language — Choose the interface language

Settings offers an interface language setting, saved with the configuration: Use Windows language, the default, or one of the shipped languages, each listed under its own name. Use Windows language selects the first of the user's Windows preferred UI languages that Circadia ships, or English when none matches.

A change takes effect at the next launch. After the user changes the setting, settings states that Circadia must restart to use the new language and offers Quit Circadia; Circadia does not restart itself. A change to the Windows display language also takes effect at Circadia's next launch. Built-in text of native Windows controls can follow the Windows display language instead of the selected language.

Debug builds provide a developer-only command-line option that forces an interface language, including the pseudo-locale, for one process run without changing the saved setting. Release builds embed only real language catalogs and exclude the pseudo-localization generator and the developer language override.

**Intent:** Follow Windows by default while letting the user choose another shipped language.

**Scenarios:**

- Windows prefers German, then English, and Circadia ships only English: Use Windows language shows English.
- The user selects another shipped language: the interface keeps its current language, settings says a restart is needed and offers Quit Circadia, and the new language appears after the user starts Circadia again.
- The user changes the Windows display language and signs in again: Circadia starts in the new language when it ships that language.
- A developer starts Circadia with the language option set to the pseudo-locale: the interface is pseudo-localized, and the saved setting is unchanged.
- A release build is started with the developer language option: it reports a usage error before opening settings or accessing Night light. Its normal language setting offers only shipped real languages.

## Regional formats

### REQ-regional-formats — Follow the regional format

Interface text formats clock times and numbers with the user's Windows regional format, including the user's overrides, such as a 24-hour clock with an English display language. Clock entry shows a 12-hour or 24-hour layout to match. Coordinate fields show and accept the regional decimal separator. The configuration file and the log store clocks and numbers independently of locale. Circadia reads the regional format at startup, and a change takes effect at the next launch.

**Scenarios:**

- The regional format uses a 24-hour clock while the interface language is English: Bedtime shows 23:00 without an AM/PM marker.
- The regional format uses a 12-hour clock: Bedtime shows 11:00 PM, and its entry has an AM/PM segment.
- The regional format uses a comma as decimal separator: latitude shows 40,7128, entering 40,7128 is accepted, and the configuration file stores 40.7128.
- The user switches the regional format to a 24-hour clock while Circadia runs: times keep the previous format until the next launch.

## Supporting evidence

| Design decision or requirement | Evidence |
| :-- | :-- |
| Localizable text, language selection, and regional formats | [Localization](../research/localization.md); WinUI control text loaded from Windows Multilingual User Interface (MUI) satellite resources, such as `ToggleSwitch` labels, followed the preferred UI language in the framework-dependent build; control text loaded through Windows App SDK MRT Core resource indexes and the self-contained build remain unverified. |
