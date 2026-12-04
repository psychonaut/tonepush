# Parametric NAM, working notes, 2026-12-03

Notes for whoever picks this up next (a person or an agent). It records where
the work stands, what was and was not run on a pedal, and what to do next. It
is not user documentation: the user-facing text lives in
`docs/_guide/stompstation-pro.md` and `README.md`. This file has its own
commit, so it can be dropped before any upstream pull request.

## Where things are

| Branch (remote `fork`) | Holds | Pull request |
| --- | --- | --- |
| `extend-backup-parametric-libraries` | Backup of every library, restore fixes, firmware 2.4 and 2.5 verified, write probe, official firmware hashes | crmne/tonepush#124 (open, do not add unrelated work) |
| `parametric-nam` | Everything above plus the Parametric NAM work below | none yet |

Commits on `parametric-nam` after the PR branch (`ef07c35`):

1. `7b8bdb4` CLI: `parametric-amps`, `parametric-drives` and `vxamps` libraries.
2. `040b439` `nam::is_parametric`: a model is Parametric when `config.params`
   is an array (a `hypernet` is optional); plain NAM refuses such files.
3. `3dd3826` `NodeKind::Pfloat`, `NodeDescription::style_field`, `pro set`
   accepts `pfloat`.
4. `fb8945e` Window: Parametric amps and drives pages, tabs shown only where
   the pedal lists the libraries, amp and drive panes follow `visible`
   styles, refresh of the block after a type or model write.

