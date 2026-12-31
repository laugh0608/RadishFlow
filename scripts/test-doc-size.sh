#!/usr/bin/env bash
set -euo pipefail

# Exercise the actual scanners against the same isolated ASCII files, including
# nested paths where shell and PowerShell wildcards can also match a slash.
script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
fixture="$(mktemp -d "${TMPDIR:-/tmp}/radishflow-doc-size.XXXXXXXX")"
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture/scripts" "$fixture/docs/topics/units" "$fixture/docs/devlogs/2026-10" "$fixture/docs/deprecated"
cp "$script_dir/check-doc-size.sh" "$fixture/scripts/"
printf '# Sample repository\n' > "$fixture/README.md"

write_sample() {
    # Count the final newline as part of the sample.
    printf '%*s\n' "$(( $2 - 1 ))" x > "$fixture/docs/$1"
}

verify_scanner() {
    local label="$1" output
    shift
    # Advisory files above 30k must be reported without failing the scan.
    write_sample devlogs/2026-10/2026-W41.md 30001
    write_sample deprecated/radishflow-architecture-draft.md 30001
    write_sample deprecated/radishflow-startup-checklist.md 30001
    write_sample deprecated/radishflow-capeopen-asset-checklist.md 30001
    write_sample deprecated/other-checklist.md 25000
    write_sample topics/units/input-drafts-and-interactions.md 25000
    write_sample topics/checklist.md 25000
    output="$("$@" 2>&1)" || { printf '%s\n' "$output" >&2; return 1; }
    if [[ "$(grep -c 'history' <<< "$output")" != 4 ]]; then
        printf '%s: expected four historical warnings\n%s\n' "$label" "$output" >&2
        return 1
    fi

    write_sample topics/units/input-drafts-and-interactions.md 25001
    write_sample topics/checklist.md 25001
    if output="$("$@" 2>&1)" || [[ "$output" != *'2 enforced file(s)'* ]]; then
        printf '%s: expected both topics to fail at 25001 characters\n%s\n' "$label" "$output" >&2
        return 1
    fi
    # Moving specific historical files must not exempt the entire directory.
    write_sample deprecated/other-checklist.md 25001
    if output="$("$@" 2>&1)" || [[ "$output" != *'3 enforced file(s)'* ]]; then
        printf '%s: expected the unlisted archive file to be enforced too\n%s\n' "$label" "$output" >&2
        return 1
    fi
    printf '%s: document size classification passed\n' "$label"
}

verify_scanner Bash bash "$fixture/scripts/check-doc-size.sh" --include-advisory --fail-on-exceeded

# Local macOS development uses the Bash scanner. Keep CI's cross-check.
if [[ "$OSTYPE" == darwin* && -z "${CI:-}" ]]; then
    exit 0
fi

if command -v pwsh >/dev/null; then
    NO_COLOR=1 verify_scanner PowerShell pwsh -NoProfile -NonInteractive -File "$script_dir/check-doc-size.ps1" \
        -RepoRoot "$fixture" -IncludeAdvisory -FailOnExceeded
else
    echo "PowerShell not tested (pwsh unavailable)." >&2
fi
