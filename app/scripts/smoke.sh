#!/bin/sh
# Sends a handful of made-up agent events to a running Code Alert whose home
# folder is the first argument. Used to check the whole path by hand:
#   HOME=/some/empty/folder CODE_ALERT_DEBUG=1 CODE_ALERT_EXIT_AFTER=10 mac/.build/release/code-alert &
#   sh app/scripts/smoke.sh /some/empty/folder
FH="$1"
B="$FH/.code-alert/bin/code-alert-bridge"
send() { printf '%s' "$2" | HOME="$FH" "$B" --source "$1"; echo "  -> $1 exit $?"; }
ls -l "$FH/.code-alert/bin" "$FH/.code-alert/run"
send claude '{"hook_event_name":"SessionStart","session_id":"t1","cwd":"/tmp/demo"}'
send claude '{"hook_event_name":"UserPromptSubmit","session_id":"t1","cwd":"/tmp/demo","prompt":"smoke test"}'
send claude '{"hook_event_name":"PreToolUse","session_id":"t1","tool_name":"Bash","tool_input":{"command":"ls"}}'
send cursor '{"conversation_id":"c1","command":"ls","hook_event_name":"beforeShellExecution"}'
# An approval nobody answers: the next event for the session settles it.
( send claude '{"hook_event_name":"PermissionRequest","session_id":"t1","tool_name":"Bash","tool_input":{"command":"ls"}}' ) &
sleep 1
send claude '{"hook_event_name":"Stop","session_id":"t1","last_assistant_message":"done"}'
wait
