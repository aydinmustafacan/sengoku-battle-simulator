"""Downloads the recordings named in sources.py into assets/local/audio.

    python tools/audio/fetch_sources.py

Needed once, and only to build sounds anew: about 800 MB. Files that are there
already are left alone, so it can be stopped and started again.
"""

import json
import time
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import quote
from urllib.request import urlopen

from sources import INSTRUMENT_FOLDERS, INSTRUMENTS, RECORDED, RECORDINGS


def fetch(job):
    url, path = job
    if path.exists():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    for attempt in range(3):
        try:
            data = urlopen(url, timeout=120).read()
            break
        except OSError:
            if attempt == 2:
                raise
            time.sleep(5)
    assert data[:4] == b"RIFF", f"{url} is no WAV file"
    path.write_bytes(data)
    print(path.name, flush=True)


jobs = []
for item, names in RECORDED.items():
    for name in names:
        jobs.append((f"https://archive.org/download/{item}/{quote(name)}", RECORDINGS / item / name.replace("/", "__")))
for repo, folders in INSTRUMENT_FOLDERS.items():
    tree = json.load(urlopen(f"https://api.github.com/repos/sgossner/{repo}/git/trees/master?recursive=1", timeout=60))["tree"]
    for path in (t["path"] for t in tree):
        if path.lower().endswith(".wav") and path.rsplit("/", 1)[0] in folders:
            jobs.append((f"https://raw.githubusercontent.com/sgossner/{repo}/master/{quote(path)}", INSTRUMENTS / repo / path))
with ThreadPoolExecutor(6) as pool:
    list(pool.map(fetch, jobs))
print(f"{len(jobs)} recordings in place")
