# Removal Workflow Cycle

Master orchestration guide for the complete data broker removal lifecycle.
This template ties all sub-skills together into a repeatable cycle.

## The complete cycle

```
┌─────────────────────────────────────────────────────────────────┐
│ 1. PLAN                                                        │
│    symeraseme plan create --campaign <id>                      │
│    symeraseme plan show                                        │
│    [review with user before executing]                         │
├─────────────────────────────────────────────────────────────────┤
│ 2. EXECUTE                                                     │
│    symeraseme plan execute --campaign <id>                     │
│    [explicit grant token required before sending]              │
├─────────────────────────────────────────────────────────────────┤
│ 3. WAIT                                                        │
│    GDPR: 30 days | CCPA: 45 days | LGPD: 15 days             │
│    Run tick daily to track deadlines                           │
├─────────────────────────────────────────────────────────────────┤
│ 4. POLL INBOX (daily)                                          │
│    symeraseme poll-inbox --username <email>                    │
│    symeraseme poll-inbox --username <email> --folders INBOX,Unbekannt │
├─────────────────────────────────────────────────────────────────┤
│ 5. CLASSIFY                                                    │
│    symeraseme classify-reply <request_id>                      │
├─────────────────────────────────────────────────────────────────┤
│ 6. RESPOND                                                     │
│    ack, confirmed → done                                       │
│    verification → auto-confirm or manual                       │
│    rejected → generate-rebuttal → send rebuttal                │
│    human_required, unclear → read the reply                    │
├─────────────────────────────────────────────────────────────────┤
│ 7. TICK (daily)                                                │
│    symeraseme tick                                        │
│    [handles deadlines, reminders, escalations]                 │
├─────────────────────────────────────────────────────────────────┤
│ 8. RE-SCAN (quarterly)                                         │
│    symeraseme plan create --campaign q2-2026-rescan           │
│    [repeat from step 2]                                        │
└─────────────────────────────────────────────────────────────────┘
```

## Decision matrix

### When to plan

- First time setting up → `plan create --campaign initial`
- New quarter → `plan create --campaign q2-2026-rescan`
- User wants to target specific brokers → `plan create --campaign <id> --max N`
- User wants jurisdiction-specific → `plan create --campaign <id> --jurisdiction GDPR`

### When to execute

- Plan is reviewed and approved by user
- A valid `execute` consent token is available and supplied with `--consent` or `--consent-file`
- Start with `--batch-size 3` to avoid rate limits
- Increase batch size gradually after confirming no issues

### When to poll inbox

- Daily after sending removal requests
- Brokers typically respond in 1-5 business days
- Each poll continues after the last mail it has read. Only the first poll of a folder uses `--since` (default 14 days)
- Use `--folders INBOX,Unbekannt,Junk` for web.de users (see #478)

### When to classify

- After each `poll-inbox` run that returns matched messages
- Batch classifications in one session to save API costs
- Check confidence score — low confidence (<0.7) may need human review

### When to generate rebuttal

- Only when classification is `REJECTED`
- Rebuttals are jurisdiction-aware (GDPR vs CCPA)
- Review generated rebuttal before sending

### When to tick

- Daily — run `tick` every morning
- Use `--dry-run` first to preview what will happen
- Handles: deadline tracking and re-scans; due reminders and DPA complaints
  become manual tasks, recorded when you complete them

### When to re-scan

- Quarterly — run `plan create` with a new campaign ID
- Catches new brokers added to the registry
- Also catches brokers that re-acquired data after initial removal

## Error handling

### Consent required

```
Sending requires an explicit execute consent token.
```

Fix:
```bash
# After explicit user approval, issue a short-lived token
symeraseme grant execute --ttl 3600
symeraseme plan execute --campaign initial --consent <token>

# Alternatively, supply a securely stored token file
symeraseme plan execute --campaign initial --consent-file /path/to/token
```

There is no `--yes` bypass or implicit consent prompt. Use `--dry-run` to
preview without sending.

### No identity profile

```
Error: No identity profile found. Run 'symeraseme init-profile' first.
```

Fix:
```bash
symeraseme init-profile
```

### IMAP errors

```
IMAP error: [AUTHENTICATIONFAILED] Invalid credentials
```

Fix:
- Use app-specific password (not regular password)
- For Gmail: enable 2FA, then create app password at https://myaccount.google.com/apppasswords
- For Outlook: obtain an OAuth2 access token and configure `IMAP_OAUTH2_ACCESS_TOKEN` (literal value or secure-store reference), or use `poll-inbox --oauth2-access-token`; the CLI does not provision an Outlook account or acquire the token for you.
- For web.de: use `--folders INBOX,Unbekannt` (see #478)

### LLM provider not available

```
Error: No LLM provider configured
```

Fix:
```bash
# Anthropic (default)
export ANTHROPIC_API_KEY="sk-ant-..."

# OpenAI
export SYMERASEME_LLM_PROVIDER=openai
export OPENAI_API_KEY="sk-..."

# Local Ollama
export SYMERASEME_LLM_PROVIDER=ollama
export SYMERASEME_LLM_MODEL=llama3.1
```

### Web form failures

Some brokers only accept opt-outs via web forms. When automation fails:
```bash
symeraseme manual-tasks list
symeraseme manual-tasks show <task_id>
# Complete manually, then:
symeraseme manual-tasks complete <task_id>
```

### Dead endpoints

If a broker's website is unreachable:
1. Check `symeraseme brokers show <broker_id>` for alternative contact methods
2. Some brokers have email fallbacks
3. If no alternative exists, the request may need manual escalation

## Agent-specific workflow tips

### Claude Code

- Skills auto-discovered from `.claude/skills/`
- Use MCP server for file redaction: `symeraseme mcp`
- Session memory persists across conversations

### Hermes

- Install skill to `~/.hermes/skills/privacy-tools/symaira-eraseme/`
- Supports progressive disclosure
- Can run background tasks via `hermes run`

### GitHub Copilot / Codex CLI

- Auto-discovered from `.agents/skills/`
- Use `/skills reload` after updates
- Works in VS Code and terminal

### Cursor

- Auto-discovered from `.cursor/skills/`
- Add `.mdc` rules for enhanced context
- Skills invoked via `/symaira-eraseme`

## Automation schedule

For fully automated removal cycles, use the built-in scheduler:

```bash
# Generate scheduler configs
symeraseme generate-scheduler --output-dir ./schedules

# Install (launchd on macOS, cron on Linux)
symeraseme schedule install

# Check status
symeraseme schedule status
```

This sets up:
- **Daily tick**: `symeraseme tick` at 09:00
- **Daily inbox poll**: `symeraseme poll-inbox` at 10:00
- **Weekly report**: `symeraseme generate-report --all-campaigns --output weekly-report.html` on Mondays

## Progress tracking

```bash
# Campaign status
symeraseme plan status

# Detailed view
symeraseme plan show --campaign initial

# Calendar view
symeraseme calendar --weeks 4

# Export request records (not a restorable database backup)
symeraseme requests list --campaign-id initial --output json > campaign.json
```

`requests list` is paginated. Use `--page` and `--page-size` to retrieve all
pages when the campaign exceeds the default page size.
