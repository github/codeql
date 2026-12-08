---
category: minorAnalysis
---
* Added C++ random number generator models for the C standard library, POSIX/BSD, Windows, OpenSSL,
  and C++ engines. The models identify the output and its cryptographic security and are also
  available through the quantum library. The OpenSSL models classify `RAND_bytes` and
  `RAND_priv_bytes` as cryptographically secure and `RAND_pseudo_bytes` as insecure. Data extensions
  can register additional generators with `randomNumberGeneratorModel`.
