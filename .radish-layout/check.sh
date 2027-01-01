#!/usr/bin/env bash
set -euo pipefail

readonly version=1.0.1

usage() {
  printf '%s\n' 'Usage: check.sh --staged | --pre-push | --range <base> <head> | --audit [--no-policy] | --version' >&2
}

fail() {
  printf '[repository layout] %s\n' "$*" >&2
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
policy=.radish-layout/policy.tsv
scratch=$(mktemp -d "${TMPDIR:-/tmp}/radish-layout-check.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
: > "$scratch/allows"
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
        printf '[repository layout] Warning: %s has uncommitted local changes; pre-push evaluates using the working tree copy.\n' "$policy" >&2
      fi
    fi
  fi

  while IFS=$'\t' read -r kind f1 f2 f3 rest || [[ -n "${kind-}" ]]; do
    case "$kind" in
      ''|'#'*) ;;
      version)
        [[ -z "$policy_version" && -n "${f1-}" && -z "${f2-}" ]] || fail "Invalid version row in $policy"
        policy_version=$f1
        ;;
      baseline)
        [[ -z "$baseline" && "${f1-}" =~ ^([0-9a-f]{40}|[0-9a-f]{64})$ && -z "${f2-}" ]] || fail "Invalid baseline row in $policy"
        baseline=$f1
        ;;
      allow)
        [[ "${f1-}" =~ ^(nested-git-repo|uppercase-top-dir|third-party-hyphen|stage-or-probe-code-dir|testdata-executable-source|os-or-ide-junk)$ ]] ||
          fail "Unknown allow rule '${f1-}' in $policy"
        [[ -n "${f2-}" && -n "${f3-}" && -z "${rest-}" ]] || fail "Invalid allow row in $policy"
        printf '%s\t%s\n' "$f1" "$f2" >> "$scratch/allows"
        ;;
      *)
        fail "Unknown '$(printf '%q' "$kind")' row in $policy"
        ;;
    esac
  done < "$policy_input"

  [[ "$policy_version" == "$version" && -n "$baseline" ]] ||
    fail "Expected policy version $version and an adoption baseline"
  if ! LC_ALL=C sort "$scratch/allows" | uniq -d > "$scratch/dup_allows"; then
    fail "Could not read allow entries"
  fi
  [[ ! -s "$scratch/dup_allows" ]] || fail "Duplicate allow rule/pattern entry in $policy"
fi

allow_rules=()
allow_patterns=()
while IFS=$'\t' read -r rule pattern; do
  [[ -n "$rule" && -n "$pattern" ]] || continue
  allow_rules+=("$rule")
  allow_patterns+=("$pattern")
done < "$scratch/allows"

