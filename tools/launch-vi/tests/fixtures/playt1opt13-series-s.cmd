@echo off
rem The exe behind it is a diagnostics build (holds VICTORY_KEYS).
rem t1opt13 (tickets 254+274): 18252fe1e + our settings menu (VICTORY_SETTINGS_MENU=1, F1/F6), off unless set. Launcher jon-t1opt13-notwin.ps1 sets it.
"C:\src\layers\vm-out\t1opt13\victory.exe" %* --console series-s
