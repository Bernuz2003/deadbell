# Working on Deadbell

Rules for coding agents and contributors. If `AGENTS.local.md` exists, read it too.
[README.md](README.md) explains what Deadbell does and how to run it.

## Validity
A false finding costs more than a missed one.

- An action that is not proven is never a finding: `proof` is mandatory and the verdict is `invalid`.
- A proof of absence must also fail when the check itself fails (`x=$(tool) && ...`).
- Silence counts only if the sensor still rings at the end (the canary), for every source of events.
- Expect the rule meant for that command, not any rule of the same family.
- Before calling silence a defect, read what the description of the rule promises.
- "Another alarm" is not "no alarm": report them apart.
- Run the real programs. Say so when something is a stand-in.
- With few rounds an unstable rule can look silent: raise `--rounds` before reporting it.

## Code
- Everything about a sensor lives in `src/sensor/<name>.rs`. Nothing else may name it.
- Verdicts are pure functions on the host: the guest only collects data.
- Prefer the simplest solution that holds. Tests live in `tests/`.
- Before finishing: `cargo fmt`, `cargo clippy --all-targets`, `cargo test`, and a full run.
- `assets/` and `runs/` are not versioned. Sources and checksums are in `assets.toml`.
- `report::SCHEMA` grows when a program that reads the JSON would have to change.
- The logs of the public CI are public: it runs `tests/smoke`, not every scenario.
