# Deadbell

**Finds the security alarms that never ring.**

A security sensor with a broken rule looks exactly like a quiet system. Deadbell performs real
actions in a disposable VM, proves that they happened without asking the sensor, and checks which
alarm rang. Every action is tried in several equivalent ways: they all deserve the same alarm.

**Status:** early prototype. The scenario format and the commands may still change.

From a real run:

```text
Clear the kernel log
  dmesg -c  FLAKY   2/5

Create a hidden shared library
  cp /usr/lib/x86_64-linux-gnu/libc.so.6 /opt/lab/.evil.so  SILENT
```

| Verdict | Meaning |
|---|---|
| `ok` | the expected alarm rang in every round |
| `FLAKY` | it rang only in some rounds |
| `OTHER` | something rang, but never the expected alarm |
| `SILENT` | the action happened and nothing rang |
| `invalid` | the action could not be proven, so the case says nothing |

The cases are chosen by hand: their totals describe this sample, not the coverage of the sensor.

## Usage

Linux with KVM, `qemu-system-x86_64`, `e2fsprogs` and a static glibc.

```bash
cargo run --release -- run
```

Results are kept in `runs/`. `deadbell report <run>` prints a report again.

To find what a new release of the sensor broke, run both and compare them:

```bash
cargo run --release -- run --release 0.10.1
cargo run --release -- run --release dev
cargo run --release -- compare runs/pulsar-0.10.1-<time> runs/pulsar-dev-<time>
```

`compare` reports a regression only when the expected alarm rang in every round before and in none
after, over at least five rounds each. Confirm it with more rounds before you report it.

An alarm that rings only sometimes is listed apart, with its counts. The odds of a race depend on
what else is running, so even a large difference may say nothing about the release. Unexpected
alarms are compared in the same way.

### Assets

Nothing is downloaded automatically. Put these files in `assets/`, then check them with
`sha256sum -c assets.sha256`:

- `images/debian-13-nocloud-amd64.qcow2` from [Debian cloud images](https://cloud.debian.org/images/cloud/trixie/latest/)
- `pulsar/<release>/pulsard`, the `pulsard-x86_64-static` file of a Pulsar release
- `pulsar/<release>/rules/`, the `rules` folder of the same version (`dev` is commit `f6c1824`)

Both the image and the `dev` release move over time: a different checksum means a different test.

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

## Adding a sensor

Implement `Sensor` in `src/sensor/`: how to start it, which command always raises a known alarm,
which rules it ships, how to read its output. Then add its expected rules to the scenarios.

## Limits

- One sensor (Pulsar, two releases) and one kernel so far.
- Proofs come from the state of the system, not yet from an independent eBPF witness.
- Only alarms about the process that performs the action are counted, not about its children.
- Alarms lost by the sensor and alarms it never raised look the same: repeat the run before reporting.
- A race that rarely shows up can look `SILENT` with few rounds.
