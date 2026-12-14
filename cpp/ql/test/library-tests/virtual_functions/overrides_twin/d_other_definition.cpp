// A different `Unrelated` that does not derive from `OtherBase`.
struct Unrelated {
  void g();
};

void Unrelated::g() {} // no override
