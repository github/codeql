class Test {
	{
		// OK: calls PrintStream.println(char[])
		System.out.println(new char[] { 'H', 'i' });
		// NOT OK: calls PrintStream.println(Object)
		System.out.println(new byte[0]); // $ Alert
	}

	void append(String s, int[] xs, int n) {
		s = s + xs; // $ Alert
		s += xs; // $ MISSING: Alert
		s += java.util.Arrays.toString(xs);
		s += xs[0];
		n += xs.length;
	}
}
