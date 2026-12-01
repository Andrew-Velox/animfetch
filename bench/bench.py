#!/usr/bin/env python3
"""Benchmarks for animfetch. Linux only. See bench/README.md.

    bench/bench.py run NAME            measure the current tree, save as NAME
    bench/bench.py compare A B         compare two saved runs
    bench/bench.py ab A B              measure both saved binaries again, taking
                                       turns, then compare (the fairest test)
"""

import argparse
import datetime
import fcntl
import json
import os
import platform
import random
import select
import shutil
import signal
import statistics
import struct
import subprocess
import sys
import termios
import time
from pathlib import Path

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
WORK = BENCH / ".work"
RESULTS = BENCH / "results"
MEASURE = WORK / "measure"

SUITES = ["build", "startup", "runtime", "latency", "micro"]

BEGIN_PAINT = b"\x1b[?2026h"
END_PAINT = b"\x1b[?2026l"
CLEAR_SCREEN = b"\x1b[2J"

# The smallest change worth reporting, as a fraction, by kind of metric. Clocks
# wander; counts of instructions, allocations and bytes hardly do.
FLOOR = {
    "time": 0.05,
    "tail": 0.20,
    "build": 0.07,
    "count": 0.01,
    "cpu_counter": 0.03,
    "memory": 0.03,
    "size": 0.005,
    "info": None,
}


# --------------------------------------------------------------------- basics

def say(text):
    print(text, flush=True)


def quantile(values, q):
    ordered = sorted(values)
    at = (len(ordered) - 1) * q
    low = int(at)
    high = min(low + 1, len(ordered) - 1)
    return ordered[low] + (ordered[high] - ordered[low]) * (at - low)


def metric(samples, unit, kind, value=None):
    """A median, and how far the middle half of the samples spread around it."""
    samples = [float(s) for s in samples]
    median = statistics.median(samples) if value is None else value
    spread = 0.0
    if len(samples) > 2 and median:
        spread = (quantile(samples, 0.75) - quantile(samples, 0.25)) / abs(median)
    return {
        "value": median,
        "unit": unit,
        "kind": kind,
        "spread": spread,
        "samples": len(samples),
    }


def turns(labels, round_number):
    """The order to measure in, reversed every other round to cancel drift."""
    return list(labels) if round_number % 2 == 0 else list(labels)[::-1]


def command(args, **kw):
    done = subprocess.run(args, capture_output=True, text=True, **kw)
    if done.returncode != 0:
        sys.exit(f"failed: {' '.join(map(str, args))}\n{done.stdout}\n{done.stderr}")
    return done.stdout


# ---------------------------------------------------------------- environment

def base_env(config="default", runtime=None):
    """A fixed environment, so your own config and shell do not leak in."""
    env = {
        "HOME": str(WORK / "home"),
        "XDG_CONFIG_HOME": str(WORK / "cfg" / config),
        "XDG_RUNTIME_DIR": str(runtime or WORK / "run"),
        "PATH": "/usr/local/bin:/usr/bin:/bin",
        "USER": "bench",
        "SHELL": shutil.which("bash") or "/bin/sh",
        "TERM": "xterm-256color",
        "LANG": "C.UTF-8",
    }
    # What the desktop is, which the WM row reads.
    for key in ("XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE", "DESKTOP_SESSION",
                "WAYLAND_DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK"):
        if key in os.environ:
            env[key] = os.environ[key]
    Path(env["HOME"]).mkdir(parents=True, exist_ok=True)
    Path(env["XDG_RUNTIME_DIR"]).mkdir(parents=True, exist_ok=True)
    return env


CONFIGS = {
    "default": "",
    "commands": "\n".join(
        ['modules = ["os", "kernel", "custom"]']
        + [f'[[custom]]\nlabel = "c{i}"\ncommand = "echo {i}"' for i in range(5)]
    ),
    "allmodules": 'modules = ["os","host","kernel","uptime","packages","shell",'
                  '"wm","terminal","cpu","gpu","memory","swap","disks","display",'
                  '"font","battery","temperature","shell_path","os_age","colors"]',
    "borders_cells": 'border_left = "07"\nborder_bottom = "12"\n'
                     'border_render = "cells"',
    "borders_image": 'border_left = "07"\nborder_bottom = "12"\n'
                     'border_render = "image"',
    # A bit of everything: raw art, borders, grey, live rows.
    "fancy": 'animation = "butterfly"\nstyle = "raw"\nwidth = 62\n'
             'info_style = "minimal"\ngray = true\nlive = true\n'
             'border_left = "07"\nborder_bottom = "12"\nborder_render = "image"',
    "live": "live = true\nlive_interval = 0.5",
}


def write_configs():
    for name, text in CONFIGS.items():
        directory = WORK / "cfg" / name / "animfetch"
        directory.mkdir(parents=True, exist_ok=True)
        (directory / "config.toml").write_text(text + "\n")


# ----------------------------------------------------------------- a terminal

