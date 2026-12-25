void change(int *);

int init(int a) {
  int b = a;
  int c = 1;
  a = b; // BAD
  return a * b * c;
}

int copy(int a, int b) {
  b = a;
  a = b; // BAD
  return a;
}

struct node {
  int *value;
  int other;
};
#define VALUE(n) ((n)->value)

int *field(struct node *p, int *a) {
  p->value = a;
  p->other = 0;
  a = VALUE(p); // BAD
  return a;
}

int changed(int a, int flag) {
  int b = a;
  ++b;
  a = b;
  int c = a;
  a = 0;
  a = c;
  int d = a;
  if (flag)
    d++;
  a = d;
  int e = a;
  change(&e);
  a = e;
  return a;
}

int swap(int a, int b) {
  int tmp = a;
  a = b;
  b = tmp;
  return a + b;
}

int narrow(int a) {
  unsigned char b = a;
  a = b;
  return a;
}

void observable(volatile int a, int b) {
  b = a;
  a = b;
}

int *different(struct node *p, struct node *q, int *a) {
  p->value = a;
  a = q->value;
  p->value = a;
  p = q;
  a = p->value;
  return a;
}
