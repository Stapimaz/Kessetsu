# Four-stage discrete audio amplifier

A typical analog-electronics course project, written as a Kessetsu bench. You (or your AI
agent) design the amplifier; the bench decides whether it meets the specification.

| File | Owner | Purpose |
|---|---|---|
| [`bench.kess`](bench.kess) | Evaluator | Supplies, signal source, 8 Ω load, analyses and every requirement |
| [`reference_design.kess`](reference_design.kess) | Designer | One design that passes the bench |
| [`agent-designs/`](agent-designs/) | AI agents | Two designs written by fresh Claude and Gemini agents through `kess mcp`; both pass |

## The assignment

Design a four-stage audio amplifier from discrete parts:

```text
in → CE stage → CE stage → emitter follower → class AB output → 8 Ω speaker
```

| Requirement | Limit | How the bench checks it |
|---|---|---|
| Supplies | ±15 V | Fixed by the bench |
| Voltage gain at 1 kHz | 1000 to 1300 | `gain_at(V(OUT),V(IN),1kHz)` (AC) |
| Lower −3 dB frequency | ≤ 20 Hz | `lower_cutoff` (AC) |
| Upper −3 dB frequency | ≥ 20 kHz | `upper_cutoff` (AC) |
| Output power into 8 Ω | ≥ 2 W at a 6 mV, 1 kHz input | `output_power` (transient, 10–20 ms) |
| Distortion at that output | THD < 3 % | `thd` with a Hann window |
| Total supply consumption at that output | ≤ 10 W | `supply_power` of both rails |
| Input impedance | ≥ 2 kΩ | `impedance(V(IN),I(VIN),1kHz)` |
| Output impedance | ≤ 2 Ω | Second instance, input grounded, 1 V test source into the output |
| Output swing when overdriven | ≥ +8 V and ≤ −8 V into 8 Ω | Third instance with a 40 mV input |
| Quiescent DC output offset | Within ±250 mV | `value(V(OUT))` (operating point) |

The upper gain bound keeps the rated test point consistent: at 6 mV in, a gain of 1000–1300
produces 2.2–3.8 W, which the 10 W consumption limit can accommodate.

Your file must define `module Amplifier(in, out, vcc, vee, gnd)`. Only resistors, capacitors,
diodes and transistors are allowed inside it (`dut Amplifier only resistor, capacitor, diode,
transistor`): no ideal sources, op-amps, models you declare yourself, precharged nodes or negative
values. Use built-in models such as `2N3904`, `BC547`, `BC337`, `BD139`/`BD140` and
`TIP31C`/`TIP32C`.

## Run it

```bash
kess test reference_design.kess --bench bench.kess
```

With an AI agent connected through `kess mcp`, give it this README and `bench.kess`, ask it to
write `design.kess`, and let it call `kessetsu_test` with `bench_path` set to `bench.kess`.
It can iterate as often as it likes; it cannot change the bench.

The reference design passes all thirteen checks (gain ≈ 1150, 2.7 W at 1.1 % THD, 8.8 W
consumption, Zin ≈ 21 kΩ, Zout ≈ 1.9 Ω, swing +9.4/−8.6 V, DC offset ≈ +18 mV). It uses
DC-coupled stages 2–4, a VBE-multiplier bias (≈ 19 mA quiescent) and a bootstrapped pull-down
so the PNP output transistor can be driven hard.

## What a PASS does and does not mean

A PASS means this circuit, with these simulation models, at 27 °C, met every bench check.
It does **not** cover:

- **Part-to-part spread:** real BD139 hFE ranges from 40 to 250. The built-in models are single
  datasheet-anchored approximations, not manufacturer models.
- **Temperature and thermal runaway:** quiescent current rises as the output transistors heat up;
  no thermal coupling or heatsink is modeled.
- **DC offset sensitivity:** the output DC level depends on transistor gain; there is no global
  feedback loop to hold it at 0 V.
- **Safe operating area, ratings and layout:** device limits, PCB parasitics, wiring and a real
  speaker's reactive impedance are outside the simulation.

Use a parameter study for tolerances and temperature, and a prototype for the rest.
