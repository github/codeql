void use(int, int);

void bad(int a, int b) {
  b = a;
  a = b; // BAD: a already has this value.
  use(a, b);
}

void good(int a, int b) {
  int tmp = b;
  b = a;
  a = tmp;
  use(a, b);
}
