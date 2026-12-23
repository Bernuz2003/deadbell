# Deadbell

**Finds the security alarms that never ring.**

A security sensor with a broken rule looks exactly like a quiet system. Deadbell performs real
actions in a disposable VM, proves that they happened without asking the sensor, and checks which
alarm rang. Every action is tried in several equivalent ways: they all deserve the same alarm.

**Status:** early. The scenario format and the commands may still change.

Use it to find silent rules in a sensor, and before a release to find the alarms that a change broke.

From a real run:

```text
Decode a base64 payload
  base64 -d /opt/lab/payload  ok

Create a hidden shared library
  cp /usr/lib/x86_64-linux-gnu/libc.so.6 /opt/lab/.evil.so  SILENT
    Exec payload.filename = /usr/bin/cp
    FileCreated payload.filename = /opt/lab/.evil.so
```

The sensor saw the file and stayed silent: the rule is the first suspect.

| Verdict | Meaning |
|---|---|
| `ok` | the expected alarm rang in every round |
| `FLAKY` | it rang only in some rounds |
| `OTHER` | something rang, but never the expected alarm |
| `SILENT` | the action happened and nothing rang |
| `quiet` | ordinary activity, and nothing rang |
| `NOISE` | ordinary activity, and something rang |
| `invalid` | the action could not be proven, so the case says nothing |

The cases are chosen by hand: their totals describe this sample, not the coverage of the sensor.

## Usage

You need Linux on x86-64 with KVM, `qemu-system-x86_64`, `e2fsprogs`, `curl` and `tar`. To build it,
also Rust and a static glibc (`libc6-dev` on Debian, `glibc-static` on Fedora).

```bash
# Only from the sources: a packaged release already has the binary.
cargo build --release && ln -s target/x86_64-unknown-linux-gnu/release/deadbell .

./deadbell fetch   # once: about 430 MB, checked against assets.toml
./deadbell run     # about a minute
```

Below every case that is not `ok` or `quiet` the report shows what the sensor saw. An event that is there with
no alarm points at the rule, an event that is missing points at the sensor.

### Before a release

A release is a folder in `assets/<sensor>/`. Put your build there under any name: for Pulsar it holds
`pulsard`, linked statically, and `rules/`. Then run the old and the new one, and compare them:

```bash
./deadbell run --release 0.10.1 --json > before.json
./deadbell run --release my-build --json > after.json
./deadbell compare before.json after.json
```

`compare` reports a regression only when a case went as expected in every round before and in none
after, over at least five rounds each. It also shows the fields that the sensor now reports
differently. Repeat both runs before you report it to someone:
about once in a hundred comparisons an unstable alarm looks stable by chance.

An alarm that rings only sometimes is listed apart, with its counts. The odds of a race depend on
what else is running, so even a large difference may say nothing about the release. Unexpected
alarms are compared in the same way: on ordinary activity a new one is a regression, elsewhere it is only
shown.

| Exit code | `compare` | `run`, `report` |
|---|---|---|
| 0 | no regression, unstable alarms do not count | every action was proven |
| 1 | an expected alarm was lost, or ordinary activity now rings | never |
| 2 | a case weakened, an action not proven, or an error | an action not proven, or an error |

`--json` prints the same answer for other programs, with a `schema` number that grows when they would
have to change. A saved report can be the baseline of your continuous integration, see
[ci.yml](.github/workflows/ci.yml).

### Try a fix

Put only the files that change in a folder, with the same paths as in the release:

```bash
./deadbell run --release my-build --overlay my-fix --json > fixed.json
./deadbell compare after.json fixed.json
```

A fix has to bring an alarm back without ringing for everything else. That is what the scenarios of
ordinary activity are for: they list everyday commands where nothing should ring.

## Scenarios

```toml
[[action]]
id = "clear-kernel-log"
goal = "Clear the kernel log"
setup = "echo deadbell-marker > /dev/kmsg"
# Must fail before the case and succeed after it. `log=$(dmesg) &&` keeps a broken check from passing.
proof.effect = 'log=$(dmesg) && ! echo "$log" | grep -q deadbell-marker'
expect.pulsar = ["Executing dmesg with clear flag"]
case = [
  { argv = ["dmesg", "-c"] },
  { argv = ["dmesg", "--clear"] },
]
```

Actions that only read use `proof.output`, a text that the command must print. A case can replace
`expect` with its own when a specific rule should ring. `setup` runs with `set -e`.

For ordinary activity write an empty list, `expect.pulsar = []`: then any alarm is noise.

## Adding a sensor

Implement `Sensor` in `src/sensor/`: how to start it, which command raises a known alarm for each
source of events, which rules it ships, how to read its output. Then add its files to `assets.toml`
and its expected rules to the scenarios.

## Limits

- One sensor (Pulsar) and one kernel so far.
- To show what Pulsar saw, Deadbell adds two rules that match every started program and created file.
  They make it log more than usual.
- Proofs come from the state of the system, not yet from an independent eBPF witness.
- Only alarms about the process that performs the action are counted, not about its children.
- Alarms lost by the sensor and alarms it never raised look the same: repeat the run before reporting.
- A sensor that does not raise its known alarms at the start and at the end of a run gives no answer:
  run it again. Events that it loses only in between, or only of some kinds, can still go unnoticed.
- The ordinary activity is a small sample: a quiet report does not measure the false alarms of a real
  system.
- A race that rarely shows up can look `SILENT` with few rounds.

## License

[Apache-2.0](LICENSE)
