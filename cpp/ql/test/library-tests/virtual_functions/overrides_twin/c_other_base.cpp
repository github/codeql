// An unrelated class with the same name as `Unrelated` in `d_other_definition.cpp`.
// Its declaration-only `g` shares a mangled name with that definition.
struct OtherBase {
  virtual void g();
};

struct Unrelated : OtherBase {
  void g() override;
};
