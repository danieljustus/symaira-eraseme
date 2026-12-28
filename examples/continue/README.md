# Continue Integration

[Continue](https://continue.dev) is an open-source AI coding assistant. It does **not** support SKILL.md natively but uses `.continue/rules/` and `.continuerc.json`.

## Installation

### Option 1: Project-Level Rules (Recommended)

```bash
cd /path/to/symaira-eraseme
mkdir -p .continue/rules
```

Create `.continue/rules/symaira-eraseme.md`:

```markdown
# Symaira EraseMe Guidelines

## Overview

Symaira EraseMe is a CLI tool for GDPR/CCPA data broker removal. It provides:
- 1,200+ curated data broker definitions
- Campaign planning and execution
- Inbox triage with LLM classification
- Deadline tracking and escalation
- Quarterly re-scan workflows

## When to Use

Use Symaira EraseMe when the user wants to:
- Remove personal data from data broker databases
- Exercise GDPR/CCPA right to erasure
- Plan and execute opt-out campaigns
- Track removal request status
- Respond to broker replies

## CLI Commands

### Setup
- `symeraseme init-profile` — Create encrypted identity
- `symeraseme show-profile` — Display identity


### Planning
- `symeraseme plan create --campaign <id>` — Create campaign
- `symeraseme plan show` — Review plan
- `symeraseme requests list` — List requests

### Execution
- `symeraseme plan execute --campaign <id> --batch-size 5 --consent <token>` — Send the planned requests through your own mail account (`SYMERASEME_SMTP_*`); web forms become manual tasks
- `symeraseme grant execute --ttl 3600` — Issue consent token

### Triage
- `symeraseme poll-inbox --username <email>` — Fetch replies
- `symeraseme classify-reply <request_id>` — Classify reply
- `symeraseme generate-rebuttal <request_id>` — Generate rebuttal

### Lifecycle
- `symeraseme tick` — Run deadline engine
- `symeraseme calendar --weeks 4` — View deadline calendar

## Best Practices

1. Always use `--dry-run` before destructive operations
2. Start with `--batch-size 3` for rate limiting
3. Use `--output json` for structured data
4. Review plans with user before execution
5. Run daily triage: `poll-inbox` + `classify-reply`
6. Quarterly re-scans with new campaign IDs

## Environment Variables

- `ANTHROPIC_API_KEY` — Required only for LLM calls using Anthropic
- `SYMERASEME_DATA_DIR` — Optional data-directory override
```

### Option 2: Project Config

Create `.continuerc.json`:

```json
{
  "rules": [
    ".continue/rules/symaira-eraseme.md"
  ],
  "context": {
    "symaira-eraseme": {
      "description": "GDPR/CCPA data broker removal tool",
      "commands": [
        "symeraseme init-profile",
        "symeraseme plan create --campaign initial --max 5",
        "symeraseme plan execute --campaign initial --batch-size 5 --dry-run",
        "symeraseme tick"
      ]
    }
  }
}
```

## Usage

Continue automatically applies rules when relevant context is detected.

## Environment Variables

These overrides are optional. Configure credentials only for the selected LLM
provider and features; other CLI commands do not require an Anthropic API key.

```bash
export ANTHROPIC_API_KEY="sk-ant-..."
export SYMERASEME_DATA_DIR="$HOME/.symeraseme"
```

## Documentation

- [Continue Rules](https://docs.continue.dev/customize/rules)
- [Continue Config](https://docs.continue.dev/reference/)
