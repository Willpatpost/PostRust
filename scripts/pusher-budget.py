"""Run one Pusher workload under the sampled limits in the MVP runbook."""

import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import time


def limit(name):
    value = int(os.environ[name])
    if value <= 0:
        raise SystemExit(f"{name} must be positive")
    return value


def target_bytes(target):
    # CMake can rename a temporary object between du's directory read and
    # stat. Discard that incomplete measurement. Never accept a partial size.
    for attempt in range(3):
        result = subprocess.run(["du", "-sk", target], env=dict(os.environ, LC_ALL="C"),
                                capture_output=True, text=True)
        if result.returncode == 0:
            return int(result.stdout.split()[0]) * 1024
        errors = result.stderr.splitlines()
        if (attempt == 2 or not target.is_dir() or not errors
                or not all(line.endswith(": No such file or directory") for line in errors)):
            raise SystemExit(result.stderr or "Cannot measure the target directory")
        print("Retrying target measurement after a file disappeared", file=sys.stderr)


def main(command):
    if not command:
        raise SystemExit("Usage: pusher-budget.py COMMAND [ARG ...]")
    target = Path(os.environ["CARGO_TARGET_DIR"])
    if not target.is_absolute() or not target.is_dir():
        raise SystemExit("CARGO_TARGET_DIR must be an existing absolute directory")
    target = target.resolve()
    home = Path.home().resolve()
    if home not in target.parents or home.stat().st_dev != target.stat().st_dev:
        raise SystemExit("Use a dedicated target directory on the home volume")
    target_limit = limit("POSTRUST_TARGET_MIB")
    free_floor = limit("POSTRUST_FREE_MIB")
    memory_limit = limit("POSTRUST_MEMORY_MIB")
    cgroup = None
    if sys.platform == "linux":
        cgroup = Path(os.environ["POSTRUST_CGROUP"])
        if str(os.getpid()) not in (cgroup / "cgroup.procs").read_text().split():
            raise SystemExit("POSTRUST_CGROUP must contain the calling process")
        maximum = (cgroup / "memory.max").read_text().strip()
        if maximum != "max" and memory_limit * 2**20 >= int(maximum):
            raise SystemExit("Set the memory stop below the cgroup limit")
    elif sys.platform != "darwin":
        raise SystemExit("This runbook covers macOS and Linux cgroup v2 only")

    def sample(phase, group=None):
        free = shutil.disk_usage(target).free
        used = target_bytes(target)
        pressure = None
        if cgroup:
            memory = int((cgroup / "memory.current").read_text())
        else:
            report = subprocess.check_output(["memory_pressure", "-Q"], text=True)
            pressure = int(re.search(r"(\d+)%", report)[1])
            rows = subprocess.check_output(["ps", "-axo", "pgid=,rss="]).splitlines()
            memory = sum(int(rss) * 1024 for pgid, rss in map(bytes.split, rows)
                         if int(pgid) == group)
        print(json.dumps(dict(phase=phase, time=time.time(), target_bytes=used,
                              free_bytes=free, memory_bytes=memory,
                              mac_free_percent=pressure)),
              file=log, flush=True)
        return (used < target_limit * 2**20 and free > free_floor * 2**20
                and memory < memory_limit * 2**20
                and (pressure is None or pressure > 10))

    os.environ.update(CARGO_BUILD_JOBS="2", CARGO_INCREMENTAL="0")
    with (target.parent / "resources.jsonl").open("a", encoding="utf-8") as log:
        print(json.dumps(dict(command=command, target=str(target), target_mib=target_limit,
                              free_mib=free_floor, memory_mib=memory_limit,
                              memory_scope=str(cgroup or "process group RSS"))), file=log)
        if not sample("pre"):
            raise SystemExit("Resource threshold reached before launch")
        child = subprocess.Popen(command, start_new_session=True)
        try:
            while True:
                if not sample("during", child.pid):
                    raise SystemExit("Resource threshold reached during execution")
                try:
                    child.wait(timeout=1)
                    break
                except subprocess.TimeoutExpired:
                    pass
        finally:
            if child.poll() is None:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                child.wait()
            ok = sample("post", child.pid)
            print(json.dumps(dict(exit=child.returncode, post_ok=ok)), file=log)
        if not ok:
            raise SystemExit("Resource threshold reached at completion")
        return child.returncode


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    sys.exit(main(sys.argv[1:]))
