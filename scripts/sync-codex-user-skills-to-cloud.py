#!/usr/bin/env python3
"""Sync local user-level Codex skills into a skill-manager cloud registry."""

from __future__ import annotations

import argparse
import json
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path


def parse_frontmatter(content: str) -> dict[str, str]:
    if not content.startswith("---\n"):
        return {}
    end = content.find("\n---\n", 4)
    if end == -1:
        return {}

    fields: dict[str, str] = {}
    for raw_line in content[4:end].splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or ":" not in line:
            continue
        key, value = line.split(":", 1)
        value = value.strip()
        if (
            len(value) >= 2
            and value[0] == value[-1]
            and value[0] in {"'", '"'}
        ):
            value = value[1:-1]
        fields[key.strip()] = value
    return fields


def request_json(
    method: str,
    url: str,
    payload: dict | None = None,
    token: str | None = None,
) -> tuple[int, str]:
    data = None
    headers = {"Accept": "application/json"}
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = f"Bearer {token}"

    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, resp.read().decode("utf-8", errors="replace")
    except urllib.error.HTTPError as exc:
        return exc.code, exc.read().decode("utf-8", errors="replace")


def build_package(skill_file: Path, imported_at: str) -> dict:
    skill_id = skill_file.parent.name
    content = skill_file.read_text(encoding="utf-8")
    frontmatter = parse_frontmatter(content)
    name = frontmatter.get("name") or skill_id
    description = frontmatter.get("description") or f"Codex user skill: {name}"

    return {
        "id": skill_id,
        "name": name,
        "description": description,
        "type": "skill",
        "category": "codex-user",
        "tags": ["codex", "user-skill"],
        "scope": "user",
        "compatibility": "codex",
        "version": "0.1.0",
        "content": content,
        "status": "draft",
        "published_at": None,
        "upstream": {
            "source": str(skill_file.parent),
            "kind": "local",
            "commit": None,
            "path": "SKILL.md",
            "imported_at": imported_at,
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Sync ~/.codex/skills/*/SKILL.md to a skill-manager cloud registry."
    )
    parser.add_argument(
        "--skills-dir",
        default=str(Path.home() / ".codex" / "skills"),
        help="Local Codex user skills directory.",
    )
    parser.add_argument(
        "--base-url",
        default="http://wenfengyang.online",
        help="Cloud skill-manager base URL.",
    )
    parser.add_argument(
        "--token",
        default=None,
        help="Optional bearer token. Usually not needed when nginx injects auth.",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="List packages that would be synced without calling the API.",
    )
    args = parser.parse_args()

    skills_dir = Path(args.skills_dir).expanduser()
    skill_files = sorted(skills_dir.glob("*/SKILL.md"))
    if not skill_files:
        print(f"No SKILL.md files found under {skills_dir}", file=sys.stderr)
        return 1

    base_url = args.base_url.rstrip("/")
    imported_at = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    created = 0
    skipped_existing = 0
    published = 0
    errors: list[str] = []

    for skill_file in skill_files:
        package = build_package(skill_file, imported_at)
        skill_id = package["id"]

        if args.dry_run:
            print(f"DRY-RUN {skill_id}: {package['name']}")
            continue

        status, body = request_json(
            "POST",
            f"{base_url}/api/packages",
            payload=package,
            token=args.token,
        )
        if status in {200, 201}:
            created += 1
            print(f"created {skill_id}")
        elif status == 409 or "already exists" in body.lower() or "duplicate" in body.lower():
            skipped_existing += 1
            print(f"exists  {skill_id}")
        else:
            errors.append(f"{skill_id}: create failed HTTP {status}: {body[:300]}")
            print(f"error   {skill_id}: create HTTP {status}", file=sys.stderr)
            continue

        status, body = request_json(
            "POST",
            f"{base_url}/api/packages/{skill_id}/publish",
            token=args.token,
        )
        if status in {200, 201}:
            published += 1
            print(f"publish {skill_id}")
        else:
            errors.append(f"{skill_id}: publish failed HTTP {status}: {body[:300]}")
            print(f"error   {skill_id}: publish HTTP {status}", file=sys.stderr)

    print()
    print(
        json.dumps(
            {
                "skills_dir": str(skills_dir),
                "base_url": base_url,
                "found": len(skill_files),
                "created": created,
                "skipped_existing": skipped_existing,
                "published": published,
                "errors": errors,
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
