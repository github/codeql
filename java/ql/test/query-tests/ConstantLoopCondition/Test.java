class Test {
  record Inner(String value) {}
  record Outer(Inner inner) {}

  void plainInstanceOf(Object value) {
    while (true) {
      if (value instanceof String) break; // $ Alert
    }
  }

  void bindingInstanceOf(Object value) {
    while (true) {
      if (value instanceof String text) break; // $ Alert
    }
  }

  void negatedInstanceOf(Object value) {
    while (true) {
      if (!(value instanceof String text)) break; // $ Alert
    }
  }

  void nestedInstanceOf(Object value) {
    while (true) {
      if (value instanceof Outer(Inner(String text))) break; // $ Alert
    }
  }

  void negatedNestedInstanceOf(Object value) {
    while (true) {
      if (!(value instanceof Outer(Inner(String text)))) break; // $ Alert
    }
  }

  void arrayInstanceOf(Object value) {
    while (true) {
      if (value instanceof String[]) break; // $ Alert
    }
  }

  void changingInstanceOf(Object value) {
    while (true) {
      if (value instanceof String) break; // OK: the value changes in the loop
      value = new Object();
    }
  }

  void multipleExits(Object value, boolean flag) {
    while (true) {
      if (value instanceof String) break; // OK: another exit is not guarded by this condition
      if (flag) break;
    }
  }

  void alternativeExit(Object value, boolean flag) {
    while (true) {
      if (value instanceof String || flag) break; // OK: either condition can lead to the exit
      flag = !flag;
    }
  }
}
