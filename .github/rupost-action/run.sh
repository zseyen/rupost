#!/usr/bin/env bash
# Run rupost with mapped Action inputs and write a Step Summary.
set -euo pipefail

bin="${RUPOST_BIN:-rupost}"
workdir="${INPUT_WORKING_DIRECTORY:-.}"
report_dir="${RUNNER_TEMP:-$(mktemp -d)}"
mkdir -p "$report_dir"
report_file="${report_dir}/rupost-action-report.json"
incident_out="${INPUT_INCIDENT_OUT:-}"
action_root="${GITHUB_ACTION_PATH:-.}"

if [ ! -f "$bin" ] && ! command -v "$bin" >/dev/null 2>&1; then
  echo "rupost binary is not executable: $bin" >&2
  exit 2
fi

# bash 3.2 无 nameref：按行或空白拆开后逐行读入数组；单行模式禁 glob，多行模式保留行内空格
split_input() {
  local raw="$1"
  local line pair had_noglob=0
  [ -z "$raw" ] && return 0
  if [[ "$raw" == *$'\n'* ]]; then
    while IFS= read -r line || [ -n "$line" ]; do
      line="${line#"${line%%[![:space:]]*}"}"
      line="${line%"${line##*[![:space:]]}"}"
      if [ -n "$line" ]; then
        printf '%s\n' "$line"
      fi
    done <<< "$raw"
  else
    case $- in
      *f*) had_noglob=1 ;;
      *) set -f ;;
    esac
    for pair in $raw; do
      printf '%s\n' "$pair"
    done
    if [ "$had_noglob" -eq 0 ]; then
      set +f
    fi
  fi
}

args=(t)
paths=()
while IFS= read -r line || [ -n "$line" ]; do
  [ -z "$line" ] && continue
  paths+=("$line")
done < <(split_input "${INPUT_PATHS:-}")
if [ "${#paths[@]}" -eq 0 ]; then
  echo "paths input is required" >&2
  exit 2
fi
args+=("${paths[@]}")
args+=(--report json --report-file "$report_file" --no-history)

if [ -n "${INPUT_ENV:-}" ]; then
  args+=(--env "$INPUT_ENV")
fi
if [ "${INPUT_STRICT_VARS:-}" = "true" ]; then
  args+=(--strict-vars)
fi
if [ "${INPUT_FAIL_FAST:-}" = "true" ]; then
  args+=(--fail-fast)
fi
if [ -n "${INPUT_CONTRACT_BASELINE:-}" ]; then
  args+=(--contract-baseline "$INPUT_CONTRACT_BASELINE")
fi
if [ "${INPUT_CONTRACT_STRICT:-}" = "true" ]; then
  args+=(--contract-strict)
fi
if [ -n "$incident_out" ]; then
  args+=(--incident-out "$incident_out")
fi

while IFS= read -r line || [ -n "$line" ]; do
  [ -z "$line" ] && continue
  args+=(--var "$line")
done < <(split_input "${INPUT_VARS:-}")

while IFS= read -r line || [ -n "$line" ]; do
  [ -z "$line" ] && continue
  args+=("$line")
done < <(split_input "${INPUT_EXTRA_ARGS:-}")

set +e
(
  cd "$workdir"
  # JSON 已由 --report-file 落盘；stdout 不再重复倾倒，避免污染 Action 日志
  "$bin" "${args[@]}" >/dev/null
)
code=$?
set -e

incident_dir=""
if [ -n "$incident_out" ] && [ -d "$workdir/$incident_out" ]; then
  incident_dir=$(cd "$workdir/$incident_out" && pwd)
elif [ -n "$incident_out" ] && [ -d "$incident_out" ]; then
  incident_dir=$(cd "$incident_out" && pwd)
fi

python3 "$action_root/.github/rupost-action/summary.py" \
  "$report_file" "$code" "$incident_dir"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  {
    echo "exit-code=$code"
    echo "report-file=$report_file"
    echo "incident-dir=$incident_dir"
  } >> "$GITHUB_OUTPUT"
fi

exit "$code"
