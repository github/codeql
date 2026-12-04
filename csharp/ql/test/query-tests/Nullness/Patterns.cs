class PatternNullGuards
{
    const string NullConstant = null;
    const string NullText = "null";

    static void Observe(string label, object value) { }
    static void ObserveNumber(string label, int? value) { }
    static string ObserveResult(string label, object value) => label;

    static void Check(object value)
    {
        if (value is string or int)
            Observe("either type", value); // non-null
        else
            Observe("neither type", value); // may be null

        if (value is null or string)
            Observe("null or string", value); // may be null
        else
            Observe("neither null nor string", value); // non-null

        if (value is string or null)
            Observe("string or null", value); // may be null

        if (value is (null or string) or int)
            Observe("nested null alternative", value); // may be null

        if (value is string or _)
            Observe("type or discard", value); // may be null

        if (value is string or var _)
            Observe("type or var discard", value); // may be null

        if (value is var captured)
            Observe("var pattern", captured); // may be null

        if (value is (not string and var _) or int)
            Observe("negated type or var discard", value); // may be null

        if (value is (not (string or int) and var _) or string)
            Observe("nested negation and var", value); // may be null

        if (value is (string and { Length: > 0 }) or (int and > 0))
            Observe("nested conjunctions", value); // non-null

        if (value is (not null and not string) or string)
            Observe("nested negation", value); // non-null

        if (value is not (string or int))
            Observe("negated disjunction", value); // may be null
        else
            Observe("negated disjunction false", value); // non-null

        if (value is NullConstant or int)
            Observe("null constant alternative", value); // may be null

        if (value is NullConstant)
            Observe("null constant", value); // may be null

        if (value is NullText)
            Observe("string null text constant", value); // non-null

        if (value is NullText or int)
            Observe("string null text or integer", value); // non-null

        if (value is default(string) or int)
            Observe("default null alternative", value); // may be null

        if (value is default(string))
            Observe("default null", value); // may be null

        if (value is not (not NullConstant or string))
            Observe("nested null constant", value); // may be null

        if (value is not (not default(string) or string))
            Observe("nested default null", value); // may be null

        if (value is (not NullText and int) or string)
            Observe("constant in conjunction", value); // non-null

        switch (value)
        {
            case string or int:
                Observe("switch case", value); // non-null
                break;
            case null:
                Observe("switch null", value); // may be null
                break;
        }

        _ = value switch
        {
            string or int => ObserveResult("switch expression", value), // non-null
            null => ObserveResult("switch expression null", value), // may be null
            _ => ""
        };
    }

    static void CheckNumber(int? value)
    {
        if (value is < 0 or > 0)
            ObserveNumber("nullable relational", value); // non-null
    }

    static void CheckNullMatchingSwitch(object value)
    {
        switch (value)
        {
            case string or var _:
                Observe("switch var discard", value); // may be null
                break;
        }

        _ = value switch
        {
            null or string => ObserveResult("switch null alternative", value), // may be null
            _ => ""
        };
    }

    static void TakeObject(object value) { }
    static void TakeNullable(int? value) { }
    static void TakeInt(int value) { }

    static void DefaultValues()
    {
        TakeObject(default(string)); // null
        TakeNullable(default(int?)); // null
        TakeInt(default(int)); // non-null
    }

    static void Dereference(object value)
    {
        if (value is string or int)
            value.ToString(); // non-null

        if (value is null or int)
            value.ToString(); // $ Alert[cs/dereferenced-value-may-be-null]
    }

    static void DereferenceDiscard(object value)
    {
        if (value is string or var _)
            value.ToString(); // $ MISSING: Alert[cs/dereferenced-value-may-be-null]
    }

    static void DereferenceNullConstant(object value)
    {
        if (value is not (not NullConstant or string))
            value.ToString(); // $ MISSING: Alert[cs/dereferenced-value-may-be-null]
    }

    static void CallDereference()
    {
        Dereference(null); // $ Source[cs/dereferenced-value-may-be-null]
    }

    static void CallDereferenceDiscard()
    {
        DereferenceDiscard(null); // $ Source[cs/dereferenced-value-may-be-null]
    }

    static void CallDereferenceNullConstant()
    {
        DereferenceNullConstant(null); // $ Source[cs/dereferenced-value-may-be-null]
    }
}
