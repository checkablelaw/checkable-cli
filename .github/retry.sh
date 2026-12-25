#!/usr/bin/env bash
# Runs the lost jobs of a workflow run again: retry.sh <run id>. Needs gh.
# GitHub cancels a job it finds no machine for after about 15 minutes, whatever the job's timeout-minutes is.
# No step of such a job has run. A run in which any check failed is left alone.
set -euo pipefail

run=$1
api=repos/$GITHUB_REPOSITORY/actions
last_attempt=6
retried=0

stop() {
  echo "::notice::$1"
  exit 0
}

while true; do
  state=$(gh api "$api/runs/$run" --jq '"\(.status) \(.conclusion) \(.run_attempt) \(.workflow_id) \(.event) \(.head_branch)"') || state=
  read -r status conclusion attempt workflow event branch <<< "$state"
  # Right after a retry, GitHub can still answer with the attempt before it.
  if [ "$status" != completed ] || [ "$attempt" -le "$retried" ]; then
    sleep 30
    continue
  fi
  [ "$conclusion" = failure ] || stop "Attempt $attempt ended with '$conclusion'."

  jobs=$(gh api "$api/runs/$run/jobs?per_page=100" --jq '.jobs[] | select(.conclusion != "success" and .conclusion != "skipped") | .id')
  for job in $jobs; do
    lost=$(gh api "repos/$GITHUB_REPOSITORY/check-runs/$job/annotations" --jq 'any(.[]; .message | startswith("The job was not acquired by Runner of type hosted"))')
    [ "$lost" = true ] || stop "Job $job did not fail for want of a machine, so attempt $attempt stands."
  done

  # In CI's concurrency group, a retry of an older run would cancel the newest one.
  newest=$(gh api "$api/workflows/$workflow/runs?branch=$branch&event=$event&per_page=1" --jq '.workflow_runs[0].id')
  [ "$newest" = "$run" ] || stop "Run $newest is newer, so this one stays as it is."

  if [ "$attempt" -ge "$last_attempt" ]; then
    echo "::error::GitHub found no machine in $attempt attempts. Run the failed jobs again later."
    exit 1
  fi
  echo "Attempt $attempt got no machine. Trying again."
  gh api --method POST "$api/runs/$run/rerun-failed-jobs"
  retried=$attempt
done
