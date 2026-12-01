@echo off
rem The exe behind it is a diagnostics build (holds VICTORY_KEYS). Ticket 331: wave fold port (VICTORY_WAVE_FOLDED, off by default).
"C:\src\layers\vm-out\t331\victory.exe" %* --console series-s
