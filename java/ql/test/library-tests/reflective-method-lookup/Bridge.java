class Super<T> {
    public void used(T value) {}
}

class Sub extends Super<String> {
    @Override public void used(String value) {}
    public void used(Integer value) {}

    void lookup() throws NoSuchMethodException {
        Sub.class.getMethod("used", Object.class); // $ MISSING: target=used(java.lang.String)
        Sub.class.getDeclaredMethod("used", Object.class); // $ MISSING: target=used(java.lang.String)
        Sub.class.getMethod("used", String.class); // $ target=used(java.lang.String)
        Sub.class.getMethod("used", Integer.class); // $ target=used(java.lang.Integer)
        Sub.class.getMethod("used", Number.class);
    }
}
