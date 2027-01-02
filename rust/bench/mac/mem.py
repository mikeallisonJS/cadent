"""Physical footprint, resident size and CPU time of a process tree on macOS.

    python3 -I mem.py <pid> [<samples> <interval-s>]

One line per process and one for the tree. With samples, repeats and then
prints the CPU the tree used over the whole window.
"""

import ctypes
import subprocess
import sys
import time

LIBPROC = ctypes.CDLL("/usr/lib/libproc.dylib")
LIBC = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
RUSAGE_INFO_V4 = 4
USER, SYSTEM, RESIDENT, FOOTPRINT = 2, 3, 8, 9


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


def nanoseconds_per_tick():
    timebase = Timebase()
    LIBC.mach_timebase_info(ctypes.byref(timebase))
    return timebase.numer / timebase.denom


def usage(pid):
    fields = (ctypes.c_uint64 * 64)()
    if LIBPROC.proc_pid_rusage(pid, RUSAGE_INFO_V4, ctypes.byref(fields)) != 0:
        return None
    return fields


def tree(pid):
    children = subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True).stdout.split()
    return [pid] + [p for child in children for p in tree(int(child))]


def name(pid):
    return subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True,
                          text=True).stdout.strip().rsplit("/", 1)[-1]


def sample(root, label=""):
    total = {"foot": 0, "rss": 0, "cpu": 0.0}
    lines = []
    for pid in tree(root):
        fields = usage(pid)
        if fields is None:
            continue
        mib = 2 ** 20
        cpu = (fields[USER] + fields[SYSTEM]) * nanoseconds_per_tick() / 1e9
        lines.append(f"  pid={pid} {name(pid)} footprint={fields[FOOTPRINT] / mib:.1f} "
                     f"resident={fields[RESIDENT] / mib:.1f} MiB cpu={cpu:.3f} s")
        total["foot"] += fields[FOOTPRINT]
        total["rss"] += fields[RESIDENT]
        total["cpu"] += cpu
    print("\n".join(lines))
    print(f"{label}TREE procs={len(lines)} footprint={total['foot'] / 2 ** 20:.1f} "
          f"resident={total['rss'] / 2 ** 20:.1f} MiB", flush=True)
    return total


def main():
    root = int(sys.argv[1])
    if len(sys.argv) < 4:
        sample(root)
        return
    samples, interval = int(sys.argv[2]), float(sys.argv[3])
    first, started = sample(root, "t+0s "), time.monotonic()
    last = first
    for index in range(1, samples + 1):
        time.sleep(interval)
        last = sample(root, f"t+{index * interval:.0f}s ")
    wall = time.monotonic() - started
    print(f"CPU: {last['cpu'] - first['cpu']:.3f} s over {wall:.0f} s = "
          f"{100 * (last['cpu'] - first['cpu']) / wall:.3f}% of one core")


if __name__ == "__main__":
    main()
