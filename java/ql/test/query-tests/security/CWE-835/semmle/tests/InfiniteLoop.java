class Test {
    public void bad() {
        for (int i=0; i<10; i++) {
            for (int j=0; i<10; j++) { // $ Alert
                // potentially infinite loop due to test on wrong variable
                if (shouldBreak()) break;
            }
        }
    }
    private boolean shouldBreak() {
        return Math.random() < 0.5;
    }

    void indirectGuard(int x) {
        boolean positive = x > 0;
        if (positive) {
            while (x > 0) { // $ Alert
                if (shouldBreak()) break;
            }
        }
        if (!positive) {
            while (x > 0) {
                if (shouldBreak()) break;
            }
        }
    }
}
