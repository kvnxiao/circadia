---
date: 2026-12-07
questions:
  - Which local Rust library correctly finds solar events on the computer-local calendar date, including polar transitions and coordinates far from the computer's time zone?
  - Which calculation errors can occur with Circadia's tested SPA calls, and do they require a fallback mode for expected failures?
observed-in:
  - solar-positioning 0.8.0 published source and compiled numeric SPA event API, and 0.7.1 on the same fixtures, compared against 36 USNO API 4.0.1 responses with 55 rise/set times retrieved 2026-12-07 with curl 8.23.0; Rust 1.100.0 on Windows 11 x64 build 26300.9974, AMD Ryzen 7 9800X3D, debug profile
  - Search evaluation counts from a scratch copy of solar-positioning 0.8.0 instrumented to count position evaluations, release profile, 2026-12-07
  - sunrise 3.0.0 published source and compiled SolarDay API, compared against 36 USNO API 4.0.1 responses retrieved 2026-10-16 with CPython 3.15.0a2; Rust 1.99.0 on Windows 11 x64 build 26300.9711, debug profile
recheck-when: The solar dependency, the sunrise and sunset definition, Circadia's date conversion, or the delta-T estimator changes, or new reference cases expose a mismatch.
---

# Local solar calculation

The tested `solar-positioning` 0.8.0 SPA interval API matches every sunrise and sunset count in 36 independent United States Naval Observatory (USNO) cases, including missing events and repeated events on one date. Version 0.7.1 gives the same counts on the same cases, and no event time differs between the two versions by more than 0.1 second. The `sunrise` 3.0.0 candidate misses events near polar transitions. These results support the application's local event calculation; they do not establish its selection of events between the user's Wake and Bedtime clock times.

Experimental comparison probes, run outside the repository with locked dependencies, tested the candidates against independent USNO fixtures. The frontmatter records each comparison's date, fixtures, and environment.

## Sunrise and sunset definition and API fit

**Observed in 0.8.0 source:** `SolarEvents::new()` selects SPA, the Solar Position Algorithm. `for_interval_from_julian` returns all rises and sets in an inclusive-start, exclusive-end interval, with event times refined to 100 ms. It calculates the elevation of the Sun's center for an observer at sea level, before atmospheric refraction. `Horizon::SunriseSunset` uses a center elevation of -50/60 degrees, including the conventional allowance for solar radius and atmospheric refraction. A tangency without a crossing is not a rise or set. [Versioned library documentation](https://docs.rs/solar-positioning/0.8.0/solar_positioning/events/index.html).

