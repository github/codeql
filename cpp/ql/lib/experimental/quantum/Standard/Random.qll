/** Exposes the C++ random number generator models as cryptographic artifacts. */

private import experimental.quantum.Language
private import semmle.code.cpp.security.RandomNumberGeneration as Random

class ModeledRandomNumberGeneratorInstance extends Crypto::RandomNumberGenerationInstance instanceof Random::RandomNumberGeneration
{
  override Crypto::DataFlowNode getOutputNode() {
    result = this.(Random::RandomNumberGeneration).getOutputNode()
  }

  override string getGeneratorName() {
    result = this.(Random::RandomNumberGeneration).getGeneratorName()
  }

  override predicate isCryptographicallySecure() {
    this.(Random::RandomNumberGeneration).isCryptographicallySecure()
  }
}
