#include "optional.h"

int source();
void sink(int);

// Exercise visible bodies that write concrete storage while value() reads modeled contents.
namespace std {
template<> class optional<int****> {
  int**** stored;
public:
  explicit optional(int**** const& p) : stored(p) {}
  optional(const optional& other) : stored(other.stored) {}
  optional& operator=(const optional& other) {
    stored = other.stored;
    return *this;
  }
  int****& emplace(int**** const& p) {
    stored = p;
    return stored;
  }
  int****& value();
};
}

void definedOperations(int**** p) {
  ****p = source();
  std::optional<int****> original(p);
  sink(****original.value()); // $ ir
  std::optional<int****> copied(original);
  sink(****copied.value()); // $ ir
  std::optional<int****> assigned(nullptr);
  assigned = original;
  sink(****assigned.value()); // $ ir
}

void definedEmplace(int**** p) {
  std::optional<int****> value(nullptr);
  ****value.emplace(p) = source();
  sink(****value.value()); // $ ir
}
