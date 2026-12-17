class Test
{
    static void Sink(string label) { }

    static void Check(object value)
    {
        if (value is string { Length: > 1 and < 10 })
            Sink("recursive");

        if (value is int and (> 0 or < -5))
            Sink("conjunction");

        if (value is not (int and > 0))
            Sink("negated conjunction");

        if (value is not (> 10 or < -10))
            Sink("negated disjunction");
    }
}
