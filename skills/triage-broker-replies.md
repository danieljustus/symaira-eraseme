# Triage Broker Replies

Guide an AI agent or user through daily inbox polling and reply classification.

## Prerequisites

- Email account configured with IMAP access
- Removal requests sent (at least a few days ago)
- LLM provider configured (set `SYMERASEME_LLM_PROVIDER` and provider-specific API key)

## Step 1: Poll the inbox

Fetch recent emails and match them against pending removal requests:

```bash
export IMAP_PASSWORD="keychain://<service>/<account>"  # or symvault://, env://
symeraseme poll-inbox \
  --host imap.gmail.com \
  --port 993 \
  --username jane@gmail.com \
  --campaign-id initial
```

A poll reads the oldest 50 mails after the point where the last one stopped and
stores the broker replies. Repeat it until it reports `No new messages found.`

### JSON output

```bash
symeraseme poll-inbox ... --output json
```

```json
{
  "total_fetched": 12,
  "total_matched": 2,
  "messages": [
    {
      "message_id": "<abc@broker.com>",
      "request_id": 1,
      "from_addr": "support@acxiom.com",
      "subject": "Re: Data Deletion Request",
      "body": "We have received your request..."
    }
  ]
}
```

## Step 2: Classify a reply

Use the LLM classifier to understand the broker's response:

```bash
# Using Anthropic (default)
symeraseme classify-reply 1

# Using OpenAI
symeraseme classify-reply 1 --provider openai --model gpt-4o

# Using local Ollama
symeraseme classify-reply 1 --provider ollama --model llama3.1
```

The classifier categorizes replies as:

| Classification | Meaning | Next action |
|----------------|---------|-------------|
| `ack` | Broker acknowledges receipt | None; wait for the result |
| `confirmed` | Data deleted or account closed | None; the request is resolved |
| `rejected` | Request denied | Generate rebuttal |
| `verification` | Broker wants more information or proof of identity | See [handle-action-required](handle-action-required.md) |
| `human_required`, `unclear` | Needs a person | Read the reply and decide |
| `autoresponder` | Automatic notice | None; wait for the reply |
| `bounce` | Address does not exist or mailbox is full | Check the broker's address |

Text output names the class, the confidence and a summary:

```text
request #1: verification (confidence 0.95)
  Broker requests identity verification via email link
```

### JSON output

```bash
symeraseme classify-reply 1 --output json
```

```json
{
  "classification": "verification",
  "event_type": "VERIFICATION_REQUESTED",
  "confidence": 0.95,
  "summary": "Broker requests identity verification via email link",
  "extracted_fields": {
    "verification_url": "https://acxiom.com/verify?token=abc"
  },
  "needs_human_review": false
}
```

## Step 3: View event history

```bash
symeraseme events show 1
symeraseme events show 1 --output json
```

## Daily triage workflow

Recommended daily schedule:

1. **Morning**: Run `poll-inbox` to fetch new replies
2. **Classify**: Run `classify-reply` for each unmatched reply
3. **Act**: Handle each classification:
   - `ack` / `confirmed` / `autoresponder` → Continue
   - `verification` → Run `auto-confirm` or handle manually
   - `rejected` → Run `generate-rebuttal`
   - `human_required` / `unclear` → Read the reply and decide
4. **Evening**: Run `tick` for deadline tracking

## Best practices

1. **Poll daily**: Brokers typically respond within 1-5 business days.
2. **Check confidence**: Low-confidence classifications (<0.7) may need human review.
3. **Batch classifications**: Classify all unmatched replies in one session to save API costs.
4. **Save API keys**: Set `SYMERASEME_LLM_PROVIDER` and the provider-specific API key (e.g. `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`) in the environment to avoid passing `--provider` every time.

## Error handling

| Symptom | Cause | Fix |
|---------|-------|-----|
| `IMAP error` | Invalid credentials or server | Check email/password; use app-specific password |
| `No unclassified inbox reply found` | All replies already classified | Check `events show <id>` for existing classifications |
| `LLM provider not available` | Provider or API key not configured | Set `SYMERASEME_LLM_PROVIDER` and provider-specific API key |
| `No new messages found` | No mail since the last poll | Before the first poll of a folder, increase `--since` to look further back |
