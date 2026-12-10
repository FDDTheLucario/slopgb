# De-bias meta prompt

For an orchestrator session. It removes the emulator-source biases listed in
[debias-inventory.md](debias-inventory.md) by handing the tasks below to
smaller agents. Everything an agent needs is in this file plus the inventory
row it is given: paste the rules, the commands and one filled template into
each agent's prompt. State date 2026-12-10, `rederive` at `ed0191a8`.

- [What a bias is, and the user's rule](#what-a-bias-is-and-the-users-rule)
- [Rules](#rules)
- [Roles: who may write what](#roles-who-may-write-what)
- [Where the evidence lives](#where-the-evidence-lives)
- [Commands](#commands)
- [How a code change is made](#how-a-code-change-is-made)
- [Models](#models)
- [Tasks](#tasks): [A ground state](#phase-a-ground-state) ·
  [B land the four written passes](#phase-b-land-the-four-written-passes) ·
  [C APU round 5](#phase-c-apu-round-5) ·
  [D measure and decide](#phase-d-measure-and-decide) ·
  [E implement](#phase-e-implement) ·
  [F what only hardware can close](#phase-f-what-only-hardware-can-close) ·
  [G close](#phase-g-close)
- [Order and parallelism](#order-and-parallelism)
- [Report format](#report-format)
- [Templates](#templates)
- [When to stop and ask the user](#when-to-stop-and-ask-the-user)

## What a bias is, and the user's rule

Every core subsystem was once partly ported from other emulators, then
rewritten in a sandboxed clean room to behave exactly like the old emulator.
That old emulator survives only as a frozen binary, **the oracle**
(`~/.cache/slopgb-oracle/obs_trace`). Where no hardware evidence decided a
behaviour, the clean room copied the oracle and wrote "oracle only" beside
it. Such a rule is an **emulator-source bias**: it exists because the old
port did it. The old port was itself fitted to test ROMs, so some of these
rules are hardware and some are artefacts of how it was built.

The method, per rule:

1. Switch the rule off (or to the alternative the evidence suggests) in a
   scratch copy and run the census. The rows that change depend on it. No
   row: the rule is unpinned.
2. Read those test ROMs' source and say exactly what each measures: which
   register is read or written on which cycle, what value hardware gave,
   and whether that value is a capture or an emulator's drawing.
3. Explain how the old port could have arrived at the rule.
4. Derive the hardware mechanism from the evidence.

**Follow evidence** (the user's standing rule): when evidence shows an
oracle behaviour is an artefact and the evidence-based behaviour keeps the
census identical, the tree follows the evidence. A golden line may change
only with a recorded reason. The oracle-parity tests then exempt exactly
the documented cases. When the evidence does not decide, the code stays,
and the row is recorded as undecided with what would settle it.

## Rules

Paste these into every agent prompt. A task that cannot be done inside
them stops and reports `BLOCKED`.

1. **Evidence order.** Die schematics and board schematics read directly;
   gbctr; Pan Docs; datasheets; hardware captures and photographs; test-ROM
   sources with their expected values. A test ROM's expected value is
   evidence only if it came from hardware: a reference picture drawn by an
   emulator is not (task A6 lists which rows are which).
2. **No emulator source, ever.** No agent reads, fetches, searches for or
   quotes from memory the source of any emulator, gate-level
   transcriptions included. Schematics are evidence; an emulator built
   from them is not. `~/.cache/rederive-quarantine/` is never opened. An
   emulator may be run as a black box; the oracle is run, never read or
   disassembled.
3. **No formula from memory.** A constant, formula or algorithm comes from
   evidence opened in the session (cite the section, sheet or row) or from
   an oracle run (then it is "oracle only"). If neither gives it, say so
   and leave it open.
4. **Never special-case a test ROM.** No predicate, offset or guard that
   exists to make named rows pass. A timing rule is a mechanism (a clock,
   latch, gate or bus) derived from evidence. A row with no derivable
   mechanism stays as it is, with the reason written down.
5. **Census identical.** After every change the gbtr census equals the
   baseline: 7199 rows pass, none baselined. A change that moves a census
   row does not land. If the row's expectation is an emulator's drawing,
   that is a question for the user, not a licence.
6. **Golden changes need reasons.** Each changed line of
   `crates/slopgb-core/tests/gbtr/golden/fingerprint.txt` is listed in the
   plan's de-bias section and the commit message with the mechanism that
   moves it. A line whose ROM has a hardware reference may only move
   towards that reference.
7. **Oracle exemptions are exact.** A case that now differs from the
   oracle on purpose gets an exemption that names the ROM, the model (and
   the instant, for a fuzz case); a signature function that accepts only
   the documented kind of difference; and a check that fails when the case
   stops differing. One per-plan file under
   `crates/slopgb-core/tests/oracle/`, not more lines in `tests/oracle.rs`.
   `exempt_case` with `oam_dma_signature` in that file is the model. No
   blanket skips, no `#[ignore]` added, no tolerance widened.
8. **Frontend untouched.** No code change under `crates/slopgb`,
   `crates/slopfp`, `crates/slopscript`, `crates/slopcam` or
   `crates/slopgb-plugin-host`; comments may change. Every public item they
   use stays source-compatible and `cargo test -p slopgb --bins` passes
   with the frontend unmodified.
9. **Old save states still load.** Do not change the stream if a retired
   field can be written as a constant and skipped on load. If the stream
   must change, follow `crates/slopgb-core/CLAUDE.md` (bump `STATE_VERSION`,
   read the new field behind the version check, add the fixture with
   `crates/slopgb-core/tests/savestate_fixtures/regen.sh` and the row in
   `docs/ui-state/save-states-and-link.md`).
10. **Test first.** A failing unit test for each behaviour, then the code.
    A removed or rewritten test is listed in the commit message with the
    row or test that covers it now.
11. **Comments** say what the code does and why hardware behaves so, with
    the pinning row and the citation. No process narrative, no upstream
    names, no other emulator's name outside `docs/rederivation/`. A rule
    only the oracle fixes is tagged "oracle only" with what would settle
    it. File caps and the function-length lint in the root `CLAUDE.md`
    apply.
12. **Signed commits.** Every commit is SSH-signed by committer
    `richard@richardmoch.xyz`; see [Commands](#commands). Never
    `--no-verify`. Sandboxed sessions never commit.
13. **Everything lands on `rederive` first**, by fast-forward from a
    landing branch that passed the gate and the audit. No agent moves
    `main`, pushes to a remote, or deletes a branch or a dirty worktree.
14. **Machine sharing.** gbtr and oracle cases each hold one machine-wide
    CPU slot while they run, so runs from several agents interleave case by
    case instead of fighting. Leave the slot count alone and never set
    `SLOPGB_GBTR_NO_LOCK`. Give every cargo invocation its own
    `CARGO_TARGET_DIR`; never kill a build that shares one. Compare
    default-profile builds only: `--release` hides overflow panics. At
    most six sandboxed sessions at once.
15. **Say what you did not verify.** A report separates what was run from
    what was read from what was inferred.

## Roles: who may write what

| Role | Runs | Reads | Writes |
|---|---|---|---|
| Analyst (Haiku, Sonnet, Opus) | parent side | the tree, the evidence, oracle runs, the records | reports and files under `~/rederive/records/debias/`; throwaway mutations in scratch worktrees that are never committed |
| Implementer (Sonnet, Opus, Haiku for comment-only work) | a sandboxed clean-room session | its clone, the evidence, oracle runs | emulator code, unit tests and the plan's de-bias section, left uncommitted in the clone |
| Merger (Sonnet) | parent side | everything but emulator source | conflict resolutions by the stated rules, oracle exemptions and other test-harness code, allowlists, docs, and deletions an audit record names. Never new emulator behaviour: if a resolution needs logic neither side wrote, it reports `BLOCKED` |
| Auditor (Opus) | parent side | everything but emulator source, the session transcripts included | a verdict and a record under `~/rederive/records/` |

Emulator behaviour under `crates/slopgb-core/src/` and
`crates/slopgb-snes-apu/src/` changes only through the Implementer role.

## Where the evidence lives

| What | Where |
|---|---|
| The inventory of biases, with IDs | [debias-inventory.md](debias-inventory.md) |
| Each subsystem's plan: specification, oracle-only tables, de-bias sections, row TSVs | `docs/rederivation/<plan>.md` and `docs/rederivation/<plan>/` |
| Audit records and the merge notes | `~/rederive/records/` |
| DMG die schematics, DMG / MGB / SGB board schematics, gbctr, fullsnes, anomie's S-DSP notes, SPC700 single-step vectors | `~/.cache/slopgb-evidence/` |
| Pan Docs | `docs/reference/pandocs/src/` (gitignored; copied into each clone) |
| Test-ROM sources: gambatte hwtests, age, mealybug, gbmicrotest, SameSuite, mooneye | `~/.cache/slopgb-test-rom-src/`; mooneye also in `test-roms-src/` |
| Each suite's pass protocol and the devices it was verified on | the howto file beside each suite in the ROM bundle under `test-roms/` |
| The timeline every FF41 read derives from | `docs/hardware-state/line-start-timeline.md` |
| Dumped boot ROMs | `bootroms/` in the main checkout |
| The oracle | `~/.cache/slopgb-oracle/obs_trace` (and `obs_trace.sgb`, `dsp_trace`, `spc_trace`) |
| Census baseline | `/home/soulcatcher/personal_repos/slopgb/target/scratch/m13_def.tsv` |

## Commands

`REPO` is `/home/soulcatcher/personal_repos/slopgb`, `W` the worktree under
test, `N` a short name unique to the run. A worktree needs the ROM bundles
and boot ROMs linked in before any harness runs, and the links removed
before `git worktree remove`:

```sh
cd "$W"
for d in game-boy-test-roms-v7.0 mts-20240926-1737-443f6e1; do
  ln -sfn "$REPO/test-roms/$d" "test-roms/$d"; done
ln -sfn "$REPO/bootroms" bootroms
```

Census, and its comparison with the baseline (prints the differing rows;
exit 0 only when none differ):

```sh
cd "$W" && SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS="$REPO/target/scratch/$N.tsv" \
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
```

The same gbtr run executes `golden_fingerprint`. Alone, and to recapture
(then explain every changed line):

```sh
CARGO_TARGET_DIR="$REPO/target/$N" cargo test -p slopgb-core --test gbtr golden_fingerprint
SLOPGB_GOLDEN=capture CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test gbtr golden_fingerprint
git diff --stat -- crates/slopgb-core/tests/gbtr/golden/fingerprint.txt
```

Oracle differential (every ignored test but the SGB fuzzer, which needs the
other binary):

```sh
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace" \
  CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored --skip oracle_sgb_fuzz
SLOPGB_REQUIRE_ROMS=1 SLOPGB_SGB_FUZZ=2000 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace.sgb" \
  CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored oracle_sgb_fuzz
```

One oracle test, one model, one ROM (substring), and one trace by hand:

```sh
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE="$HOME/.cache/slopgb-oracle/obs_trace" \
  SLOPGB_ORACLE_MODEL=cgb SLOPGB_ORACLE_FILTER=<substring> CARGO_TARGET_DIR="$REPO/target/$N" \
  cargo test -p slopgb-core --test oracle -- --ignored <test name> --nocapture
~/.cache/slopgb-oracle/obs_trace <rom> <model> <frames> [--dump <frame>]
```

The rest of the gate:

```sh
SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core --test mooneye
SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core            # lib, savestate_migration, doc_symbols, provenance, source_size
cargo test -p slopgb --bins                                 # frontend, unmodified
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check
```

The whole gate on one worktree, as one script (links the bundles itself,
writes its logs to `$REPO/target/scratch/gate_<N>*`, ends with
`GATE <N>: PASS` or `GATE <N>: FAIL`):

```sh
~/rederive/gate.sh "$W" "$N"
```

A signed commit, and the check that it is signed:

```sh
export SSH_AUTH_SOCK=/run/user/1000/ssh-agent.socket && git commit -S -m "<message>" \
  && git log -1 --format='%G? %ce'      # must print: G richard@richardmoch.xyz
```

A signing error that names `ssh_askpass` means the agent is down: stop and
ask the user to start it. Landing on `rederive` is a fast-forward and
nothing else:

```sh
git -C "$REPO" push . rederive-land/<plan>:rederive      # refuses anything but a fast-forward
```

## How a code change is made

Implementation goes through the clean-room kit. Analysts and auditors are
parent-side and read-only.

1. **Task file.** The Opus analyst that reached the verdicts writes
   `~/rederive/debias-<plan>-<n>.task.md` from the
   [sandbox template](#sandbox-task-file): the artefact rows, the mechanism
   and evidence for each, the tests to write first, the expected oracle
   differences, the done-condition.
2. **Clear the label.** A plan's clone is `~/rederive/<plan>-impl/`; an
   existing one is resumed with its old prompt, so park it first (task A5).
   One session per plan label at a time.
3. **Launch** from the main checkout, as a background task (a session may
   run six hours). The kit (`docs/rederivation/cleanroom/cleanroom.sh`, run
   from the `kit` worktree) makes a depth-1 clone of `rederive`, copies the
   ROM bundles and Pan Docs in, installs the sandbox settings and prefixes
   its own rules to the task file:

   ```sh
   BRANCH=rederive PROMPT_FILE=$HOME/rederive/debias-<plan>-<n>.task.md MODEL=<sonnet|opus|haiku> \
     ~/rederive/launch.sh impl <plan>
   # an Opus session that should hand legwork to Sonnet subagents also gets:
   #   APPEND_FILE=$HOME/rederive/sonnet-dispatch.md
   ```

   The launcher reads the login token itself; never print, log or copy it.
   The log is `~/rederive/<plan>-impl.log` and ends with `exit <code>`.
4. **Land.** Create the branch at the commit the clone was made from (the
   first line of `~/rederive/<plan>-impl.setup.log` names it), make sure
   `.claude/worktrees/impl-<plan>` does not exist, then:

   ```sh
   git -C "$REPO" branch rederive-debias/<plan>-r<n> <clone base commit>
   ~/rederive/land-impl.sh <plan> rederive-debias/<plan>-r<n>
   ```

   The script commits the session's work signed, drops any frontend hunk,
   rebases onto `rederive`, rebuilds the allowlists and runs `cargo check`.
   Its commit message is generic: the Merger rewords it (signed amend,
   before anything is pushed) to say which inventory rows changed and why,
   with the golden lines and removed tests listed.
5. **Gate** (`~/rederive/gate.sh`). Census identical; golden changed only
   on the lines the session's de-bias section lists.
6. **Exemptions.** The Merger writes one exemption per oracle difference
   the de-bias section predicts, and only those (rule 7). A difference the
   section does not predict is a finding: back to the analyst.
7. **Gate again**, now with the oracle tests green.
8. **Audit** (Opus, [template](#opus)). It reads the diff, the plan
   section, the evidence cited, the exemptions, and the session transcript
   under `~/.claude/projects/-home-soulcatcher-rederive-<plan>-impl/` for
   any read the clean room forbids.
9. **Fast-forward `rederive`**, move the `kit` worktree to the new head,
   append one line to `~/rederive/records/NOTES.md`.

Docs-only work (a capture-ROM specification, a corrected table) uses the
kit's `spec` role and lands with `~/rederive/land-doc.sh`.

## Models

| Model | Give it | Never give it |
|---|---|---|
| **Haiku** | one mechanical thing with exact commands and an exact output shape: run a named census or mutation and list the rows; cut one ROM's asm around a named label; apply a listed comment change; regenerate a fixture; tally | a choice between two readings; a conflict; "find" anything |
| **Sonnet** | reading a set of ROM sources and stating what each measures; writing a mutation patch for a stated rule; failing tests from a stated rule; implementing a fully specified mechanism in the sandbox; a merge with stated rules; exemptions | a verdict on hardware against artefact; a mechanism the evidence leaves open |
| **Opus** | deriving a mechanism from the die schematic and captures that disagree; reconciling two changes to one mechanism; every hardware / artefact / undecided verdict; audits | legwork a cheaper model can be told exactly how to do |

## Tasks

`After` lists hard dependencies. "×n" is one agent per item, all in
parallel. Each task's report follows [Report format](#report-format); "Done
when" is the check that can fail.

### Phase A: ground state

All of A runs at once.

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| A1 | Haiku | none | Census of `rederive` head in a fresh worktree, compared with the baseline | the comparison prints `7199 vs 7199 rows, 0 differ` |
| A2 | Haiku | none | Oracle differential on `rederive` head; list every failing test and case | the log has a `test result` line for the run, and the failing cases are exactly the 12 CPU CGB C cases of `oracle_irq_halt_stop` the APU plan's Status names; anything else is `FAILED` |
| A3 | Haiku | none | `git -C "$REPO/.claude/worktrees/kit" checkout --detach rederive` | `git rev-parse HEAD` there equals `git rev-parse rederive` and `git status --short` is empty |
| A4 | Haiku | none | Save the uncommitted work of the worktrees `ihs-exempt`, `int-stat-debias` and `int-window-debias` as patches under `~/rederive/records/debias/patches/` (`git diff HEAD --binary`, untracked files other than `bootroms` copied beside it); change nothing in them | each patch is non-empty and `git apply --check -R` accepts it inside its worktree |
| A5 | Haiku | none | For each `~/rederive/<plan>-impl/` clone: compare `git diff` there with `~/rederive/<plan>-impl.patch`; if equal, move the clone to `~/.cache/rederive-quarantine/clones/`; if not, leave it and report the plan | no `~/rederive/*-impl/` directory is left except those reported as differing |
| A6 | Sonnet | none | Row provenance: from each suite's howto file and README, classify what every census row is judged against (`capture` named in the file name, `photo`, `author-emulator`, `self-check`, `unknown`), one pattern per line with the citation, to `~/rederive/records/debias/row-provenance.tsv` | a script matches all 7199 baseline rows to exactly one pattern each, and no pattern lacks a citation |
| A7 | Opus | A6 | The user's decision sheet: for every inventory row whose Closes is `user`, one paragraph with the evidence, the options and what each option moves (census rows, golden lines); plus the standing question of unobserved rules (README decision 5) | every `user` row of the inventory has an entry; no entry recommends moving a census row without saying which rows |

### Phase B: land the four written passes

The passes exist; the work is integration. Merge order, fixed:
**VRAM DMA, then interrupts, then STAT, then window.** Each landing is the
same seven steps; `x` is the landing's number.

| Step | Model | Task | Done when |
|---|---|---|---|
| Bx.1 | Sonnet (Merger) | New worktree `.claude/worktrees/land-<plan>` on branch `rederive-land/<plan>` from `rederive`; `git cherry-pick -x` the code commit named below (never the allowlist commits); resolve by the conflict rules below; apply the landing's listed fixes; commit signed | `cargo check --workspace --tests` passes, `git log -1 --format=%G?` prints `G`, and `git status --short` is empty |
| Bx.2 | Haiku | `~/rederive/gate.sh` on that worktree; paste its summary block and every failing oracle case | the census line reads `0 differ`; the oracle may fail only in cases the plan's de-bias section predicts |
| Bx.3 | Sonnet (Merger) | Exemptions for exactly the failing cases of Bx.2 that the de-bias section predicts (rule 7); allowlists; the plan's Status line | the oracle command passes; the number of exempt cases equals the number of predicted failing cases of Bx.2; deleting any one entry makes the test fail |
| Bx.4 | Haiku | Gate again | the script ends `GATE <N>: PASS` |
| Bx.5 | Opus (Auditor) | Audit the landing branch against `rederive` | verdict `PASS`, with every golden line and exemption matched to a de-bias item |
| Bx.6 | Haiku | Fast-forward `rederive`; move the `kit` worktree; append the NOTES line | `git rev-parse rederive` equals the landing branch's head |
| Bx.7 | Haiku | Remove the landing's old worktrees if `git status --short` there shows nothing but `bootroms` (remove that link first); report the dirty ones untouched | `git worktree list` no longer shows the removed ones |

**Conflict rules for Bx.1.**

- `crates/slopgb-core/tests/provenance.allow`: `rederive`'s side.
- `crates/slopgb-core/tests/doc_symbols.allow`: both sides' entries, then
  delete what the test reports stale.
- `STATE_VERSION`: `rederive`'s value. None of the four passes changes the
  stream. In `docs/ui-state/save-states-and-link.md` keep `rederive`'s rows
  and extend the pass's version range to the current version.
- A file the pass added: the MIT header every other file has.
- Comments and docs outside `docs/rederivation/` name no other emulator.
- Plan documents: keep both sides' text; the Status paragraph says the
  de-bias pass is merged and when.
- Anything under `crates/slopgb-core/src/apu/`: `rederive`'s side (the
  passes predate the clean-room APU).
- Other emulator code: take the pass's version of a hunk when everything
  `rederive` changed in it since the pass's base is comments, licence
  headers or renames. If `rederive` changed behaviour there too, stop:
  `BLOCKED`, with both hunks, for task B4.0's analyst or a sandbox session.

| Landing | Cherry-pick | Fixes to apply in Bx.1 | Notes for Bx.3 |
|---|---|---|---|
| B1 VRAM DMA | 84fcd123 from `rederive-debias/vram-dma` | soften the de-bias item 7 sentence that says Pan Docs' capture shows A15 through the trailing M-cycle: the audit could not see it | the plan lists six places the oracle is expected to differ; the irq save-state fixtures named `hdma_gate` read "differs" by design |
| B2 interrupts | 95b141f6 from `rederive-debias/interrupts-halt-stop` (the branch already sits on B1's commits) | confirm nothing is named vram_dma_halt_not_taken_at_prefetch; delete the sentences in the plan and in the `interconnect/speed.rs` comments that still describe the unheld-HALT hand-over or countdown | start from the `ihs-exempt` patch of A4 (19 entries); every entry is re-checked against Bx.2's list, not trusted |
| B3 STAT | 4a1791ee from `rederive-int/stat-debias` | the `int-stat-debias` patch of A4, which holds the audit's required change: the comment and plan text must say the CGB side of STAT-5 is not derived; correct "10 runs" to 11 | 33 cases from 11 double-speed LYC ROMs on three models |
| B4 window | f9750bd1 from `rederive-debias/ppu-window`, resolved as B4.0 rules | the audit's wording change: in the D1, D3, D4, D6, D13 and D14 paragraphs "the port" becomes "the oracle-matching code"; the `int-window-debias` patch of A4 is the reference resolution, not an input to apply blind | the window tables grow; the worktree's counts (52 and 35) are a guide |

Three more tasks belong to this phase:

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| B4.0 | Opus | A4; its measurement after B3.6 | **WIN-1 against the STAT rise.** Decide, from die sheet 21, Pan Docs' window penalty and gambatte `window/m2int_wxA5_m0irq_{1,2}`, whether the visible mode-0 flip and the interrupt's rise share one lead on a window line (the window pass's D2) or differ by a dot (STAT task 5 on `main`), and what D2 does to the end of the DMG object hold of STAT-4. Then have a Haiku run the census and golden on B3's tree with the window pass applied, since the two were never measured together | a written ruling that names the sheet cells it rests on, states the flip and rise dots for a bare line, a window line and an aborted-window line on DMG and CGB, and a census of the combined tree with `0 differ`; or `BLOCKED` with the rows that moved |
| B5 | Sonnet (Merger) | B4.6 | Close the two exemptions that cannot fail (inventory, "Oracle exemptions on main"): give the window-line rise exemption and the two save-state skips a count or list that fails when a listed case stops differing | the oracle command passes, and a scratch run with one such case forced equal fails |
| B6 | Haiku | B4.6 | Recount: `grep -rn -i -E "oracle[ -]only" crates/slopgb-core/src` per file; mark every inventory row whose Closes is `branch` as landed with its commit | the report lists the count per file and 20 rows marked |

### Phase C: APU round 5

C1 to C3 start at once; C4 waits for B2.6 because the exemption lives in
the same test as B2's.

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| C1 | Haiku | none | Run `oracle_irq_halt_stop` on model `cgb` with the filter "duty0_pos6_to_pos7"; for each failing case paste the first differing M-cycle line from both sides | 12 cases listed, each with the T-cycle, the PCM12 byte on each side and the CPU access of that cycle |
| C2 | Sonnet | none | Read the asm of those 12 ROMs in the gambatte hwtests `speedchange` directory: the writes and their order, what the verdict is read from, and whether anything reads PCM12 | a table with one row per ROM; each cell cites a source line |
| C3 | Opus | C1, C2 | Verdict. The candidates are the place of the pause's extra dots (APU-38), CPU CGB C's power-off anchor (APU-39) and the PCM hide window (APU-6). Establish which one the differing cycle isolates (oracle probes are allowed; they are oracle-only evidence), then decide: a mechanism the evidence supports gives the oracle's value (write the sandbox task file), or the tree's value follows from rules already derived and the oracle's is unexplained (exempt the 12 cases, with a signature of one PCM12 byte in one M-cycle) | a ruling that names the isolating probe and its result, and either a task file or the exemption signature; it may not propose a new fitted constant |
| C4 | Sonnet | C3, B2.6 | Carry out C3: either launch and land the sandbox session as in Phase E, or write the exemption | the oracle command passes; census `0 differ`; golden untouched |
| C5 | Haiku | C4 | Gate | `GATE <N>: PASS` |
| C6 | Opus | C5 | Audit, then C7 | verdict `PASS` |
| C7 | Haiku | C6 | Fast-forward `rederive`, NOTES line, update the APU plan's Status | `rederive` equals the landing head |

### Phase D: measure and decide

One pipeline per group. The groups cover every inventory row that Phase B
does not land and the user does not own.

| Group | Plan label | Inventory rows | Starts after |
|---|---|---|---|
| apu-pulse | apu | APU-1 to APU-5, APU-33 | C7 |
| apu-pcm | apu | APU-6, APU-7, APU-8 | C7 |
| apu-envelope | apu | APU-10 to APU-15 | C7 |
| apu-noise | apu | APU-16 to APU-25 | C7 |
| apu-sweep | apu | APU-26 to APU-32, APU-34, APU-35 | C7 |
| apu-clock | apu | APU-36 to APU-46 | C7 |
| ihs | interrupts-halt-stop | IHS-7 to IHS-11, IHS-13 to IHS-20 | B2.6 |
| vram-dma | vram-dma | VDMA-4, VDMA-5, VDMA-7, VDMA-10 to VDMA-20 | B2.6 |
| stat | stat-irq | STAT-5, STAT-6, STAT-11 to STAT-23 | B4.6 |
| window | ppu-window | WIN-5, WIN-7 to WIN-13, WIN-15 to WIN-24 | B4.6 |
| pipe-stage | ppu-pipeline | PIPE-6, PIPE-10, PIPE-18, PIPE-19, PIPE-20, PIPE-24, PIPE-25 | B4.6 |
| pipe-objects | ppu-pipeline | PIPE-1 to PIPE-5, PIPE-8, PIPE-9, PIPE-12, PIPE-13, PIPE-15 to PIPE-17, PIPE-21, MISC-7 | B4.6 |
| oam-dma | oam-dma | ODMA-1 to ODMA-10 | A1 |
| small | small-items | SMALL-1 to SMALL-13, MISC-13, MISC-17, MISC-18, MISC-19, MISC-22, MISC-24 | A1 |
| boot | boot-and-power-on-data | BOOT-1, BOOT-2, BOOT-4 to BOOT-7, BOOT-9, BOOT-10, BOOT-11 | A1 |
| sgb | sgb-hle | SGB-1 to SGB-15 | A1 |
| snes | snes-audio | SNES-1 to SNES-17 | A1 |

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| D1.g ×17 | Sonnet | the group's start | For each row of the group: if the plan or its TSVs already record a census of that mutation, cite it; otherwise write the smallest patch that switches the rule off or to the alternative the inventory's Evidence column names, to `~/rederive/records/debias/mut/<ID>.patch`. One rule per patch. For the snes group there is no census: instead quote, per row, the lines of anomie's notes and of fullsnes that speak to it | every row has a citation or a patch; each patch passes `git apply --check` on `rederive` head and `cargo check -p slopgb-core` with it applied |
| D2.id ×(one per patch) | Haiku | D1.g | Apply one patch in a scratch worktree, run the census and the comparison, report the rows that changed and whether `golden_fingerprint` passed; remove the worktree | the comparison ran to its `census:` line; the report is that line plus the changed rows |
| D3.g ×17 | Sonnet | the group's D2 | For every row D2 found moved: read the ROM's source and its entry in the A6 table; state the register, the cycle, the expected value and where that value came from. For the boot group also run the boot-ROM comparison the inventory names for BOOT-4, BOOT-5, BOOT-6 and BOOT-9 in a scratch copy of `tests/bootrom.rs` and report what the firmware gives | one table row per moved census row, each with a source citation; rows with no moved census row are listed as unpinned |
| D4.g ×17 | Opus | D3.g | Verdict per inventory row: **hardware** (cite what pins it; the work is a citation), **artefact** (state the mechanism the evidence gives and how the port could have got the other one; the work is a change), **undecided** (state what each ROM pins and the ROM that would settle it). Then write the sandbox task file for the artefact and citation rows, and the list of capture-ROM specifications for Phase F. Say which rows need Opus in the sandbox | every row of the group has one of the three verdicts with its evidence; no artefact verdict rests on a row A6 marks `author-emulator` or on the oracle; the task file exists |

Hard derivations inside D4, named so they are not handed down:

- **pipe-stage** is the hardest group. PIPE-10's lead is the expression
  the old tree had, and the plans say the pixel photographs and the
  interrupt grids disagree by a dot on object lines. PIPE-19 and PIPE-20
  are guards justified by the rows they keep. The derivation has to start
  from the die's write strobes and pixel clock, not from the rows.
- **apu-envelope** and **apu-noise**: APU-13 and APU-16 carry state shaped
  by decoded oracle saves. Derive the state from die sheets 18 to 20 first,
  then see what the rows require of it.
- **window**: WIN-15 and WIN-16 are the two cases kept against the netlist.
- **oam-dma**: ODMA-9 is the only place hardware dumps contradict the code.

### Phase E: implement

One landing per task file, as in
[How a code change is made](#how-a-code-change-is-made). A plan label runs
one session at a time (the six apu groups queue); different labels run in
parallel, six sessions at most.

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| E1.g ×17 | Sonnet when D4 specified every mechanism and no row is L; Opus when D4 says so; Haiku when the task file holds only listed comment and citation changes | D4.g, and the label's previous landing | The sandboxed session, from the task file | the log ends `exit 0`; in the clone the census equals a census of the unmodified clone, `cargo test -p slopgb-core` passes, clippy and fmt are clean, and the plan's de-bias section has an entry per row |
| E2.g ×17 | Sonnet (Merger) | E1.g | Land with `~/rederive/land-impl.sh`; reword the commit | the script prints `OK`; the head is signed |
| E3.g ×17 | Haiku | E2.g | Gate | census `0 differ`; golden changed only on listed lines; oracle fails only in predicted cases |
| E4.g ×17 | Sonnet (Merger) | E3.g | Exemptions (rule 7); nothing if E3's oracle run is green | as Bx.3 |
| E5.g ×17 | Haiku | E4.g | Gate | `GATE <N>: PASS` |
| E6.g ×17 | Opus (Auditor) | E5.g | Audit, transcript included | verdict `PASS`; a `PASS WITH CHANGES` goes back to E1 or E4 with the list |
| E7.g ×17 | Haiku | E6.g | Fast-forward `rederive`, move the `kit` worktree, NOTES line, park the clone (as A5) | `rederive` equals the landing head; the clone directory is gone |

### Phase F: what only hardware can close

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| F1.p ×11 | Sonnet (sandbox, `spec` role, docs only) | the plan's last E7 | For every row of the plan with verdict undecided: a capture-ROM specification in `docs/rederivation/<plan>/` on the model of `docs/rederivation/sgb-hle/capture-rom-receiver.md` (set-up, the access and its cycle, what each outcome would read, which unit to run it on), and the plan's oracle-only table brought up to date | every undecided row is named in exactly one specification; `cargo test -p slopgb-core --test doc_symbols` passes after landing |
| F2 | Haiku | all F1 | One table of every specification: plan, file, rows it would close, hardware needed, to `~/rederive/records/debias/captures-needed.md` | the rows listed equal the undecided rows of all D4 reports |

### Phase G: close

| ID | Model | After | Task | Done when |
|---|---|---|---|---|
| G1 | Haiku | F2 | Final census, golden, mooneye and oracle on `rederive` head; recount the "oracle only" comments per file | census `0 differ`; the oracle command passes; counts reported beside B6's |
| G2 | Sonnet (Merger) | G1 | Bring [debias-inventory.md](debias-inventory.md) up to date: each row's verdict and commit, the counts table re-tallied, the README's Open evidence table matched to what is still open | a script recounts the table from the rows and agrees; `doc_symbols` passes |
| G3 | Opus (Auditor) | G2 | Final audit of `rederive` against the commit this file names: every behaviour change traces to a verdict and its evidence; every golden line that moved has its reason; every exemption is exact and can fail; no comment cites the oracle as evidence for hardware; no test ROM is special-cased | a record under `~/rederive/records/` with `PASS`, or the list of findings as new tasks |

Merging `rederive` into `main` is the user's decision and no task here.

## Order and parallelism

```text
A1..A7 ───────────────────────────────────────────────┐ (all at once)
B1 → B2 → B3 → B4 → B5, B6        B4.0 analysis runs beside B1..B3
C1, C2 → C3 ........ C4 (after B2) → C5 → C6 → C7
D oam-dma, small, boot, sgb, snes        from A1
D ihs, vram-dma                          from B2
D stat, window, pipe-stage, pipe-objects from B4
D apu-*                                  from C7
E per group after its D4; one session per plan label; six sessions at most
F per plan after its last landing;  G last
```

Landings on `rederive` are serial: one fast-forward at a time, and a
landing branch that is no longer a fast-forward is rebased and gated
again. Analyses are not: every D1 to D4 of a started group runs beside the
B chain. Censuses queue on the CPU slots, so start them early.

### Task count

Forty task definitions; the fan-out is 17 groups, 11 plans and 4 landings.

| Model | Definitions | Which | Agent runs |
|---|---|---|---|
| Haiku | 19 | A1 to A5, Bx.2, Bx.4, Bx.6, Bx.7, B6, C1, C5, C7, D2, E3, E5, E7, F2, G1 | 78, plus one D2 per mutation patch (178 at most) |
| Sonnet | 12 | A6, Bx.1, Bx.3, B5, C2, C4, D1, D3, E2, E4, F1, G2 | 92 |
| Opus | 8 | A7, B4.0, Bx.5, C3, C6, D4, E6, G3 | 43 |
| chosen by D4 | 1 | E1, the sandboxed session | 17 |

## Report format

Every agent ends with this and nothing after it:

```text
TASK <id>  MODEL <model>  STATUS DONE | FAILED | BLOCKED
CHECK <the done-condition's command or test> -> <its last line, verbatim>
RESULT
<the task's own table or text; see the template>
RAN        <commands actually run, one per line>
READ       <evidence opened: file and section, sheet or line>
INFERRED   <claims not run and not read>
NOT DONE   <what is missing and why>
```

`FAILED` means the done-condition was checked and did not hold. `BLOCKED`
means a rule stopped the work. Neither is repaired by weakening the check.

## Templates

Fill the angle brackets. Paste [Rules](#rules), the relevant
[Commands](#commands) and the [Report format](#report-format) after the
template.

### Haiku

```text
You run one mechanical task in the slopgb repository and report. Make no
judgement calls: if a command fails or prints something this prompt does
not describe, paste the output, set STATUS FAILED and stop.

TASK <id>
Worktree: <absolute path, or "create: git -C REPO worktree add --detach <path> rederive">
Run exactly, in order:
  1. <command>
  2. <command>
Report RESULT as: <exact shape, e.g. one line "suite<TAB>row [model]<TAB>before<TAB>after" per changed row>
Done when: <the check>
Do not edit any file except: <list, or "none">
Do not run: git push, git checkout of a branch another worktree holds, rm on anything this prompt does not name.
```

### Sonnet

```text
You do one bounded piece of the slopgb de-bias work and report facts with
their sources. You do not decide whether a behaviour is hardware.

TASK <id>   ROLE <Analyst | Merger>
Goal: <one sentence>
Inventory rows: <IDs with their rows pasted from debias-inventory.md>
Inputs to read first: <plan file and sections; record files; the D2 report>
Steps:
  1. <step>
  2. <step>
Stated rules for this task: <e.g. the conflict rules; rule 7 for exemptions>
You may write: <paths>
You may not: read or recall any emulator's source; change emulator code
<unless ROLE is Merger and the change is a listed deletion>; widen a test.
For each ROM you read, give: the file, the label or line, the register and
cycle of the access, the expected value, and where that value came from.
Report RESULT as: <table columns>
Done when: <the check>
```

### Opus

```text
You are the analyst for one question of the slopgb de-bias work. Derive
from evidence; the oracle is a black box whose behaviour is never a reason.

TASK <id>   ROLE <Analyst | Auditor>
Question: <the decision to make>
Inventory rows: <IDs with their rows>
What is already measured: <D2 census results; D3 ROM table; the audit record>
Evidence to open yourself: <sheets, Pan Docs sections, ROM sources, plan sections>
Constraints: census identical; golden only with reasons; no row-fitted
predicate; no formula from memory; nothing from any emulator's source.
Use Sonnet subagents for legwork (one ROM's source each, one probe each)
and Haiku for runs; give each the exact command and output shape.
Deliver:
  - per row: verdict hardware | artefact | undecided, the evidence it rests
    on (cited), how the port could have reached the other behaviour, and
    the change or the ROM that would settle it;
  - for artefacts: the mechanism in hardware terms, precise enough to test;
  - the sandbox task file at <path> (template below), or the audit record.
Done when: <the check>
For an audit: verdict PASS | PASS WITH CHANGES | FAIL; every finding names
a file and line; check the session transcript at <path> for forbidden reads.
```

### Sandbox task file

Saved as `~/rederive/debias-<plan>-<n>.task.md`; the kit puts its own rules
in front of it.

```text
## Your role: implementation — remove emulator bias from <plan> (<group>)

This tree's <plan> code was rederived in a clean room to behave like the
old emulator (the oracle). The rows below were then measured and judged
parent-side. Change only what they list.

Rows to change (artefacts):
  <ID>: today <what the code does, file and function>.
        Evidence: <citation>. Mechanism: <the rule in hardware terms>.
        Tests first: <the behaviours to pin, with expected values and their source>.
        Expected oracle differences: <which ROMs, models or fuzz seeds, and in what>.
Rows to cite only (hardware):
  <ID>: replace the "oracle only" tag at <file, item> with <rows and citation>.
Rows to leave (undecided): <IDs>; touch nothing for them.

For each row: failing unit test, then the code. Write one entry per row in
docs/rederivation/<plan>.md under "### De-bias: ROM-source analysis"
(row, census rows that depend on it, what the ROM source measures, verdict,
change made, expected oracle differences, golden lines moved and why).
First run a census of the unmodified clone and keep it; compare against it
after every row.

Done when: the census equals the unmodified clone's; `SLOPGB_REQUIRE_ROMS=1
cargo test --offline -p slopgb-core` passes; the oracle tests differ only
where an entry predicts; clippy and fmt are clean. Report the table and
every command whose result you rely on.
```

## When to stop and ask the user

- A change would move a census row, whatever the row is judged against.
- A golden line with a hardware reference would move away from it.
- The inventory row's Closes is `user` (BOOT-3, BOOT-8, APU-9, PIPE-14,
  MISC-21, IHS-1, IHS-2, SNES-18), or A7's sheet is unanswered and the task
  depends on it.
- An audit ends `FAIL`, or the same landing gets `PASS WITH CHANGES` twice.
- Signing fails, a dirty worktree or an unlanded clone is in the way, or
  anything would have to be deleted that this file does not name.
- Evidence would have to come from an emulator's source.
