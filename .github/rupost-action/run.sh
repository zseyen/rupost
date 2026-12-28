#!/usr/bin/env bash
# Run rupost with mapped Action inputs and write a Step Summary.
set -euo pipefail

bin="${RUPOST_BIN:-rupost}"
workdir="${INPUT_WORKING_DIRECTORY:-.}"
report_dir="${RUNNER_TEMP:-$(mktemp -d)}"
mkdir -p "$report_dir"
# 每次调用使用独立报告，避免同 job 多次运行互相覆盖或读到上一次结果。
# mktemp 会先创建空文件；删掉后再交给 rupost，避免“报告已存在，将覆盖”噪音。
report_file=$(mktemp "${report_dir}/rupost-action-report.XXXXXX")
rm -f "$report_file"
incident_out="${INPUT_INCIDENT_OUT:-}"
action_root="${GITHUB_ACTION_PATH:-.}"

if [ ! -f "$bin" ] && ! command -v "$bin" >/dev/null 2>&1; then
  echo "rupost binary is not executable: $bin" >&2
  exit 2
fi

parse_bool() {
  local name="$1"
  local raw="$2"
  local lowered
  lowered=$(printf '%s' "$raw" | tr '[:upper:]' '[:lower:]')
  case "$lowered" in
    true) printf 'true\n' ;;
    false) printf 'false\n' ;;
    *)
      echo "invalid boolean input ${name}: '${raw}' (expected true or false)" >&2
      exit 2
      ;;
  esac
}

strict_vars=$(parse_bool "strict-vars" "${INPUT_STRICT_VARS:-true}")
fail_fast=$(parse_bool "fail-fast" "${INPUT_FAIL_FAST:-false}")
contract_strict=$(parse_bool "contract-strict" "${INPUT_CONTRACT_STRICT:-false}")

parse_upload_incident() {
  local raw="$1"
  local lowered
  lowered=$(printf '%s' "$raw" | tr '[:upper:]' '[:lower:]')
  case "$lowered" in
    bundle|report|false) printf '%s\n' "$lowered" ;;
    *)
      echo "invalid upload-incident: '${raw}' (expected bundle, report, or false)" >&2
      exit 2
      ;;
  esac
}

upload_incident=$(parse_upload_incident "${INPUT_UPLOAD_INCIDENT:-bundle}")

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
if [ "$strict_vars" = "true" ]; then
  args+=(--strict-vars)
fi
if [ "$fail_fast" = "true" ]; then
  args+=(--fail-fast)
fi
if [ -n "${INPUT_CONTRACT_BASELINE:-}" ]; then
  args+=(--contract-baseline "$INPUT_CONTRACT_BASELINE")
fi
if [ "$contract_strict" = "true" ]; then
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

