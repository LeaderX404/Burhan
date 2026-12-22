# Independent snapshot vector
This public test-only AES-128-GCM vector was produced with Node crypto/OpenSSL
before retiring the JavaScript snapshot test. Key 000102030405060708090a0b0c0d0e0f,
nonce 101112131415161718191a1b, exact BRHSNAP1 AAD lines and UTF-8 state.
The native tests never need Node. Never use the fixture key for real state.
