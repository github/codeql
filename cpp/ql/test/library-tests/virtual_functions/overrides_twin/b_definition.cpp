// The out-of-line definition spells the parameter type without `ns::`.
#include "derived.h"
void ns::Derived::set(Res) {} // $ MISSING: overrides=ns::Base::set(Res)
