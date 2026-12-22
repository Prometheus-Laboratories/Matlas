#!/usr/bin/env python3
"""Posts a published GitHub release of Massif to the Discord server.

Usage: discord_release.py <tag>

Reads the release (its notes and files) with `gh`, then posts:
- to DISCORD_WEBHOOK_DOWNLOAD, the version and a link to each download;
- to DISCORD_WEBHOOK_CHANGELOG, the release notes, split into messages
  of at most 2,000 characters (Discord's limit), at entry boundaries.
A webhook left unset is skipped. DRY_RUN=1 prints instead of posting.
"""
import json
import os
import subprocess
import sys
import time
import urllib.request

LIMIT = 2000


def release(tag):
    out = subprocess.run(["gh", "release", "view", tag, "--json", "name,tagName,body,url,isPrerelease,assets"], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def platform(name):
    n = name.lower()
    if "windows" in n or n.endswith((".exe", ".msi")):
        return "Windows"
    if "macos" in n or "mac" in n or n.endswith(".dmg"):
        return "macOS"
    if "linux" in n or n.endswith((".appimage", ".deb", ".rpm", ".tar.gz")):
        return "Linux"
    return "Other"


def size(n):
    return f"{n / 1_048_576:.0f} MB" if n >= 1_048_576 else f"{n / 1024:.0f} KB"


def download_message(r):
    kind = "beta" if r["isPrerelease"] else "stable"
    lines = [f"## {r['name']} is out ({kind})", ""]
    for plat in ("Windows", "macOS", "Linux", "Other"):
        files = [a for a in r["assets"] if platform(a["name"]) == plat]
        if files:
            links = " · ".join(f"[{a['name']}]({a['url']}) ({size(a['size'])})" for a in files)
            lines.append(f"**{plat}**: {links}")
    lines += ["", f"Release page and notes: <{r['url']}>"]
    return "\n".join(lines)


def split(text, limit=LIMIT):
    """Splits at blank lines (entries), then at lines, then hard."""
    parts, cur = [], ""
    for block in text.split("\n\n"):
        piece = block if not cur else "\n\n" + block
        if len(cur) + len(piece) <= limit:
            cur += piece
            continue
        if cur:
            parts.append(cur)
        cur = ""
        for line in block.split("\n"):
            while len(line) > limit:
                parts.append(line[:limit])
                line = line[limit:]
            piece = line if not cur else "\n" + line
            if len(cur) + len(piece) <= limit:
                cur += piece
            else:
                parts.append(cur)
                cur = line
    if cur.strip():
        parts.append(cur)
    return parts


def changelog_messages(r):
    body = r["body"].replace("\r\n", "\n").strip()
    # GitHub's "## New in X" heading becomes the message title.
    head = f"# {r['name']}" + (" (beta)" if r["isPrerelease"] else "")
    return split(head + "\n\n" + body)


def post(hook, content):
    if os.environ.get("DRY_RUN"):
        print(f"--- {len(content)} chars\n{content}\n")
        return
    data = json.dumps({"content": content, "allowed_mentions": {"parse": []}, "flags": 4}).encode()
    req = urllib.request.Request(hook + "?wait=true", data=data, headers={"Content-Type": "application/json", "User-Agent": "Massif release bot"})
    for attempt in range(5):
        try:
            urllib.request.urlopen(req, timeout=30).read()
            time.sleep(1)
            return
        except urllib.error.HTTPError as e:
            if e.code == 429:
                time.sleep(float(json.loads(e.read() or b"{}").get("retry_after", 2)) + 0.5)
                continue
            raise


def main():
    tag = sys.argv[1]
    r = release(tag)
    download = os.environ.get("DISCORD_WEBHOOK_DOWNLOAD", "").strip()
    changelog = os.environ.get("DISCORD_WEBHOOK_CHANGELOG", "").strip()
    if download or os.environ.get("DRY_RUN"):
        post(download, download_message(r))
    else:
        print("DISCORD_WEBHOOK_DOWNLOAD is not set: no download post.")
    if changelog or os.environ.get("DRY_RUN"):
        for m in changelog_messages(r):
            post(changelog, m)
    else:
        print("DISCORD_WEBHOOK_CHANGELOG is not set: no changelog post.")


if __name__ == "__main__":
    main()
