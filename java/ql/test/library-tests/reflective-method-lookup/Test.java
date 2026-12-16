class Parent {
    public void run(int i) {}
}

class Test extends Parent {
    public void run(String s) {}
    private void check() {}
    private void check(long l) {}
    public void pair(int i, String s) {}
    public void pair(String s, int i) {}
    public <T> void generic(T value) {}

    void lookup(Class<?>[] types, Class<?> type) throws NoSuchMethodException {
        Test.class.getMethod("run", int.class); // $ target=run(int) SPURIOUS: target=run(java.lang.String)
        Test.class.getMethod("run", new Class<?>[]{String.class}); // $ target=run(java.lang.String) SPURIOUS: target=run(int)
        Test.class.getDeclaredMethod("check"); // $ target=check() SPURIOUS: target=check(long)
        Test.class.getDeclaredMethod("check", long.class); // $ target=check(long) SPURIOUS: target=check()
        Test.class.getMethod("pair", int.class, String.class); // $ target=pair(int,java.lang.String) SPURIOUS: target=pair(java.lang.String,int)
        Test.class.getMethod("generic", Object.class); // $ target=generic(java.lang.Object)
        Test.class.getMethod("run", types); // $ target=run(int) target=run(java.lang.String)
        Test.class.getMethod("run", type); // $ target=run(int) target=run(java.lang.String)
    }
}
