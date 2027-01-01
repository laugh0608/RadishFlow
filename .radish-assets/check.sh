#!/usr/bin/env bash
set -euo pipefail

readonly version=1.0.2
readonly file_limit=5242880
readonly batch_limit=10485760

usage() {
  printf '%s\n' 'Usage: check.sh --staged | --pre-push | --range <base> <head> | --audit [--no-policy] | --version' >&2
}

fail() {
  printf '[repository assets] %s\n' "$*" >&2
  exit 2
}

if [[ ${1-} == --version && $# == 1 ]]; then
  printf '%s\n' "$version"
  exit
fi

mode=
no_policy=0
case "${1-}:$#" in
  --staged:1|--pre-push:1|--range:3|--audit:1)
    mode=$1
    ;;
  --audit:2)
    [[ ${2-} == --no-policy ]] || { usage; exit 2; }
    mode=$1
    no_policy=1
    ;;
  *)
    usage
    exit 2
    ;;
esac

cd "$(git rev-parse --show-toplevel)"
policy=.radish-assets/policy.tsv
scratch=$(mktemp -d "${TMPDIR:-/tmp}/radish-asset-check.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
: > "$scratch/binaries"
: > "$scratch/exceptions"
: > "$scratch/paths"
baseline=
policy_version=
policy_input=$policy

if [[ "$no_policy" == 0 ]]; then
  if [[ "$mode" == --staged ]]; then
    if git cat-file -e ":$policy" 2>/dev/null; then
      git show ":$policy" > "$scratch/policy"
      policy_input=$scratch/policy
    elif git cat-file -e "HEAD:$policy" 2>/dev/null; then
      fail "The candidate commit removes $policy"
    elif [[ ! -f "$policy" ]]; then
      fail "Missing $policy"
    fi
  else
    [[ -f "$policy" ]] || fail "Missing $policy"
    if [[ "$mode" == --pre-push ]] && git rev-parse --verify --quiet HEAD >/dev/null; then
      if ! git diff --quiet HEAD -- "$policy" 2>/dev/null; then
        printf '[repository assets] Warning: %s has uncommitted local changes; pre-push evaluates using the working tree copy.\n' "$policy" >&2
      fi
    fi
  fi

  while IFS=$'\t' read -r kind first second third fourth rest || [[ -n "${kind-}" ]]; do
    case "$kind" in
      ''|'#'*) ;;
      version)
        [[ -z "$policy_version" && -n "${first-}" && -z "${second-}" ]] || fail "Invalid version row in $policy"
        policy_version=$first
        ;;
      baseline)
        [[ -z "$baseline" && "${first-}" =~ ^([0-9a-f]{40}|[0-9a-f]{64})$ && -z "${second-}" ]] || fail "Invalid baseline row in $policy"
        baseline=$first
        ;;
      deny)
        [[ -n "${first-}" && -z "${second-}" ]] || fail "Invalid deny row in $policy"
        printf '%s\n' "$first" >> "$scratch/paths"
        ;;
      allow)
        [[ -n "${first-}" && "${second-}" =~ ^[1-9][0-9]{0,9}$ && "${third-}" =~ ^(-|[0-9a-f]{64})$ && -n "${fourth-}" && -n "${rest-}" ]] ||
          fail "Invalid allow row in $policy"
        printf '%s\t%s\t%s\n' "$first" "$second" "$third" >> "$scratch/exceptions"
        ;;
      *) fail "Unknown '$(printf '%q' "$kind")' row in $policy" ;;
    esac
  done < "$policy_input"
  [[ "$policy_version" == "$version" && -n "$baseline" ]] || fail "Expected policy version $version and an adoption baseline"
  if ! cut -f1 "$scratch/exceptions" | LC_ALL=C sort | uniq -d > "$scratch/duplicates"; then
    fail "Could not read exception paths"
  fi
  [[ ! -s "$scratch/duplicates" ]] || fail "Each path may have only one exception"
fi

shopt -s nocasematch
errors=0
allowed_hits=0

