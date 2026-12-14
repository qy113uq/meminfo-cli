# meminfo-cli

Small Rust CLI for reading `/proc/meminfo` and reporting pressure against warning and critical thresholds. It is meant for shell profiles, login banners, and lightweight health checks where a full monitoring agent is too much.

## Behavior

- Reads `MemTotal`, `MemAvailable`, `MemFree`, `Buffers`, `Cached`, `SwapTotal`, and `SwapFree` through a buffered reader.
- Falls back to `MemFree + Buffers + Cached` when `MemAvailable` is absent.
- Computes pressure as `(MemTotal - MemAvailable) / MemTotal`.
- Defaults to warn at 90% and critical at 97%.
- Exits 0 for ok, 1 for warn, 2 for critical, and 3 for usage or read errors.
- `--json` emits a single line suitable for shell prompts.

## Usage

```sh
cargo run --bin meminfo -- --warn 90 --crit 97
```

Sample output:

```text
pressure=91.2% level=warn used=14942kB total=16384kB available=1442kB swap_used=0kB warn=90.0% crit=97.0%
```

Point it at a saved sample during testing:

```sh
cargo run --bin meminfo -- --meminfo /tmp/meminfo.txt --json
```

## Caveats

- Linux only; the default path is `/proc/meminfo`.
- Percentages use the kernel's available-memory estimate, not raw free memory.
- The tool reports one sample per invocation; polling belongs in the shell or timer.
- Threshold validation rejects values outside 0..100 and requires warn <= crit.

## Tests

```sh
cargo test
```
