#!/usr/bin/env bash
set -euo pipefail

readonly version=1.1.0
readonly avg_min_non_empty_lines=20

usage() {
  printf '%s\n' 'Usage: check.sh --staged | --pre-push | --range <base> <head> | --audit [--no-policy] | --version' >&2
}

fail() {
  printf '[repository size] %s\n' "$*" >&2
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
policy=.radish-size/policy.tsv
scratch=$(mktemp -d "${TMPDIR:-/tmp}/radish-size-check.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
: > "$scratch/budgets"
: > "$scratch/exempts"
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
        printf '[repository size] Warning: %s has uncommitted local changes; pre-push evaluates using the working tree copy.\n' "$policy" >&2
      fi
    fi
  fi

  while IFS=$'\t' read -r kind f1 f2 f3 f4 f5 rest || [[ -n "${kind-}" ]]; do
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
      budget)
        [[ "${f1-}" =~ ^(agent_entry|doc_entry|doc_active|doc_history|code_source|code_test)$ ]] ||
          fail "Unknown budget class '${f1-}' in $policy"
        [[ "${f2-}" =~ ^[1-9][0-9]{0,7}$ && "${f3-}" =~ ^[1-9][0-9]{0,9}$ && "${f4-}" =~ ^[1-9][0-9]{0,7}$ && "${f5-}" =~ ^[1-9][0-9]{0,7}$ && -z "${rest-}" ]] ||
          fail "Invalid budget row in $policy"
        printf '%s\t%s\t%s\t%s\t%s\n' "$f1" "$f2" "$f3" "$f4" "$f5" >> "$scratch/budgets"
        ;;
      exempt)
        [[ -n "${f1-}" && -n "${f2-}" && -z "${f3-}" ]] || fail "Invalid exempt row in $policy"
        printf '%s\n' "$f1" >> "$scratch/exempts"
        ;;
      allow)
        [[ -n "${f1-}" && "${f2-}" =~ ^[1-9][0-9]{0,7}$ && "${f3-}" =~ ^[1-9][0-9]{0,9}$ && "${f4-}" =~ ^[1-9][0-9]{0,7}$ && -n "${f5-}" ]] ||
          fail "Invalid allow row in $policy"
        if [[ -n "${rest-}" && "${f5-}" =~ ^[1-9][0-9]{0,7}$ ]]; then
          printf '%s\t%s\t%s\t%s\t%s\n' "$f1" "$f2" "$f3" "$f4" "$f5" >> "$scratch/allows"
        else
          printf '%s\t%s\t%s\t%s\t-\n' "$f1" "$f2" "$f3" "$f4" >> "$scratch/allows"
        fi
        ;;
      *)
        fail "Unknown '$(printf '%q' "$kind")' row in $policy"
        ;;
    esac
  done < "$policy_input"

  [[ "$policy_version" == "$version" && -n "$baseline" ]] ||
    fail "Expected policy version $version and an adoption baseline"
  if ! cut -f1 "$scratch/allows" | LC_ALL=C sort | uniq -d > "$scratch/dup_allows"; then
    fail "Could not read allow paths"
  fi
  [[ ! -s "$scratch/dup_allows" ]] || fail "Each path may have only one allow entry"
  if ! cut -f1 "$scratch/budgets" | LC_ALL=C sort | uniq -d > "$scratch/dup_budgets"; then
    fail "Could not read budget classes"
  fi
  [[ ! -s "$scratch/dup_budgets" ]] || fail "Each budget class may be overridden only once"
fi

# Load exempts into an array once to avoid per-file disk reads.
exempt_patterns=()
while IFS= read -r pattern; do
  [[ -n "$pattern" ]] && exempt_patterns+=("$pattern")
done < "$scratch/exempts"

shopt -s nocasematch