class Terminal:
    """A command running on a pseudo-terminal of its own."""

    def __init__(self, argv, env, cols=120, rows=40):
        self.master, slave = os.openpty()
        self.resize(cols, rows)

        def controlling():
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.started = time.perf_counter()
        self.process = subprocess.Popen(
            argv, env=env, stdin=slave, stdout=slave, stderr=slave,
            start_new_session=True, preexec_fn=controlling, close_fds=True,
        )
        os.close(slave)
        self.output = bytearray()

    def resize(self, cols, rows):
        # Ten by twenty pixels a cell, which picture borders are sized from.
        size = struct.pack("HHHH", rows, cols, cols * 10, rows * 20)
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, size)

    def read(self, timeout):
        """Take whatever arrives within `timeout` seconds."""
        if not select.select([self.master], [], [], max(timeout, 0))[0]:
            return b""
        try:
            data = os.read(self.master, 1 << 16)
        except OSError:
            data = b""
            time.sleep(min(max(timeout, 0), 0.001))
        self.output += data
        return data

    def drain(self, seconds):
        end = time.perf_counter() + seconds
        mark = len(self.output)
        while (left := end - time.perf_counter()) > 0:
            self.read(min(left, 0.05))
        return bytes(self.output[mark:])

    def wait_for(self, needle, since=0, timeout=10.0):
        end = time.perf_counter() + timeout
        while self.output.find(needle, since) < 0:
            if time.perf_counter() > end:
                tail = bytes(self.output[-400:])
                raise RuntimeError(f"never saw {needle!r}; last output: {tail!r}")
            self.read(0.05)
        return time.perf_counter()

    def send(self, data):
        os.write(self.master, data)

    def until_exit(self, timeout=120.0):
        end = time.perf_counter() + timeout
        while self.process.poll() is None:
            if time.perf_counter() > end:
                raise RuntimeError("command did not finish")
            self.read(0.01)
        while self.read(0.0):
            pass
        return self.process.returncode

    def close(self):
        if self.process.poll() is None:
            try:
                os.killpg(self.process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.process.wait()
        os.close(self.master)


# ---------------------------------------------------------------------- build

def build_measure():
    WORK.mkdir(parents=True, exist_ok=True)
    source = BENCH / "measure.c"
    if MEASURE.exists() and MEASURE.stat().st_mtime > source.stat().st_mtime:
        return
    command(["cc", "-O2", "-static", "-Wall", "-o", str(MEASURE), str(source)])


def cargo(args, target):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    return command(["cargo", *args], cwd=ROOT, env=env)


def build_binaries(destination):
    """The two binaries a saved run keeps: the program and its microbenchmarks."""
    destination.mkdir(parents=True, exist_ok=True)
    target = WORK / "target"
    cargo(["build", "--release", "--locked"], target)
    shutil.copy2(target / "release" / "animfetch", destination / "animfetch")

    messages = cargo(["test", "--release", "--locked", "--no-run",
                      "--message-format=json"], target)
    for line in messages.splitlines():
        entry = json.loads(line)
        if entry.get("executable") and entry.get("profile", {}).get("test"):
            shutil.copy2(entry["executable"], destination / "microbench")
            return
    sys.exit("cargo did not report a test binary")


def bench_build(reps):
    target = WORK / "target-build"
    out = {}

    def timed(args):
        start = time.perf_counter()
        cargo(args, target)
        return time.perf_counter() - start

    for name, args in [
        ("release", ["build", "--release", "--locked"]),
        ("debug", ["build", "--locked"]),
        ("check", ["check", "--locked"]),
    ]:
        clean, incremental = [], []
        for _ in range(reps):
            shutil.rmtree(target, ignore_errors=True)
            clean.append(timed(args))
        for _ in range(reps):
            os.utime(ROOT / "src" / "main.rs")
            incremental.append(timed(args))
        out[f"build/{name}/clean_s"] = metric(clean, "s", "build")
        out[f"build/{name}/incremental_s"] = metric(incremental, "s", "build")
        say(f"  {name}: clean {statistics.median(clean):.2f}s, "
            f"incremental {statistics.median(incremental):.2f}s")

    for name, extra in [("default", []), ("no_default_features", ["--no-default-features"])]:
        cargo(["build", "--release", "--locked", *extra], target)
        binary = target / "release" / "animfetch"
        out[f"size/{name}/binary_bytes"] = metric([binary.stat().st_size], "B", "size")
        for line in command(["size", "-A", str(binary)]).splitlines():
            parts = line.split()
            if len(parts) == 3 and parts[0] in (".text", ".rodata", ".data", ".bss",
                                                ".eh_frame", ".data.rel.ro"):
                out[f"size/{name}/section{parts[0]}_bytes"] = metric(
                    [int(parts[1])], "B", "size")

    tree = cargo(["tree", "--locked", "-e", "normal", "--prefix", "none"], target)
    crates = {line.replace(" (*)", "") for line in tree.splitlines() if line.strip()}
    out["size/dependencies/crates"] = metric([len(crates) - 1], "crates", "count")

    lines = sum(len(p.read_text().splitlines())
                for p in (ROOT / "src").rglob("*.rs") if p.name != "bench.rs")
    out["size/source/rust_lines"] = metric([lines], "lines", "info")

    cargo(["test", "--release", "--locked", "--no-run"], target)
    runs = []
    for _ in range(reps):
        start = time.perf_counter()
        report = cargo(["test", "--release", "--locked"], target)
        runs.append(time.perf_counter() - start)
    passed = sum(int(line.split("passed")[0].split()[-1])
                 for line in report.splitlines() if line.startswith("test result"))
    out["build/test/run_s"] = metric(runs, "s", "build")
    out["build/test/tests_passed"] = metric([passed], "tests", "info")
    shutil.rmtree(target, ignore_errors=True)
    return out


# -------------------------------------------------------------------- startup

def startup_scenarios():
    """name, arguments, config, terminal size (None is a pipe), extra env."""
    normal = (120, 40)
    kitty = {"TERM": "xterm-kitty"}
    scenarios = [
        ("version", ["--version"], "default", None, {}),
        ("help", ["--help"], "default", None, {}),
        ("list", ["--list"], "default", None, {}),
        ("list_borders", ["--list-borders"], "default", None, {}),
        ("once_piped", ["--once"], "default", None, {}),
        ("once", ["--once"], "default", normal, {}),
        ("once_large_terminal", ["--once", "-W", "0", "-H", "0"], "default", (250, 70), {}),
        ("once_no_art", ["--once", "--no-art"], "default", normal, {}),
        ("once_gray", ["--once", "--no-color"], "default", normal, {}),
        ("once_anim_small", ["--once", "-a", "saturn"], "default", normal, {}),
        ("once_anim_largest", ["--once", "-a", "gojo-dance", "--style", "raw"],
         "default", normal, {}),
        ("once_all_modules", ["--once"], "allmodules", normal, {}),
        ("once_5_commands", ["--once"], "commands", normal, {}),
        ("once_borders_cells", ["--once"], "borders_cells", normal, {}),
        ("once_borders_image", ["--once"], "borders_image", normal, kitty),
        ("once_fancy", ["--once"], "fancy", normal, kitty),
    ]
    for style in ("half", "quad", "ramp", "raw"):
        scenarios.append((f"once_style_{style}", ["--once", "--style", style],
                          "default", normal, {}))
    for info in ("classic", "boxed", "tree", "sections", "chips", "iconic",
                 "card", "minimal"):
        scenarios.append((f"once_info_{info}", ["--once", "--info", info],
                          "default", normal, {}))
    scenarios.append(("once_bonsai", ["--once", "-a", "bonsai", "--seed", "7"],
                      "default", normal, {}))
    scenarios.append(("once_bonsai_pixels", ["--once", "-a", "bonsai", "--seed", "7"],
                      "default", normal, kitty))
    return scenarios


def able(bins, args):
    """The binaries that can run these arguments: an older one has no bonsai."""
    if "bonsai" not in args:
        return list(bins)
    found = []
    for label, directory in bins.items():
        listed = subprocess.run([str(directory / "animfetch"), "--list"], text=True,
                                env=base_env(), capture_output=True).stdout
        if any("bonsai" in line.split() for line in listed.splitlines()):
            found.append(label)
    return found


def measured(binary, args, env, size, runs, warmup):
    """Run `measure` over one command; its samples, and what one run printed."""
    out = WORK / "samples.jsonl"
    argv = [str(MEASURE), str(out), str(runs), str(warmup), "--", str(binary), *args]
    if size is None:
        done = subprocess.run(argv, env=env, capture_output=True,
                              stdin=subprocess.DEVNULL, start_new_session=True)
        if done.returncode:
            sys.exit(f"{binary} {args} failed: {done.stderr.decode()}")
        printed = len(done.stdout)
    else:
        terminal = Terminal(argv, env, *size)
        try:
            if terminal.until_exit():
                sys.exit(f"{binary} {args} failed: {bytes(terminal.output[-500:])!r}")
            printed = len(terminal.output)
        finally:
            terminal.close()
    samples = [json.loads(line) for line in out.read_text().splitlines()]
    return samples, printed / (runs + warmup)


def startup_metrics(prefix, samples, printed):
    def column(key, scale=1.0):
        return [s[key] * scale for s in samples]

    out = {
        f"{prefix}/wall_ms": metric(column("wall_ns", 1e-6), "ms", "time"),
        f"{prefix}/cpu_ms": metric(
            [(s["user_us"] + s["sys_us"]) / 1000 for s in samples], "ms", "time"),
        f"{prefix}/max_rss_kb": metric(column("max_rss_kb"), "KiB", "memory"),
        f"{prefix}/page_faults": metric(column("minor_faults"), "faults", "memory"),
        f"{prefix}/output_bytes": metric([printed], "B", "count"),
    }
    if all(s["instructions"] >= 0 for s in samples):
        out[f"{prefix}/instructions"] = metric(
            column("instructions"), "instr", "cpu_counter")
        out[f"{prefix}/cycles"] = metric(column("cycles"), "cycles", "time")
    return out


def bench_startup(bins, rounds, runs):
    results = {label: {} for label in bins}
    scenarios = startup_scenarios() + [
        ("play_2s", ["--play", "-s", "2"], "default", (120, 40), {}),
    ]
    for name, args, config, size, extra in scenarios:
        env = {**base_env(config), **extra}
        playing = name.startswith("play")
        n_rounds, n_runs = (min(rounds, 3), 1) if playing else (rounds, runs)
        taking = able(bins, args)
        samples = {label: [] for label in taking}
        printed = {label: [] for label in taking}
        for r in range(n_rounds):
            for label in turns(taking, r):
                got, size_out = measured(bins[label] / "animfetch", args, env, size,
                                         n_runs, 0 if playing else 2)
                samples[label] += got
                printed[label].append(size_out)
        for label in taking:
            results[label].update(startup_metrics(
                f"startup/{name}", samples[label], statistics.median(printed[label])))
        say("  " + name.ljust(24) + "  ".join(
            f"{l}: {results[l][f'startup/{name}/wall_ms']['value']:.2f}ms" for l in taking))
    return results


# -------------------------------------------------------------------- runtime

def proc_snapshot(pid):
    base = Path("/proc") / str(pid)
    cpu_ns = sum(int((task / "schedstat").read_text().split()[0])
                 for task in (base / "task").iterdir())
    io = dict(line.split(": ") for line in (base / "io").read_text().splitlines())
    status = dict(line.split(":\t", 1)
                  for line in (base / "status").read_text().splitlines() if ":\t" in line)
    faults = int((base / "stat").read_text().rsplit(")", 1)[1].split()[7])
    return {
        "cpu_ns": cpu_ns,
        "write_calls": int(io["syscw"]),
        "read_calls": int(io["syscr"]),
        "wakeups": int(status["voluntary_ctxt_switches"]),
        "faults": faults,
        "rss": int(status["VmRSS"].split()[0]),
        "peak_rss": int(status["VmHWM"].split()[0]),
    }


def memory_rollup(pid):
    text = (Path("/proc") / str(pid) / "smaps_rollup").read_text()
    found = {}
    for line in text.splitlines()[1:]:
        key, value = line.split(":", 1)
        found[key] = int(value.split()[0])
    return found


class Session:
    """animfetch left running, interactive or pinned above a shell."""

    def __init__(self, binary, mode, args, config, extra, size=(120, 40)):
        runtime = WORK / "run" / f"s{time.monotonic_ns()}"
        env = {**base_env(config, runtime), **extra}
        argv = [str(binary), *args]
        if mode in ("pin", "pin_hidden"):
            # With job control the `sleep` takes the terminal from the shell,
            # as an editor would, and the pin stops painting.
            job_control = "set -m; " if mode == "pin_hidden" else ""
            script = job_control + '"$@"; sleep 600; true'
            argv = [shutil.which("bash"), "-c", script, "bash",
                    str(binary), "--pin", *args]
        self.runtime = runtime
        self.pinned = None
        self.terminal = Terminal(argv, env, *size)
        try:
            if mode == "pin_hidden":
                self.terminal.drain(1.0)
            else:
                self.first_paint = (self.terminal.wait_for(END_PAINT)
                                    - self.terminal.started)
            if mode == "interactive":
                self.pid = self.terminal.process.pid
            else:
                self.terminal.drain(0.2)
                pid_files = list(runtime.glob("animfetch-*.pid"))
                if len(pid_files) != 1:
                    raise RuntimeError(f"expected one pid file, found {pid_files}")
                self.pid = self.pinned = int(pid_files[0].read_text())
        except BaseException:
            self.close()
            raise

    def close(self):
        # The pinned process leaves the shell's group, so it is ended by name.
        if self.pinned is None:
            for path in self.runtime.glob("animfetch-*.pid"):
                self.pinned = int(path.read_text())
        if self.pinned is not None:
            try:
                os.kill(self.pinned, signal.SIGKILL)
            except ProcessLookupError:
                pass
        self.terminal.close()
        shutil.rmtree(self.runtime, ignore_errors=True)


RUNTIME = [
    # name, mode, arguments, config, extra env, terminal size
    ("pin_default", "pin", [], "default", {}, (120, 40)),
    ("pin_60fps", "pin", ["--fps", "60"], "default", {}, (120, 40)),
    ("pin_large_60fps", "pin", ["--fps", "60", "-W", "0", "-H", "0"], "default", {},
     (250, 70)),
    ("pin_raw_coloured_60fps", "pin",
     ["--fps", "60", "-a", "gojo-dance", "--style", "raw"], "default", {}, (120, 40)),
    ("pin_fancy", "pin", [], "fancy", {"TERM": "xterm-kitty"}, (120, 40)),
    ("pin_live", "pin", [], "live", {}, (120, 40)),
    ("pin_hidden", "pin_hidden", [], "default", {}, (120, 40)),
    ("interactive_idle", "interactive", [], "default", {}, (120, 40)),
    ("interactive_60fps", "interactive", ["--fps", "60"], "default", {}, (120, 40)),
    ("interactive_live", "interactive", [], "live", {}, (120, 40)),
    ("pin_bonsai", "pin", ["-a", "bonsai", "--seed", "7"], "default", {}, (120, 40)),
    ("pin_bonsai_pixels", "pin", ["-a", "bonsai", "--seed", "7"], "default",
     {"TERM": "xterm-kitty"}, (120, 40)),
    ("pin_bonsai_60fps", "pin", ["-a", "bonsai", "--seed", "7", "--fps", "60"],
     "default", {}, (120, 40)),
]


def sample_runtime(binary, scenario, seconds):
    _, mode, args, config, extra, size = scenario
    session = Session(binary, mode, args, config, extra, size)
    try:
        session.terminal.drain(1.0)
        counters = subprocess.Popen(
            [str(MEASURE), "--attach", str(session.pid), str(int(seconds * 1000))],
            stdout=subprocess.PIPE, text=True)
        before = proc_snapshot(session.pid)
        start = time.perf_counter()
        output = session.terminal.drain(seconds)
        elapsed = time.perf_counter() - start
        after = proc_snapshot(session.pid)
        memory = memory_rollup(session.pid)
        hardware = json.loads(counters.communicate()[0])
    finally:
        session.close()

    delta = {k: after[k] - before[k] for k in before}
    frames = output.count(END_PAINT)
    sample = {
        "cpu_ms_per_s": delta["cpu_ns"] / 1e6 / elapsed,
        "frames_per_s": frames / elapsed,
        "bytes_per_s": len(output) / elapsed,
        "write_calls_per_s": delta["write_calls"] / elapsed,
        "read_calls_per_s": delta["read_calls"] / elapsed,
        "wakeups_per_s": delta["wakeups"] / elapsed,
        "page_faults_per_s": delta["faults"] / elapsed,
        "rss_kb": after["rss"],
        "peak_rss_kb": after["peak_rss"],
        "pss_kb": memory.get("Pss", 0),
        "private_dirty_kb": memory.get("Private_Dirty", 0),
    }
    if hardware["instructions"] >= 0:
        sample["instructions_per_s"] = hardware["instructions"] / elapsed
    if frames:
        sample["cpu_us_per_frame"] = delta["cpu_ns"] / 1e3 / frames
        sample["bytes_per_frame"] = len(output) / frames
        if hardware["instructions"] >= 0:
            sample["instructions_per_frame"] = hardware["instructions"] / frames
    return sample


RUNTIME_KINDS = {
    "cpu_ms_per_s": ("ms/s", "time"),
    "cpu_us_per_frame": ("us", "time"),
    "frames_per_s": ("fps", "info"),
    "bytes_per_s": ("B/s", "cpu_counter"),
    "bytes_per_frame": ("B", "count"),
    "write_calls_per_s": ("/s", "cpu_counter"),
    "read_calls_per_s": ("/s", "cpu_counter"),
    "wakeups_per_s": ("/s", "time"),
    "page_faults_per_s": ("/s", "time"),
    "rss_kb": ("KiB", "memory"),
    "peak_rss_kb": ("KiB", "memory"),
    "pss_kb": ("KiB", "memory"),
    "private_dirty_kb": ("KiB", "memory"),
    "instructions_per_s": ("instr/s", "cpu_counter"),
    "instructions_per_frame": ("instr", "cpu_counter"),
}


def bench_runtime(bins, rounds, seconds):
    results = {label: {} for label in bins}
    for scenario in RUNTIME:
        name = scenario[0]
        taking = able(bins, scenario[2])
        samples = {label: [] for label in taking}
        for r in range(rounds):
            for label in turns(taking, r):
                samples[label].append(
                    sample_runtime(bins[label] / "animfetch", scenario, seconds))
        for label in taking:
            for key, (unit, kind) in RUNTIME_KINDS.items():
                values = [s[key] for s in samples[label] if key in s]
                if values:
                    results[label][f"runtime/{name}/{key}"] = metric(values, unit, kind)
        say("  " + name.ljust(24) + "  ".join(
            f"{l}: {results[l][f'runtime/{name}/cpu_ms_per_s']['value']:.3f}ms CPU/s"
            for l in taking))
    return results


# -------------------------------------------------------------------- latency

def keystroke_latency(binary, count, args):
    """Key pressed to prompt redrawn, at moments spread across the frame."""
    session = Session(binary, "interactive", args, "default", {})
    terminal = session.terminal
    times = []
    try:
        terminal.drain(0.5)
        typed = 0
        for _ in range(count):
            terminal.drain(random.uniform(0.005, 0.09))
            typed += 1
            mark = len(terminal.output)
            start = time.perf_counter()
            terminal.send(b"~")
            done = terminal.wait_for(("~" * typed + "█").encode(), mark)
            times.append((done - start) * 1000)
            if typed == 20:
                terminal.send(b"\x15")  # Ctrl-U
                terminal.drain(0.1)
                typed = 0
    finally:
        session.close()
    return times


def command_latency(binary, count):
    """Enter pressed on `true` to the next empty prompt."""
    session = Session(binary, "interactive", [], "default", {})
    terminal = session.terminal
    times = []
    try:
        for _ in range(count):
            terminal.drain(0.15)
            mark = len(terminal.output)
            terminal.send(b"true")
            terminal.wait_for("true█".encode(), mark)
            mark = len(terminal.output)
            start = time.perf_counter()
            terminal.send(b"\r")
            done = terminal.wait_for("$ █".encode(), mark)
            times.append((done - start) * 1000)
    finally:
        session.close()
    return times


def resize_latency(binary, count):
    """Terminal resized to the pane painted again at the new size."""
    session = Session(binary, "interactive", [], "default", {})
    terminal = session.terminal
    times = []
    try:
        for i in range(count):
            terminal.drain(random.uniform(0.1, 0.2))
            mark = len(terminal.output)
            start = time.perf_counter()
            terminal.resize(*((100, 35) if i % 2 == 0 else (120, 40)))
            terminal.wait_for(CLEAR_SCREEN, mark)
            cleared = terminal.output.find(CLEAR_SCREEN, mark)
            done = terminal.wait_for(END_PAINT, cleared)
            times.append((done - start) * 1000)
    finally:
        session.close()
    return times


def first_paint(binary, mode, count):
    times = []
    for _ in range(count):
        session = Session(binary, mode, [], "default", {})
        times.append(session.first_paint * 1000)
        session.close()
    return times


def bench_latency(bins, rounds, scale):
    probes = [
        ("keystroke", lambda b: keystroke_latency(b, 100 // scale, [])),
        ("keystroke_60fps", lambda b: keystroke_latency(b, 100 // scale, ["--fps", "60"])),
        ("command_true", lambda b: command_latency(b, 30 // scale)),
        ("resize_redraw", lambda b: resize_latency(b, 20 // scale)),
        ("first_paint_interactive", lambda b: first_paint(b, "interactive", 20 // scale)),
        ("first_paint_pin", lambda b: first_paint(b, "pin", 20 // scale)),
    ]
    results = {label: {} for label in bins}
    for name, probe in probes:
        samples = {label: [] for label in bins}
        for r in range(rounds):
            for label in turns(bins, r):
                samples[label].append(probe(bins[label] / "animfetch"))
        for label in bins:
            everything = [t for batch in samples[label] for t in batch]
            for tag, q in (("p50", 0.5), ("p95", 0.95), ("p99", 0.99)):
                # The spread is between rounds: how well the figure repeats.
                per_round = [quantile(batch, q) for batch in samples[label]]
                results[label][f"latency/{name}/{tag}_ms"] = metric(
                    per_round, "ms", "time" if tag == "p50" else "tail",
                    value=quantile(everything, q))
        say("  " + name.ljust(24) + "  ".join(
            f"{l}: p50 {results[l][f'latency/{name}/p50_ms']['value']:.3f}ms" for l in bins))
    return results


# ---------------------------------------------------------------------- micro

def bench_micro(bins, rounds, samples, name_filter):
    collected = {label: {} for label in bins}
    for r in range(rounds):
        for label in turns(bins, r):
            env = {**base_env(), "BENCH_SAMPLES": str(samples)}
            if name_filter:
                env["BENCH_FILTER"] = name_filter
            report = command(
                [str(bins[label] / "microbench"), "bench::microbenchmarks", "--exact",
                 "--ignored", "--nocapture", "--test-threads=1"], env=env)
            for line in report.splitlines():
                if line.startswith("BENCH\t"):
                    entry = json.loads(line.split("\t", 1)[1])
                    collected[label].setdefault(entry["name"], []).append(entry)
            say(f"  round {r + 1}/{rounds}: {label} done")

    results = {label: {} for label in bins}
    for label, benches in collected.items():
        for name, entries in benches.items():
            prefix = f"micro/{name}"
            times = metric([e["ns"] for e in entries], "ns", "time")
            # Whichever is wider: spread between rounds, or within one.
            within = statistics.median(
                (e["ns_p75"] - e["ns_p25"]) / e["ns"] for e in entries)
            times["spread"] = max(times["spread"], within)
            results[label][f"{prefix}/ns"] = times
            results[label][f"{prefix}/allocs"] = metric(
                [e["allocs"] for e in entries], "allocs", "count")
            results[label][f"{prefix}/alloc_bytes"] = metric(
                [e["alloc_bytes"] for e in entries], "B", "count")
            if all(e["instructions"] is not None for e in entries):
                results[label][f"{prefix}/instructions"] = metric(
                    [e["instructions"] for e in entries], "instr", "cpu_counter")
    return results


# ------------------------------------------------------------------ reporting

def describe_machine():
    def read(path, default="?"):
        try:
            return Path(path).read_text().strip()
        except OSError:
            return default

    cpu = next((l.split(":", 1)[1].strip()
                for l in read("/proc/cpuinfo").splitlines()
                if l.startswith("model name")), "?")
    git = lambda *a: subprocess.run(["git", *a], cwd=ROOT, capture_output=True,
                                    text=True).stdout.strip()
    return {
        "date": datetime.datetime.now().isoformat(timespec="seconds"),
        "commit": git("rev-parse", "HEAD"),
        "uncommitted_files": git("status", "--porcelain").splitlines(),
        "rustc": command(["rustc", "--version"]).strip(),
        "cpu": cpu,
        "cpus": os.cpu_count(),
        "kernel": platform.release(),
        "governor": read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "load_average": list(os.getloadavg()),
        "perf_event_paranoid": read("/proc/sys/kernel/perf_event_paranoid"),
    }


def human(value, unit):
    if unit in ("B", "B/s", "instr", "instr/s", "cycles", "allocs") and abs(value) >= 1000:
        for limit, suffix in ((1e9, "G"), (1e6, "M"), (1e3, "k")):
            if abs(value) >= limit:
                return f"{value / limit:.2f}{suffix} {unit}"
    if unit == "ns":
        for limit, name in ((1e9, "s"), (1e6, "ms"), (1e3, "us")):
            if value >= limit:
                return f"{value / limit:.2f} {name}"
    if value == int(value) and abs(value) < 1e7:
        return f"{int(value)} {unit}"
    return f"{value:.3f} {unit}" if abs(value) < 100 else f"{value:.1f} {unit}"


def tables(metrics):
    """One table per suite: a row for each scenario, a column for each metric."""
    suites = {}
    for key, m in metrics.items():
        suite, rest = key.split("/", 1)
        scenario, name = rest.rsplit("/", 1)
        suites.setdefault(suite, {}).setdefault(scenario, {})[name] = m

    lines = []
    for suite, scenarios in suites.items():
        lines += [f"## {suite}", ""]
        # Scenarios that report the same things share a table.
        groups = {}
        for scenario, found in scenarios.items():
            groups.setdefault(tuple(found), []).append(scenario)
        for columns, names in groups.items():
            lines.append("| scenario | " + " | ".join(columns) + " |")
            lines.append("|---" * (len(columns) + 1) + "|")
            for scenario in names:
                cells = [human(scenarios[scenario][c]["value"], scenarios[scenario][c]["unit"])
                         for c in columns]
                lines.append(f"| {scenario} | " + " | ".join(cells) + " |")
            lines.append("")
    return lines


def write_report(directory, label, data):
    machine = data["machine"]
    lines = [f"# Benchmark: {label}", ""]
    lines += [f"- {key}: {value}" for key, value in machine.items()
              if key != "uncommitted_files"]
    lines += [f"- uncommitted files: {len(machine['uncommitted_files'])}", ""]
    lines += tables(data["metrics"])
    (directory / "report.md").write_text("\n".join(lines) + "\n")


def save(label, metrics, machine):
    directory = RESULTS / label
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "results.json"
    # A partial run (`--only`) replaces its own suites and leaves the rest.
    if path.exists():
        old = json.loads(path.read_text())["metrics"]
        fresh = {key.split("/")[0] for key in metrics}
        metrics = {**{k: v for k, v in old.items() if k.split("/")[0] not in fresh},
                   **metrics}
    data = {"machine": machine, "metrics": metrics}
    path.write_text(json.dumps(data, indent=1) + "\n")
    write_report(directory, label, data)
    return directory


def load(label):
    path = RESULTS / label / "results.json"
    if not path.exists():
        sys.exit(f"no saved run named {label!r} (looked for {path})")
    return json.loads(path.read_text())


def judge(key, a, b):
    """(relative change, verdict) for one metric measured twice."""
    if a["value"] == b["value"]:
        return 0.0, "same"
    if not a["value"]:
        return None, "changed"
    change = (b["value"] - a["value"]) / abs(a["value"])
    floor = FLOOR[b["kind"]]
    if floor is None:
        return change, "info"
    # The painter's instruction counts shift with where the heap puts its
    # buffers: 4.5% was seen between two runs of one binary.
    if key.startswith("micro/pane/") and key.endswith("/instructions"):
        floor = 0.06
    threshold = floor if b["kind"] in ("count", "size") else max(
        floor, 1.5 * max(a["spread"], b["spread"]))
    # A few pages either way is the allocator and the loader, not the code.
    tiny = b["kind"] == "memory" and abs(b["value"] - a["value"]) < 64
    # A tenth of a millisecond of CPU a second is within what the clock speed
    # alone moves, and a large fraction of a process that is nearly idle.
    tiny = tiny or (key.endswith("/cpu_ms_per_s")
                    and abs(b["value"] - a["value"]) < 0.1)
    if abs(change) <= threshold or tiny:
        return change, "same"
    return change, "better" if change < 0 else "WORSE"


def compare(label_a, label_b, a, b, destination, show_all):
    rows = []
    for key in a["metrics"]:
        if key in b["metrics"]:
            x, y = a["metrics"][key], b["metrics"][key]
            change, verdict = judge(key, x, y)
            rows.append((key, x, y, change, verdict))

    lines = [f"# {label_a} -> {label_b}", ""]
    for key in ("cpu", "kernel", "rustc", "governor"):
        if a["machine"].get(key) != b["machine"].get(key):
            lines.append(f"**Warning:** {key} differs: {a['machine'].get(key)} "
                         f"vs {b['machine'].get(key)}")
    lines += ["Lower is better throughout. `same` means within the noise.", ""]

    lines += ["## Summary", "", "| suite | better | worse | same |", "|---|---|---|---|"]
    suites = list(dict.fromkeys(r[0].split("/")[0] for r in rows))
    for suite in suites:
        verdicts = [r[4] for r in rows if r[0].startswith(suite + "/")]
        lines.append(f"| {suite} | {verdicts.count('better')} | "
                     f"{verdicts.count('WORSE')} | {verdicts.count('same')} |")
    lines.append("")

    def table(title, chosen):
        out = [f"## {title}", ""]
        if not chosen:
            return out + ["None.", ""]
        out += [f"| metric | {label_a} | {label_b} | change |", "|---|---|---|---|"]
        for key, x, y, change, _ in chosen:
            shown = "n/a" if change is None else f"{change:+.1%}"
            out.append(f"| {key} | {human(x['value'], x['unit'])} | "
                       f"{human(y['value'], y['unit'])} | {shown} |")
        return out + [""]

    def size(row):
        return -abs(row[3] or 0)

    lines += table("Worse", sorted((r for r in rows if r[4] == "WORSE"), key=size))
    lines += table("Better", sorted((r for r in rows if r[4] == "better"), key=size))
    if show_all:
        lines += table("Everything", rows)

    for label, own, other in ((label_a, a, b), (label_b, b, a)):
        missing = sorted(set(own["metrics"]) - set(other["metrics"]))
        if missing:
            lines += [f"## Only in {label}", ""] + [f"- {k}" for k in missing] + [""]

    text = "\n".join(lines) + "\n"
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(text)
    print(text)
    say(f"written to {destination}")


# ------------------------------------------------------------------- commands

def measure_all(bins, suites, quick, name_filter):
    merged = {label: {} for label in bins}

    def add(results):
        for label, metrics in results.items():
            merged[label].update(metrics)

    if "startup" in suites:
        say("startup")
        add(bench_startup(bins, *((2, 5) if quick else (6, 10))))
    if "runtime" in suites:
        say("runtime")
        add(bench_runtime(bins, *((1, 2.0) if quick else (5, 5.0))))
    if "latency" in suites:
        say("latency")
        add(bench_latency(bins, *((1, 5) if quick else (5, 1))))
    if "micro" in suites:
        say("micro")
        add(bench_micro(bins, *((1, 5) if quick else (3, 11)), name_filter))
    return merged


def check_quiet():
    load_now = os.getloadavg()[0]
    if load_now > 2.0:
        say(f"warning: load average is {load_now:.1f}; close what you can, "
            "timings will be noisy")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ("run", "ab", "compare"):
        p = sub.add_parser(name)
        if name == "run":
            p.add_argument("label")
        else:
            p.add_argument("before")
            p.add_argument("after")
            p.add_argument("--all", action="store_true",
                           help="list every metric, not only what moved")
        if name != "compare":
            p.add_argument("--only", help=f"comma-separated: {','.join(SUITES)}")
            p.add_argument("--quick", action="store_true",
                           help="few samples: checks the harness, not the program")
            p.add_argument("--filter", help="microbenchmarks whose name contains this")
        if name == "run":
            p.add_argument("--force", action="store_true",
                           help="rebuild and overwrite a saved run")
    args = parser.parse_args()

    if args.action == "compare":
        compare(args.before, args.after, load(args.before), load(args.after),
                RESULTS / args.after / f"compare-with-{args.before}.md", args.all)
        return

    if sys.platform != "linux":
        sys.exit("these benchmarks read /proc and perf counters: Linux only")
    suites = args.only.split(",") if args.only else SUITES
    if unknown := set(suites) - set(SUITES):
        sys.exit(f"unknown suite: {', '.join(unknown)}")

    build_measure()
    write_configs()
    check_quiet()
    started = time.time()

    if args.action == "run":
        directory = RESULTS / args.label
        if (directory / "results.json").exists() and not (args.force or args.only):
            sys.exit(f"{args.label!r} already exists; --force to overwrite it")
        machine = describe_machine()
        say("building")
        build_binaries(directory / "bin")
        metrics = {}
        if "build" in suites:
            say("build")
            metrics.update(bench_build(1 if args.quick else 3))
        metrics.update(measure_all({args.label: directory / "bin"}, suites,
                                   args.quick, args.filter)[args.label])
        save(args.label, metrics, machine)
        say(f"saved {directory / 'report.md'}")
    else:
        bins = {label: RESULTS / label / "bin" for label in (args.before, args.after)}
        if args.before == args.after:
            sys.exit("ab needs two different runs")
        for label, directory in bins.items():
            for file in ("animfetch", "microbench"):
                if not (directory / file).exists():
                    sys.exit(f"{directory / file} is missing; `run {label}` makes it")
        suites = [s for s in suites if s != "build"]
        machine = describe_machine()
        measured_now = measure_all(bins, suites, args.quick, args.filter)
        sides = {}
        for label in bins:
            saved = load(label)["metrics"]
            # Build figures cannot be taken from a binary; use the saved ones.
            kept = {k: v for k, v in saved.items()
                    if k.split("/")[0] in ("build", "size")}
            sides[label] = {"machine": machine,
                            "metrics": {**kept, **measured_now[label]}}
        destination = RESULTS / args.after / f"ab-with-{args.before}.md"
        compare(args.before, args.after, sides[args.before], sides[args.after],
                destination, args.all)
    say(f"took {(time.time() - started) / 60:.1f} min")


if __name__ == "__main__":
    main()
