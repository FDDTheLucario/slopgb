# Attack meta prompt: the last four open items

For an orchestrator session. It closes the four items the clean-room
rederivation left open by handing the tasks below to smaller agents. Paste
[Rules](#rules), the commands a task needs, one filled
[template](#templates) and the [report format](#report-format) into each
agent's prompt: an agent knows nothing else. State date 2026-12-10;
`rederive` at `691dee4f`, `main` at `42dd036a`, same tree.

This file extends [debias-meta-prompt.md](debias-meta-prompt.md) (the
long-running removal of oracle-only rules, its phases D to G) and uses
[debias-inventory.md](debias-inventory.md) for row IDs. Where the two
disagree on the four items here, this file is newer.

- [The four items](#the-four-items)
- [Rules](#rules)
- [Roles and the clean-room split](#roles-and-the-clean-room-split)
- [Where the evidence lives](#where-the-evidence-lives)
- [Commands](#commands)
- [How a sandboxed change is made](#how-a-sandboxed-change-is-made)
- [Models](#models)
- Tasks: [P ground state](#phase-p-ground-state) ·
  [S the SGB fuzz](#phase-s-the-sgb-fuzz) ·
  [B the four branches](#phase-b-the-four-branches) ·
  [C APU round 5](#phase-c-apu-round-5) ·
  [K rules and expectations](#phase-k-rules-and-test-expectations) ·
  [Z close](#phase-z-close)
- [Order, parallel groups, critical path](#order-parallel-groups-critical-path)
- [Report format](#report-format)
- [Templates](#templates)
- [When to stop and ask the user](#when-to-stop-and-ask-the-user)
- [Not verified when this was written](#not-verified-when-this-was-written)

## The four items

| # | Item | State on 2026-12-10 | Phase |
|---|---|---|---|
| 1 | `oracle_sgb_fuzz` differs from the oracle in all 66 cases | never gated: `~/rederive/gate.sh` only reports it | S |
| 2 | `oracle_irq_halt_stop` differs in 12 CPU CGB C cases (one PCM12 byte) | no fifth APU round was run | C |
| 3 | Four de-bias branches never merged | written, audited, stale against `rederive` | B |
| 4 | Rule-level items and test expectations that match another emulator's behaviour with no ROM or document cited | listed by the carry-over audits | K |

The goal for all four: nothing in the tree rests on another emulator's
behaviour alone. Each rule or expectation ends in one of three states:
**re-sourced** (a ROM row or document is shown to pin it, by a measurement
made here), **re-derived** (rewritten in the clean room from a
behaviour-only specification), or **deleted**.

## Rules

A task that cannot be done inside them stops and reports `BLOCKED`.

1. **Evidence order.** Die and board schematics read directly; gbctr; Pan
   Docs; datasheets; hardware captures and photographs; test-ROM sources
   with their expected values. An expected value is evidence only if it
   came from hardware (the suite's howto file says which devices). The
   oracle is never evidence about hardware.
2. **No emulator source, ever.** No agent reads, fetches, searches for,
   ports or quotes from memory the source of any emulator, gate-level
   transcriptions included. `~/.cache/rederive-quarantine/` is never
   opened. An emulator may be run as a black box; the oracle is run, never
   read or disassembled.
3. **No formula from memory.** A constant, formula or algorithm comes from
   evidence opened in the session (cite the section, sheet or row) or from
   an oracle run (then it is tagged "oracle only" with what would settle
   it).
4. **Never special-case a test ROM.** No predicate, offset or guard that
   exists to make named rows pass. A timing rule is a mechanism derived
   from evidence. A row with no derivable mechanism stays as it is, with
   the reason written down.
5. **Census identical.** After every change the gbtr census equals
   `/home/soulcatcher/personal_repos/slopgb/target/scratch/m13_def.tsv`:
   7199 rows pass, none baselined. A change that moves a row does not land.
6. **Follow evidence; golden changes need reasons.** Where evidence shows
   an oracle behaviour is an artefact and the census stays identical, the
   tree follows the evidence. Where evidence is silent, oracle parity is
   kept and the rule is recorded as undecided with what would settle it.
   Each changed line of
   `crates/slopgb-core/tests/gbtr/golden/fingerprint.txt` is listed in the
   plan's de-bias section and in the commit message with the mechanism
   that moves it.
7. **Oracle exemptions are exact.** A case that differs from the oracle on
   purpose gets an exemption that names the ROM, the model and (for a fuzz
   case) the seed or instant; a signature function that accepts only the
   documented kind of difference; and a check that fails when the case
   stops differing. One file per plan under
   `crates/slopgb-core/tests/oracle/`. `exempt_case`
   (`crates/slopgb-core/tests/oracle/oam_dma.rs`) with a signature such as
   `vram_dma_signature` is the model. No blanket skip, no `#[ignore]` added, no tolerance widened.
8. **Frontend untouched.** No code change under `crates/slopgb`,
   `crates/slopfp`, `crates/slopscript`, `crates/slopcam` or
   `crates/slopgb-plugin-host`; comments may change. Public items they use
   stay source-compatible; `cargo test -p slopgb --bins` passes unmodified.
9. **Old save states load.** `STATE_VERSION` is 43 and none of the four
   branches changes the stream (verified: each retired field is written as
   a constant and skipped on load). If a task finds it must change the
   stream, the next number is 44, then 45, in landing order; follow
   `crates/slopgb-core/CLAUDE.md` (read behind the version check, fixture
   by `crates/slopgb-core/tests/savestate_fixtures/regen.sh` from the last
   commit that wrote the old version, a row in
   `docs/ui-state/save-states-and-link.md`).
10. **Test first.** A failing unit test for each behaviour, then the code.
    A removed or rewritten test is listed in the commit message with the
    row or test that covers it now.
11. **Comments** say what the code does and why hardware behaves so, with
    the pinning row and the citation. No process narrative, no upstream
    names, no other emulator's name outside `docs/rederivation/`. File
    caps and the function-length lint of the root `CLAUDE.md` apply. A new
    Rust or shell file starts with the MIT SPDX header every other file
    has (`tests/provenance.rs` checks it).
12. **Signed commits.** Every commit is SSH-signed by committer
    `richard@richardmoch.xyz` ([Commands](#commands)). Never
    `--no-verify`. Sandboxed sessions never commit.
13. **`rederive` first, then `main`.** Work lands on `rederive` by
    fast-forward from a landing branch that passed the gate and the audit
    (a landing that changes only test harness or docs, such as P5, B5 and
    Z2, needs the gate and no audit).
    `main` moves only in task Z4, by a merge whose tree equals
    `rederive`'s. No agent pushes to a remote, deletes a branch or removes
    a dirty worktree unless its task says so.
14. **Machine sharing.** Every cargo run gets its own `CARGO_TARGET_DIR`;
    never kill a build that shares one. Leave the CPU slots alone (never
    set `SLOPGB_GBTR_NO_LOCK`). Default-profile builds only: `--release`
    hides overflow panics. At most six sandboxed sessions at once.
15. **Docs stay checkable.** `cargo test -p slopgb-core --test doc_symbols`
    passes after every docs change: a backticked code name or path must
    exist in the tree or be in `crates/slopgb-core/tests/doc_symbols.allow`
    with its reason.
16. **Say what you did not verify.** A report separates what was run from
    what was read from what was inferred.

## Roles and the clean-room split

| Role | Runs | May write |
|---|---|---|
| Analyst (Haiku, Sonnet, Opus) | parent side | reports and files under `~/rederive/records/attack/`; throwaway mutations in scratch worktrees that are never committed |
| Preparer (Sonnet) | parent side | a preparation branch: the region to re-derive replaced by a `todo!("rederive: <label>")` stub with its signature and contract, the comments and tests that describe the removed code stripped, and a behaviour-only specification section in the plan |
| Implementer (Opus unless the task says Sonnet) | a sandboxed session started by `~/rederive/launch.sh` | emulator code, its unit tests and its comments, left uncommitted in the clone |
| Merger (Sonnet; Opus where the task says) | parent side | conflict resolutions that take one side's hunk, oracle exemptions and other harness code under `crates/slopgb-core/tests/`, allowlists, docs, deletions a ruling names |
| Auditor (Opus) | parent side | a verdict and a record under `~/rederive/records/` |

The split, as a rule every agent can apply: **any new or changed line
under `crates/slopgb-core/src/` or `crates/slopgb-snes-apu/src/` (code
or unit test) is written by a sandboxed Implementer.** Parent-side agents
may there only (a) apply, unchanged, a hunk a sandboxed session wrote,
(b) delete lines a ruling names, (c) write stubs on a preparation branch,
(d) change a comment where an audit record or a ruling states the facts
it must carry; such a comment cites evidence only. A merge that needs a
code or test line neither side wrote is `BLOCKED` and goes to a sandbox
session.

A specification is **behaviour-only**: what callers and the bus observe,
on which cycle, with the rows and document sections that pin it. It never
describes the removed code, its state or its names, and it never quotes
`~/rederive/records/` (the audit records quote upstream lines).

## Where the evidence lives

| What | Where |
|---|---|
| Plans: specification, oracle-only tables, de-bias sections | `docs/rederivation/<plan>.md` and its directory |
| Audit records, merge notes | `~/rederive/records/`: the notes file, the three carry-over audits (`~/rederive/records/carryover-audit.md`, its part 2, and the sessions audit) and the four `*-debias.md` |
| Die schematics, board schematics, gbctr, fullsnes | `~/.cache/slopgb-evidence/` |
| Pan Docs | `docs/reference/pandocs/src/` in the main checkout (gitignored; copied into each clone) |
| Test-ROM sources: gambatte hwtests, age, mealybug, gbmicrotest, SameSuite, mooneye | `~/.cache/slopgb-test-rom-src/`; mooneye also in `test-roms-src/` |
| Each suite's pass protocol and verified devices | the howto file beside the suite in the ROM bundle under `test-roms/` |
| The oracle | `~/.cache/slopgb-oracle/obs_trace`; `obs_trace.sgb` for the SGB fuzz |
| Census baseline | `/home/soulcatcher/personal_repos/slopgb/target/scratch/m13_def.tsv` |
| Saved SGB fuzz runs | `/tmp/slopgb-sgb-fuzz-<pid>/` (the ROMs and the difference list; may be gone, task P2 remakes them) |

## Commands

`REPO` is `/home/soulcatcher/personal_repos/slopgb`, `W` the worktree
under test, `N` a short name unique to the run.

```sh
# a worktree, with the ROM bundles linked in (remove the links before `git worktree remove`)
git -C "$REPO" worktree add -b <branch> "$REPO/.claude/worktrees/<name>" rederive
cd "$W"
for d in game-boy-test-roms-v7.0 mts-20240926-1737-443f6e1; do
  ln -sfn "$REPO/test-roms/$d" "test-roms/$d"; done
ln -sfn "$REPO/bootroms" bootroms

# census, and its comparison with the baseline (exit 0 only when nothing differs)
SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS="$REPO/target/scratch/$N.tsv" \
  CARGO_TARGET_DIR="$REPO/target/$N" cargo test -p slopgb-core --test gbtr
python3 - "$REPO/target/scratch/m13_def.tsv" "$REPO/target/scratch/$N.tsv" <<'PY'
import sys
def load(p):
    d = {}
    for l in open(p):
        f = l.rstrip('\n').split('\t')
        if len(f) >= 3 and f[0] != 'demo':
            d[(f[0], f[1])] = f[2]
    return d
a, b = load(sys.argv[1]), load(sys.argv[2])
diff = sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k))
print(f"census: {len(a)} vs {len(b)} rows, {len(diff)} differ")
for k in diff:
    print("\t".join((k[0], k[1], str(a.get(k)), str(b.get(k)))))
sys.exit(1 if diff or len(b) != len(a) else 0)
PY

# golden alone; recapture (then explain every changed line)
CARGO_TARGET_DIR="$REPO/target/$N" cargo test -p slopgb-core --test gbtr golden_fingerprint
SLOPGB_GOLDEN=capture CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test gbtr golden_fingerprint

# oracle differential: everything but the SGB fuzz, then the SGB fuzz
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace" \
  CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored --skip oracle_sgb_fuzz
SLOPGB_REQUIRE_ROMS=1 SLOPGB_SGB_FUZZ=2000 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace.sgb" \
  CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored oracle_sgb_fuzz

# one oracle test, one model, one ROM (substring); one trace by hand
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace" \
  SLOPGB_ORACLE_MODEL=cgb SLOPGB_ORACLE_FILTER=<substring> CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored <test name> --nocapture
~/.cache/slopgb-oracle/obs_trace <rom> <model> <frames> [--dump <frame>]
~/.cache/slopgb-oracle/obs_trace.sgb <rom> sgb <frames> --sgb [--dump <frame>]

# the whole gate on one worktree: census, core suite, mooneye, oracle, frontend,
# clippy, fmt. Logs in $REPO/target/scratch/gate_<N>*; last line GATE <N>: PASS|FAIL
~/rederive/gate.sh "$W" "$N"

# the failing oracle cases of a gate run, and the check against the open list
O="$REPO/target/scratch"; L="$HOME/rederive/records/attack/open-oracle.txt"
grep -oE '[^/ ]+\.gbc? \[[a-z0-9]+\]:' "$O/gate_${N}_oracle.log" | sort -u > "$O/gate_${N}_oracle.cases"
diff "$O/gate_${N}_oracle.cases" "$L" && echo "ORACLE: OPEN LIST ONLY"

# docs check
CARGO_TARGET_DIR="$REPO/target/$N" cargo test -p slopgb-core --test doc_symbols

# a signed commit and its check (must print: G richard@richardmoch.xyz)
export SSH_AUTH_SOCK=/run/user/1000/ssh-agent.socket && git commit -S -m "<message>" \
  && git log -1 --format='%G? %ce'

# landing on rederive: a fast-forward and nothing else
git -C "$REPO" push . rederive-land/<name>:rederive
```

**When a gate passes.** The 12 APU cases of item 2 fail the oracle step of
every gate until phase C lands, so the script's last line reads `FAIL`
until then. The **open list** is the file the check above reads: P1
writes it (those 12 cases), C7 empties it. A gate passes when its last
line is `GATE <N>: PASS`, or, while the open list is not empty, when all
of these hold: the census line reads `0 differ`; `core suite` shows `0
FAILED lines`; the summary has no `frontend`, `clippy` or `fmt` failure
line; and the check prints `ORACLE: OPEN LIST ONLY`. `~/rederive/gate.sh`
only reports the SGB fuzz (`sgb fuzz: ok` or `DIFFERS`) until Z1 makes it
count.

A signing error that names `ssh_askpass` means the agent is down: stop and
ask the user. In zsh write `"${branch}:path"`, never `$branch:path` (the
colon is a modifier there).

## How a sandboxed change is made

1. **Label.** Sessions are named by a label. The labels of this plan are
   `attack-sgb`, `attack-sgbtests`, `attack-apu5`, `attack-ihs`,
   `attack-window`, `attack-cpu`, `attack-ppu` and `attack-mem`. Task P4
   adds them to the
   `plans` list in `~/rederive/launch.sh` **before any session starts**:
   the launcher builds each session's deny list from that list, so a label
   missing from it leaves that clone and its transcript readable to the
   other sessions. Old labels (`apu`, `stat-irq`, ...) still have clones
   under `~/rederive/`; a label whose clone exists is resumed with its old
   prompt, so never reuse one.
2. **Preparation branch** (Preparer): `rederive-prep/<label>`, from
   `rederive`, one signed commit: the stubs and the specification.
   `grep` of the branch for the removed names finds nothing.
3. **Task file** (the Opus analyst of the phase):
   `~/rederive/<label>.task.md`, from the
   [sandbox template](#sandbox-task-file).
4. **Launch** from the main checkout as a background task (a session may
   run six hours):

   ```sh
   BRANCH=rederive-prep/<label> PROMPT_FILE=$HOME/rederive/<label>.task.md MODEL=<opus|sonnet> \
     ~/rederive/launch.sh impl <label>
   # Opus sessions that should hand legwork to Sonnet subagents also get:
   #   APPEND_FILE=$HOME/rederive/sonnet-dispatch.md
   ```

   The launcher makes a depth-1 clone of the branch at
   `~/rederive/<label>-impl/`, copies the ROM bundles and Pan Docs in and
   installs the sandbox settings. **The sandbox denies git history, `git
   diff` and `git checkout`** (the clone has one commit): the task file
   must say so and tell the session to compare against a copy it makes
   itself. It also denies the main checkout, every other clone,
   `~/rederive/records/`, the quarantine, the network and `/tmp` outside
   its own temp directory. The launcher reads the login token itself;
   never print, log or copy it. The log is `~/rederive/<label>-impl.log`
   and ends `exit <code>`.
5. **Land** (Merger). Create the landing branch at the commit the clone
   was made from (first line of `~/rederive/<label>-impl.setup.log`), make
   sure `.claude/worktrees/impl-<label>` does not exist, then:

   ```sh
   git -C "$REPO" branch rederive-land/<label> <clone base commit>
   ~/rederive/land-impl.sh <label> rederive-land/<label>
   ```

   The script commits the session's work signed, drops any frontend hunk,
   rebases onto `rederive`, rebuilds the allowlists and runs `cargo
   check`. Its commit message is generic and names a model: reword it
   (signed amend, before the fast-forward) to say what changed and why,
   with golden lines and removed tests listed, ending
   `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
6. **Gate**, **exemptions** (only for differences the session's plan
   section predicts; anything else goes back to the analyst), **gate
   again**, **audit** (the diff, the specification, the evidence cited,
   the exemptions, and the transcript under
   `~/.claude/projects/-home-soulcatcher-rederive-<label>-impl/` for any
   read the clean room forbids), **fast-forward**, one line in
   `~/rederive/records/NOTES.md`.

## Models

| Model | Give it | Never give it |
|---|---|---|
| **Haiku** | one mechanical thing with exact commands and an exact output shape: run a named command and tally, apply a given edit, regenerate a fixture, fast-forward | a choice between two readings; a conflict; "find" anything |
| **Sonnet** (the default) | reading ROM sources and saying what each measures; a mutation patch for a stated rule; exemptions; a merge with stated rules; preparation branches; a fully specified sandbox session | a hardware / artefact / undecided verdict; a mechanism the evidence leaves open |
| **Opus** | root causes; derivations; reconciling two changes to one mechanism; every verdict; rebases where behaviour could change; audits | legwork a cheaper model can be told exactly how to do |

Sandboxed sessions run Opus unless the task says Sonnet.

## Phase P: ground state

All five start at once. No other phase starts before P3 and P4 are done,
and no landing branch is cut before P5 has landed.

| ID | Model | Task | Done when |
|---|---|---|---|
| P1 | Haiku | `~/rederive/gate.sh` on a fresh detached worktree of `rederive` (`.claude/worktrees/attack-base`, name `base`). Report the summary block; write the failing oracle cases ([Commands](#commands)) to the open list, `~/rederive/records/attack/open-oracle.txt` | census line `7199 vs 7199 rows, 0 differ`; every summary line but the oracle's is ok; the open list has exactly 12 lines, all `[cgb]`, all with "duty0_pos6_to_pos7" in the name; anything else is `FAILED` |
| P2 | Haiku | The SGB fuzz command on the same tree (own target dir). Copy the difference list and the 33 ROMs it names to `~/rederive/records/attack/sgb/head/`. Tally the 66 first differences by kind: a CPU step line (`ours: S ...`), or the first hash field named (`fb=`, `sgb=`, `snes=`, `border=`) | 66 cases listed; the tally sums to 66. Expected from the saved run of 2026-12-10: 8 step, 14 `fb=`, 20 `sgb=`, 24 `snes=`, 0 `border=` |
| P3 | Haiku | Save the uncommitted work of the worktrees `ihs-exempt`, `int-stat-debias` and `int-window-debias` under `~/rederive/records/attack/patches/` (`git diff HEAD --binary` each; untracked files other than `bootroms` copied beside it). Change nothing in them | each patch is non-empty and `git apply --check -R` accepts it in its worktree |
| P4 | Haiku | (a) In `~/rederive/launch.sh`, add the eight labels of this plan to the `plans` list: write the edited copy to a new file and `mv` it over (running launchers hold the old inode). (b) `git -C "$REPO/.claude/worktrees/kit" checkout --detach rederive` | `grep -c '"attack-' ~/rederive/launch.sh` prints 1 and that line holds all eight; `bash -n` accepts the script; the kit's `HEAD` equals `rederive` and its status is empty |
| P5 | Sonnet (Merger) | `crates/slopgb-core/tests/oracle.rs` is 1863 lines against a cap of 2000, and phases B and C add exemptions. Move, without changing a token of logic, the exemption tables and their signature helpers into per-plan modules under `crates/slopgb-core/tests/oracle/` (window, STAT fuzz, OAM DMA, DMG0 tile), on branch `rederive-land/oracle-split`; signed commit; gate; then fast-forward `rederive` | the file is under 1600 lines; the gate passes with the open list unchanged; `git diff --stat` shows no file outside `crates/slopgb-core/tests/` |

## Phase S: the SGB fuzz

### What is known

Read from the saved runs under `/tmp/slopgb-sgb-fuzz-*` and from git, on
2026-12-10; nothing was rerun.

- The run of 2026-12-08 09:55 (before the SGB de-bias merged; 805 ROMs)
  differed in 18 of 1610 cases, all inside `_TRN` capture sequences. The
  run of 2026-12-08 16:47 and both runs of 2026-12-10 differ in 66 of 66
  with byte-identical lists. So the cause landed between `3da35975` and
  `32a64dea` on `rederive`, and nothing later (the APU, the relicense, the
  comment scrub, the carry-over sessions) changed the set.
- Two commits in that range change SGB code: `7ce6dfd4` (the de-bias: a
  malformed packet keeps the pending multi-packet command) and `e43f5026`
  (the fade trigger and the start after a stop slot, written to match the
  oracle).
- [sgb-hle.md](sgb-hle.md), "De-bias: ROM-source analysis", predicts the
  first kind of difference exactly: after a cut packet or a bad stop with
  a command pending, a P1 read gives `FF` here and `FE` in the oracle. It
  also says the fuzzer cannot see the change, which was true of the
  session's base and is false: the fuzzer sees it (`7ce6dfd4` is cause A, `e43f5026` dates today's 66). No exemption was written.
- The four ROMs whose first difference is a CPU step show that signature
  (A after a P1 read: `FF` against `FE` three times, `FD` against `FF`
  once). The other 62 first differ in the `sgb=` or `snes=` state hash,
  14 of them with the picture: what a command applied to the wrong
  packets would do, but not yet shown to be only that.

So the lead hypothesis is one cause, a documented evidence decision
without its exemption. The tasks test it instead of assuming it.

### Tasks

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| S1 | Haiku | P2 | History points. For each of `3da35975`, `7ce6dfd4`, `e43f5026` and `32a64dea`: a detached worktree, the SGB fuzz command with its own target dir, the count of differing cases and P2's tally | four lines `commit roms cases step fb sgb snes border`; a run that did not reach its `oracle_sgb_fuzz:` summary line is `FAILED`, not 0 |
| S2 | Sonnet (Analyst) | P2 | Attribution by mutation. In a scratch worktree of `rederive`, reverse-apply the `crates/slopgb-core/src/joypad.rs` hunks of `7ce6dfd4` (resolve by hand if later edits moved them; the test hunks may be dropped), build, run the SGB fuzz. Never commit; remove the worktree | the report gives the residual count and tally, and the reverse patch as applied. 0 residual means the de-bias explains all 66 |
| S3 | Opus (Analyst) | S1, S2 | Root cause and ruling. (a) Assign each of the 66 cases to a cause. For the de-bias cause, show the mechanism on one case per kind with `--dump` of the first differing frame: which packet was cut or bad-stopped, which command was pending, which later packet each side consumed as what. (b) For any residual of S2, or any S1 line that contradicts the single-cause reading: reduce one ROM to the shortest sequence list that still differs, bisect it over `3da35975..32a64dea`, and state the rule that differs. (c) Verdict per cause: **regression** (the tree departs from the oracle with no evidence decision behind it: write `~/rederive/attack-sgb.task.md` and a preparation note) or **evidence decision** (name the plan section and the evidence; confirm the exemption design below or replace it) | `~/rederive/records/attack/sgb-ruling.md` exists; its per-cause case counts sum to 66; every cause has a verdict that cites either a plan section with its evidence or a task file; no cause is "unknown" |
| S4 | Sonnet (Merger) | S3 | The exemption, in `crates/slopgb-core/tests/oracle/sgb_hle.rs`, as S3 ruled. Default design below. Update the de-bias section of [sgb-hle.md](sgb-hle.md) (the sentence that says the fuzzer does not see the change; the list of exempt cases and their signature). Branch `rederive-land/sgb-fuzz`, signed | the SGB fuzz command passes; with any one exempt entry removed it fails; with every drain removed (a scratch edit) the exact set fails; `sgb_fuzz_roms_run_their_scripts` passes for the drained ROMs |
| S4r | sandbox `attack-sgb`, Opus | S3 | Only if S3 found a regression: the session of the task file, landed as in [How a sandboxed change is made](#how-a-sandboxed-change-is-made) | the SGB fuzz differs only where S3's evidence decisions say |
| S5 | Haiku | S4 (and S4r) | The gate on `rederive-land/sgb-fuzz` | the gate passes, and its summary shows `sgb fuzz: ok` |
| S6 | Opus (Auditor) | S5 | Audit: the exemption is exact (rule 7), the exact set still covers every sequence kind, the ruling's evidence is what the plan cites | `PASS` |
| S7 | Haiku | S6 | Fast-forward `rederive`; NOTES line | `rederive` equals the landing head |

**Default exemption design** (S3 confirms or replaces it). The difference
needs a start that cuts a packet, or a 1 in the stop slot, *while a
multi-packet command is pending*. A **drain** is seven well-formed
one-packet commands: whatever was pending (at most six more packets)
completes, and the rest run as commands of their own, the same on both
sides. So:

- **Exact set**: the same sequences, with a drain before every sequence
  that sends a malformed packet or raw P1 writes (the malformed, raw-write
  and MLT_REQ kinds of `sequence`). It must match the oracle with no
  exemption. This keeps full coverage of malformed packets with nothing
  pending, and of every command.
- **Exempt set**: the undrained ROMs of today. Each case must differ; its
  first difference may not come before the frame of its first undrained
  risky sequence; and the exact set, which runs the same sequences, must
  match. A case that stops differing fails the test.

If the exact set differs anywhere, there is a second cause: back to S3.

## Phase B: the four branches

Order, fixed: **VRAM DMA, interrupts, STAT, window.** Verified today:

| Landing | Take | Base | Also needed |
|---|---|---|---|
| B1 VRAM DMA | `84fcd123` from `rederive-debias/vram-dma` (tip `3a1effe4`) | `21035f8a`, 34 commits behind | nothing uncommitted |
| B2 interrupts | `95b141f6` from `rederive-debias/interrupts-halt-stop` (tip `89c896ad`, which already holds B1's three commits) | same | the `ihs-exempt` patch of P3: 19 exemption entries in a new file, edits to `tests/oracle.rs` and the plan |
| B3 STAT | `4a1791ee` from `rederive-int/stat-debias` | same | the `int-stat-debias` patch of P3: the audit's comment fix and four more files; its new exemption file has the pre-relicense header |
| B4 window | `f9750bd1` from `rederive-debias/ppu-window` | `e7716774`, 51 commits behind | the `int-window-debias` patch of P3 (14 files) is the only integration that exists; it is a reference, never applied blind |

Never cherry-pick the branches' allowlist commits.

**What `rederive` did since those bases**, and what it means:

| Since | Effect on the landings |
|---|---|
| The clean-room APU (v43) | everything under `crates/slopgb-core/src/apu/` is `rederive`'s. B2's commit adds a test-only accessor to the old APU and removes the `leave_double_speed` call from `switch_at_once` (its item 12): that removal was measured against the old APU only |
| The MIT relicense | every file the branches touch conflicts on line 1: take `rederive`'s header; new files get the MIT header |
| The comment scrub | comments and docs outside `docs/rederivation/` name no other emulator; re-check every comment hunk a branch brings |
| The carry-over sessions | `dispatch_interrupt` and the IME = 1 HALT return in `cpu/execute.rs` are rewritten, with new tests in `cpu/execute_tests/interrupts.rs`; `cpu/mod.rs` and `interconnect/speed.rs` changed nearby. B2 adds a function next to `dispatch_interrupt` that calls it, edits the `op_halt` comments and deletes the HALT entry's rewind projection. `ppu/render/mode0.rs`: the carry-over hunks (tile-data read, about line 239 on) do not overlap B3's (about lines 48 and 170) or B4's (about line 155), but B3 and B4 both edit the flip lead there. FEA0 reads, the OAM-bug patterns and the deleted CPU CGB E RP split touch no file the four commits change |
| `tests/oracle.rs` grew by about 1100 lines | B3 and B4 conflict throughout; after P5 their exemption hunks go to the per-plan modules |

**Conflict rules for every Bx.1.**

- `crates/slopgb-core/tests/provenance.allow`: `rederive`'s side.
  `crates/slopgb-core/tests/doc_symbols.allow`: both sides' entries, then
  delete what the test reports stale.
- `STATE_VERSION` and its table: rule 9. Keep `rederive`'s rows and add
  the branch's clause to the row it edits (v39 for B1, v41 for B4).
- Plan documents: both sides' text; the Status paragraph says the pass is
  merged and when. `docs/rederivation/README.md`: `rederive`'s text, then
  re-apply the branch's one-line changes by hand.
- Emulator code: take the branch's hunk when everything `rederive` changed
  in that hunk since the base is a header, a comment or a rename. Take
  `rederive`'s when the branch's hunk only re-states code `rederive` has
  since rewritten. If both changed behaviour in one hunk, or the result
  needs a line neither wrote: `BLOCKED`, with both hunks, to the B0 ruling
  of that landing.

### Tasks

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| B0a | Opus (Analyst) | P3 | **Interrupts against the carry-over code and the new APU.** Read B2's commit, the carry-over plan's S1 and S2 contracts ([carryover.md](carryover.md)) and the APU plan's pause rows ([apu.md](apu.md), K1 to K10). Rule: (1) how the branch's new function composes with the rewritten `dispatch_interrupt` and HALT return (PC on entry, the `set_dispatching` wrap, which tests of each side must still pass); (2) whether item 12 holds on the clean-room APU: does the evidence it cites still decide it, and what does removing the call do to the census and to P1's 12 cases (have a Haiku run it in a scratch worktree); keep the hunk, or drop it and record item 12 as not landed; (3) which lines, if any, neither side wrote: those become `~/rederive/attack-ihs.task.md` | `~/rederive/records/attack/b2-ruling.md`: a resolution per conflicting hunk that B2.1 can apply without judgement, a census result for (2), and either "no sandbox needed" or the task file |
| B0b | Opus (Analyst) | P3 | **The window pass's D2 against the STAT rise.** On `rederive` the interrupt's rise on a window line has no window term (dot 260) and the visible flip keeps one (261); `the_window_terms_shorten_the_flips_lead_not_the_rises` pins both. The window pass deletes `window_flip_lead_cut` (die sheet 21 shows no window input to either source), which puts the flip at 260 too; the STAT pass's DMG object hold ends at the visible flip, so D2 moves that hold's end on a window line with objects at X = 167. Decide from die sheet 21, Pan Docs' window penalty and gambatte `window/m2int_wxA5_m0irq_{1,2}`: the flip and rise dots for a bare line, a window line and an aborted-window line, DMG and CGB, and where the hold ends. The two passes were never measured together: after B3.6 have a Haiku run census and golden on B3's tree with the window commit applied as the P3 patch resolves it. Write `~/rederive/attack-window.task.md` for every line the reconciliation needs that neither sandbox session wrote (the pinned test's new expectation is one) | `~/rederive/records/attack/b4-ruling.md` names the sheet cells it rests on, gives the six dot pairs and the hold's end, and holds a census of the combined tree with `0 differ`; or `BLOCKED` with the rows that moved |
| Bx.1 | B1, B3: Sonnet (Merger). B2, B4: Opus (Merger), with the B0 ruling | P5, and the previous landing's Bx.6; B0a for B2; B0b for B4 | Worktree `.claude/worktrees/land-<plan>`, branch `rederive-land/<plan>` from `rederive`; `git cherry-pick -x` the commit; resolve by the rules and the ruling; apply the landing's fixes (below); signed commit | `cargo check --workspace --tests` passes; head is signed; status is empty; no code or test line under `crates/slopgb-core/src/` is in neither the branch's commit nor `rederive` (list any that is: it must come from a sandbox session) |
| Bx.1s | sandbox `attack-ihs` (B2) or `attack-window` (B4), Opus | Bx.1 | Only if the ruling wrote a task file: preparation branch from the Bx.1 head with the disputed lines stubbed, session, land onto `rederive-land/<plan>` | the session's own done-condition; the ruling's census still `0 differ` |
| Bx.2 | Haiku | Bx.1 (and Bx.1s) | Gate; paste the summary and the failing oracle cases that are not on the open list | census `0 differ`; `core suite` fails at most `golden_fingerprint`; this task only lists, Bx.3 judges the cases |
| Bx.3 | Sonnet (Merger) | Bx.2 | Match every case and every golden line of Bx.2 to an item of the plan's de-bias section; one that matches none is a finding for the B0 analyst, not an exemption. Then: exemptions for exactly the matched cases (rule 7), in the plan's module under `tests/oracle/`; the golden recaptured, each changed line listed with its item; the plan's Status line | the oracle fails only on the open list; the count of exempt cases equals the count of matched cases; removing any one entry makes the test fail |
| Bx.4 | Haiku | Bx.3 | Gate | the gate passes |
| Bx.5 | Opus (Auditor) | Bx.4 | Audit the landing branch against `rederive`: every golden line and exemption matched to a de-bias item; every `src` line traced to a sandbox session; comments name no emulator | `PASS` |
| Bx.6 | Haiku | Bx.5 | Fast-forward `rederive`; move the `kit` worktree; NOTES line; remove the landing's old worktrees whose status shows nothing but `bootroms` (remove that link first), report dirty ones untouched | `rederive` equals the landing head |
| B5 | Sonnet (Merger) | B4.6 | Two exemptions on `rederive` cannot fail: the window-line rise (`window_rise`) and the two save-state skips after an FF0F or FF41 write. Give each a count or list that fails when a listed case stops differing; land as one gated fast-forward | the gate passes; a scratch run with one such case forced equal fails |

**Fixes each Bx.1 applies.**

| Landing | Fixes | Notes for Bx.3 |
|---|---|---|
| B1 | soften the de-bias item 7 sentence that says Pan Docs' capture shows A15 through the trailing M-cycle (the audit could not see it) | six places the plan expects the oracle to differ; the irq save-state fixtures named `hdma_gate` and `pause_gate` read "differs" by design; G8 was never run for this pass |
| B2 | the B0a ruling; delete the plan sentences and the `interconnect/speed.rs` comments that still describe the unheld-HALT hand-over or countdown (the function the audit told the merge to delete is on no ref; an empty `vram_dma_halt_not_taken` is what is left: delete it and its call in `interconnect/bus.rs` if B1 left it empty) | start from the P3 patch (19 entries, five of them for item 12's APU grid: they stand or fall with the B0a ruling); every entry is re-checked against Bx.2's list, not trusted. The 12 cases of phase C are not B2's: leave them failing and say so |
| B3 | the P3 patch's audit change: the comment and plan text must say the CGB side of the DMG object hold is not derived; "10 runs" becomes 11; MIT header on the exemption file | 33 cases: 11 double-speed LYC ROMs on three models. One golden line moves (`m0enable/lycdisable_ff45_ds_2_xout0` on `Cgb`) |
| B4 | the B0b ruling; the audit's wording change: in the D1, D3, D4, D6, D13 and D14 paragraphs "the port" becomes "the oracle-matching code" | the window tables grow (the dirty worktree's counts, 52 and 35, are a guide); four `Cgb` golden lines move, plus what B0b's ruling predicts |

## Phase C: APU round 5

The 12 cases: gambatte
`speedchange{,2,3,5}*_ch1*_duty0_pos6_to_pos7_timing*_2_cgb04c_outaudio1`
on CPU CGB C. One M-cycle's PCM12 read gives `0C` where the oracle gives
`00`. The ROMs' verdict is audio output; none is known to read PCM12.
Suspects from the inventory: the place of the pause's extra dots (APU-38),
CPU CGB C's power-off anchor (APU-39), the PCM hide window (APU-6).

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| C1 | Haiku | P1 | `oracle_irq_halt_stop`, model `cgb`, filter "duty0_pos6_to_pos7". For each failing case paste the first differing M-cycle line from both sides | 12 cases, each with the T-cycle, the PCM12 byte on each side and the CPU access of that cycle |
| C2 | Sonnet (Analyst) | none | Read the asm of the 12 ROMs (gambatte hwtests, `speedchange/`): the writes and their order, what the verdict is read from, whether anything reads PCM12, and whether the switch is a pause or an immediate one | one row per ROM; each cell cites a source line |
| C3 | Opus (Analyst) | C1, C2 | Verdict. Find which suspect the differing cycle isolates (oracle probes are allowed and are oracle-only evidence). Then: (a) **derivation**: a mechanism the evidence supports (die sheets 18 to 20, the plan's K rows, the hide window's one capture) gives the oracle's value: write `~/rederive/attack-apu5.task.md`, behaviour-only; or (b) **exemption**: the tree's `0C` follows from rules already derived and the oracle's `00` has no mechanism: specify the exemption (the 12 names, model `cgb`, signature: exactly one M-cycle record differs, only in its PCM12 byte, `0C` here and `00` there, and no later line differs) and the evidence record for the APU plan: what was probed, why no ROM or capture decides, what would. No new fitted constant either way. State whether the ruling depends on `switch_at_once` (B0a's item 12) | `~/rederive/records/attack/apu5-ruling.md` names the isolating probe and its result and holds the task file or the signature |
| C1b | Haiku | B2.6 | C1 again on the new `rederive` | the same 12 lines as C1; any change goes back to C3 |
| C4 | (a) sandbox `attack-apu5`, Opus, then Sonnet (Merger) to land; (b) Sonnet (Merger) alone | C3, C1b | Carry out C3. For (b) the exemption goes in a new module under `tests/oracle/` and the record into [apu.md](apu.md) (Status, and the oracle-only table) | `oracle_irq_halt_stop` passes; census `0 differ`; golden untouched |
| C5 | Haiku | C4 | Gate | `GATE <N>: PASS` (the 12 cases pass or are exempt on this branch) |
| C6 | Opus (Auditor) | C5 | Audit (for (a) with the transcript) | `PASS` |
| C7 | Haiku | C6 | Fast-forward `rederive`; empty the open list (every landing branch cut earlier is now behind and is rebased and gated again); NOTES line | `rederive` equals the landing head; the open list has 0 lines |

## Phase K: rules and test expectations

The items, from the three carry-over audit records. T1 (the CPU CGB C
verdict pin) is already deleted and T2 went with the RP split: not here.

| Item | Where on `rederive` | What rests on another emulator | Measured by |
|---|---|---|---|
| R1 | `cpu/execute.rs`, `step`: the halted CPU's idle cycle is a `fetch_opcode`; `run_dma` at the wake and after the opcode fetches | the choice of service points | three mutations: the idle cycle as a plain tick; no service at the wake; no service after the fetch. After B2.6 (B2 edits this function) |
| R2 | `ppu/regs/stage.rs`, `strobe_tick`: the DMG FF40 arm restores `render_lcdc_pending` | the timing it keeps was aligned to an emulator's tracer | one mutation: the restore removed |
| R3 | `interconnect/memory.rs`, `read_wram_bus` | first cited to an emulator; now to the CGB schematic | one mutation: a CGB WRAM read drives the cartridge bus; and the schematic sheet opened |
| R4 | `cpu/execute.rs`: the OAM-bug trigger arms of PUSH (`tick_addr`), INC/DEC rr, LD A,(HL±) | which instruction puts which register on the bus | one mutation per arm; Pan Docs "OAM Corruption Bug"; blargg `oam_bug/2-causes` |
| R6 | `ppu/line_clock.rs`: `ly_late` through `later_revision` | first ported as one line; since re-derived from captures | two mutations: the term off on CPU CGB E, off on the AGB; the age and wilbertpol captures its comment names |
| T3 | `sgb_corrupt_stop_bit_discards_packet` (`joypad_tests.rs`) | the expectation; the plan's evidence map says no ROM, no capture | Pan Docs "Command Packet Transfers", fullsnes on the ICD2 packet port, opened and quoted |
| T4 | `sgb_reset_pulse_mid_packet_restarts` (same file) | the expectation | the same two documents |
| T5 | `sc_rewrite_mid_transfer_restarts_bit_counter` (`serial_tests.rs`) | the expectation; `write_sc` itself is clean-room | one mutation: an SC write does not restart the bit counter; the gambatte `serial/start_wait*` sources |
| W25 | `halt_wake_advances_oam_dma_one_catchup_cycle`, `speed_switch_pause_exit_does_not_catch_up_oam_dma` (`interconnect_tests/oam_dma.rs`) | whether the four gambatte rows they cite really bracket the cycle | two mutations: no catch-up at the wake; a catch-up at the pause exit |
| D1 | `crates/slopgb/src/postfx.rs`, `gbc_lcd_px` | the colour formula is the one another emulator publishes | no measurement: frontend code does not change (rule 8). Cite-only check |

A mutation that moves a hardware-sourced row re-sources the item to that
row. A mutation that moves nothing leaves the item resting on the oracle
alone: it is re-derived from documents, or its test is deleted, or (where
documents are silent too) it is recorded as undecided with parity kept.

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| K1 ×3 | Sonnet (Analyst) | P1; the cpu group after B2.6 | One agent per group: **cpu** (R1, R4), **ppu** (R2, R6), **mem** (R3, T5, W25). Write the smallest patch per mutation in the table to `~/rederive/records/attack/mut/<item>-<n>.patch`; one rule per patch; test hunks left out | each patch passes `git apply --check` on `rederive` and `cargo check -p slopgb-core` with it applied (unit tests may fail: that is data) |
| K2 ×13 | Haiku | its patch | One agent per patch: scratch worktree, apply, census and comparison, `golden_fingerprint`, mooneye; remove the worktree | the comparison reached its `census:` line; the report is that line, the changed rows, the golden verdict and the mooneye result line |
| K3 ×4 | Sonnet (Analyst) | the group's K2; the fourth at once | Per group: for every row K2 found moved, read the ROM's source and the suite's howto: the register, the cycle, the expected value, and whether that value came from hardware. The mem agent also reads the gambatte `serial/` sources for an SC rewrite mid-transfer. A fourth agent reads documents only: for T3 and T4 it quotes what Pan Docs and fullsnes say about the stop bit and about a reset pulse inside a packet; for D1 it opens the ROM bundle's howto and quotes the "Screenshot Colors" formula beside the code's weights | one table row per moved census row with a source citation; items with no moved row listed as unpinned; the quotes with file and line |
| K4 | Opus (Analyst) | all K3; S3 for T3 and T4 | Verdict per item: **re-sourced** (name the rows or the document sentence; the work is a comment the Merger writes, rule (d) of the split), **re-derive** (write the behaviour-only specification as a new section for [carryover.md](carryover.md), and the task file; a replaced unit test counts as re-derive), **delete** (name the lines and what covers the behaviour afterwards), or **undecided, parity kept** (only when rows and documents are both silent: say what would settle it; the test or comment must then say "oracle only", not cite a ROM it does not pin). For T3 and T4 use S3's ruling on the receiver. For D1: if the howto prints the formula, the verdict is cite-only and the record says so; if it does not, stop and ask the user (the code may not change). Group the work into the sessions `attack-cpu`, `attack-ppu`, `attack-mem` and, for T3 and T4, `attack-sgbtests`; say which need Opus | `~/rederive/records/attack/rules-ruling.md` has one verdict per item with its evidence; no verdict rests on the oracle or on a row K3 marked as not from hardware; one task file per session that has work |
| K5 ×≤4 | Sonnet (Preparer) | K4; B4.6 | Per session: `rederive-prep/<label>` from `rederive`: stub every region K4 marked re-derive, strip the comments and unit tests that restate the removed lines (K4 lists them), add K4's specification section; signed commit. A session whose work is test replacements only gets no stub, just the specification with the old tests removed | `cargo check -p slopgb-core --tests` passes on the branch; `grep` for the stubbed bodies' distinctive tokens (K4 lists them) finds nothing; `doc_symbols` passes |
| K6 ×≤4 | sandbox: `attack-cpu` Opus; `attack-ppu` Opus; `attack-mem` Sonnet; `attack-sgbtests` Sonnet (tests only). Only the sessions K4 gave work | its K5 | The session of the task file | the log ends `exit 0`; in the clone the census equals a census of the unmodified clone taken first, `cargo test -p slopgb-core` passes, clippy and fmt are clean |
| K7 ×≤4 | Sonnet (Merger) | its K6; one landing at a time | Land with `~/rederive/land-impl.sh`; reword the commit; apply the deletions and write the citation comments K4 named for that group (a group with no session lands them on a branch of its own) | the script prints `OK`; head signed |
| K8 ×≤4 | Haiku | its K7 | Gate | the gate passes. An oracle difference off the open list is unexpected here unless K4 predicted it; then a Sonnet writes the exemption (rule 7) and the gate runs again |
| K9 ×≤4 | Opus (Auditor) | its K8 | Audit with the transcript; and the question this phase exists for: does any changed line still match another emulator's behaviour with no ROM row or document sentence cited beside it | `PASS` |
| K10 ×≤4 | Haiku | its K9 | Fast-forward `rederive`; NOTES line; move the session's clone to `~/.cache/rederive-quarantine/clones/` | `rederive` equals the landing head |

## Phase Z: close

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| Z1 | Haiku | every landing | Make the SGB fuzz count: in `~/rederive/gate.sh` its line sets `ok=0` on failure (edit a copy and `mv` it over). Then the gate on `rederive` head | the open list is empty; `GATE <N>: PASS` with `sgb fuzz: ok` |
| Z2 | Sonnet (Merger) | Z1 | Docs: the Open evidence table and the SGB row of [README.md](README.md); each touched plan's Status; mark the 20 `branch` rows of [debias-inventory.md](debias-inventory.md) landed with their commits, and its "State of the unmerged de-bias work" and "Oracle exemptions" sections; append to `~/rederive/records/carryover-sessions-audit.md` one line per item of phase K with its end state. One gated fast-forward | `doc_symbols` passes; the inventory's counts table re-tallies from its rows |
| Z3 | Opus (Auditor) | Z2 | Final audit of `rederive` against `691dee4f`: each of the four items is closed as this file defines; every behaviour change traces to a ruling and its evidence; every golden line that moved has its reason; every exemption is exact and can fail; every `src` line that changed came from a sandbox session whose transcript is clean; no test ROM is special-cased | a record `~/rederive/records/attack-audit.md` with `PASS`, or findings as new tasks |
| Z4 | Haiku | Z3, and the user's word | In the main checkout, on `main`: `git merge --no-ff -S rederive`, message ending with the co-author line; check signature and tree. Do not push | `git log -1 --format=%G?` prints `G`; `git rev-parse 'main^{tree}'` equals `git rev-parse 'rederive^{tree}'` |

## Order, parallel groups, critical path

```text
G0  P1 P2 P3 P4 P5                         all at once
G1  after G0, all at once, four lanes:
    lane S   S1 S2 → S3 → S4 (S4r) → S5 → S6 → S7
    lane B   B0a B0b ‖ (P5 landed) B1.1 … B1.6 → B2.1 … B2.6 → B3.1 … B3.6 → B4.1 … B4.6 → B5
    lane C   C1 C2 → C3 ……… C1b (after B2.6) → C4 → C5 → C6 → C7
    lane K   K3 docs; K1 ppu, mem → K2 → K3 ┐
             K1 cpu (after B2.6) → K2 → K3 ┴→ K4 → K5 (after B4.6) → K6 → K7 … K10
G2  Z1 → Z2 → Z3 → Z4
```

- Analyses never wait for landings they do not name. B0a and B0b run
  beside B1; all of S1 to S3, C1 to C3 and the ppu and mem halves of K1 to
  K3 run beside the whole B chain.
- Landings on `rederive` are serial: one fast-forward at a time. A landing
  branch that is no longer a fast-forward is rebased and gated again
  (Haiku), and audited again only if the rebase touched a file it changed.
- K5 waits for B4 so that the preparation branches are cut once, from a
  tree that already holds the four passes. The K6 sessions then run in
  parallel (four, under the limit of six).
- Censuses queue on the CPU slots: start K2 and the gates early.

**Critical path:** P4, P5 → B1 → B2 → B3 → B4 (six steps each, two gates
per landing) → K5 → the slowest K6 session → K7 to K10 for each group in
turn → Z1 → Z2 → Z3 → Z4. Lanes S and C finish inside the B chain unless
S3 or C3 calls for a sandbox session. What shortens the path: B0a and B0b
finishing before B2.1 and B4.1 need them, and K4 being ready when B4.6
lands.

### Task count

Forty-five task definitions. Agent runs, with every conditional session
taken:

| Model | Definitions | Which | Runs |
|---|---|---|---|
| Haiku | 19 | P1 to P4, S1, S5, S7, Bx.2, Bx.4, Bx.6, C1, C1b, C5, C7, K2, K8, K10, Z1, Z4 | 46: 13 for K2, 12 for the B gates and fast-forwards, 8 for K8 and K10, 13 single |
| Sonnet | 11 | P5, S2, S4, Bx.3, B5, C2, K1, K3, K5, K7, Z2 | 26, and B1.1, B3.1: 28 |
| Opus | 10 | S3, S6, B0a, B0b, Bx.5, C3, C6, K4, K9, Z3 | 16, and B2.1, B4.1: 18 |
| Sonnet or Opus by the row | 2 | Bx.1, C4 | counted above (C4 as one Sonnet run) |
| Sandboxed sessions | 3 | S4r, Bx.1s, K6 (and C4's branch (a)) | up to 8. K6: `attack-cpu`, `attack-ppu` (Opus), `attack-mem`, `attack-sgbtests` (Sonnet), as many as K4 gives work (a replaced unit test is work; a citation is not). By ruling only: `attack-sgb`, `attack-ihs`, `attack-window`, `attack-apu5` (Opus) |

About 92 parent-side agent runs (46 Haiku, 28 Sonnet, 18 Opus), plus the
two census runs B0a and B0b hand to a Haiku, and up to 8 sandboxed
sessions.

## Report format

Every agent ends with this and nothing after it:

```text
TASK <id>  MODEL <model>  STATUS DONE | FAILED | BLOCKED
CHECK <the done-condition's command or test> -> <its last line, verbatim>
RESULT
<the task's own table or text>
RAN        <commands actually run, one per line>
READ       <evidence opened: file and section, sheet or line>
INFERRED   <claims not run and not read>
NOT DONE   <what is missing and why>
```

`FAILED`: the done-condition was checked and did not hold. `BLOCKED`: a
rule stopped the work. Neither is repaired by weakening the check.

## Templates

Fill the angle brackets; paste [Rules](#rules), the commands the task
uses and the [report format](#report-format) after the template.

### Haiku

```text
You run one mechanical task in the slopgb repository and report. Make no
judgement calls: if a command fails or prints something this prompt does
not describe, paste the output, set STATUS FAILED and stop.

TASK <id>
Worktree: <absolute path, or the exact command that creates it>
Run exactly, in order:
  1. <command>
  2. <command>
Report RESULT as: <exact shape, e.g. one line "commit roms cases step fb sgb snes border">
Done when: <the check>
Do not edit any file except: <list, or "none">
Do not run: git push to a remote, git checkout of a branch another
worktree holds, rm on anything this prompt does not name, --no-verify.
```

### Sonnet

```text
You do one bounded piece of the slopgb rederivation's last open items and
report facts with their sources. You do not decide whether a behaviour is
hardware, and you write no line under crates/slopgb-core/src/ unless your
ROLE is Preparer (stubs only) or you are applying, unchanged, a hunk this
prompt names.

TASK <id>   ROLE <Analyst | Preparer | Merger>
Goal: <one sentence>
Inputs to read first: <plan file and sections; ruling; record; patch>
Steps:
  1. <step>
  2. <step>
Stated rules for this task: <the conflict rules; rule 7 for exemptions; ...>
You may write: <paths>
You may not: read or recall any emulator's source; widen a test; resolve a
conflict with a line neither side wrote (report BLOCKED with both hunks).
For each ROM you read, give: the file, the label or line, the register and
cycle of the access, the expected value, and where that value came from.
Report RESULT as: <table columns>
Done when: <the check>
```

### Opus

```text
You are the analyst for one question of the slopgb rederivation's last
open items. Derive from evidence; the oracle is a black box whose
behaviour is never a reason. You write no emulator code: what must be
written goes into a behaviour-only task file for a sandboxed session.

TASK <id>   ROLE <Analyst | Merger | Auditor>
Question: <the decision to make>
What is already measured: <the Haiku and Sonnet reports, pasted>
Evidence to open yourself: <sheets, Pan Docs sections, ROM sources, plan sections>
Constraints: census identical; golden only with reasons; no row-fitted
predicate; no formula from memory; nothing from any emulator's source.
Use Sonnet subagents for legwork (one ROM's source each, one probe each)
and Haiku for runs; give each the exact command and output shape.
Deliver:
  - the ruling at <path>: per cause or item a verdict, the evidence it
    rests on (cited), how the oracle could have come to the other
    behaviour, and the change, exemption or capture that closes it;
  - for a change: the mechanism in hardware terms, precise enough to test,
    and the sandbox task file at <path> (template below);
  - for an exemption: the cases, the signature and why it cannot hide
    another difference.
Done when: <the check>
For a merge: every resolution takes one side's hunk; list any line that
is neither side's. For an audit: verdict PASS | PASS WITH CHANGES | FAIL;
every finding names a file and line; check the transcript at <path>.
```

### Sandbox task file

Saved as `~/rederive/<label>.task.md`; the kit puts its own rules in front
of it.

```text
## Your role: implementation — <what>, session <label>

This tree is the preparation branch rederive-prep/<label>. Read
docs/rederivation/README.md (Clean-room procedure, Acceptance gate, The
oracle), crates/slopgb-core/CLAUDE.md and <plan file>, section <name>:
it is your specification (behaviour, cycle placement, evidence).

This clone has one commit. git history, git diff and git checkout are
denied: do not try them. Take a copy of the tree first and compare
against it. First run a census of the unmodified clone and keep it.

Your stubs: <file, function, what callers expect>, each
`todo!("rederive: <label>")`.
Citations to write (no behaviour change): <file, item, the rows or the
document sentence the ruling named>.
Tests to replace: <test name; what the new test must pin and from which
row or document>.
Leave alone: <items ruled undecided>.

Derive from: <Pan Docs sections, sheets, ROM sources by path>. Test
first. A rule only the oracle fixes is tagged "oracle only" with what
would settle it. Write one entry per item in <plan file> under
"<section>": what the evidence measures, the verdict, the change,
expected oracle differences, golden lines moved and why.

Done when: the census equals the unmodified clone's; `SLOPGB_REQUIRE_ROMS=1
cargo test --offline -p slopgb-core` passes; the oracle tests differ only
where an entry predicts; clippy and fmt are clean. Report the table and
every command whose result you rely on.
```

## When to stop and ask the user

- A change would move a census row, or a golden line with a hardware
  reference would move away from it.
- S3 finds a cause that is neither a regression nor covered by a recorded
  evidence decision; or C3 or K4 would need a new evidence decision of the
  "Follow evidence" kind that no plan records yet.
- D1's citation does not hold (the frontend may not change).
- `STATE_VERSION` would have to change.
- An audit ends `FAIL`, or one landing gets `PASS WITH CHANGES` twice.
- Signing fails; a dirty worktree or an unlanded clone is in the way;
  something would have to be deleted that no task names.
- Evidence would have to come from an emulator's source.
- Z4: `main` moves only on the user's word, and nothing is pushed without
  it.

## Not verified when this was written

- Nothing was built or run for this plan except `doc_symbols`. The SGB
  facts come from saved difference lists and git; S1 and S2 are what
  tests the single-cause reading.
- Whether the four commits still cherry-pick: file and hunk overlap was
  listed, no cherry-pick was tried.
- The exemption counts in the dirty worktrees (19, 33, 52 and 35) were
  read from uncommitted files.
- That a drain of seven one-packet commands empties every pending command
  in both receivers follows from the plan's specification (a command is at
  most seven packets); S4's exact set is the check.
- Whether the 12 APU cases use the pause or the immediate switch (C2
  answers it), and so whether B2's item 12 touches them.
- That the K mutations are each a few lines: the regions were read, the
  patches not written.
