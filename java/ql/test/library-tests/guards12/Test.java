class Test {
  void foo(String s, boolean unknown) {
    int x = switch(s) {
      case "a", "b" -> 1;
      case "c" -> 2;
      case "d" -> 2;
      default -> 3;
    };
    switch (s) {
      case "a", "b" -> { }
      case "c" -> { }
      case "d" -> { }
      default -> { }
    }
    int len = s.length();
    switch (s) {
      case String _ when len == 4 -> { }
      case "e" -> { }
      default -> { }
    }
    switch (unknown ? s : s.toLowerCase()) {
      case "f" -> { }
      case String s2 when len == 4 -> { }
      case "g" -> { }
      default -> { }
    }
    switch (s) {
      case "h":
      case String _ when len == 4:
      case "i":
        String target = "Shouldn't be controlled by any of those tests";
        break;
      default:
        break;
    }
  }

  record R(String value) {}

  void matched(Object value) {}
  void unmatched(Object value) {}
  void caseNull(Object value) {}
  void caseString(Object value) {}
  void caseRecord(Object value) {}

  void patternChecks(Object value) {
    if (value instanceof String s) {
      matched(value);
    } else {
      unmatched(value);
    }
    switch (value) {
      case null -> caseNull(value);
      case String s -> caseString(value);
      case R(String s) -> caseRecord(value);
      default -> unmatched(value);
    }
    if (value instanceof R(String s)) {
      matchedRecord(value);
    } else {
      unmatched(value);
    }
  }

  void matchedRecord(Object value) {}

  void patternChecksWithoutNullCase(Object value) {
    if (value instanceof R(String s)) {
      matchedRecord(value);
    } else {
      unmatched(value);
    }
    switch (value) {
      case String s -> caseString(value);
      case R(String s) -> caseRecord(value);
      default -> unmatched(value);
    }
  }

  record S(Object value) {}

  void refutableRecordPattern(Object value) {
    if (value instanceof S(String s)) {
      matchedRecord(value);
    } else {
      unmatched(value);
    }
  }
}
