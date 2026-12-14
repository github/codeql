#include "wrappers.h"

int source();
void sink(int);

void writeAtDepthFive(BloombergLP::bdlb::NullableValue<int****>& n) {
  ****n.value() = source();
  sink(****n.value()); // $ ir
}