is_exempt() {
  local p=$1 pattern
  case "$p" in
    .radish-assets/*|.radish-size/*|.radish-layout/*|node_modules/*|*/node_modules/*|vendor/*|*/vendor/*|\
    third_party/*|*/third_party/*|third-party/*|*/third-party/*|\
    docs/third-party/*|docs/reference/*|migrations/*|*/migrations/*|\
    LICENSE.md|*/LICENSE.md|THIRD_PARTY_NOTICES.md|\
    *.min.js|*.min.mjs|*.min.cjs|*.min.css|*.generated.*|*.g.dart|*.designer.cs|\
    package-lock.json|pnpm-lock.yaml|yarn.lock|Cargo.lock|pubspec.lock|poetry.lock)
      return 0 ;;
  esac
  if (( ${#exempt_patterns[@]} > 0 )); then
    for pattern in "${exempt_patterns[@]}"; do
      [[ "$p" == $pattern ]] && return 0
    done
  fi
  return 1
}

classified_cls=
classify_path() {
  local p=$1
  classified_cls=
  case "$p" in
    AGENTS.md|CLAUDE.md)
      classified_cls=agent_entry
      return 0 ;;
    *.md)
      case "$p" in
        README.md|*/README.md|docs/index.md|docs/status/current.md|docs/planning/current.md|docs/planning/daily-start.md|docs/radishmind-current-focus.md)
          classified_cls=doc_entry
          return 0 ;;
        CHANGELOG.md|docs/changelog/*|docs/devlogs/*|docs/records/*|docs/archive/*|docs/deprecated/*|docs/planning/archive.md|docs/planning/*-history.md)
          classified_cls=doc_history
          return 0 ;;
        *)
          classified_cls=doc_active
          return 0 ;;
      esac
      ;;
    *.rs|*.ts|*.tsx|*.js|*.jsx|*.mjs|*.cjs|*.cs|*.go|*.py|*.dart|*.gd|*.swift|*.kt|*.java|*.c|*.cpp|*.cc|*.h|*.hpp|*.m|*.mm|*.vue|*.svelte|*.css|*.scss|*.sh|*.ps1)
      case "$p" in
        tests/*|*/tests/*|test/*|*/test/*|__tests__/*|*/__tests__/*|testdata/*|*/testdata/*|\
        *tests/*|*/*tests/*|*.test.*|*.spec.*|*_test.*|test_*.py|*test.cs|*tests.cs)
          classified_cls=code_test
          return 0 ;;
        *)
          classified_cls=code_source
          return 0 ;;
      esac
      ;;
  esac
  return 1
}

lim_l=0
lim_b=0
lim_m=0
lim_a=0
budget_from_allow=0
load_budget() {
  local p=$1 cls=$2 b_cls b_l b_b b_m b_a a_path al ab am aa
  budget_from_allow=0
  case "$cls" in
    agent_entry) lim_l=300;  lim_b=20480; lim_m=900;  lim_a=450 ;;
    doc_entry)   lim_l=250;  lim_b=18432; lim_m=1200; lim_a=480 ;;
    doc_active)  lim_l=650;  lim_b=49152; lim_m=1800; lim_a=520 ;;
    doc_history) lim_l=1200; lim_b=98304; lim_m=2400; lim_a=600 ;;
    code_source) lim_l=1200; lim_b=57344; lim_m=360;  lim_a=160 ;;
    code_test)   lim_l=1800; lim_b=81920; lim_m=400;  lim_a=180 ;;
    *) fail "Unknown class $cls" ;;
  esac
  if [[ -s "$scratch/budgets" ]]; then
    while IFS=$'\t' read -r b_cls b_l b_b b_m b_a; do
      if [[ "$b_cls" == "$cls" ]]; then
        lim_l=$b_l; lim_b=$b_b; lim_m=$b_m; lim_a=$b_a
        break
      fi
    done < "$scratch/budgets"
  fi
  if [[ -s "$scratch/allows" ]]; then
    while IFS=$'\t' read -r a_path al ab am aa; do
      if [[ "$a_path" == "$p" ]]; then
        lim_l=$al; lim_b=$ab; lim_m=$am
        if [[ "$aa" != - ]]; then
          lim_a=$aa
        fi
        budget_from_allow=1
        break
      fi
    done < "$scratch/allows"
  fi
}

measure_stream() {
  LC_ALL=C awk '
    BEGIN {
      lines = 0; non_empty = 0; total_bytes = 0; non_empty_bytes = 0; max_line = 0;
    }
    {
      raw_len = length($0) + 1;
      total_bytes += raw_len;
      lines++;
      line = $0;
      sub(/\r$/, "", line);
      l = length(line);
      if (l > max_line) max_line = l;
      if (line !~ /^[ \t]*$/) {
        non_empty++;
        non_empty_bytes += l;
      }
    }
    END {
      avg = (non_empty > 0) ? int((non_empty_bytes + non_empty - 1) / non_empty) : 0;
      printf "%d %d %d %d %d\n", lines, total_bytes, max_line, avg, non_empty;
    }
  '
}

measure_blob() {
  local oid=$1 exact_bytes lines _bytes max_line avg non_empty
  exact_bytes=$(git cat-file -s "$oid")
  read -r lines _bytes max_line avg non_empty < <(git cat-file blob "$oid" | measure_stream)
  printf '%s %s %s %s %s\n' "$lines" "$exact_bytes" "$max_line" "$avg" "$non_empty"
}

errors=0
ratchet_notices=0
allowed_hits=0

check_metrics() {
  local p=$1 cls=$2 cur_l=$3 cur_b=$4 cur_m=$5 cur_a=$6 cur_ne=$7
  local has_parent=$8 par_l=${9:-0} par_b=${10:-0} par_m=${11:-0} par_a=${12:-0}
  load_budget "$p" "$cls"
  (( budget_from_allow )) && allowed_hits=$((allowed_hits + 1))

  local check_avg=0
  if (( lim_a > 0 && cur_ne >= avg_min_non_empty_lines )); then
    check_avg=1
  fi

  local over_l=0 over_b=0 over_m=0 over_a=0
  (( cur_l > lim_l )) && over_l=1
  (( cur_b > lim_b )) && over_b=1
  (( cur_m > lim_m )) && over_m=1
  (( check_avg && cur_a > lim_a )) && over_a=1

  if (( over_l == 0 && over_b == 0 && over_m == 0 && over_a == 0 )); then
    return 0
  fi

  local reasons=()
  if (( has_parent == 0 )); then
    (( over_l )) && reasons+=("lines=${cur_l}>${lim_l}")
    (( over_b )) && reasons+=("bytes=${cur_b}>${lim_b}")
    (( over_m )) && reasons+=("max_line_bytes=${cur_m}>${lim_m}")
    (( over_a )) && reasons+=("avg_line_bytes=${cur_a}>${lim_a}")
    printf '[repository size] Exceeded %s limit: %s (%s)\n' "$cls" "$p" "$(IFS=', '; printf '%s' "${reasons[*]}")" >&2
    errors=$((errors + 1))
    return 1
  fi

  # Ratchet for pre-existing oversized files: no exceeded dimension may grow.
  local regressed=()
  if (( over_l && cur_l > par_l )); then
    regressed+=("lines ${par_l}->${cur_l} (limit ${lim_l})")
  fi
  if (( over_b && cur_b > par_b )); then
    regressed+=("bytes ${par_b}->${cur_b} (limit ${lim_b})")
  fi
  if (( over_m && cur_m > par_m )); then
    regressed+=("max_line_bytes ${par_m}->${cur_m} (limit ${lim_m})")
  fi
  if (( over_a && cur_a > par_a )); then
    regressed+=("avg_line_bytes ${par_a}->${cur_a} (limit ${lim_a})")
  fi

  if (( ${#regressed[@]} > 0 )); then
    printf '[repository size] Ratchet blocked %s growth: %s (%s)\n' "$cls" "$p" "$(IFS=', '; printf '%s' "${regressed[*]}")" >&2
    errors=$((errors + 1))
    return 1
  fi

  ratchet_notices=$((ratchet_notices + 1))
  printf '[repository size] Notice: grandfathered oversized %s did not grow: %s (lines=%s/%s, bytes=%s/%s, max_line=%s/%s)\n' \
    "$cls" "$p" "$cur_l" "$lim_l" "$cur_b" "$lim_b" "$cur_m" "$lim_m" >&2
  return 0
}

scan_diff() {
  local tree=$1 parent record fields path old_path added oid parent_oid base_oid cls
  local cur_l cur_b cur_m cur_a cur_ne par_l par_b par_m par_a par_ne
  shift
  while IFS= read -r -d '' record; do
    added=${record%%$'\t'*}
    fields=${record#*$'\t'}
    path=${fields#*$'\t'}
    old_path=
    if [[ -z "$path" ]]; then
      IFS= read -r -d '' old_path || break
      IFS= read -r -d '' path || break
    fi
    [[ "$added" == - ]] && continue
    is_exempt "$path" && continue
    classify_path "$path" || continue
    cls=$classified_cls

    oid=$(git rev-parse --verify --quiet --end-of-options "$tree:$path") ||
      fail "Could not resolve $(printf '%q' "$path")"
    # Content inherited verbatim from any parent commit (including pure renames) is accounted for in parent history.
    base_oid=
    for parent in "$@"; do
      if parent_oid=$(git rev-parse --verify --quiet --end-of-options "$parent:$path"); then
        if [[ "$oid" == "$parent_oid" ]]; then
          continue 2
        fi
        [[ -z "$base_oid" ]] && base_oid=$parent_oid
      elif [[ -n "$old_path" ]] && parent_oid=$(git rev-parse --verify --quiet --end-of-options "$parent:$old_path"); then
        if [[ "$oid" == "$parent_oid" ]]; then
          continue 2
        fi
        [[ -z "$base_oid" ]] && base_oid=$parent_oid
      fi
    done

    read -r cur_l cur_b cur_m cur_a cur_ne < <(measure_blob "$oid")
    if [[ -n "$base_oid" ]]; then
      read -r par_l par_b par_m par_a par_ne < <(measure_blob "$base_oid")
      check_metrics "$path" "$cls" "$cur_l" "$cur_b" "$cur_m" "$cur_a" "$cur_ne" 1 "$par_l" "$par_b" "$par_m" "$par_a" || true
    else
      check_metrics "$path" "$cls" "$cur_l" "$cur_b" "$cur_m" "$cur_a" "$cur_ne" 0 || true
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
  diff_args=(--numstat -z -M90% --no-ext-diff --no-textconv --diff-filter=AMRT)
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
  local path checked=0 cur_l cur_b cur_m cur_a cur_ne
  : > "$scratch/audit_paths"
  while IFS= read -r -d '' path; do
    [[ -f "$path" ]] || continue
    is_exempt "$path" && continue
    classify_path "$path" || continue
    checked=$((checked + 1))
    printf '%s\0' "$path" >> "$scratch/audit_paths"
  done < <(git ls-files -z)

  if [[ -s "$scratch/audit_paths" ]]; then
    xargs -0 -n 500 env LC_ALL=C awk '
      function emit() {
        if (prev != "") {
          avg = (non_empty > 0) ? int((non_empty_bytes + non_empty - 1) / non_empty) : 0;
          printf "%d\t%d\t%d\t%d\t%d\t%s\n", lines, total_bytes, max_line, avg, non_empty, prev;
        }
      }
      FILENAME != prev {
        emit();
        prev = FILENAME;
        lines = 0; non_empty = 0; total_bytes = 0; non_empty_bytes = 0; max_line = 0;
      }
      {
        total_bytes += length($0) + 1;
        lines++;
        line = $0;
        sub(/\r$/, "", line);
        l = length(line);
        if (l > max_line) max_line = l;
        if (line !~ /^[ \t]*$/) {
          non_empty++;
          non_empty_bytes += l;
        }
      }
      END { emit(); }
    ' < "$scratch/audit_paths" > "$scratch/audit_metrics"

    while IFS=$'\t' read -r cur_l cur_b cur_m cur_a cur_ne path; do
      classify_path "$path" || continue
      check_metrics "$path" "$classified_cls" "$cur_l" "$cur_b" "$cur_m" "$cur_a" "$cur_ne" 0 || true
    done < "$scratch/audit_metrics"
  fi
  printf '[repository size] Audit summary: checked=%d exceeded=%d allowed=%d\n' "$checked" "$errors" "$allowed_hits" >&2
}

case "$mode" in
  --staged)
    git diff --cached --numstat -z -M90% --no-ext-diff --no-textconv --diff-filter=AMRT -- > "$scratch/diff"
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

if (( errors > 0 )); then
  if [[ "$mode" != --audit ]]; then
    printf '[repository size] Split oversized files or document a bounded exception in .radish-size/policy.tsv.\n' >&2
  fi
  exit 1
fi
