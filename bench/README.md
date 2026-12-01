# Benchmarks

Linux only. Needs `cargo`, `python3`, a C compiler with static libc, and `size`
(binutils). Nothing is installed and no crate is added.

## Before and after a feature

```sh
bench/bench.py run baseline        # once, on the old code
# ... implement the feature ...
bench/bench.py run my-feature      # measure the new code
bench/bench.py ab baseline my-feature
```

`ab` is the one to trust. It runs both saved binaries again in the same session,
taking turns, so a busier machine, a different CPU frequency or a system update
since the baseline cannot pass as a change in the code. It takes about twice as
long as measuring one. The report is saved as
`results/my-feature/ab-with-baseline.md`.

`compare baseline my-feature` is instant and only reads the two saved results.
Use it for build time and size, which `ab` copies from the saved runs anyway.

Add `--all` to either to list every metric, not only the ones that moved.

## What is measured

| suite | what | how |
|---|---|---|
| `build` | clean and incremental build time (release, debug, check), test time | separate target directory |
| `size` | binary and section sizes, with and without bundled borders, crate count | saved under the `build` suite |
| `startup` | `--version`, `--list`, `--once` for every art and info style, borders, custom commands, large art, 2s of `--play` | wall and CPU time, peak RSS, page faults, instructions, bytes printed |
| `runtime` | pinned and interactive sessions left running: 12 and 60 fps, large terminal, live rows, borders, hidden pin | CPU per second and per frame, instructions, bytes, syscalls, wakeups, memory |
| `latency` | keystroke to redraw, command round trip, resize to repaint, time to first frame | p50, p95, p99 on a pseudo-terminal |
| `micro` | single functions: art loading and scaling, composing, painting, borders, config, each system module | time, allocations, bytes allocated, instructions per call |

Part of a run: `--only startup,micro`. One group of microbenchmarks:
`--only micro --filter render/`. `--quick` takes very few samples and is only for
checking that the harness works.

Every run uses its own `HOME`, config and terminal size, so your
`~/.config/animfetch` has no effect, and your running pins are not touched.

## Reading a comparison

- **Instructions, allocations, bytes and size** barely vary between runs. Start
  here. Allocations, bytes and size are flagged from about 1%, instructions from
  3% (6% for `micro/pane/*`, which moves with the heap layout).
- **Time** is called a change only beyond 5%, or beyond the spread of the samples
  if that is wider. p95 and p99 latency need 20%.
- **Times do not carry across sessions.** With one unchanged binary, two sessions
  gave 0.23 and 0.49 ms/s of CPU for `pin_default`, and 0.06 and 0.24 ms for the
  median keystroke, while instructions per frame held still. Use `ab` for time.
- A handful of `WORSE` or `better` time rows with unchanged instruction counts is
  noise. Run `ab` again, or copy a saved run under a second name and `ab` the two
  to see how much this machine moves on its own.
- A new feature that does more work *should* cost more. The comparison shows how
  much, and where.
- `fetch/*` and the `once_*` rows read this machine (package count, GPU, disks),
  so they only compare on the same machine, and installing packages moves them.

Close browsers and other builds first. `results/*/bin/` holds the saved binaries;
it is ignored by git and `ab` cannot run without it, so avoid `git clean -x`.

## Keeping it working

The microbenchmarks live in `src/bench.rs` and call internal functions. If a
feature changes one of their signatures, update the call there: `cargo test` will
not compile until you do. Saved binaries are unaffected. Renaming a benchmark
makes it show as "only in" one side. Add new benchmarks for new code at the
bottom of the matching function.
