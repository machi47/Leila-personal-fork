"""Posts a published release to the Clancy Discord's releases channel.

The release notes' "What's new" (English) and "Novidades" (Portuguese) parts go in as two
embeds, with the download links and a link to every change on GitHub. Run by
.github/workflows/release-discord.yml with the release as JSON (the event's `release`, or
`gh api` for a release posted again by hand); the channel's webhook comes from the
DISCORD_RELEASE_WEBHOOK secret. `--dry-run` prints the message instead of sending it.

    python3 tools/release_discord.py release.json [--dry-run]
"""

import json
import os
import re
import sys
import urllib.request

# An embed's text, kept under Discord's 4096 with room for the link that follows a cut.
# (Discord takes 6000 characters in all of a message's embeds: the two languages, their links
# and the downloads.)
MOST = 2500
RED = 0xE53935
GREEN = 0x2E7D32


def part(body: str, start: str) -> str:
    """The notes from the heading that begins with `start` to the next heading of any level
    (`## ...` or `### ...`), without the heading itself."""
    lines = body.replace("\r\n", "\n").split("\n")
    out, inside = [], False
    for line in lines:
        if line.startswith("## ") and line[3:].startswith(start):
            inside = True
            continue
        if inside and re.match(r"#{2,3} ", line):
            break
        if inside and line.strip() == "---":
            break
        if inside:
            out.append(line)
    return "\n".join(out).strip()


def cut(text: str, url: str, more: str) -> str:
    if len(text) <= MOST:
        return text
    head = text[:MOST]
    # End at a line break, not inside a word or a link.
    head = head[: head.rfind("\n")] if "\n" in head else head
    return f"{head}\n\n[{more}]({url})"


def message(release: dict) -> dict:
    tag = release["tag_name"]
    version = tag.lstrip("v")
    url = release["html_url"]
    body = release.get("body") or ""
    english = part(body, "What's new") or "See the release notes on GitHub."
    portuguese = part(body, "Novidades") or "Veja as notas da versão no GitHub."
    # Windows first, then Linux.
    zips = sorted((a for a in release.get("assets", []) if a["name"].endswith(".zip")), key=lambda a: "linux" in a["name"])
    links = " · ".join(f"[{a['name']}]({a['browser_download_url']})" for a in zips)
    embeds = [
        {
            "title": f"Clancy {version}: o que há de novo",
            "url": url,
            "color": RED,
            "description": cut(portuguese, url, "Todas as novidades no GitHub"),
        },
        {
            "title": f"Clancy {version}: what's new",
            "url": url,
            "color": GREEN,
            "description": cut(english, url, "Everything on GitHub"),
        },
    ]
    downloads = {
        "title": "Download",
        "url": url,
        "color": RED,
        "description": (
            (links + "\n\n" if links else "")
            + "Quem já tem a Clancy: o launcher mostra a atualização no Início, é um clique. "
            "Todas as mudanças / every change: " + url
        ),
    }
    embeds.append(downloads)
    return {
        "content": f"**Clancy {version} saiu! · Clancy {version} is out!**",
        "embeds": embeds,
        "allowed_mentions": {"parse": []},
    }


def main() -> int:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    dry = "--dry-run" in sys.argv
    with open(args[0], encoding="utf-8") as f:
        release = json.load(f)
    if release.get("prerelease") or release.get("draft"):
        print("a test build or a draft: not posted")
        return 0
    payload = message(release)
    if dry:
        print(json.dumps(payload, ensure_ascii=False, indent=2))
        return 0
    hook = os.environ.get("DISCORD_RELEASE_WEBHOOK", "").strip()
    if not hook:
        print("::warning::DISCORD_RELEASE_WEBHOOK is not set: the release was not posted to Discord")
        return 0
    request = urllib.request.Request(
        hook,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json", "User-Agent": "clancy-release-post"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        print(f"posted to Discord: HTTP {response.status}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
