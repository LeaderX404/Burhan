# Independent approval protocol vectors

These are test-only RSA-2048 public moduli and PSS signatures generated
using Node's independent cryptographic implementation with the protocol
message in packages/control/approvals.burhan and the pinned Agent.md.
No private keys were saved. These values do not confer any real approval.
The native suite uses the fixed vectors to test exact intent, role ordering,
distinct keys, expiry and tamper rejection with no external signing runtime.
If the constitution is deliberately amended, independently regenerate and
review the vectors; do not bypass a digest or signature failure.
