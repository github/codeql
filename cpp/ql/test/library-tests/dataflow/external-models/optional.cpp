#include "../optional/optional.h"

int source();
void sink(int);

void testOptionalPointerDepth(std::optional<int****>& value) {
  ****value.value() = source();
  sink(*****value); // $ ir
}
