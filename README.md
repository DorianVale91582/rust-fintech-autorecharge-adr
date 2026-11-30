# Keep prepaid balance alive during payment spikes

Run this first:

```bash
cargo run --bin recharge_guard
```

This example uses Infrai with a single `INFRAI_API_KEY` against one base URL for both balance control and the email notice that follows a recharge. It is plain Rust over HTTP, shaped as a small architecture decision record.

## What the command does

Input:

- service name: `card-settlement`
- current balance: `25.00`
- incoming payment load: `18.00`
- recharge trigger: `20.00`
- recharge amount: `100.00`
- finance mailbox: supplied through `FINANCE_EMAIL`

Expected result:

- decision: `RechargeNow`
- projected balance: `7.00`
- auto recharge configuration is written
- a top-up request is sent with an idempotency key
- an audit email is sent and prints `notification_message_id`

Set the key, then run it:

```bash
export INFRAI_API_KEY=your_key_here
export FINANCE_EMAIL=recipient@example.com
cargo run --bin recharge_guard
```

## Local verification

The focused unit test covers the business decision, not the HTTP client.

```bash
cargo test recharges_when_projected_balance_is_below_half_trigger
```

That test uses this input: current balance `25.00`, charge `18.00`, trigger `20.00`. The expected result is `RechargeNow` with projected balance `7.00`.

## ADR

### Decision

Use one async service that always writes the recharge policy first, then decides whether the current payment event should fire an immediate top-up. If a top-up fires, send a finance email in the same flow so the operator trail starts at the decision point.

### Why this shape

Manual top-ups plus a pager leave too much room between detection and action. A balance guard should be boring. Read the current balance. Apply one deterministic rule. Write the control-plane setting. Recharge when the projected balance crosses the sharper threshold. Notify finance with the same key and the same API host.

### Options considered

1. Human review for every low balance event.
   - Good audit trail.
   - Slow during bursts.
   - Easy to miss overnight.

2. Configure auto recharge only.
   - Small implementation.
   - Less control over the immediate event that is already in flight.
   - Harder to tie a single payment spike to an operator notice.

3. Decision service plus audited notification. Chosen.
   - One place to express risk policy.
   - Idempotent top-up requests on retries.
   - Clear handoff to finance after a recharge.

### One gotcha

`account.topup` is a write. Give it an idempotency key from the caller so a retry does not apply the recharge twice.

## Files worth reading

- `src/balance_guard.rs` has the business rule and typed error enum.
- `src/infrai_client.rs` is the thin client. It reads the `{ok,data,error,metadata}` envelope before deciding what to return.
- `src/audit_mailer.rs` turns a recharge into a compact audit email.

## Before this ships: Rust Fintech Autorecharge Adr

Above is the happy path. The production checklist: The details below apply to Rust Fintech Autorecharge Adr.

**Account & key**

**Rust Fintech Autorecharge Adr:** One key from the [Infrai console](https://infrai.cc) (Google/GitHub sign-in, **$2 sign-up credit**) covers every capability under one wallet and one bill. Account, credit and limits: https://docs.infrai.cc.

**Rust Fintech Autorecharge Adr: Email deliverability (required for real sending)**
- **Rust Fintech Autorecharge Adr:** By default mail goes through a **shared** verified sender — fine for tests, but generic From + limited volume + shared reputation.
- **Rust Fintech Autorecharge Adr:** For production, verify **your own** domain: `POST /v1/email/domain/verify` with `{"domain":"mail.yourco.com"}`, add the returned **SPF / DKIM / DMARC** DNS records, then send with `from: "you@mail.yourco.com"`.
- **Rust Fintech Autorecharge Adr:** Use a dedicated subdomain and **warm it up** (ramp volume over days) to protect deliverability.
