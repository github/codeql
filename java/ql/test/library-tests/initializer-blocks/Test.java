class Test {
    static int x = 1;
    static { x++; } // $ staticBlock=0
    int y = 2;
    { y++; } // $ instanceBlock=0
    static int z = 3;
    static { { z++; } } // $ staticBlock=1
    int w = 4;
    { w++; } // $ instanceBlock=1

    void method() { { y++; } }
}
