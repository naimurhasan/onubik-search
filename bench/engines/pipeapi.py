import json
import sys
import time
import urllib.parse

PIPE = r"\\.\pipe\dockerDesktopLinuxEngine"


def call(method, path, timeout=3600):
    deadline = time.time() + timeout
    with open(PIPE, "r+b", buffering=0) as pipe:
        request = (
            f"{method} {path} HTTP/1.1\r\nHost: docker\r\n"
            "Accept: application/json\r\nConnection: close\r\n\r\n"
        ).encode("ascii")
        pipe.write(request)
        chunks = []
        while time.time() < deadline:
            data = pipe.read(65536)
            if not data:
                break
            chunks.append(data)
    return b"".join(chunks).decode("utf-8", "replace")


def pull(image):
    name, _, tag = image.rpartition(":")
    query = urllib.parse.urlencode({"fromImage": name or image, "tag": tag or "latest"})
    return call("POST", f"/v1.45/images/create?{query}")


def last_line(text):
    lines = [l for l in text.splitlines() if l.strip()]
    return lines[-1] if lines else ""


if __name__ == "__main__":
    for image in sys.argv[1:]:
        out = pull(image)
        print(f"{image} => {last_line(out)[:200]}", flush=True)
