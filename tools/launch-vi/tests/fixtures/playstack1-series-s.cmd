@echo off
rem The exe behind it is a diagnostics build (holds VICTORY_KEYS). Ticket STACK1: t331 + PW1 (VICTORY_PORT_WINDOWS let-go fix) + WS2 (VICTORY_PORT_GUARD6) + WS1 (VICTORY_TEXTURE_RETRY, VICTORY_WC_KEEP_GUARD, VICTORY_RECHECK_WHOLE), each off unless set, + their counters.
"C:\src\layers\vm-out\stack1\diag\victory.exe" %* --console series-s
