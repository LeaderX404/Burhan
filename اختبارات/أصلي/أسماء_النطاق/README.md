# Independent DNS/TCP byte fixtures

The fixtures encode the query contract and the ten response shapes from
the independent DNS/TCP regression reference. The transaction ID is filled
from the real client query at runtime, with one bit flipped for the negative
transaction case. All other bytes are fixed. The native test uses direct
Linux socket syscalls rather than the DNS implementation under test. It
runs only on an ephemeral loopback port and splits the TCP length prefix.
