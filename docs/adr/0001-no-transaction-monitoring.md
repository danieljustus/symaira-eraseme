# ADR 0001: No transaction monitoring in EraseMe

- Status: accepted
- Date: 2026-12-23
- Decided by: Daniel Justus (maintainer)
- Issue: #1469

## Context

The reference product for the breach monitor and the digital footprint (#1446)
also alerts on unusual debits, duplicate bookings and unknown merchants on bank
and card accounts. It offers this only for US and Canadian accounts.

## Decision

EraseMe does not monitor bank or card transactions, and the function is not
planned in another Symaira product either.

## Reasons

- The [product boundaries](../product-boundaries.md) give EraseMe privacy and
  data-broker removal workflows. Account monitoring is a financial function.
- In the EU, account access needs a PSD2 account-information provider. EraseMe
  would have to protect bank tokens and might depend on a paid provider.

## Consequences

- EraseMe stores no bank credentials or tokens and reads no account data.
- A later request needs a new decision that names the owning product, the data
  source and its costs.