is_allowed() {
  local rule=$1 path=$2 i
  if (( ${#allow_rules[@]} > 0 )); then
    for (( i = 0; i < ${#allow_rules[@]}; i++ )); do
      if [[ "${allow_rules[$i]}" == "$rule" && "$path" == ${allow_patterns[$i]} ]]; then
        return 0
      fi
    done
  fi
  return 1
}

errors=0
seen_audit_dirs=$'\n'

report_issue() {
  local rule=$1 path=$2 detail=$3 dedup_dir=${4-}
  if is_allowed "$rule" "$path"; then
    return 0
  fi
  if [[ "$mode" == --audit && -n "$dedup_dir" ]]; then
    local key="${rule}|${dedup_dir}"
    if [[ "$seen_audit_dirs" == *$'\n'"$key"$'\n'* ]]; then
      return 0
    fi
    seen_audit_dirs="${seen_audit_dirs}${key}"$'\n'
    printf '[repository layout] [%s] %s (%s)\n' "$rule" "$dedup_dir" "$detail" >&2
    errors=$((errors + 1))
    return 0
  fi
  printf '[repository layout] [%s] %s (%s)\n' "$rule" "$path" "$detail" >&2
  errors=$((errors + 1))
}

check_stage_segment() {
  local seg=$1 matched=1
  shopt -s nocasematch
  if [[ "$seg" =~ (^|[-_.])m[0-9]+($|[-_.]) ]] ||
     [[ "$seg" =~ (^|[-_.])phase[0-9]+($|[-_.]) ]] ||
     [[ "$seg" =~ (^|[-_.])l[0-9]+[-_]acceptance($|[-_.]) ]] ||
     [[ "$seg" =~ (^|[-_.])lock-[0-9]+($|[-_.]) ]] ||
     [[ "$seg" =~ ^sw-(g|v)[0-9]+ ]] ||
     [[ "$seg" == 't0' ]] ||
     [[ "$seg" =~ \.mvp($|\.) ]] ||
     [[ "$seg" =~ (^|[-_])(probe|probes|spike|spikes)($|[-_]) ]]; then
    matched=0
  fi
  shopt -u nocasematch
  return "$matched"
}

check_path_rules() {
  local path=$1 file_mode=${2:-100644}
  local top rest sub sub2 base

  # 1. Unexpected gitlink (submodule / nested repo committed into index).
  if [[ "$file_mode" == '160000' ]]; then
    report_issue 'nested-git-repo' "$path" 'gitlink entry is not allowed without explicit policy allow'
    return 0
  fi

  # 2. OS / personal IDE junk files.
  base=${path##*/}
  case "$base" in
    .DS_Store|Thumbs.db|Desktop.ini)
      report_issue 'os-or-ide-junk' "$path" 'OS metadata file must not be tracked'
      return 0
      ;;
  esac
  case "$path" in
    .run/*.run.xml)
      report_issue 'os-or-ide-junk' "$path" 'personal IDE run configuration should not be tracked'
      return 0
      ;;
  esac

  top=${path%%/*}
  if [[ "$path" == */* ]]; then
    rest=${path#*/}
  else
    rest=
  fi

  # 3. Uppercase standard top-level directory names (case-sensitive check).
  if [[ -n "$rest" ]]; then
    case "$top" in
      Docs|Scripts|Deploy|DataBases|Databases|ThirdParty|LICENSES|Apps|Crates|Packages|Tests|Assets|Tools|Fixtures|\
      Clients|Services|Server|Web|Cmd|Internal|Patches|Experiments|Platforms|Adapters)
        report_issue 'uppercase-top-dir' "$path" "use lowercase top-level directory instead of '$top/'" "$top/"
        ;;
      third-party)
        report_issue 'third-party-hyphen' "$path" "use 'third_party/' instead of 'third-party/'" "$top/"
        ;;
    esac
  fi

  # 4. Executable source / test harness scripts inside Go testdata/ or root fixtures/.
  case "$path" in
    testdata/*.go|*/testdata/*.go|\
    testdata/*.py|*/testdata/*.py|testdata/*.sh|*/testdata/*.sh|testdata/*.bash|*/testdata/*.bash|\
    testdata/*.js|*/testdata/*.js|testdata/*.mjs|*/testdata/*.mjs|testdata/*.cjs|*/testdata/*.cjs|\
    testdata/*.ts|*/testdata/*.ts|testdata/*.tsx|*/testdata/*.tsx)
      report_issue 'testdata-executable-source' "$path" 'executable source or script should not live under testdata/'
      ;;
    fixtures/*.rs|fixtures/*.go|fixtures/*.ts|fixtures/*.tsx|\
    fixtures/*.py|fixtures/*.sh|fixtures/*.bash|fixtures/*.js|fixtures/*.mjs|fixtures/*.cjs)
      report_issue 'testdata-executable-source' "$path" 'source code or script should not live under root fixtures/'
      ;;
  esac

  # 5. Stage / milestone / probe directory names under code, platform, adapter, or test roots.
  case "$top" in
    apps|crates|packages|platforms|services|cmd|adapters|tests|fixtures|tools|testdata)
      if [[ -n "$rest" && "$rest" == */* ]]; then
        sub=${rest%%/*}
        if check_stage_segment "$sub"; then
          report_issue 'stage-or-probe-code-dir' "$path" "stage or probe directory name '$top/$sub/'" "$top/$sub/"
        else
          rest=${rest#*/}
          if [[ "$rest" == */* ]]; then
            sub2=${rest%%/*}
            if check_stage_segment "$sub2"; then
              report_issue 'stage-or-probe-code-dir' "$path" "stage or probe directory name '$top/$sub/$sub2/'" "$top/$sub/$sub2/"
            fi
          fi
        fi
      fi
      ;;
  esac
}

scan_worktree_nested_git() {
  local entry name top
  for entry in */.git */*/.git; do
    [[ -e "$entry" ]] || continue
    name=${entry%/.git}
    top=${name%%/*}
    case "$top" in
      node_modules|target|vendor|.venv|venv|dist|build|.next|.nuxt|.gradle|Pods|bin|obj) continue ;;
    esac
    report_issue 'nested-git-repo' "$name" 'nested independent Git repository inside worktree; relocate to ../Private/'
  done
}

scan_tree_diff() {
  local parent=$1 head_ref=$2 meta path file_mode status oid parent_oid extra_parent
  shift 2
  if [[ "$head_ref" == ':STAGED:' ]]; then
    if [[ -n "$parent" ]]; then
      git diff --cached --raw --no-abbrev -z --no-renames --diff-filter=AM "$parent" -- > "$scratch/raw"
    else
      git diff --cached --raw --no-abbrev -z --no-renames --diff-filter=AM -- > "$scratch/raw"
    fi
  elif [[ -n "$parent" ]]; then
    git diff --raw --no-abbrev -z --no-renames --diff-filter=AM "$parent" "$head_ref" -- > "$scratch/raw"
  else
    git diff-tree --root --no-commit-id -r --raw --no-abbrev -z --no-renames --diff-filter=AM "$head_ref" -- > "$scratch/raw"
  fi

  while IFS= read -r -d '' meta; do
    IFS= read -r -d '' path || break
    read -r _ file_mode _ oid status <<< "$meta"
    [[ "$status" == A* || "$status" == M* ]] || continue
    # For merge commits, content inherited verbatim from another parent is governed by that parent's history.
    if (( $# > 0 )); then
      for extra_parent in "$@"; do
        if parent_oid=$(git rev-parse --verify --quiet --end-of-options "$extra_parent:$path") && [[ "$oid" == "$parent_oid" ]]; then
          continue 2
        fi
      done
    fi
    check_path_rules "$path" "$file_mode"
  done < "$scratch/raw"
}

scan_range() {
  local base=$1 head=$2 commit
  local -a revisions lineage
  head=$(git rev-parse --verify --quiet --end-of-options "$head^{commit}") || fail 'Missing head commit'
  revisions=("$head")
  if [[ -n "$base" ]]; then
    base=$(git rev-parse --verify --quiet --end-of-options "$base^{commit}") || fail 'Missing base commit; fetch the history first'
    revisions+=("^$base")
  fi
  git cat-file -e "$baseline^{commit}" 2>/dev/null || fail 'Missing adoption baseline; fetch the history first'
  revisions+=("^$baseline")
  git rev-list --parents --topo-order --reverse "${revisions[@]}" -- > "$scratch/commits"
  while read -r -a lineage; do
    commit=${lineage[0]}
    if (( ${#lineage[@]} > 2 )); then
      scan_tree_diff "${lineage[1]}" "$commit" "${lineage[@]:2}"
    elif (( ${#lineage[@]} > 1 )); then
      scan_tree_diff "${lineage[1]}" "$commit"
    else
      scan_tree_diff '' "$commit"
    fi
  done < "$scratch/commits"
}

run_audit() {
  local line file_mode path checked=0
  scan_worktree_nested_git
  while IFS= read -r -d '' line; do
    file_mode=${line%% *}
    path=${line#*$'\t'}
    checked=$((checked + 1))
    check_path_rules "$path" "$file_mode"
  done < <(git ls-files --stage -z)
  printf '[repository layout] Audit summary: checked=%d issues=%d\n' "$checked" "$errors" >&2
}

case "$mode" in
  --staged)
    scan_worktree_nested_git
    if git rev-parse --verify --quiet HEAD >/dev/null; then
      scan_tree_diff 'HEAD' ':STAGED:'
    else
      scan_tree_diff '' ':STAGED:'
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

if (( errors > 0 )); then
  if [[ "$mode" != --audit ]]; then
    printf '[repository layout] Fix layout issues or document a bounded transition allow row in .radish-layout/policy.tsv.\n' >&2
  fi
  exit 1
fi
