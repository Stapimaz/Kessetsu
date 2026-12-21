# Designs by AI agents

On 2026-12-01 two AI agents with no prior context received the assignment and
[`../bench.kess`](../bench.kess), with Kessetsu connected through `kess mcp`. The assignment text was
[`../README.md`](../README.md) without the paragraph describing the reference design, so the agents
had no hint about its topology. The request they received is in [`prompt.txt`](prompt.txt).

| File | Agent | Time | Original trial | Current bench (with DC offset) | Topology it chose |
|---|---|---|---|---|---|
| [`claude-opus-5.5.kess`](claude-opus-5.5.kess) | Claude Opus 5.5 | 4 min 46 s | 11 / 11 PASS | 13 / 13 PASS | Complementary BD139/BD140 drivers, TIP31C/TIP32C output, VBE multiplier |
| [`gemini-4-neon.kess`](gemini-4-neon.kess) | Gemini 4 Neon | 6 min 20 s | 11 / 11 PASS | 13 / 13 PASS | BC337 follower with an active current sink, BD139/BD140 output |

Both agents iterated with `kessetsu_test` against the original 11-check bench, and both went on to
check the DC operating point (output offset, idle current) even before the bench graded it. The
bench now includes ±250 mV quiescent DC output offset checks (13 checks total), and both preserved
designs pass all 13 checks unchanged, apart from a provenance header. Rerun either one yourself:

```bash
kess test claude-opus-5.5.kess --bench ../bench.kess
```

This shows that agents can converge when every claim is measured. It does not show that the circuits
work as hardware; see [what a PASS does not cover](../README.md#what-a-pass-does-and-does-not-mean).
