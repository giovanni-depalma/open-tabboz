# CLAUDE.md

@AGENTS.md

## Claude Code specifics

The imported `AGENTS.md` above is the source of truth. The notes below only add
Claude-specific workflow.

- **Before editing**, read the issue you are working on and restate its
  acceptance criteria. If non-trivial work has no issue, propose the issue
  text using the phase prefixes from AGENTS.md §7.
- **Boundary self-check** before finishing any change touching
  `crates/tabboz-core`:
  ```bash
  cargo tree -p tabboz-core --edges normal --depth 1   # only serde, serde_json
  grep -rniE "zarria|\"cash\"|\"study\"|\"day\"" crates/tabboz-core/src && echo "VIOLATION"
  grep -rnE "std::(fs|net|time|thread)|println!|HashMap" crates/tabboz-core/src && echo "REVIEW"
  ```
  The first must list only the allowed crates; the second must print nothing;
  anything flagged by the third must be justified (for example, `HashMap`
  used for lookup only, never iterated to make decisions).
- **Run the quality gates** for every area you touched and report their real
  output. Never claim that a check passed if you didn't run it.
- **Issue work:** analyze with the `issue-breakdown` skill, then implement
  with the `issue-implementation` skill (`.claude/skills/`).
- **Scenario work:** use the `scenario-validator` skill
  (`.claude/skills/scenario-validator/`) and paste its report into the PR.
- **Never** weaken or skip a test, regenerate golden files to make a test
  pass without explaining the behavior change, or add `#[allow(...)]` /
  `# type: ignore` without a reason.
- Commit and push only on the designated branch. Open PRs only when asked, and
  use `.github/pull_request_template.md`.