After PR #124 merges, rebase this branch onto `main`. If the PR was squash
merged, use `git rebase --onto main extend-backup-parametric-libraries
parametric-nam`. `origin/main` already had two dependency commits (#125,
#128) that the branch lacks.

## What was run on a pedal (StompStation PRO, 2.4.4 and 2.5.3)

- Backup, verify, preflight and restore of all 7 libraries, a restore sweep
  that moves an IR and restores it, and the write probe
  (`crates/voidx-client/examples/write-probe.rs`) under USB audio load.
- CLI import of a free HyperWaveNet `.nam` (5153 100w Blue) into
  `parametric-amps` slot 1: read back in full, export byte identical to the
  source, clear, import again. It is in slot 1 now.
- Export of a Parametric drive (`Analogman King Of Tone v4 HiGain OD.pnam`,
  architecture HyperA2) byte for byte.

## What was NOT run on a pedal

- The window changes in `fb8945e`: pages, drag and drop, the Parametric
  controls, the refresh after a type change. Only unit tests with hand made
  nodes exist.
- Whether the pedal's player loads and sounds right with the imported
  HyperWaveNet model. Nobody listened yet. The pedal's own sample is HyperA2,
  so HyperWaveNet and ConcatWaveNet files are only accepted by shape.
- A live write to a `pfloat` knob (`p1` to `p12`), and the linear scaling
  `vmin + (raw - min) / (max - min) * (vmax - vmin)`. The node also has a
  `shape` field (0.5 on the drive sample) that is ignored; it may mean the
  display is not linear.
- Restoring a backup that holds models in `pnam_list`, `pnam_drive` or
  `vxamp_list`. Unit tests only. The current pedal does hold two Parametric
  models, so a restore sweep is now possible.
- Firmware 2.3.x. It is read only in TonePush; the 2.3.6 image was compared
  statically with 2.4.4 (strings only) and looks like 2.2 plus Global EQ, a
  CAPO/SYNTH pitch engine and Dual Amp, with only the 4 base libraries.
- VxAmp: no `.vxamp` file has been seen, only one slot written by VoidX
  Control (read back with `export-raw`, see the VxAmp notes below). Nothing
  is known about the file format, so there is no import or export.

## Firmware facts worth keeping

- Libraries under `root` (type `list`): `presets`, `ir_list`, `nam_amp`,
  `nam_drive` (always), plus on 2.4 and later `pnam_list` and `pnam_drive`
  (item type `pnam`, gzip, 2097152 bytes x 10) and `vxamp_list` (item type
  `vxamp`, 12288 x 16). Chunk size 1024 everywhere.
- A Parametric slot is the gzip of the model's JSON, zero padded to 2097152
  bytes before compression, then padded to the slot size: the same layout as
  a NAM slot, which is why `nam::encode` and `decode` fit.
- `amp` and `drive` have `type` (enum NAM, Parametric NAM), `model`
  (plist into `nam_amp` or `nam_drive`), `pmodel` (plist into `pnam_list` or
  `pnam_drive`) and `p1` to `p12` (`pfloat`, raw 0 to 1). The pedal rewrites
  each node's `style` when `type` or `model` changes: `visible:false;` hides
  the nodes of the other mode, and a loaded model sets `vname`, `vmin`,
  `vmax`, `vdef` and `vtype` on the controls it defines.
- The 2.5.3 schema has no snapshot, scene or bank nodes. A "snapshot" in
  this project's talk with the owner means a NAM or PNAM model file.
- A VxAmp slot (one written by VoidX Control on 2.5.3, model "5150 6L6
  Red"): 12288 bytes, the first 8256 used and the rest zero. Bytes 0 to 3 are
  the used length as a little-endian u32 (8256), bytes 4 to 7 are zero, bytes
  8 to 19 are the text `Amp model` padded with NULs, and the payload from
  byte 20 is high entropy (about 7.93 bits per byte; zlib, raw deflate, bz2
  and lzma all fail, and it is not plain float data). The name is not in the
  slot. VoidX Control converts a NAM into this, so the format is Sonulab's.
- New blocks since 2.2: `volume`, `vxamp`, `amp\nam2` (Dual Amp),
  `output\global_eq`, `pitch\engine`. The window shows them only through the
  generic node walk: `vxamp` has a tile name ("VxAmp") but `volume` falls
  back to the generic name, has `cat:Expr` and so gets the Wah colour, and
  Global EQ lands in the Master pane.

## Next steps, in order

1. Owner check of the window against the pedal (checklist in the last
   message of the 2026-12-03 session): both pages list their models, Type
   Parametric NAM shows the model picker and the model's own knobs, plain NAM
   controls disappear, knobs move on the pedal and match its display.
2. Verify `pfloat` writes from the CLI first, with care and a rollback
   bundle: `tonepush pro set 'root\app\drive\p1' 0.7`, read back, restore the
   old value, and compare the pedal's own display with the window's number to
   settle linear scaling and `shape`.
3. Run a restore sweep on the current pedal state (it holds a Parametric amp
   and drive): backup, change, restore, backup, compare slot by slot, as in
   the 2.4.4 sweep. This is the first real check of restoring into the new
   libraries.
4. Decide with the owner the two open UI questions: the drive's own Volume
   (`lvl`) and a model's third control can both read "Volume" in the
   Parametric state, and the two-option `type` enum renders as a toggle.
5. Tile name and icon for `volume` (`vxamp` has a name), a colour for `volume`, then
   Global EQ, pitch engine and Dual Amp panes. Check first how the generic
   walk renders them on a real pedal.
6. VxAmp: get a `.vxamp` file (VoidX Control export, Sonulab MagicMatch on
   Windows or macOS, free beta, or Sonulab Amp Studio) and compare its bytes
   with a slot read by `export-raw`. If the file is the slot's used bytes,
   add import and export (header check, zero padding to 12288 bytes) in the
   CLI and the window. Until then the CLI refuses to import, and the window
   page (list, rename, move, remove; import and export disabled) only
   manages models. NAM files cannot simply be renamed: a NAM is about 280 KB
   and a slot holds 12288 bytes.
7. Smaller gaps left on purpose: a failed audition does not refresh the
   snapshot on the restore path; the worker round trip of the block refresh
   and the empty library line in the model popup have no test; `facts_of`
   and `capture_backup` totals for Parametric libraries have no test.
8. Firmware 2.3.x needs a pedal on 2.3.6. Flash only with the owner's
   explicit approval, then run backup, write probe and restore sweep before
   adding `2.3` to `VERIFIED_FIRMWARE` (`crates/voidx-client/src/device.rs`).

## Sending it upstream

- Wait for #124. Then open pull requests that are small and in this order:
  CLI libraries with the `nam.rs` and `Pfloat` commits first, the window
  last.
- The window change is a user-visible UI change: the maintainer's rules
  require before and after screenshots at representative sizes, light and
  dark where supported, in the pull request description. The screenshot tests
  are `#[ignore]`d and need `TONEPUSH_SCREENSHOTS` and a discrete GPU. There
  is no runtime demo mode (`pro::demo` is test only), so a pedal or a new
  demo fixture is needed.
- Release notes belong under `packaging/release-notes/` and only when a
  release is cut.

## Working notes

- Run `gh` as `env -u GITHUB_TOKEN gh ...`: the `GITHUB_TOKEN` in the shell
  has no scopes and overrides the keyring login. `gh pr edit` fails on a
  Projects classic error; edit a pull request with
  `gh api -X PATCH repos/crmne/tonepush/pulls/N -f title=... -F body=@file`.
- Git author for this checkout is `Krzysztof Krzyżaniak (eloy)
  <eloy@kofeina.net>` (repo local). Do not use the global work address.
- No em dashes in code comments, docs, commit messages or replies.
- Hardware runs: start silence toward the pedal's sound card first, because
  the 2.x USB serial misbehaves once the computer uses the pedal as audio:
  `sox -q -n -r 48000 -c 2 -b 16 -e signed-integer -t raw - trim 0 900 |
  pw-cat -p -a --target alsa_output.usb-SONULAB_StompStation_PRO_STOMPPRO-10000000ce9f6e74-02.analog-stereo
  --rate 48000 --channels 2 --format s16 -`. Stop it afterwards with
  `pkill -x sox` and `pkill -x pw-cat`, never with `pkill -f` in the same
  shell command.
- Always take a fresh backup (`tonepush pro backup <dir>`, about 7 minutes)
  before a write, and pass it as `--rollback`. Backups live in
  `~/.local/share/tonepush/backups/`; the one named
  `stompstation-pro-2.5.3-20261203-before-parametric-amp.vxbundle` predates
  the Parametric amp import.
- Scratch goes under `~/.cache/tonepush-*` and is deleted afterwards, never
  under `/tmp`. None is left behind now.
- Models used for tests: `/home/eloy/Downloads/models-5153-v1` (free,
  HyperWaveNet and ConcatWaveNet) and the owner's
  `/home/eloy/Sync/Gitara/Sonulab/Analogman King Of Tone v4 HiGain OD.pnam`.
- Sonulab sells two Parametric amp captures (CR410H-OD1-O and CR51, 39 EUR
  each) that would be real HyperA2 amp files to test with.
