#!/usr/bin/env bash
# Idempotently apply the MIZAN governance ruleset to main without creating branches.
set -euo pipefail
umask 077

REPOSITORY="${MIZAN_GITHUB_REPOSITORY:-karyaberkah2025/foer-Research}"
TOKEN="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
RULESET_NAME="MIZAN protect main"
API="https://api.github.com/repos/$REPOSITORY"
[[ "$REPOSITORY" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || { echo "Invalid MIZAN_GITHUB_REPOSITORY" >&2; exit 2; }
[[ -n "$TOKEN" ]] || { echo "GH_TOKEN is required; it must have Repository Administration: Read and write." >&2; exit 2; }
command -v curl >/dev/null 2>&1 || { echo "curl is required" >&2; exit 2; }
command -v jq >/dev/null 2>&1 || { echo "jq is required" >&2; exit 2; }

BODY="$(cat <<'JSON'
{
  "name": "MIZAN protect main",
  "target": "branch",
  "enforcement": "active",
  "conditions": {
    "ref_name": {
      "include": ["refs/heads/main"],
      "exclude": []
    }
  },
  "rules": [
    {"type": "deletion"},
    {"type": "non_fast_forward"},
    {
      "type": "required_status_checks",
      "parameters": {
        "strict_required_status_checks_policy": false,
        "required_status_checks": [
          {"context": "Rust orchestration, Lake build, and Lean axiom audit"}
        ]
      }
    }
  ],
  "bypass_actors": []
}
JSON
)"

HEADERS=(-H "Accept: application/vnd.github+json" -H "X-GitHub-Api-Version: 2022-11-28" -H "Authorization: Bearer $TOKEN")
EXISTING="$(curl -fsS "${HEADERS[@]}" "$API/rulesets?includes_parents=false")"
RULESET_ID="$(jq -r --arg name "$RULESET_NAME" '.[] | select(.name==$name) | .id' <<<"$EXISTING" | head -n 1)"
if [[ -n "$RULESET_ID" ]]; then
  curl -fsS -X PUT "${HEADERS[@]}" -H "Content-Type: application/json" --data "$BODY" "$API/rulesets/$RULESET_ID" >/dev/null
  ACTION="updated"
else
  curl -fsS -X POST "${HEADERS[@]}" -H "Content-Type: application/json" --data "$BODY" "$API/rulesets" >/dev/null
  ACTION="created"
fi

VERIFY="$(curl -fsS "${HEADERS[@]}" "$API/rulesets?includes_parents=false")"
jq -e --arg name "$RULESET_NAME" '
  any(.[]; .name==$name and .enforcement=="active"
    and (.conditions.ref_name.include | index("refs/heads/main") != null)
    and ([.rules[].type] | index("deletion") != null)
    and ([.rules[].type] | index("non_fast_forward") != null)
    and ([.rules[].type] | index("required_status_checks") != null))
' <<<"$VERIFY" >/dev/null || { echo "Ruleset write did not verify; inspect GitHub repository Settings > Rules > Rulesets." >&2; exit 1; }
echo "MIZAN_MAIN_RULESET_$ACTION repository=$REPOSITORY branch=main enforcement=active"