This conventional horizon matches the USNO definition. It does not model local terrain, observer elevation, or the weather-dependent visible horizon. USNO notes that conditions affect observed rise/set times. [USNO event definitions](https://aa.usno.navy.mil/faq/RST_defs).

**Observed in the published crate and probe lockfile:** Version 0.8.0 is MIT licensed and declares Rust 1.85 as its minimum. With default features disabled and `std` enabled, its numeric event API has no additional crate dependencies. Its integration with the Jiff date-time crate is an optional feature, so the selected feature set does not introduce a date library or an IANA time-zone database. The comparison probes use their own date libraries for fixture dates; this is not an application date-library decision.

The API represents time as a Julian date, a continuous astronomical day count. Its time scale is UT1, which follows Earth's rotation. Circadia can approximate UT1 with UTC, the civil time standard, and supply the actual UTC boundaries obtained from Windows clock rules. Longitude changes the solar results, not the computer's date or time zone. The probe uses the library's `delta_t::estimate_from_date` to estimate delta T: the difference in seconds between Terrestrial Time (TT), used for the astronomical model, and UT1. SPA supports years -2000 through 6000, but the estimator imposes the narrower date limits described below. Neither range establishes the range of dates Circadia is tested for.

**Observed in the published changelog and 0.8.0 source:** Version 0.7.0 introduced independent interval searches with multiple-event support, and 0.7.1 fixed shallow crossings missed at the boundaries between search segments. Version 0.7.2 corrects the sign of a coefficient in SPA's model of Earth's axial tilt. Version 0.8.0 refines event times to 100 ms instead of 1 ms, computes crossing elevations with the same observer-relative position as its position API, and limits each event search to 65,536 position evaluations. Circadia's lockfile selects 0.8.0. A change to that version requires these reference checks. [Project and version history](https://github.com/klausbrunner/solarpositioning-rs).

## Independent reference comparison

The comparison probe stored full USNO responses and request URLs. Its tests did not call a live solar service. Expected results come from USNO, not from either Rust candidate. The API returns a list of events for the requested local calendar date and UTC offset, including zero or multiple events of one type. [USNO API documentation](https://aa.usno.navy.mil/data/api).

**Measured with 0.8.0:** the reference comparison covers 36 cases and 55 individual rise/set times. Separate checks distinguish invalid coordinates and invalid search inputs from legitimate missing events. All reference event counts match.

| Reference group | Coverage and result |
| :-- | :-- |
| Ordinary latitudes | New York on four dates across the seasons, Sydney at both solstices, and the equator at both solstices and the March equinox; maximum timing difference 29.724 seconds, at the equator's sunset on 2026-06-21. |
| Polar and high-latitude dates | Tromsø dates where polar day or polar night begins, ends, or holds, Longyearbyen, and both poles; maximum difference 72.498 seconds, at Tromsø sunrise on 2026-11-27. |
| Date assignment | Longitude +180 and -180, Kiritimati across New Year, Sydney coordinates with New York's UTC offset, and New York coordinates with Tokyo's UTC offset; counts and dates match, with a maximum difference of 30.699 seconds. |
| Clock-change intervals | Explicit 23-hour and 25-hour New York UTC intervals; events match references requested at the offset in effect at the events, with a maximum difference of 27.000 seconds. Finding the instants of Windows clock changes is outside this test. |

The comparison limits are 60 seconds through latitude +/-66 degrees and 120 seconds beyond it. A uniform 60-second limit fails for three Tromsø events: sunsets on May 18 and July 26 differ by 71.119 and 64.172 seconds, and sunrise on November 27 differs by 72.498 seconds. The limits retain those measured differences rather than describing the result as universal one-minute accuracy. USNO reports whole minutes, and when the Sun barely crosses the horizon elevation, small model differences move the event time by much more. These fixtures establish numerical agreement within the stated limits, not agreement with the Sun as observed from the ground.

**Measured with 0.7.1 on the same fixtures:** event counts and limit results are identical to 0.8.0. Each event time differs from the 0.8.0 time by at most 0.096 seconds, at New York's sunset on 2026-03-20.

**Observed in `sunrise` 3.0.0 source and execution against the 2026-10-16 fixtures:** The candidate computes one value for the Sun's angular position relative to Earth's equatorial plane and places rise and set symmetrically around local solar noon. The probe searches neighboring dates and filters returned instants into the target local date. Even with that search, it reports no sunrise for Tromsø on May 18, misses a sunset on July 26, and returns one sunset where USNO records two on July 27. It also differs by over ten minutes on some polar events. Those failures rule it out for the missing-event behavior that the [schedule specification](../specs/schedule.md) requires. [Versioned candidate API](https://docs.rs/sunrise/3.0.0/sunrise/struct.SolarDay.html).

## Calculation errors and date limits

The error review informs whether startup needs a fallback mode for expected solar calculation failures. No failure with valid input was observed in the recorded fixtures. The source provides concrete rejection paths for unsupported inputs and guards against unexpected numerical defects; it does not establish that the calculation fails in expected operation.

**Observed in 0.8.0 source:** The numeric SPA event calculation performs local arithmetic. Its built-in SPA position provider, the library's default source of solar positions, returns `Ok` without network, file, or service access. The interval wrapper rejects nonfinite elevation or hour angle. Each search for a crossing or for solar noon stops with a computation error after 65,536 position evaluations. Upstream tests exercise those guards with custom position providers that fail, return nonfinite values, or keep the Sun on the horizon; they do not demonstrate failure of the built-in SPA provider.

| Condition | Evidence and classification |
| :-- | :-- |
| No sunrise or sunset | A successful empty event list, including polar fixtures; no fallback or retry is needed. |
| Unsupported date | `delta_t::estimate` accepts fractional years, such as 2026.5, from -500 through 3000. `estimate_from_date` uses the month's midpoint, so every month in calendar year 3000 exceeds the upper limit. All months of year 2999 satisfy that estimator limit. |
| Invalid interval, month, or delta T | Input validation rejects reversed search intervals, months outside 1–12, and nonfinite delta T. An interval whose start equals its end returns no events. With supported dates and valid user coordinates, such inputs would indicate a defect in Circadia's calls to the library. |
| Nonfinite computed position | The event wrapper reports a computation error. No recorded reference case triggers this guard with the built-in SPA provider. |
| Search evaluation limit | A search that exceeds 65,536 position evaluations reports a computation error. **Measured with an instrumented copy of 0.8.0:** no fixture search needs more than 28 evaluations. Every UTC day of 2026 at 17 latitudes from the equator to both poles and four longitudes, 24,820 interval calls, returns `Ok` with at most 32 evaluations per search. Reaching the limit would indicate a defect, like the nonfinite guard. |
| Windows clock or time-zone conversion failure | A separate failure to read or convert dates, not a failed solar crossing calculation. The [Windows conversion research](windows-clock-conversion.md) records the conversion's evidence and limits. |

These findings come from `delta_t.rs`, `events.rs`, `spa/mod.rs`, and `tests/events_numeric.rs` in the published 0.8.0 crate. The [timing measurement](solar-performance.md) also calls `estimate_from_date`; the date restriction applies before its interval search. [Versioned crate source](https://docs.rs/crate/solar-positioning/0.8.0/source/).

The evidence supports validating the dates and intervals required by an operation and reporting an unexpected failure as a defect. It does not justify several user-configurable solar fallback modes or a persistent cache for expected calculation outages. Retrying identical inputs does not inherently repair a deterministic rejection. The recorded fixtures do not prove that every finite coordinate and supported date succeeds. Host behavior with an unsupported system date has not been tested.

## Adoption and remaining evidence

For local solar calculation, the evidence supports `solar-positioning` 0.8.0 with the tested SPA model, standard horizon, and minimal feature set. The [schedule specification](../specs/schedule.md) defines event omission and activity-interval filtering separately.

The local calculation needs no network after installation. The saved references cover selected edge cases, not every coordinate and date. The [timing probe](solar-performance.md) measures local per-date calculation cost. These calculator fixtures do not establish full application latency, UI integration, or host behavior with unsupported system dates. A missing event is a successful calculation with an empty event list; a library input or calculation error remains distinguishable from that result.
