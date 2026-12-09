# Schedule model (analysis tooling, not emulator code)

Python used for "Analysis: task 2" of [ppu-pipeline.md](../../ppu-pipeline.md).
`model.py` is a per-dot model of one mode-3 line built from the DMG netlist
blocks; `DMG` and `CGB` in it are the schedule. The rest extracts a ROM run's
VRAM, OAM and register writes from oracle dumps (`dump.py`, `ext.py`: CPU
instants and written values only), compares frames with reference pictures
(`cmp.py`, `regress.py`, `sweep.py`), brackets each offset (`joint.py`,
`bracket.py`, `brackets_all.py`) and compares the model with the oracle's own
frame through its per-line hashes (`ohash.py`, `oprobe.py`, `oreg.py`,
`omodels.py`, and the probe ROM builder `mkrom.py`, `probes_px.py`).

Needs Python 3 with Pillow, the ROM bundle under `test-roms/` and the oracle
(`SLOPGB_ORACLE`, default `~/.cache/slopgb-oracle/obs_trace`). Work files go to
`$SCHEDULE_MODEL_WORK` (default `$TMPDIR/schedule-model`).

```sh
cd docs/rederivation/ppu-pipeline/schedule-model
python3 regress.py /dev/null 'gambatte/scy/**/*.gbc'          # rom, picture, model, speed, writes, differing pixels
python3 bracket.py cgb ds 'gambatte/bgtilemap/*.gbc' l3       # rows excluding each neighbouring offset
python3 brackets_all.py out.tsv scx:dmg:ss scx:cgb:ds          # ../sampling_brackets.tsv
python3 oprobe.py <rom> dmg hunt=1                             # lines on which model and oracle differ
python3 probes_px.py l1 l0 l2                                  # the probes of ../sampling_oracle_probes.tsv
python3 omodels.py sgb dmg px0_l1=0 obj_hi=5                   # the oracle's other models on the mealybug ROMs
```

The first run of a ROM takes about five seconds (15 oracle dumps); results are
cached. `prefill.py <rom> <model>` fills the cache for one row (run several at
once with `xargs -P`).
