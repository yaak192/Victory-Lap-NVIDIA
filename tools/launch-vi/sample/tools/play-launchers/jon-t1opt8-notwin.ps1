# t1opt8 launcher (ticket 259: t1opt3 set + VICTORY_TABLE_BOUND_FRESH=1, port of Xeltax 0dbc99c83 on t1opt6-mem 18252fe1e; exe in vm-out, folder t1opt8). Base: t1opt3 launcher (t1opt2 + VICTORY_UPSCALER=6 crash fix + lane fixes (off) + F1 menu rows) (Jon 19:20 + 20:00: trustno1 graphics + our memory/speed): trustno1 8fc22547 + their 63b902fe memory stack (SLOT_EVICT, ALLOCATOR_TRIM, BUDGET_PACK) + our cherry-picked switches ON (t1opt2: VM tier 1 + Opus A/B). PRESSURE_KEEP and GUARD_COMMIT_MB left off (own A/B: SLOT_EVICT already lets textures go under pressure). Fresh start, no save.
# input recording + start saves, failed list (shaders / pipeline methods / dropped
# draws), pipeline fallback log, draw rank, load + residency lines, shader cache,
# frame log, stacks at 120/300 s, shots every 30 s, card memory, GPU dmon,
# per-thread CPU, system counters incl. paging. The summary runs at the end.
$ErrorActionPreference = 'Continue'
if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'a game is running' }
Get-ChildItem env:VICTORY_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue
$data = 'C:\layer-data\fresh-play'  # title storage/settings only, no saves: the game starts from the beginning
if (-not (Test-Path $data)) { throw 'fresh-play data folder missing' }; $env:VICTORY_MENU_FILE = 'C:\layer-data\t1-home\victory-settings.txt'; New-Item -ItemType Directory -Force 'C:\layer-data\t1-home' | Out-Null
$env:VICTORY_DATA_DIR = $data
$name = 'jon-t1opt8-notwin-' + (Get-Date -Format 'MMdd-HHmm')
$runs = 'C:\layer-data\runs'
$tools = 'C:\src\layers\victory-lap\tools'
$rec = 'C:\layer-data\recordings'; New-Item -ItemType Directory -Force $rec | Out-Null
Copy-Item $data "$rec\$name-saves" -Recurse
$env:VICTORY_INPUT_RECORD = "$rec\$name.txt"
$env:VICTORY_DRAW_RANK = "$runs\victory-$name-rank.txt"
$Set = @(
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
    'VICTORY_TEXTURE_DROP_MIPS=1', 'VICTORY_MAPPED_TRIM=30', 'VICTORY_WINDOW_KEEP=1', 'VICTORY_PORT_WINDOWS=1', 'VICTORY_PORT_SECTIONS_MB=3072',
    # ours: submit thread / textures
    'VICTORY_RECHECK_LONG=1', 'VICTORY_RECHECK_VOLATILE=1', 'VICTORY_JOIN_BARRIERS=1', 'VICTORY_WAIT_ONCE=1', 'VICTORY_ASK_SPREAD=1', 'VICTORY_FRONT_PLAN_WIDE=1',
    'VICTORY_STEPS_HOLDER_INDEX=1', 'VICTORY_STEPS_READS_JOIN=1',
    # t1opt8 (ticket 259): texture slots draws make through tables keep the freshness rules (port of Xeltax 0dbc99c83; off unless set)
    'VICTORY_TABLE_BOUND_FRESH=1'

)
# F1 menu (Jon 20:36 toggles for DLSS and others): his launcher choices (DLSS, picture, frame generation, cap) and every saved switch, as `victory play` applies them (t1-menu.ps1).
$Set = & "$PSScriptRoot	1-menu.ps1" -Set $Set -MenuFile $env:VICTORY_MENU_FILE -DefaultDlss off
$vram = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$tools\vram-watch.ps1", '-Out', "$runs\victory-$name-vram.csv", '-Every', '5'
$perf = Start-Process typeperf -PassThru -WindowStyle Hidden -ArgumentList '"\Processor(_Total)\% Processor Time"','"\Memory\Pages/sec"','"\Memory\Available MBytes"','"\Memory\Committed Bytes"','"\Paging File(_Total)\% Usage"','"\PhysicalDisk(_Total)\Disk Bytes/sec"','"\Process(victory)\% Processor Time"','"\Process(victory)\Working Set"','"\Process(victory)\Private Bytes"','-si','5','-f','CSV','-o',"$runs\victory-$name-counters.csv",'-y'
$threads = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "$PSScriptRoot\thread-log.ps1", '-Out', "$runs\victory-$name-threads"
$gpu = Start-Process nvidia-smi -PassThru -WindowStyle Hidden -ArgumentList 'dmon', '-s', 'pucmt', '-d', '5', '-o', 'T' -RedirectStandardOutput "$runs\victory-$name-gpu.txt"
try {
    & "$tools\victory-run.ps1" -Name $name -Play -Set $Set -Victory "$PSScriptRoot\playt1opt8-series-s.cmd"
} finally {
    Stop-Process -Id $vram.Id, $perf.Id, $threads.Id, $gpu.Id -ErrorAction SilentlyContinue
    python -I "$tools\run-summary.py" $name *> "$runs\victory-$name-summary-console.txt"
    "session $name over $(Get-Date -Format o)" | Out-File "$runs\jon-t1opt8-notwin-sessions.log" -Append -Encoding ascii
}
