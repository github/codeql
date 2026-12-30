#include "optional.h"
int source();
void sink(int);
struct Payload { int member; };

template<template<class> class O> void operations() {
  O<int> value(source());
  sink(value.value()); // $ ir
  sink(*value); // $ ir
  O<int> written(0);
  *written = source();
  sink(written.value()); // $ ir
  const O<int>& ref = value;
  sink(*ref); // $ ir
  sink(ref.value()); // $ ir
  O<int> copied(static_cast<const O<int>&>(value));
  sink(*copied); // $ ir
  O<int> moved(static_cast<O<int>&&>(copied));
  sink(*moved); // $ ir
  O<int> assigned;
  assigned = moved;
  sink(*assigned); // $ ir
  O<int> moveAssigned;
  moveAssigned = static_cast<O<int>&&>(assigned);
  sink(*moveAssigned); // $ ir
  O<int> scalar;
  scalar = source();
  sink(*scalar); // $ ir
  scalar.reset();
  sink(scalar.has_value());
  O<int> clean;
  clean = 0;
  sink(*clean);
  Payload payload = {source()};
  O<Payload> object(payload);
  sink(object->member); // $ ir
  const O<Payload>& constObject = object;
  sink(constObject->member); // $ ir
  O<Payload> writtenObject(Payload{0});
  writtenObject->member = source();
  sink((*writtenObject).member); // $ ir
  int integer = source();
  int *ptr = &integer;
  O<int*> pointer(ptr);
  sink(**pointer); // $ ir
}
void all() { operations<std::optional>(); operations<bsl::optional>(); }

void scalarEmplacement() {
  std::optional<int> a;
  sink(a.emplace(source())); // $ ir
  sink(*a); // $ ir
  bsl::optional<int> b;
  sink(b.emplace(source())); // $ ir
  sink(*b); // $ ir
}

int **storage();

template<template<class> class O> void nestedWrites() {
  O<int**> a{storage()};
  **a.value() = source();
  sink(***a); // $ ir
  O<int**> b{storage()};
  ***b = source();
  sink(***b.operator->()); // $ ir
  O<int**> c{storage()};
  ***c.operator->() = source();
  sink(**c.value()); // $ ir
}

struct Base {};
struct Derived : Base {};
enum Count { zero, one };
Derived *source(Derived);
Count source(Count);
void sink(Base *);

template<template<class> class O> void scalarConversions() {
  O<Base*> base(source(Derived{}));
  sink(base.value()); // $ ir
  O<bool> flag;
  flag = source(Derived{});
  sink(*flag); // $ ir
  O<int> count;
  sink(count.emplace(source(zero))); // $ ir
  sink(*count); // $ ir
}

void regressions() {
  nestedWrites<std::optional>();
  nestedWrites<bsl::optional>();
  scalarConversions<std::optional>();
  scalarConversions<bsl::optional>();
}

void writesThroughEmplace() {
  std::optional<int> a;
  a.emplace(0) = source();
  sink(*a); // $ ir

  bsl::optional<int> b;
  b.emplace(0) = source();
  sink(b.value()); // $ ir

  std::optional<int**> pointers;
  **pointers.emplace(storage()) = source();
  sink(**pointers.value()); // $ ir
}

void writeThroughSavedEmplaceReference() {
  std::optional<int> value;
  int& stored = value.emplace(0);
  stored = source();
  sink(*value); // $ MISSING: ir
}
