@echo off
rem The exe behind it is a diagnostics build (holds VICTORY_KEYS). Ticket BC7FIX: sixng1 = stack1 + VICTORY_DSTORAGE_LINE (streaming summary at info) + VICTORY_BCPACK_BC7_DICT (BC7 dictionary read whole), each off unless set to 1.
"C:\src\layers\vm-out\sixng1\diag\victory.exe" %* --console series-s
