import json
import subprocess
import time


def run(args, timeout=600, check=True):
    res = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    if check and res.returncode != 0:
        raise RuntimeError(f"{' '.join(args)} -> {res.returncode}: {res.stderr.strip()}")
    return res.stdout.strip()


def compose(compose_file, *args, timeout=1800):
    return run(["docker", "compose", "-f", compose_file, *args], timeout=timeout)


def up(compose_file, service):
    compose(compose_file, "up", "-d", service)


def stop(compose_file, service):
    compose(compose_file, "stop", service, timeout=300)


def down(compose_file, service, volumes=False):
    args = ["rm", "-sf", service]
    compose(compose_file, *args, timeout=300)
    if volumes:
        compose(compose_file, "down", "-v", timeout=300)


def volume_bytes(volume):
    out = run(
        ["docker", "run", "--rm", "-v", f"{volume}:/v", "alpine:3.20", "du", "-sb", "/v"],
        timeout=1800,
    )
    return int(out.split()[0])


def peak_rss(container, samples):
    return max(samples) if samples else 0


def sample_rss(container):
    out = run(
        ["docker", "stats", "--no-stream", "--format", "{{.MemUsage}}", container],
        check=False,
    )
    if not out or "/" not in out:
        return 0
    return _size(out.split("/")[0].strip())


def _size(text):
    units = {"B": 1, "KiB": 1024, "MiB": 1024**2, "GiB": 1024**3, "kB": 1000, "MB": 1000**2, "GB": 1000**3}
    for unit, mult in sorted(units.items(), key=lambda kv: -len(kv[0])):
        if text.endswith(unit):
            return int(float(text[: -len(unit)]) * mult)
    return 0


def drop_vm_cache():
    run(["wsl", "-d", "docker-desktop", "sysctl", "-w", "vm.drop_caches=3"], check=False)
    time.sleep(2)


def inspect_health(container):
    out = run(["docker", "inspect", container], check=False)
    if not out:
        return "missing"
    state = json.loads(out)[0]["State"]
    return state.get("Health", {}).get("Status", state.get("Status", "unknown"))
