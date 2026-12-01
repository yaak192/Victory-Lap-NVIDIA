# Jon's play build from 2026-11-30 ('y'): stack1 (his play set + SB1 + texture retry + the PORT_WINDOWS fix) + the BC7 dictionary fix. Exe vm-outsixng1diagictory.exe (sha c058edde).
# STACK1 test launcher (2026-11-30): Jon's play set as in jon-t331play-notwin.ps1 (already holding SB1's VICTORY_STORE_BESIDE=1 + VICTORY_GUARD_HOT=50, kept tonight) + VICTORY_TEXTURE_RETRY=1 (WS1, passed on speed), same F1 menu step, on the stack1 diag exe: t331 + PW1 (VICTORY_PORT_WINDOWS let-go fix) + WS2 (VICTORY_PORT_GUARD6, off unless set; not in $Set, verdict pending: the queue's B arm sets it) + WS1 (VICTORY_TEXTURE_RETRY, VICTORY_WC_KEEP_GUARD, VICTORY_RECHECK_WHOLE, each off unless set). Frozen.
# 09:15 2026-11-29 candidate play launcher (waits for Jon's yes: new play exe): Jon's play set on the t331 exe with VICTORY_WAVE_FOLDED=1 (water + VFX compute translated; ABAB 18.5/18.9 vs 19.5/19.2 fps, RAM same).
# Test launcher (07:45 2026-11-29): Jon's play set (jon-t1opt3-notwin.ps1) on the t331 diag exe (VICTORY_WAVE_FOLDED port of upstream 8f0a0c24 on t1opt13). Frozen.
# t1opt3 launcher (t1opt2 + VICTORY_UPSCALER=6 crash fix + lane fixes (off) + F1 menu rows) (Jon 19:20 + 20:00: trustno1 graphics + our memory/speed): trustno1 8fc22547 + their 63b902fe memory stack (SLOT_EVICT, ALLOCATOR_TRIM, BUDGET_PACK) + our cherry-picked switches ON (t1opt2: VM tier 1 + Opus A/B). PRESSURE_KEEP and GUARD_COMMIT_MB left off (own A/B: SLOT_EVICT already lets textures go under pressure). Fresh start, no save.
# input recording + start saves, failed list (shaders / pipeline methods / dropped
# draws), pipeline fallback log, draw rank, load + residency lines, shader cache,
# frame log, stacks at 120/300 s, shots every 30 s, card memory, GPU dmon,
# per-thread CPU, system counters incl. paging. The summary runs at the end.
$ErrorActionPreference = 'Continue'
if (Get-Process victory -ErrorAction SilentlyContinue | Where-Object { -not $_.HasExited }) { throw 'a game is running' }
Get-ChildItem env:VICTORY_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue
$data = 'C:\layer-data\play-data\' + (Get-Date -Format 'MMdd-HHmmss'); Copy-Item 'C:\layer-data\fresh-start-template' $data -Recurse  # Jon 21:55 11-28: fresh-play had picked up saves (SARC0015 09:15, Player 11-27), so it no longer started from the beginning. Every start copies a clean template (settings only, no saves); the session's saves stay in play-data\<time>
if (-not (Test-Path $data)) { throw 'fresh-play data folder missing' }; $env:VICTORY_MENU_FILE = 'C:\layer-data\t1-home\victory-settings.txt'; New-Item -ItemType Directory -Force 'C:\layer-data\t1-home' | Out-Null
$env:VICTORY_DATA_DIR = $data
$name = 'jon-best1130-' + (Get-Date -Format 'MMdd-HHmm')
$runs = 'C:\layer-data\runs'
$tools = 'C:\src\layers\victory-lap\tools'
$rec = 'C:\layer-data\recordings'; New-Item -ItemType Directory -Force $rec | Out-Null
Copy-Item $data "$rec\$name-saves" -Recurse
$env:VICTORY_INPUT_RECORD = "$rec\$name.txt"
$env:VICTORY_DRAW_RANK = "$runs\victory-$name-rank.txt"
$Set = @(
    'VICTORY_STORE_BESIDE=1',  # SB1 2026-11-30: guard-lock waits 44 -> 21 ms a frame, +1 fps cafe (b-1 20.05, b-3 20.55 vs A 19.05-19.3), story free RAM same
    'VICTORY_GUARD_HOT=50',  # SB1 (with STORE_BESIDE)
    'VICTORY_TEXTURE_RETRY=1',  # WS1 2026-11-30 (passed on speed): a texture the card refused for want of memory is asked again after 500 ms + render-target reserve capped at budget/8 (about 1.15 GB on a 9.0 GB budget, was 3 GB)
    'VICTORY_BCPACK_BC7_DICT=1',
    'VICTORY_DSTORAGE_LINE=1',
    'VICTORY_SETTINGS_MENU=1',  # tickets 254+274 (08:58 2026-11-28): our menu (F1/F6, launcher tabs); t1opt13 suites 521/0, café ABAB within 0.3 fps
    'VICTORY_PRELUDE_POOL=1',  # ticket 272: already the default (host.rs:1544); explicit only, changes nothing
    'VICTORY_FFX_PHASES=1', 'VICTORY_STREAMLINE_DIR=C:\layer-data\nvidia-sdk\Streamline\bin\x64',  # Jon 21:50 11-28: the signed DLSS files for the F1 DLSS row (tested 11-28 02:33)
     # Jon 02:55 2026-11-28: DLSS as an F1 toggle; t1opt8 exe (FFX fix 18252fe1e, suite 507/0, café run clean) needs this for the jitter phases
    'VICTORY_BVH_LOG_ONCE=1',  # ticket 270 (Jon yes 02:15 2026-11-28): +5 fps on the café route, no picture change
    # trustno1 play.rs SETTINGS table at 63b902fe (what `victory play` starts with: their graphics and their memory stack), unchanged. 20:27: was their older Play-VIctory.cmd set (LEVELS_ON_DEMAND=1, no WC_NO_BACK/SOFT_VIEWS/EARLY_DEPTH/AMBIENT_SPECULAR/LEAVE_OUT).
    'VICTORY_THIN=1', 'VICTORY_JOIN_PARTS=8', 'VICTORY_RELAY=2', 'VICTORY_RELAY_COPY=1', 'VICTORY_WIDE_BACK=1', 'VICTORY_CARD_REHASH_RUNS=1',
    'VICTORY_JOIN_COPIES=1', 'VICTORY_CARD_STEPS=2', 'VICTORY_CARD_AWAKE=1', 'VICTORY_CARD_BUFFERS_MIN_KB=64', 'VICTORY_INDIRECT_WINDOW=1', 'VICTORY_INDIRECT_BATCH=2',
    'VICTORY_UPLOAD_AHEAD=1', 'VICTORY_SHOW_AFTER=1', 'VICTORY_MAP_THREADS=1', 'VICTORY_TEXSPK_PASS_MS=8', 'VICTORY_PASSES_HOT=1', 'VICTORY_HELPER_PRIORITY=1',
    'VICTORY_WC_NO_BACK=1', 'VICTORY_WC_NO_BACK_MIN_KB=1024', 'VICTORY_SOFT_VIEWS=copies', 'VICTORY_TEXTURE_POOL=1', 'VICTORY_RIPE_BLOCKS=0', 'VICTORY_TEXTURE_NO_WAIT=1',
    'VICTORY_TEXTURE_CATCHUP=0', 'VICTORY_TEXTURE_STAGE_MS=16', 'VICTORY_LEVELS_ON_DEMAND=0', 'VICTORY_PRELUDE_UPLOADS=1', 'VICTORY_SHOW_NEW_LATER=1', 'VICTORY_POOL_SMALL=0',
    'VICTORY_TABLED_REREAD=1', 'VICTORY_QUEUE_HOST_TEXTURES=0', 'VICTORY_HEAP_SYNC_FIRST=1', 'VICTORY_SYNC_IN_PLACE=1', 'VICTORY_SPANS_QUICK=1', 'VICTORY_SYNC_FINE=1',
    'VICTORY_HEAP_SYNC_AT_SUBMIT=1', 'VICTORY_AMBIENT=0.8', 'VICTORY_AMBIENT_AIR=1.5', 'VICTORY_AMBIENT_SPECULAR=1', 'VICTORY_EARLY_DEPTH=1', 'VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298',
    'VICTORY_PIPELINE_BOOK=1', 'VICTORY_SLOT_EVICT=1', 'VICTORY_ALLOCATOR_TRIM=1', 'VICTORY_BUDGET_PACK=1',
    # our recorders: stats panel (F3)
    'VICTORY_PANEL=1',
    # t1crash fix (20:30): the title's own upscaler on Series S (its FidelityFX path divides by zero here; our base always patched this).
    'VICTORY_UPSCALER=6',
    # ours, cherry-picked onto their base (each off unless set): memory
    'VICTORY_TEXTURE_DROP_MIPS=0', 'VICTORY_MAPPED_TRIM=30', 'VICTORY_WINDOW_KEEP=1', 'VICTORY_PORT_WINDOWS=1', 'VICTORY_PORT_SECTIONS_MB=3072',
    # ours: submit thread / textures
    'VICTORY_RECHECK_LONG=1', 'VICTORY_RECHECK_VOLATILE=1', 'VICTORY_JOIN_BARRIERS=1', 'VICTORY_WAIT_ONCE=1', 'VICTORY_ASK_SPREAD=1', 'VICTORY_FRONT_PLAN_WIDE=1',
    'VICTORY_STEPS_HOLDER_INDEX=1', 'VICTORY_STEPS_READS_JOIN=1',
    'VICTORY_WAVE_FOLDED=0'  # ticket 331. Jon 2026-11-29 10:46: "leave off till investigated" (Fable: his fold-on play had the card wait at 23.9 ms a frame vs 9.1/7.5; the fold is one suspect). Story A/B t331story queued.

)
# F1 menu (Jon 20:36 toggles for DLSS and others): his launcher choices (DLSS, picture, frame generation, cap) and every saved switch, as `victory play` applies them (t1-menu.ps1).
$Set = & "$PSScriptRoot\t1-menu.ps1" -Set $Set -MenuFile $env:VICTORY_MENU_FILE -DefaultDlss off
# Ticket 290 (debug report F1, 11:20 2026-11-28): one name for the run folder and the recorders, plus run-meta.json.
# Before this, the recorders took the name first, victory-run.ps1 filed the run as <name>-2, and the summary never found it.
. "$tools\runner-lib.ps1"
$name = Get-FreeRunName $runs $name
New-Item -ItemType Directory -Force "$runs\victory-$name" | Out-Null
$playCmd = "$PSScriptRoot\playbest1130-series-s.cmd"
$exePath = ([regex]::Match((Get-Content -Raw $playCmd), '[A-Za-z]:\\[^"\r\n]*?victory\.exe')).Value
$exeSha = if ($exePath -and (Test-Path -LiteralPath $exePath)) { (Get-FileHash -Algorithm SHA256 -LiteralPath $exePath).Hash } else { '' }
[ordered]@{ mode = 'play'; launcher = $MyInvocation.MyCommand.Path; started = (Get-Date -Format o); cmd = $playCmd; exe = $exePath; exe_sha256 = $exeSha; settings = @($Set) } | ConvertTo-Json -Depth 3 | Out-File -Encoding utf8 "$runs\victory-$name\run-meta.json"
$vram = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$tools\vram-watch.ps1", '-Out', "$runs\victory-$name-vram.csv", '-Every', '5'
$deadNote = Get-DeadGameNote; if ($deadNote) { Write-Warning $deadNote; $deadNote | Out-File -Append -Encoding utf8 "$runs\victory-$name\confounds.txt" }  # 2026-11-29: a dead victory.exe entry takes the counters (Fable big dump)
$perf = Start-Process typeperf -PassThru -WindowStyle Hidden -ArgumentList '"\Processor(_Total)\% Processor Time"','"\Memory\Pages/sec"','"\Memory\Available MBytes"','"\Memory\Committed Bytes"','"\Paging File(_Total)\% Usage"','"\PhysicalDisk(_Total)\Disk Bytes/sec"','"\Process(victory)\% Processor Time"','"\Process(victory)\Working Set"','"\Process(victory)\Private Bytes"','-si','5','-f','CSV','-o',"$runs\victory-$name-counters.csv",'-y'
$threads = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$PSScriptRoot\thread-log.ps1", '-Out', "$runs\victory-$name-threads"
$gpu = Start-Process nvidia-smi -PassThru -WindowStyle Hidden -ArgumentList 'dmon', '-s', 'pucmt', '-d', '5', '-o', 'T' -RedirectStandardOutput "$runs\victory-$name-gpu.txt"
try {
    & "$tools\victory-run.ps1" -Name $name -Play -Set $Set -Victory "$PSScriptRoot\playbest1130-series-s.cmd"
} finally {
    Stop-Process -Id $vram.Id, $perf.Id, $threads.Id, $gpu.Id -ErrorAction SilentlyContinue
    python -I "$tools\run-summary.py" $name *> "$runs\victory-$name-summary-console.txt"
    "session $name over $(Get-Date -Format o)" | Out-File "$runs\jon-bc7b-notwin-sessions.log" -Append -Encoding ascii
}
