---
date: 2026-12-07
questions:
  - How expensive is calculating one date's solar events locally?
  - Does measured calculation cost justify a persistent solar cache?
observed-in:
  - solar-positioning 0.8.0 Solar Position Algorithm interval API on Julian dates, with default features disabled and `std` enabled
  - Rust 1.100.0 default Cargo debug profile, unoptimized with debuginfo
  - Windows 11 x64 build 26300.9974
  - AMD Ryzen 7 9800X3D, 16 logical processors
  - Measurements recorded 2026-12-07 17:22:52 to 17:22:55 UTC
recheck-when: The solar library, calculation convention, compiler/profile, or representative hardware changes.
---

# Local solar calculation cost

Calculating one New York date took a median 0.756 ms in the measured debug build. The four measured cases, one New York date and three Tromsø dates, had medians from 0.295 to 0.935 ms. These measurements support calculating a date's solar events when Circadia needs them; they do not demonstrate a need for a persistent solar cache.

## Method

An experimental timing probe, run outside the repository, used the calculation function of the [reference comparison probe](solar-calculation.md#independent-reference-comparison) unchanged, with locked dependencies. That function makes the same `solar-positioning` calls as Circadia's solar calculation code. Each call constructs `SolarEvents` and searches the complete supplied 24-hour interval. It estimates delta T, the difference between astronomical model time and Earth-rotation time. Returned event times use Julian dates, continuous astronomical day counts, which the function converts to Unix seconds. No event result is reused.

A Rust runner starts a fresh worker process for each case. The worker measures its first calculator call separately, followed by 1,000 timed repetitions. The Rust monotonic clock measures calculation and result construction; JSON parsing, output serialization, process startup, and the runner are outside those intervals. Expected event counts are specified independently of the calculator, and the runner rejects a mismatch.

Dates use explicit fixed UTC offsets to isolate calculation from Windows date conversion. Coordinates are 40.7128, -74.0060 for New York and 69.6492, 18.9553 for Tromsø. The runner records exact UTC intervals, all samples, and host metadata in JSON files outside the repository.

## Measured results

Measurements used the environment in the frontmatter.

| Location and local date | UTC offset | Sunrise / sunset count | Median per calculation | Observed range | First call in the process |
| :-- | :-- | :-- | --: | :-- | --: |
| New York, 2026-10-17 | -04:00 | 1 / 1 | 0.756 ms | 0.679–1.381 ms | 0.748 ms |
| Tromsø polar day, 2026-06-21 | +02:00 | 0 / 0 | 0.378 ms | 0.366–0.695 ms | 0.413 ms |
| Tromsø polar night, 2026-12-21 | +01:00 | 0 / 0 | 0.295 ms | 0.291–0.533 ms | 0.487 ms |
| Tromsø repeated sunset, 2026-07-27 | +02:00 | 1 / 2 | 0.935 ms | 0.893–3.189 ms | 0.975 ms |

The 3.189 ms maximum in the repeated-sunset case is a single sample. Thirty worker launches without a calculation request took a median 8.264 ms, with a range of 7.749–9.845 ms. This includes process launch/wait, executable initialization, and empty JSON input/output. It is separate from calculation timing and does not apply when Circadia calls the library inside its existing process.

## Applicability and limits

**Design inference:** Calculating the few dates needed for a current schedule, graph, or Preview is proportionate to these measured costs. Circadia can calculate when the required dates or location/time-zone inputs change, then evaluate the generated temperature curve. This does not require calculating solar events on each temperature update or maintaining a persistent multi-location cache.

The samples cover four dates on one desktop. They are not a universal latency bound or a release-build estimate. First call means the first calculator call in that process; it does not mean a launch before Windows has cached the executable's files. Location acquisition, Windows time-zone conversion, rendering, and Night light operations were not timed.

The [solar correctness research](solar-calculation.md) records independent reference comparisons and their accuracy limits. The timing probe's four event counts matched expectations written into its runner independently of the calculator. Matching counts alone do not establish astronomical accuracy, and measured performance does not define Circadia's solar-selection or transition rules.
