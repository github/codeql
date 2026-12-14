namespace ns {
struct Res {};

struct Base {
  virtual void set(ns::Res) = 0;
  virtual void set(int) = 0;
};

struct Derived : Base {
  void set(ns::Res) override;
};
} // namespace ns
