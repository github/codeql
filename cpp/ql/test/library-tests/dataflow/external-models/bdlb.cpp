#include "../bdlb-values/wrappers.h"

// value() returns int****&, covering the reference and four pointer indirections.
int readContainedInt(BloombergLP::bdlb::NullableValue<int****>& value) {
  return ****value.value();
}
