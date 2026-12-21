#!/usr/bin/env bash
# scripts/local-gate.mjs — gterm's verification gate, speaking the
# `local-gate-result@1` handshake (issue #954): invoked with `--json <path>`,
# it runs the gate command string from AGENTS.md §Commands and writes one
# steps[] row per command (schema, id, status passed|failed, exit_code,
# duration_ms, stdout_tail/stderr_tail), then exits with the gate's own exit
# code. Without `--json` it prints the human log and behaves exactly as
# before.
#
# Gate steps (AGENTS.md §Commands):
#   1. cargo fmt --check
#   2. cargo clippy --workspace --all-targets -- -D warnings
#   3. cargo test --workspace
#
# Fail fast: a failing step marks the run failed and the remaining steps are
# recorded as failed rows whose tail names the short-circuit — the receipt
# never reads as green, and the parser tolerates a null exit_code.

set -u

GATE_STEPS=("fmt" "clippy" "test")
GATE_CMDS=(
  "cargo fmt --check"
  "cargo clippy --workspace --all-targets -- -D warnings"
  "cargo test --workspace"
)

json_path=""
if [[ "${1:-}" == "--json" && -n "${2:-}" ]]; then
  json_path="$2"
fi

IDS=()
STATUSES=()
DURATIONS=()
EXITCODES=()
OUT_TAILS=()
ERR_TAILS=()

json_escape() {
  local s="$1"
  s="${s//\\/\\\\}"
  s="${s//\"/\\\"}"
  s="${s//$'\n'/\\n}"
  s="${s//$'\t'/\\t}"
  s="${s//$'\r'/\\r}"
  printf '%s' "$s"
}

tail_of() { # file -> compacted, bounded tail
  tail -c 20000 "$1" | tr -d '\000' | tr '\r' ' '
}

run_step() { # id cmd ; appends one row to the step arrays
  local id="$1" cmd="$2"
  local out_file err_file start_ns end_ns exit_code status duration_ms out_tail err_tail out_b err_b

  out_file="$(mktemp /tmp/gterm-gate-out.XXXXXX)"
  err_file="$(mktemp /tmp/gterm-gate-err.XXXXXX)"

  start_ns=$(date +%s%N)
  bash -c "$cmd" >"$out_file" 2>"$err_file"
  exit_code=$?
  end_ns=$(date +%s%N)

  duration_ms=$(( (end_ns - start_ns) / 1000000 ))
  [[ "$duration_ms" -lt 0 ]] && duration_ms=0

  if [[ "$exit_code" -eq 0 ]]; then status="passed"; else status="failed"; fi

  out_b=$(wc -c <"$out_file"); err_b=$(wc -c <"$err_file")
  out_tail=$(tail_of "$out_file")
  err_tail=$(tail_of "$err_file")

  IDS+=("$id")
  STATUSES+=("$status")
  DURATIONS+=("$duration_ms")
  EXITCODES+=("$exit_code")
  OUT_TAILS+=("$out_tail")
  ERR_TAILS+=("$err_tail")

  printf '── %s\n  exit: %s (%s) · %sms · out %sB · err %sB\n' \
    "$id" "$exit_code" "$status" "$duration_ms" "$out_b" "$err_b"

  rm -f "$out_file" "$err_file"
}

record_not_run() { # id reason ; a fail-fast row the parser reads as failed
  local id="$1" reason="$2"
  IDS+=("$id")
  STATUSES+=("failed")
  DURATIONS+=(0)
  EXITCODES+=("")
  OUT_TAILS+=("$reason")
  ERR_TAILS+=("")
  printf '── %s\n  not run — %s; fail-fast marks the receipt failed\n' "$id" "$reason"
}

# fmt -> clippy -> test, fail fast.
run_step "${GATE_STEPS[0]}" "${GATE_CMDS[0]}"
if [[ "${EXITCODES[0]}" -ne 0 ]]; then
  record_not_run "clippy" "fmt failed"
  record_not_run "test" "fmt failed"
else
  run_step "${GATE_STEPS[1]}" "${GATE_CMDS[1]}"
  if [[ "${EXITCODES[1]}" -ne 0 ]]; then
    record_not_run "test" "clippy failed"
  else
    run_step "${GATE_STEPS[2]}" "${GATE_CMDS[2]}"
  fi
fi

all_passed=1
for s in "${STATUSES[@]}"; do
  [[ "$s" == "passed" ]] || { all_passed=0; break; }
done

if [[ -n "$json_path" ]]; then
  {
    printf '{\n'
    printf '  "schema": "local-gate-result@1",\n'
    printf '  "gate": "gterm verification gate (fmt + clippy -D warnings + test)",\n'
    printf '  "steps": [\n'
    n=${#IDS[@]}
    for i in "${!IDS[@]}"; do
      printf '    {\n'
      printf '      "id": "%s",\n' "$(json_escape "${IDS[$i]}")"
      printf '      "status": "%s",\n' "${STATUSES[$i]}"
      if [[ -n "${EXITCODES[$i]}" ]]; then
        printf '      "exit_code": %s,\n' "${EXITCODES[$i]}"
      else
        printf '      "exit_code": null,\n'
      fi
      printf '      "duration_ms": %s,\n' "${DURATIONS[$i]}"
      printf '      "stdout_tail": "%s",\n' "$(json_escape "${OUT_TAILS[$i]}")"
      printf '      "stderr_tail": "%s"\n' "$(json_escape "${ERR_TAILS[$i]}")"
      if (( i + 1 < n )); then printf '    },\n'; else printf '    }\n'; fi
    done
    printf '  ]\n'
    printf '}\n'
  } >"$json_path"
fi

if [[ "$all_passed" -eq 1 && ${#IDS[@]} -eq 3 ]]; then
  printf 'gate: PASSED (3 steps)\n'
  exit 0
else
  printf 'gate: FAILED\n'
  exit 1
fi
