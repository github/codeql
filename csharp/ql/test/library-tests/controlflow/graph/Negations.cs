class Negations
{
    static void Sink(string label) { }

    static void Double(object value)
    {
        if (value is not (not (var _)))
            Sink("double-match");
        else
            Sink("double-non-match");
        Sink("double-after");
    }

    static void DoubleDiscard(object value)
    {
        if (value is not (not (_)))
            Sink("double-discard-match");
        else
            Sink("double-discard-non-match");
        Sink("double-discard-after");
    }

    static void Quadruple(object value)
    {
        if (value is not (not (not (not (var _)))))
            Sink("quadruple-match");
        else
            Sink("quadruple-non-match");
        Sink("quadruple-after");
    }

    static void DoubleRefutable(object value)
    {
        if (value is not (not (int)))
            Sink("refutable-match");
        else
            Sink("refutable-non-match");
        Sink("refutable-after");
    }

    static void DoubleDisjunction(object value)
    {
        if (value is not (not (int or string)))
            Sink("disjunction-match");
        else
            Sink("disjunction-non-match");
        Sink("disjunction-after");
    }
}
