void take_const_ref_int(const int &);

void test_materialize_temp_int()
{
  take_const_ref_int(42); // $ asExpr=42 asIndirectExpr=42
}

struct A {};

A get();
void take_const_ref(const A &);

void test1(){
  take_const_ref(get()); // $ asExpr="call to get" asIndirectExpr="call to get"
}

void take_ref(A &);

A& get_ref();

void test2() {
  take_ref(get_ref()); // $ asExpr="call to get_ref" asIndirectExpr="call to get_ref"
}

struct S {
  int a;
  int b;
};

void test_aggregate_literal() {
  S s1 = {1, 2}; // $ asExpr=1 asExpr=2 asExpr={...}
  const S s2 = {3, 4}; // $ asExpr=3 asExpr=4 asExpr={...}
  S s3 = (S){5, 6}; // $ asExpr=5 asExpr=6 asExpr={...}
  const S s4 = (S){7, 8}; // $ asExpr=7 asExpr=8 asExpr={...}

  S s5 = {.a = 1, .b = 2}; // $ asExpr=1 asExpr=2 asExpr={...}

  int xs[] = {1, 2, 3}; // $ asExpr=1 asExpr=2 asExpr=3 asExpr={...}
  const int ys[] = {[0] = 4, [1] = 5, [0] = 6}; // $ asExpr=4 asExpr=5 asExpr=6 asExpr={...}
}

void test_postfix_crement(int *p, int q) { // $ asParameter=p asParameter=q parameterNode=p parameterNode=q
  p++; // $ asExpr="... ++" asIndirectExpr="... ++" asExpr=p asIndirectExpr=p
  q++; // $ asExpr="... ++" asExpr=q
  (p++); // $ asExpr="... ++" asIndirectExpr="... ++" asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  (q++); // $ asExpr="... ++" asExpr="q(... ++)"
  (void)(p++); // $ asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  (void)(q++); // $ asExpr="q(... ++)"
  (void)p++; // $ asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  (void)q++; // $ asExpr="q(... ++)"
  int *p1 = p++; // $ asExpr="... ++" asIndirectExpr="... ++" asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  int q1 = q++; // $ asExpr="... ++" asExpr="q(... ++)"
  (int*)(p++); // $ asExpr="... ++" asIndirectExpr="... ++" asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  (int)(q++); // $ asExpr="... ++" asExpr="q(... ++)"
  int *p2 = (int*)(p++); // $ asExpr="... ++" asIndirectExpr="... ++" asExpr="p(... ++)" asIndirectExpr="p(*... ++)"
  int q2 = (int)(q++); // $ asExpr="... ++" asExpr="q(... ++)"
}

struct C {
  C();
};

void test_constructor_calls() {
  C c; // $ asExpr="call to C"
  C *p = new C; // $ asExpr="call to C" asExpr=new asIndirectExpr=new
}

void test_parameters(
  int x, // $ asParameter=x parameterNode=x
  int &r, // $ asParameter=r(*r) parameterNode=r(*r)
  const int &cr, // $ asParameter=cr(*cr) parameterNode=cr(*cr)
  int &&rr, // $ asParameter=rr(*rr) parameterNode=rr(*rr)
  int *p, // $ asParameter=p parameterNode=p
  int *&rp) { // $ asParameter=rp(*rp) parameterNode=rp(*rp)
}

struct NoDestructor {
  void f();
};

NoDestructor get_no_destructor();

struct HasDestructor {
  ~HasDestructor();
  void f();
};

HasDestructor get_has_destructor();

void test_temporaries() {
  get_no_destructor().f(); // $ asExpr="call to get_no_destructor" asIndirectExpr="call to get_no_destructor"
  get_has_destructor().f(); // $ asExpr="call to get_has_destructor" asExpr="reuse of temporary object" asIndirectExpr="reuse of temporary object" SPURIOUS: numberOfNodes="call to get_has_destructor: 2" asExpr="call to get_has_destructor(reuse of temporary object)" asIndirectExpr="call to get_has_destructor(reuse of temporary object)" MISSING: asIndirectExpr="call to get_has_destructor"
  get_has_destructor(); // $ asExpr="call to get_has_destructor(reuse of temporary object)" asExpr="reuse of temporary object" asIndirectExpr="call to get_has_destructor(reuse of temporary object)" asIndirectExpr="reuse of temporary object"
}
