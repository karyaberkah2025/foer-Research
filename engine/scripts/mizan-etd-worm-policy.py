#!/usr/bin/env python3
"""Strict resource-scoped validation for the MIZAN EtD S3 WORM bucket policy."""
from __future__ import annotations

import fnmatch
import json
import pathlib
import sys
from typing import Any


def _strings(value: Any) -> list[str]:
    if isinstance(value, str):
        return [value]
    if isinstance(value, list) and all(isinstance(item, str) for item in value):
        return value
    return []


def _wildcard_principal(statement: dict[str, Any]) -> bool:
    if statement.get("Principal") == "*":
        return True
    principal = statement.get("Principal")
    if not isinstance(principal, dict):
        return False
    for value in principal.values():
        if value == "*":
            return True
        if isinstance(value, list) and "*" in value:
            return True
    return False


def _action_matches(statement: dict[str, Any], action: str) -> bool:
    patterns = _strings(statement.get("Action"))
    return any(fnmatch.fnmatchcase(action.lower(), pattern.lower()) for pattern in patterns)


def _resource_matches(statement: dict[str, Any], resource_arn: str) -> bool:
    patterns = _strings(statement.get("Resource"))
    return any(fnmatch.fnmatchcase(resource_arn, pattern) for pattern in patterns)


def _covers_object_prefix(statement: dict[str, Any], bucket: str, prefix: str) -> bool:
    probes = (
        f"arn:aws:s3:::{bucket}/{prefix}/__mizan_worm_policy_probe__",
        f"arn:aws:s3:::{bucket}/{prefix}/nested/__mizan_worm_policy_probe__",
    )
    return all(_resource_matches(statement, probe) for probe in probes)


def validate_bucket_policy(policy: dict[str, Any], bucket: str, prefix: str) -> None:
    if not bucket or not prefix or prefix.startswith("/") or prefix.endswith("/"):
        raise ValueError("bucket and normalized non-empty prefix are required")
    statements = policy.get("Statement", [])
    if isinstance(statements, dict):
        statements = [statements]
    if not isinstance(statements, list) or not statements:
        raise ValueError("bucket policy has no valid Statement list")

    common = [
        statement for statement in statements
        if isinstance(statement, dict)
        and statement.get("Effect") == "Deny"
        and _wildcard_principal(statement)
    ]

    for action in ("s3:DeleteObject", "s3:DeleteObjectVersion"):
        if not any(
            _action_matches(statement, action)
            and not statement.get("Condition")
            and _covers_object_prefix(statement, bucket, prefix)
            for statement in common
        ):
            raise ValueError(
                f"bucket policy must unconditionally deny {action} for every object under "
                f"arn:aws:s3:::{bucket}/{prefix}/"
            )

    bucket_arn = f"arn:aws:s3:::{bucket}"
    object_probes = (
        f"arn:aws:s3:::{bucket}/{prefix}/__mizan_worm_policy_probe__",
        f"arn:aws:s3:::{bucket}/{prefix}/nested/__mizan_worm_policy_probe__",
    )
    secure_transport_protected = False
    for statement in common:
        condition = statement.get("Condition")
        if not isinstance(condition, dict) or set(condition) != {"Bool"}:
            continue
        bool_condition = condition.get("Bool")
        if not isinstance(bool_condition, dict) or bool_condition != {"aws:SecureTransport": "false"}:
            continue
        actions = _strings(statement.get("Action"))
        if not any(pattern.lower() in ("*", "s3:*") for pattern in actions):
            continue
        resources = _strings(statement.get("Resource"))
        covers_bucket = any(fnmatch.fnmatchcase(bucket_arn, pattern) for pattern in resources)
        covers_objects = all(
            any(fnmatch.fnmatchcase(probe, pattern) for pattern in resources)
            for probe in object_probes
        )
        if covers_bucket and covers_objects:
            secure_transport_protected = True
            break
    if not secure_transport_protected:
        raise ValueError(
            "bucket policy must deny all S3 actions over insecure transport for the bucket "
            "and the configured EtD checkpoint object prefix"
        )


def main(argv: list[str]) -> int:
    if len(argv) != 4:
        print("usage: mizan-etd-worm-policy.py POLICY_JSON_FILE BUCKET PREFIX", file=sys.stderr)
        return 2
    path, bucket, prefix = argv[1:]
    try:
        policy = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
        if not isinstance(policy, dict):
            raise ValueError("bucket policy root must be an object")
        validate_bucket_policy(policy, bucket, prefix)
    except (OSError, json.JSONDecodeError, ValueError) as error:
        print(f"MIZAN EtD WORM bucket policy rejected: {error}", file=sys.stderr)
        return 1
    print("MIZAN_ETD_WORM_BUCKET_POLICY_VALID")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
