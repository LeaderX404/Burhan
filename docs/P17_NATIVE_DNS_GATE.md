# P17 — DNS/TCP

```sh
env -i PATH=/not-present ./tools/burhan verify-dns /tmp/burhan-dns-test
```

Ten independent regression cases now run via Burhan's native driver:
two positive responses and eight malformed responses. They verify the
exact query bytes, transaction ID, compressed owner, question, answer
bounds, unexpected additional records and CNAME/truncation rejection.
The fixture peer uses raw Linux syscalls, not the DNS library being
tested. Responses are fixed binary vectors, with a dynamic transaction
ID; the TCP length prefix is split across writes.

All ten JavaScript reference tests passed before removal, and all ten
native counterparts passed with an empty environment. The native
driver invokes this gate from its full `verify` command. No network
access beyond loopback is required.

After P17: 37 JS/MJS files and one Shell file remain. This is not yet a
complete retirement. The browser adapter and unmatched independent
tests retain their documented scope.
