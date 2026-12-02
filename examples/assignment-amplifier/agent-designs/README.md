# Designs by AI agents

On 2026-12-01 two AI agents with no prior context received the assignment and
[`../bench.kess`](../bench.kess), with Kessetsu connected through `kess mcp`. The assignment text was
[`../README.md`](../README.md) without the paragraph describing the reference design, so the agents
had no hint about its topology. The request they received is in [`prompt.txt`](prompt.txt).

| File | Agent | Time | Bench result | Topology it chose |
|---|---|---|---|---|
| [`claude-opus-5.5.kess`](claude-opus-5.5.kess) | Claude Opus 5.5 | 4 min 46 s | 11 / 11 PASS | Complementary BD139/BD140 drivers, TIP31C/TIP32C output, VBE multiplier |
| [`gemini-4-neon.kess`](gemini-4-neon.kess) | Gemini 4 Neon | 6 min 20 s | 11 / 11 PASS | BC337 follower with an active current sink, BD139/BD140 output |

Both agents iterated with `kessetsu_test` against the unchanged bench, and both went on to check the
DC operating point (output offset, idle current), which the bench does not grade. The designs are kept
as the agents wrote them, apart from a provenance header. Rerun either one yourself:

```bash
kess test claude-opus-5.5.kess --bench ../bench.kess
```

This shows that agents can converge when every claim is measured. It does not show that the circuits
work as hardware; see [what a PASS does not cover](../README.md#what-a-pass-does-and-does-not-mean).