# 仅允许本次运行新建、且不包含符号链接或包外文件的复现包。
check_incident() {
  python3 - "$1" "$workdir" "$incident_out" <<'PY'
import json
import os
import re
import stat
import sys

phase, workdir, out = sys.argv[1:]

def is_link(meta):
    # Windows junction 等重解析点也可能指向复现包之外。
    return stat.S_ISLNK(meta.st_mode) or bool(
        getattr(meta, "st_file_attributes", 0) & 0x400
    )

def lstat(path):
    try:
        return os.lstat(path)
    except FileNotFoundError:
        return None

def components(path):
    return [p for p in re.split(r"[\\/]" if os.name == "nt" else "/", path) if p not in ("", ".")]

def locate():
    if any(c in out for c in "\r\n\0"):
        raise ValueError("路径包含控制字符")
    original_parts = components(out)
    if ".." in original_parts:
        raise ValueError("路径不能包含 ..")

    logical = os.path.abspath(workdir)
    physical = os.path.realpath(workdir)
    relative = out
    base = logical
    external = False

    if os.path.isabs(out):
        for candidate in (logical, physical):
            prefix = candidate.rstrip("/" + (os.sep if os.name == "nt" else ""))
            normalized_out = out
            if os.name == "nt":
                prefix = prefix.replace("\\", "/")
                normalized_out = out.replace("\\", "/")
                matches = normalized_out.lower().startswith(prefix.lower() + "/")
            else:
                matches = normalized_out.startswith(prefix + "/")
            if matches:
                relative = normalized_out[len(prefix) + 1:]
                base = candidate
                break
        else:
            # 保留工作流显式指定的工作目录之外的绝对路径。
            external = True
            base = os.path.realpath(os.path.dirname(out.rstrip("/")) or os.sep)
            relative = os.path.basename(out.rstrip("/"))
    elif os.name == "nt" and (os.path.splitdrive(out)[0] or out.startswith(("\\", "/"))):
        raise ValueError("路径位于工作目录之外")

    parts = components(relative)
    if not parts:
        raise ValueError("路径必须包含复现包目录名")

    current = base
    for index, part in enumerate(parts):
        current = os.path.join(current, part)
        meta = lstat(current)
        if meta is None:
            continue
        if is_link(meta):
            raise ValueError("路径包含符号链接")
        if index < len(parts) - 1 and not stat.S_ISDIR(meta.st_mode):
            raise ValueError("父路径不是目录")

    if not external:
        if os.path.commonpath([physical, os.path.realpath(current)]) != physical:
            raise ValueError("路径位于工作目录之外")
    return current

def validate_bundle(target):
    meta = lstat(target)
    if meta is None:
        return False
    if is_link(meta) or not stat.S_ISDIR(meta.st_mode):
        raise ValueError("复现包不是普通目录")

    files = set()
    dirs = set()

    def walk_error(error):
        raise error

    for directory, dirnames, filenames in os.walk(target, onerror=walk_error, followlinks=False):
        for name in dirnames + filenames:
            path = os.path.join(directory, name)
            meta = os.lstat(path)
            rel = os.path.relpath(path, target).replace(os.sep, "/")
            if is_link(meta):
                raise ValueError("复现包包含符号链接")
            if stat.S_ISDIR(meta.st_mode):
                dirs.add(rel)
            elif stat.S_ISREG(meta.st_mode) and meta.st_nlink == 1:
                files.add(rel)
            else:
                raise ValueError("复现包包含非普通文件")

    core = {"manifest.json", "report.json", "snapshot.json"}
    if not core.issubset(files):
        raise ValueError("复现包缺少必要文件")
    with open(os.path.join(target, "manifest.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    if not isinstance(manifest, dict) or not isinstance(manifest.get("artifact_digests"), list):
        raise ValueError("复现包清单无效")
    expected = {"manifest.json"}
    for digest in manifest["artifact_digests"]:
        if not isinstance(digest, dict) or not isinstance(digest.get("file"), str):
            raise ValueError("复现包清单无效")
        name = digest["file"]
        if (not name or name.startswith("/") or "\\" in name
                or any(p in ("", ".", "..") for p in name.split("/"))):
            raise ValueError("复现包清单包含包外路径")
        expected.add(name)
    if not core.issubset(expected) or files != expected:
        raise ValueError("复现包内容与清单不一致")
    expected_dirs = set()
    for name in expected:
        parent = os.path.dirname(name)
        while parent:
            expected_dirs.add(parent)
            parent = os.path.dirname(parent)
    if dirs != expected_dirs:
        raise ValueError("复现包包含清单之外的目录")
    return True

try:
    target = locate()
    if phase == "before":
        if lstat(target) is not None:
            raise ValueError("目标路径已存在")
    elif validate_bundle(target):
        print(target)
except (OSError, ValueError) as error:
    print(f"[!] incident-dir 未输出：{error}", file=sys.stderr)
    sys.exit(1)
PY
}

incident_allowed=0
if [ -n "$incident_out" ]; then
  if check_incident before; then
    incident_allowed=1
  else
    # 不安全的输出路径：停止执行，避免向工作目录之外写入或上传。
    exit 2
  fi
fi

set +e
(
  cd "$workdir"
  # JSON 已由 --report-file 落盘；stdout 不再重复倾倒，避免污染 Action 日志
  "$bin" "${args[@]}" >/dev/null
)
code=$?
set -e

incident_dir=""
if [ "$incident_allowed" -eq 1 ] && [ "$code" -ne 0 ]; then
  if ! incident_dir=$(check_incident after); then
    incident_dir=""
  fi
fi

if [ ! -s "$report_file" ]; then
  rm -f "$report_file"
  report_file=""
fi

python3 "$action_root/.github/rupost-action/summary.py" \
  "${report_file:-/dev/null}" "$code" "$incident_dir"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  {
    echo "exit-code=$code"
    echo "report-file=$report_file"
    echo "incident-dir=$incident_dir"
    echo "upload-incident=$upload_incident"
  } >> "$GITHUB_OUTPUT"
fi

exit "$code"
