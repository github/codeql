int reference(int a) {
  int &alias = a;
  int b = a;
  alias = 42;
  a = b;
  return a;
}

int cast(int a) {
  int b = (unsigned char)a;
  a = b;
  int c = a;
  a = static_cast<short>(c);
  return a;
}

struct S { int x; };

int device(volatile S *p, int a) {
  p->x = a;
  a = p->x;
  return a;
}

int indirect(int a) {
  int *p = &a;
  int b = a;
  *p = 0;
  a = b;
  return a;
}

int volatilePointerRef(volatile S *&p, int a) {
  p->x = a;
  a = p->x;
  return a;
}

int redirected(S *q, S *other, int a) {
  S *&p = q;
  p->x = a;
  q = other;
  a = p->x;
  return a;
}

struct R { int &r; };

int referenceField(int a) {
  R obj{a};
  R *p = &obj;
  int b = a;
  p->r = 42;
  a = b;
  return a;
}

void consume(int, int);

int argumentOrder(int a) {
  int b = a;
  consume(a = b, b = 42);
  return a;
}

int ordinaryPointer(S *p, int a) {
  p->x = a;
  a = p->x; // BAD
  return a;
}
