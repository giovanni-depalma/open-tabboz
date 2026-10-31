# CLAUDE.md

@AGENTS.md

## Claude Code specifics

The imported `AGENTS.md` above is the source of truth. The notes below only add
Claude-specific workflow.

- **Before editing**, read the issue you are working on and restate its
  acceptance criteria. If there is no issue for non-trivial work, ask for one
  or propose its text.
- **Boundary self-check** before finishing any change touching `core/`:
  ```bash
  grep -rnE "^\s*(import|from)\s+(numpy|gymnasium|torch|stable_baselines3)" src/open_tabboz/core && echo "VIOLATION"
  grep -rniE "zarria|\"cash\"|\"study\"|\"day\"" src/open_tabboz/core && echo "VIOLATION"
  ```
  Both commands must print nothing.
- **Run the full quality gates** (`ruff format --check .`, `ruff check .`,
  `mypy --strict src tests`, `pytest`) and report their real output. Never
  claim that a check passed if you didn't run it.
- **Scenario work:** invoke the `scenario-validator` skill
  (`.claude/skills/scenario-validator/`) and paste its report into the PR.
- **Never** weaken a test, add `# type: ignore` without a code and reason, or
  skip a quality gate to get green.
- Commit and push only on the designated branch. Open PRs only when asked, and
  use `.github/pull_request_template.md`.
