# Working on display-terminal

display-terminal is nife's display terminal: a terminal drawn on a screen, full screen or in a
window, built on libghostty-vt. For commits, naming and decisions, nife's skills under
[`notes/skills/`](https://github.com/nifeos/nife/tree/main/notes/skills) apply here too.

## This repository's rules

- **nife's build never needs Zig.** Zig runs only in this repository. What nife takes is a built
  program, as it takes any package.
- **A pin changes in a pull request of its own**, which names the release it takes. The pins are
  in [`pins.toml`](pins.toml).
- **Every third-party part that reaches a built program has its notice** in
  [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
- **A grade that misses names its reason.** An unexplained miss fails.
- **New names are provisional.**
- **Machine-local facts stay out.** Nothing true only of one person's machines goes in this public
  repository.
- **No contractions** in any text.

Commits end with a `Co-Authored-By:` trailer naming the model.

## What guards `main`

One ruleset, in force. A change arrives by pull request through the merge queue, as a merge commit,
with its review threads resolved, its branch up to date with `main` and the check
`hold / architect hold` green. The checks `lint` and `library`, one for each target, are required
beside it.
`main` is neither deleted nor force-pushed. The settings file of
[partsfoundry/crate-workflows](https://github.com/partsfoundry/crate-workflows) judges the rest.

Name of this file: provisional, after nife's `AGENTS.md`.
