#!/usr/bin/env bash
# Runs retry.sh with a 'gh' that plays back a run, one state per attempt. Needs jq.
set -uo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0

mkdir "$work/bin"
cat > "$work/bin/gh" <<'EOF'
#!/usr/bin/env bash
attempt=$(cat attempt)
path= filter=.
while [ $# -gt 0 ]; do
  case $1 in
    --jq) filter=$2; shift ;;
    --method) shift ;;
    repos/*) path=$1 ;;
  esac
  shift
done
case $path in
  repos/o/r/actions/runs/7) file=run-$attempt.json ;;
  repos/o/r/actions/runs/7/jobs*) file=jobs-$attempt.json ;;
  repos/o/r/actions/workflows/3/runs*) file=newest.json ;;
  repos/o/r/check-runs/*/annotations) file=annotations-$(echo "$path" | cut -d/ -f5).json ;;
  repos/o/r/actions/runs/7/rerun-failed-jobs) echo rerun >> reruns; echo $((attempt + 1)) > attempt; exit ;;
  *) echo "unexpected: $path" >&2; exit 1 ;;
esac
exec jq -r "$filter" "$file"
EOF
printf '#!/bin/sh\n' > "$work/bin/sleep"
chmod +x "$work/bin/gh" "$work/bin/sleep"

# attempt <number> <conclusion> <job>...
# A job is 'passed', 'failed', 'lost' (GitHub found no machine) or 'stopped' (someone cancelled it while it waited).
attempt() {
  local number=$1 conclusion=$2
  shift 2
  jq -n --argjson number "$number" --arg conclusion "$conclusion" \
    '{status: "completed", conclusion: $conclusion, run_attempt: $number, workflow_id: 3, head_branch: "main", event: "push"}' > "run-$number.json"
  printf '%s\n' "$@" | jq -Rn '{jobs: [inputs | {
    passed: {id: 1, conclusion: "success", runner_id: 5},
    failed: {id: 2, conclusion: "failure", runner_id: 5},
    lost: {id: 3, conclusion: "cancelled", runner_id: 0},
    stopped: {id: 4, conclusion: "cancelled", runner_id: 0}
  }[.]]}' > "jobs-$number.json"
}

start() {
  rm -rf "$work/run"
  mkdir "$work/run"
  cd "$work/run" || exit 1
  echo 1 > attempt
  echo '{"workflow_runs": [{"id": 7}]}' > newest.json
  echo '[{"message": "Process completed with exit code 101."}]' > annotations-2.json
  echo '[{"message": "The job was not acquired by Runner of type hosted even after multiple attempts"}, {"message": "a notice"}]' > annotations-3.json
  echo '[{"message": "The run was canceled by @someone."}]' > annotations-4.json
}

retry() {
  PATH=$work/bin:$PATH GITHUB_REPOSITORY=o/r timeout 20 "$repo/.github/retry.sh" 7 > output 2>&1
  code=$?
}

reruns() { if [ -f reruns ]; then wc -l < reruns | xargs; else echo 0; fi; }

expect() {
  if [ "$2" = "$3" ]; then
    echo "ok   $1"
  else
    printf 'FAIL %s\n  expected: %s\n  got:      %s\n' "$1" "$2" "$3"
    cat output
    failures=$((failures + 1))
  fi
}

start
attempt 1 failure passed lost
attempt 2 failure passed lost
attempt 3 success passed passed
retry
expect "a job without a machine runs again until it gets one" "0 2" "$code $(reruns)"

start
attempt 1 failure passed lost
attempt 2 failure passed failed
retry
expect "a check that fails after a retry stays red" "0 1" "$code $(reruns)"

start
attempt 1 failure passed failed
retry
expect "a failed check never runs again" "0 0" "$code $(reruns)"

start
attempt 1 failure failed lost
retry
expect "a failed check beside a lost job never runs again" "0 0" "$code $(reruns)"

start
attempt 1 failure passed stopped
retry
expect "a job someone cancelled stays cancelled" "0 0" "$code $(reruns)"

start
attempt 1 success passed
retry
expect "a run that passed stays as it is" "0 0" "$code $(reruns)"

start
attempt 1 failure passed lost
echo '{"workflow_runs": [{"id": 8}]}' > newest.json
retry
expect "an older run doesn't cancel the newest one" "0 0" "$code $(reruns)"

start
for number in 1 2 3 4 5 6 7; do attempt $number failure passed lost; done
retry
expect "it gives up, and says so, after six attempts" "1 5" "$code $(reruns)"

exit $((failures > 0))
