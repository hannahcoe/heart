## Technical Roadmap (Implementation Overview)

### Signal I/O Layer

Implement functionality to write out and read back heart signal data, forming
the technical core of the system.

### Heart Signal Generator

Provide a signal generator capable of:

- Controlled frequency variation
- Controlled amplitude variation
- Randomized changes within defined threshold limits

### Dropout Handling

Introduce randomly generated dropouts in the signal, respecting the specified
constraints.

### Protocol and Logging

Implement a protocol layer that records events and transmits log data for
further processing or analysis.

#### TODO: Browser-Based Wi-Fi Diagnostics

- [ ] Serve a diagnostics page (and a machine-readable data endpoint) over the
	device's Wi-Fi access point so a connected browser can inspect a run.
- [ ] Record the heart's generated behavior over time: active mode, selected
	state/phase (including each random-mode selection), beat timing or heart
	rate, generated amplitude, and whether each beat was dropped.
- [ ] Record every pacemaker impulse measured on the input: detection time,
	measured amplitude, timing relative to the expected beat, and the decision
	made for that impulse (accepted or the reason it was rejected).
- [ ] Show the run's final outcome and relevant failure details, and allow the
	recorded data to be inspected or downloaded for grading.
- [ ] Keep logging bounded and suitable for the device's memory/network
	constraints; expose enough history to review a complete run where practical.

### Development Setup

- [ ] Identify the exact ESP32-C3 development-board model, then document and
	verify build-and-flash setup instructions for Windows 11, macOS, and Ubuntu.