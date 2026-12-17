using System;

class MethodGroups
{
    static void Accept(Delegate handler) { }

    static void Test()
    {
        Accept(MethodGroups.Qualified); // $ MISSING: methodGroupTarget=Qualified
    }

    static void Qualified() { }
}
