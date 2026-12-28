# Setup Identity

Guide an AI agent or user through creating and managing their identity vault.

## Prerequisites

- Symaira EraseMe CLI (`symeraseme`) is available on PATH
- No existing identity profile (run `symeraseme show-profile` to check)

## Creating an identity profile

The identity profile stores the user's personal information in an encrypted
vault. This data is used to fill in removal request forms and templates.

### Step 1: Initialize the profile

```bash
symeraseme init-profile
```

In a terminal you will be prompted for:
- **Full name** — Legal name as it appears on official records.
- **Email address** — Primary email used for removal requests.

Without a terminal, pass both:

```bash
symeraseme init-profile --full-name "Jane Doe" --email jane@example.com
```

Run it again to change the name or the main email address. Every other detail
stays, and a profile that cannot be read with the current key is not replaced.

### Step 2: Verify the profile

```bash
symeraseme show-profile
```

Expected output:
```
Name:  Jane Doe
Email: jane@example.com
```

### JSON output (for AI agents)

```bash
symeraseme show-profile --output json
```

```json
{
  "full_name": "Jane Doe",
  "email_addresses": ["jane@example.com"],
  "addresses": [],
  "phone_numbers": [],
  "jurisdictions": []
}
```

## Required fields and best practices

| Field | Required | Best practice |
|-------|----------|---------------|
| Full name | Yes | Use legal name as it appears on government ID |
| Email | Yes | Primary email; add aliases later via identity vault |
| Addresses | No | Add if plan includes brokers requiring postal verification |
| Phone numbers | No | Add if plan includes brokers requiring SMS verification |
| Jurisdictions | No | Add GDPR for EU, CCPA for California; affects broker filtering by `--jurisdiction` |

## When to update the profile

Update the profile when:

- The user changes their name (marriage, legal name change)
- The user switches primary email addresses
- Removal requests start failing due to outdated contact info
- The user moves to a new jurisdiction (affects which laws apply)

## Error handling

| Symptom | Cause | Fix |
|---------|-------|-----|
| `No identity profile found` | Profile not yet created | Run `init-profile` |
| `File exists` error | Profile already exists | Use `show-profile` to view; update via `init-profile` (overwrites) |
| Keyring errors | No system keyring available | Restore OS keyring access; `SYMERASEME_DATA_DIR` changes storage location but does not configure a keyring |

## Troubleshooting

**Q: Can I have multiple profiles?**
A: No. The system supports one identity vault per machine. Use different
   machines for different identities, or manually backup/restore the vault file.

**Q: How is my data stored?**
A: The identity profile is encrypted at rest using AES-256-GCM, and the
   event store database uses a standard Fernet envelope (AES-128-CBC + HMAC-SHA256).
   The key is resolved through the configured secure secret provider.

**Q: What if I mistype my name?**
A: Re-run `init-profile` with the correct information. It overwrites the
   existing profile.

## Secrets from Symaira Vault

Symaira EraseMe supports canonical `symvault://` URIs for credentials.

```bash
# Store credentials needed by the selected provider
symvault set anthropic/prod-key "sk-ant-..."
symvault set email/imap-password "your-imap-password"
```

Reference only the credentials used by the selected features:

```bash
# Optional: required for LLM calls when using the Anthropic provider
export ANTHROPIC_API_KEY="symvault://anthropic/prod-key"
# Optional: required for inbox polling
export IMAP_PASSWORD="symvault://email/imap-password"
```

EraseMe supports provider-specific LLM configuration: the default is Anthropic
(`ANTHROPIC_API_KEY`); select another provider with
`SYMERASEME_LLM_PROVIDER`. OpenAI uses `OPENAI_API_KEY`, Ollama can use
`OLLAMA_HOST`, and `openai-compatible` requires `SYMERASEME_LLM_BASE_URL`. These settings are
needed only when invoking LLM-backed features. Browser execution and CAPTCHA
solving are not provided by the current CLI/MCP path, so no CAPTCHA API key is
required; web forms use durable manual tasks by default.
