# Send Removal Requests

Guide an AI agent or user through executing a planned removal campaign.

## Prerequisites

- [Campaign planned](plan-removal-campaign.md) (`symeraseme plan create`)
- [Mail account set up](SKILL.md#setup--identity) by the user (`symeraseme mail-account set` or the app's Settings)
- Consent token issued for destructive operations

## Step 1: Dry-run first

Always validate the plan before sending real requests:

```bash
symeraseme plan execute --campaign initial --dry-run
```

This simulates sending without actually dispatching emails or submitting forms.

### JSON output

```bash
symeraseme plan execute --campaign initial --dry-run --output json
```

```json
{
  "results": [
    {
      "request_id": 1,
      "success": true,
      "dry_run": true
    },
    {
      "request_id": 2,
      "success": true,
      "dry_run": true
    }
  ]
}
```

## Step 2: Obtain consent

Sending requires an explicit consent token issued after user approval. There is
no implicit consent prompt or `--yes` bypass:

```bash
# Issue a short-lived token after explicit user approval
symeraseme grant execute --ttl 3600
# Supply the returned token
symeraseme plan execute --campaign initial --consent <token>

# Or supply a securely stored token file
symeraseme plan execute --campaign initial --consent-file /path/to/token
```

## Step 3: Execute the campaign

```bash
symeraseme plan execute --campaign initial --batch-size 5 --consent <token>
```

### Batch size recommendations

| Batch size | Use case |
|------------|----------|
| 1-3 | First run, testing setup |
| 5-10 | Normal daily operation |
| 10-20 | Catch-up after extended pause |

## Consent tokens

Consent tokens allow automated execution without interactive prompts:

```bash
# Issue a token valid for 1 hour
symeraseme grant execute --ttl 3600

# List active tokens
symeraseme grant --list

# Revoke a specific token
symeraseme grant --revoke <token>

# Revoke all active tokens
symeraseme grant --revoke-all
```

### JSON output

```bash
symeraseme grant --list --output json
```

```json
[
  {
    "token": "abc123...",
    "command": "execute",
    "expires_at": "2026-05-20T15:00:00"
  }
]
```

## Best practices

1. **Always dry-run first**: Use `--dry-run` to verify the plan before sending.
2. **Drip sending**: Start with `--batch-size 3` to avoid rate limits. Increase
   gradually as brokers respond.
3. **Short-lived tokens**: Issue tokens with short TTLs (e.g., 3600s = 1 hour)
   for automation scripts.
4. **Review after execution**: Use `symeraseme requests list` to check
   which requests were sent successfully.
5. **Monitor responses**: Run `poll-inbox` after a few days to catch broker
   replies (see [triage workflow](triage-broker-replies.md)).

## Error handling

| Symptom | Cause | Fix |
|---------|-------|-----|
| Consent required | No valid consent token supplied | Issue a token via `grant execute`, then supply `--consent` or `--consent-file` |
| `Campaign 'X' not found` | Campaign not planned | Run `plan create` first |
| `SMTP is not configured` | No mail account | Ask the user to run `symeraseme mail-account set` or to use the app's Settings |
| `Error sending email` | Wrong settings or password | Check `symeraseme mail-account show`; `symeraseme mail-account test` names the reason |
| `No removal requests planned` | No matching requests | Check `plan show` for the campaign |
