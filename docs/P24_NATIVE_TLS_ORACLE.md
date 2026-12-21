# P24 — independent TLS test peers without JavaScript

No production TLS or cryptographic code was rewritten. P21 moved the
independent SHA/HMAC/HKDF/GCM/X25519/KeyUpdate/RSA-PSS known-answer and
differential vectors into verify-tls. The native gate includes native
authenticated echo and wrong-PSK rejection.

P24 replaces the live Node orchestration with a Burhan host gate. It
uses explicit OpenSSL as an independent testing peer only, not a runtime
or build dependency of TLS.

```sh
env -i PATH=/not-present ./tools/burhan verify-tls ./proof-tls
env -i PATH=/not-present ./tools/burhan verify-tls-openssl /usr/bin/openssl ./proof-tls-openssl
```

The second command uses direct bounded subprocess and loopback socket
primitives. It proves both PSK peer directions, TLS 1.3/X25519 echo,
OpenSSL and native KeyUpdate, invalid update flag rejection, an independent
TLS record relay flipping the last tag bit of the second encrypted client
record (both peers reject, no echo), and a freshly generated RSA-2048
certificate using OpenSSL, exact DER fingerprint and explicit trusted UTC.
It tests upper-case SAN matching and rejection for wrong CN, wrong pin,
not-yet-valid and expired dates. The ephemeral test private key is not
part of the repository and is removed after success.

The RSA-PSS malformed-signature/date/crypto vectors are fixed independently
generated public test material rather than the former live randomized PSS
vector generator; actual certificate handshakes exercise fresh transcript
signatures with an independently generated RSA key. OpenSSL remains
mandatory only for the independent peer test, not for native runtime.
The TLS workflow no longer installs Node. Other historical reference jobs
still do; JavaScript inventory falls to 24 files.
