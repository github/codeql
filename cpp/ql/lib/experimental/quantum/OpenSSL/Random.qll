private import cpp
private import experimental.quantum.Standard.Random

/** A call to an OpenSSL random byte generator. */
class OpenSslRandomNumberGeneratorInstance extends ModeledRandomNumberGeneratorInstance {
  OpenSslRandomNumberGeneratorInstance() {
    this.(Call).getTarget().hasGlobalName(["RAND_bytes", "RAND_priv_bytes", "RAND_pseudo_bytes"])
  }
}
