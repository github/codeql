public class A {

  public interface Cond {
    boolean cond();
  }

  void test1(int x, Cond c) {
    int i;

    // --- do loops ---

    do {
      if (c.cond())
        continue; // $ Alert // BAD
      if (c.cond())
        break;
    } while (false);

    do {
      if (c.cond())
        continue;
      if (c.cond())
        break;
    } while (true);

    do {
      if (c.cond())
        continue;
      if (c.cond())
        break;
    } while (c.cond());

















    // --- nested loops ---

    do {
      do {
        if (c.cond())
          continue; // $ Alert // BAD
        if (c.cond())
          break;
      } while (false);
      if (c.cond())
        break;
    } while (true);

    do {
      do {
        if (c.cond())
          continue; // GOOD
        if (c.cond())
          break;
      } while (true);
    } while (false);

    do {
      switch (x) {
      case 1:
        // do [1]
        break; // break out of the switch
      default:
        // do [2]
        // break out of the loop entirely, skipping [3]
        continue; // $ Alert // BAD; labelled break is better
      };
      // do [3]
    } while (false);
  }

  void testConstant(boolean flag) {
    final boolean never = false;
    do {
      if (flag)
        continue; // $ MISSING: Alert
    } while (never);

    final boolean always = true;
    do {
      if (flag)
        continue;
      break;
    } while (always);

    boolean again = false;
    do {
      again = !again;
      if (flag)
        continue;
    } while (again);
  }
}
