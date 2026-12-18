# The story, as the messages three real Claude Code sessions would send. Times are seconds of recording.
W=/Users/sam/work
say() { echo "{\"hook_event_name\":\"$1\",\"session_id\":\"$2\",\"cwd\":\"$W/$3\"$4}" | env -i HOME="$HOME" TERM_PROGRAM=ghostty "$B" --source claude > /dev/null 2>&1; }
sleep 0.2
say UserPromptSubmit docs docs ',"prompt":"Rewrite the install guide"'
say UserPromptSubmit api api-server ',"prompt":"Move payments to the new provider"'
say UserPromptSubmit shop storefront ',"prompt":"Add a coupon field to checkout"'
say SubagentStart shop storefront ',"agent_id":"h1","agent_type":"Explore","description":"Find where coupons are applied"'
say SubagentStart shop storefront ',"agent_id":"h2","agent_type":"general-purpose","description":"Check the checkout tests"'
say PreToolUse shop storefront ',"agent_id":"h1","tool_name":"Grep","tool_input":{"pattern":"applyCoupon"}'
say PreToolUse shop storefront ',"agent_id":"h2","tool_name":"Bash","tool_input":{"command":"npm test -- checkout"}'
say PreToolUse docs docs ",\"tool_name\":\"Edit\",\"tool_input\":{\"file_path\":\"$W/docs/install.md\"}"
say PreToolUse api api-server ",\"tool_name\":\"Read\",\"tool_input\":{\"file_path\":\"$W/api-server/src/payments.ts\"}"
sleep 3.0
# 4s: the api session stops to ask. Its helper waits for the answer, as it would for an agent.
(say PermissionRequest api api-server ',"tool_name":"Bash","tool_input":{"command":"npm run migrate -- --env staging"}'; say PostToolUse api api-server ',"tool_name":"Bash"'; say PreToolUse api api-server ",\"tool_name\":\"Edit\",\"tool_input\":{\"file_path\":\"$W/api-server/src/payments.ts\"}") &
sleep 5.6
# 9.6s: the docs session finishes.
say Stop docs docs ',"last_assistant_message":"The install guide is rewritten: three steps, and the old Homebrew notes are gone."'