is_denied() {
  local pattern
  case "$1" in
    private-resources/*|output/playwright/*|playwright-report/*|*/playwright-report/*|test-results/*|*/test-results/*|\
    node_modules/*|*/node_modules/*|target/*|dist/*|build/*|.cache/*|\
    *.chm|*.zip|*.7z|*.rar|*.tar|*.tgz|*.tbz|*.tbz2|*.gz|*.bz2|*.xz|*.zst|\
    *.apk|*.aab|*.ipa|*.dmg|*.msi|*.msix|*.appx|*.deb|*.rpm)
      return 0 ;;
  esac
  while IFS= read -r pattern; do
    [[ -n "$pattern" && "$1" == $pattern ]] && return 0
  done < "$scratch/paths"
  return 1
}

is_binary() {
  [[ "${2-}" == - ]] && return 0
  case "$1" in
    *.png|*.jpg|*.jpeg|*.gif|*.webp|*.avif|*.bmp|*.ico|*.icns|*.tif|*.tiff|*.psd|*.exr|\
    *.ttf|*.otf|*.woff|*.woff2|*.eot|*.pdf|*.pen|*.penpot|*.fig|*.sketch|*.ai|*.pptx|*.docx|*.xlsx|\
    *.glb|*.gltf|*.blend|*.fbx|*.obj|*.stl|*.step|*.stp|*.mp4|*.mov|*.webm|*.wav|*.mp3|*.ogg|*.flac|\
    *.db|*.sqlite|*.sqlite3|*.dll|*.so|*.dylib|*.exe|*.wasm|*.pdb|*.jar|\
    *.pfx|*.p12|*.jks|*.keystore) return 0 ;;
  esac
  return 1
}

blob_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    git cat-file blob "$1" | sha256sum | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    git cat-file blob "$1" | shasum -a 256 | cut -d ' ' -f 1
  else
    fail 'SHA-256 verification requires sha256sum or shasum'
  fi
}

has_exception() {
  local path=$1 size=$2 oid=$3 allowed cap hash actual
  while IFS=$'\t' read -r allowed cap hash; do
    [ "$path" = "$allowed" ] || continue
    (( size <= cap )) || return 1
    if [[ "$hash" != - ]]; then
      actual=$(blob_sha256 "$oid")
      [ "$actual" = "$hash" ] || return 1
    fi
    return 0
  done < "$scratch/exceptions"
  return 1
}

scan_diff() {
  local tree=$1 parent record path fields oid parent_oid info size binary denied
  shift
  while IFS= read -r -d '' record; do
    fields=${record#*$'\t'}
    path=${fields#*$'\t'}
    binary=0
    denied=0
    is_binary "$path" "${record%%$'\t'*}" && binary=1
    is_denied "$path" && denied=1
    (( binary || denied )) || continue

    oid=$(git rev-parse --verify --quiet --end-of-options "$tree:$path") ||
      fail "Could not resolve $(printf '%q' "$path")"
    # Content inherited at this path is accounted for in its parent's history.
    for parent in "$@"; do
      if parent_oid=$(git rev-parse --verify --quiet --end-of-options "$parent:$path") && [[ "$oid" == "$parent_oid" ]]; then
        continue 2
      fi
    done
    info=$(printf '%s\n' "$oid" | git cat-file --batch-check='%(objecttype) %(objectsize)') ||
      fail "Could not inspect $(printf '%q' "$path")"
    case "$info" in
      blob\ *) size=${info#blob } ;;
      # Gitlinks do not store a binary blob in this repository.
      *)
        if (( denied )); then
          printf '[repository assets] Blocked path %q\n' "$path" >&2
          errors=$((errors + 1))
        fi
        continue ;;
    esac
    (( binary )) && printf '%s %s\n' "$oid" "$size" >> "$scratch/binaries"
    if (( denied || (binary && size > file_limit) )); then
      if has_exception "$path" "$size" "$oid"; then
        allowed_hits=$((allowed_hits + 1))
      else
        if (( denied )); then
          printf '[repository assets] Blocked path or artifact type %q (%s bytes)\n' "$path" "$size" >&2
        else
          printf '[repository assets] Binary needs an exception %q (%s bytes; limit %s)\n' "$path" "$size" "$file_limit" >&2
        fi
        errors=$((errors + 1))
      fi
    fi
  done < "$scratch/diff"
}

scan_range() {
  local base=$1 head=$2 commit
  local -a revisions diff_args lineage
  head=$(git rev-parse --verify --quiet --end-of-options "$head^{commit}") || fail 'Missing head commit'
  revisions=("$head")
  if [[ -n "$base" ]]; then
    base=$(git rev-parse --verify --quiet --end-of-options "$base^{commit}") || fail 'Missing base commit; fetch the history first'
    revisions+=("^$base")
  fi
  git cat-file -e "$baseline^{commit}" 2>/dev/null || fail 'Missing adoption baseline; fetch the history first'
  revisions+=("^$baseline")
  git rev-list --parents --topo-order --reverse "${revisions[@]}" -- > "$scratch/commits"
  diff_args=(--numstat -z --no-renames --no-ext-diff --no-textconv --diff-filter=AMT)
  while read -r -a lineage; do
    commit=${lineage[0]}
    if (( ${#lineage[@]} > 1 )); then
      git diff "${diff_args[@]}" "${lineage[1]}" "$commit" -- > "$scratch/diff"
    else
      git diff-tree --root --no-commit-id -r "${diff_args[@]}" "$commit" -- > "$scratch/diff"
    fi
    scan_diff "${lineage[@]}"
  done < "$scratch/commits"
}

run_audit() {
  local line meta file_mode oid path info size binary denied checked=0
  local allowed_path _cap _hash sample_len stripped_len
  : > "$scratch/tracked_paths"
  : > "$scratch/audit_entries"
  : > "$scratch/audit_oids"
  while IFS= read -r -d '' line; do
    meta=${line%%$'\t'*}
    path=${line#*$'\t'}
    read -r file_mode oid _ <<< "$meta"
    printf '%s\n' "$path" >> "$scratch/tracked_paths"
    checked=$((checked + 1))

    if [[ "$file_mode" == '160000' ]]; then
      if is_denied "$path"; then
        printf '[repository assets] Blocked path %q\n' "$path" >&2
        errors=$((errors + 1))
      fi
      continue
    fi

    printf '%s\t%s\0' "$oid" "$path" >> "$scratch/audit_entries"
    printf '%s\n' "$oid" >> "$scratch/audit_oids"
  done < <(git ls-files --stage -z)

  if [[ -s "$scratch/audit_oids" ]]; then
    git cat-file --batch-check='%(objecttype) %(objectsize)' < "$scratch/audit_oids" > "$scratch/audit_sizes" ||
      fail 'Could not inspect tracked blob sizes'

    exec 3< "$scratch/audit_sizes"
    while IFS= read -r -d '' line; do
      IFS= read -r info <&3 || fail 'Unexpected EOF reading blob sizes'
      oid=${line%%$'\t'*}
      path=${line#*$'\t'}
      case "$info" in
        blob\ *) size=${info#blob } ;;
        *) continue ;;
      esac

      denied=0
      binary=0
      is_denied "$path" && denied=1
      is_binary "$path" "" && binary=1

      if (( ! binary && size > file_limit )); then
        # Check if Git considers this oversized blob binary (contains NUL in first 8000 bytes).
        sample_len=$(( size < 8000 ? size : 8000 ))
        stripped_len=$( (git cat-file blob "$oid" 2>/dev/null || true) | head -c 8000 | LC_ALL=C tr -d '\0' | wc -c | tr -d '[:space:]' )
        if (( stripped_len < sample_len )); then
          binary=1
        fi
      fi

      if (( denied || (binary && size > file_limit) )); then
        if has_exception "$path" "$size" "$oid"; then
          allowed_hits=$((allowed_hits + 1))
        else
          if (( denied )); then
            printf '[repository assets] Blocked path or artifact type %q (%s bytes)\n' "$path" "$size" >&2
          else
            printf '[repository assets] Binary needs an exception %q (%s bytes; limit %s)\n' "$path" "$size" "$file_limit" >&2
          fi
          errors=$((errors + 1))
        fi
      fi
    done < "$scratch/audit_entries"
    exec 3<&-
  fi

  if [[ "$no_policy" == 0 && -s "$scratch/exceptions" ]]; then
    while IFS=$'\t' read -r allowed_path _cap _hash; do
      if ! grep -Fxq -- "$allowed_path" "$scratch/tracked_paths"; then
        printf '[repository assets] Notice: allow entry does not match any tracked file: %q\n' "$allowed_path" >&2
      fi
    done < "$scratch/exceptions"
  fi
  printf '[repository assets] Audit summary: checked=%d exceeded=%d allowed=%d\n' "$checked" "$errors" "$allowed_hits" >&2
}

case "$mode" in
  --staged)
    git diff --cached --numstat -z --no-renames --no-ext-diff --no-textconv --diff-filter=AMT -- > "$scratch/diff"
    if git rev-parse --verify --quiet HEAD >/dev/null; then
      scan_diff '' HEAD
    else
      scan_diff ''
    fi
    ;;
  --range)
    base=$2
    [[ "$base" =~ ^0+$ ]] && base=
    scan_range "$base" "$3"
    ;;
  --pre-push)
    while read -r local_ref local_oid remote_ref remote_oid; do
      [[ "$local_oid" =~ ^0+$ ]] && continue
      [[ "$remote_oid" =~ ^0+$ ]] && remote_oid=
      scan_range "$remote_oid" "$local_oid"
    done
    ;;
  --audit)
    run_audit
    ;;
esac

if [[ "$mode" != --audit ]]; then
  total=$(LC_ALL=C sort -u "$scratch/binaries" | awk '{ sum += $2 } END { printf "%.0f\n", sum }')
  if (( total > batch_limit )); then
    printf '[repository assets] Notice: unique changed binary content totals %s bytes (10 MiB review threshold).\n' "$total" >&2
  fi
fi
if (( errors > 0 )); then
  if [[ "$mode" != --audit ]]; then
    printf '[repository assets] See .radish-assets/policy.tsv for repository exceptions.\n' >&2
  fi
  exit 1
fi
