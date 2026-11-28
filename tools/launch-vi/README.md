# LAUNCH VI

Jon's private launcher for the VIctory play builds (ticket 266, mockup v6). A native Qt window (PySide6 widgets + QSS, no web view): one fixed 1280x760 window, seven tabs, nothing scrolls.

## Run it

```
py -m venv .venv
.venv\Scripts\pip install -r requirements.txt
.venv\Scripts\python launch_vi.py
```

With PySide6 installed for the system Python, `py launch_vi.py` is enough.

- `py launch_vi.py --shots shots --sample` writes an offscreen PNG of every tab, using the example data in `sample/`.
- `.venv\Scripts\python -m pytest -q` runs the tests. They use fixtures only: no game, no PC paths, no network.

Keys: ◀ ▶ change the value, ↑ ↓ move between rows, Tab goes to the next tab and Shift+Tab to the one before, PgUp and PgDn turn pages. On PLAY, ◀ ▶ pick the version and ↑ ↓ pick the texture preset. Esc leaves a text box.

## Files

| File | What it holds |
|---|---|
| `config.json` | Every path the app uses (PC defaults). Relative paths are taken from this folder. |
| `versions.json` | The versions on the PLAY tab: name, badge, play `.cmd`, launcher `.ps1` (for the test bench) and the base switch set. |
| `settings.json` | The rows of each tab: values, the `VICTORY_*` switches each value sets or takes out, the recommended value, the status and tested note, the versions that unlock it, `rejected`, `coming` and `needs`. Also the presets and the test bench pairs. |
| `launch_vi_app/` | The package: `model` (switch sets), `launcher` (PLAY), `benchq` (queue lines), `runs` (summaries, log, PC busy), `hardware`, `repos`, and `ui/`. |
| `launch_vi_app/fonts/` | Chakra Petch, Inter and JetBrains Mono, bundled under the OFL (`OFL.txt`). If they are missing, Segoe UI and Consolas are used instead. |
| `tests/` | pytest, with fixtures copied from the PC launchers and a sample run. |
| `shots/` | The seven tabs, rendered offscreen. |

The app writes three files next to itself: `launch-vi-state.json` (the last choices), `launch-vi-pulls.json` (the REPOS list) and `plays\<session>.ps1` (one launcher per PLAY).

## How the parts work

**Switch set.** The version's `base_set` comes first. Each row whose version unlocks it then applies its value in `settings.json` order: a set switch is changed in place (or added at the end), and an unset switch is taken out. Rows that are rejected, coming or test-bench rows never write anything. Only `VICTORY_*` switches get through; `XCL_*` never does.

- **The rule that must hold:** Stable + Recommended (and Stable + Reset) gives exactly the `$Set` of `jon-t1opt3-notwin.ps1`, in the same order. The test reads it with the same parser auto-test.ps1 uses.
- Fresh gives exactly the t1opt8 set.

**PLAY.**
1. It refuses if `victory.exe` is running, and if the version's play `.cmd` is missing.
2. It writes `plays\launch-vi-<version>-MMdd-HHmm.ps1` and starts it in a new PowerShell window. That script follows the same steps as jon-t1opt3-notwin.ps1:
   - the running-game guard;
   - clear `VICTORY_*` and `XCL_*`, then `$env:XCL_NETWORK = '0'`;
   - the start data, the menu file and the input recording;
   - the four recorders;
   - `& tools\victory-run.ps1 -Name $name -Play -Set $Set -Victory <cmd>`;
   - `run-summary.py` at the end.

   The process environment also has `XCL_NETWORK=0`, and nothing in the app can turn it on.

**Texture presets.** Low, Medium, Balanced, High and Custom set the three texture rows. Ticket 263 has not landed, so the rows and presets are marked COMING: they are stored and shown, but they write no switches. Once 263 lands:
1. Set `"presets_coming": false` and `"coming": false` on `world`, `far` and `plants` in `settings.json`.
2. Check the placeholder switch names (`VICTORY_TEXTURE_QUALITY_WORLD/FAR/PLANTS`).

A test already covers each preset with the flags off.

**TEST BENCH.** "Queue A/B test" appends two lines to `tools\auto-queue.txt` in the runner's format: `name|launcher|jon-drive|480 or 900|extras,meta`.
- Lines are ASCII with CRLF endings, and existing lines are never touched.
- The checks mirror `Test-QueueLine`. They also reject commas or `|` in any field, non-ASCII text, `XCL_*` switches, and seconds other than 480 or 900.
- Names are `<pair>-on-N` and `<pair>-off-N`, with N counting up past the queue and the done list. Story runs add `touch=jon`.

The side panel shows:
- the queue: auto-queue.txt minus `auto-test-done.txt`, with the runner's current line marked;
- the last two lines of `auto-test.log`;
- the last finished pair's `steady.fps_med`, `steady.frame_ms_at_6k`, `memory.free_low_mib` and `memory.pages_p95`, for on and off. A run filed as `-2` or `-3` is followed.

**Last session** (PLAY tab). It reads the newest `runs\victory-*\summary.json`. If the run folder has a per-second CSV (names in `config.json` `per_second_csv`; the first column with `fps` and the first with `free`, in MiB or GB), it draws fps and free RAM with the 20 fps and 4 GB lines.

**REPOS.** PULL + BUILD:
1. Clones (or fetches) the address into `pulls_dir\<owner-repo-ref>` and checks out that branch or commit. Only `https://` and `git@` addresses are accepted, and `GIT_TERMINAL_PROMPT=0` is set.
2. Runs `build_command` (default `bash tools\vm-build.sh <name>`) with `LAUNCH_VI_PULL_DIR` set.
3. Shows the steps it reads from that output.
4. Shows the status from `vm_out_dir\<name>`: `BUILD-FAILED`, or `victory.exe` present.

Remove deletes only that pull's folder. It refuses anything outside `pulls_dir` and anything in `protected_paths`. The pull is the only network use in the app.

**PC busy header.** Refreshed every 5 s off the UI thread. It shows whether `victory.exe` is running, the `suite-wait-*` flags younger than 90 minutes (the same window auto-test.ps1 uses) and the runner's current run.

## To confirm on the PC

These are written as best guesses and are easy to change in the JSON files:
- **Switch names** for DLSS (`VICTORY_DLSS=1`, `VICTORY_DLSS_MODE=quality`), frame generation (`VICTORY_FRAMEGEN=2/3/4`), the frame cap (`VICTORY_FRAME_INTERVAL_US=33333/16667`) and the full overlay (`VICTORY_PANEL=2`). I didn't have `t1-menu.ps1`. The written launcher does not call it, so the app's own choices are the ones used, while `VICTORY_MENU_FILE` is still set the same way.
- **The other versions:**
  - +Memory Map is assumed to be `jon-t1opt7-notwin.ps1` with `playt1opt7-series-s.cmd`, and the t1opt3 set plus `VICTORY_MEMORY_CENSUS=1`.
  - maren's DXR and Previous Base are assumed to be `playmaren2-series-s.cmd` and `play35-series-s.cmd` with no switch set; they get the fork's own defaults plus victory-run's tuned set. PLAY refuses while a `.cmd` is missing.
- **Floor Trim switch** (`VICTORY_MAPPED_TRIM_FLOOR_MB`): the row is rejected and never written, so the name is only for show.
- **The build hand-off:** `vm-build.sh <name>` is called as the ticket says. If it needs the source folder in another form, change `build_command` in `config.json`.
- **Window Mode** has no switch yet, so it is marked COMING.
