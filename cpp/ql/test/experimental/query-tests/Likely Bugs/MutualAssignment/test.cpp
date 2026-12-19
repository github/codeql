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
