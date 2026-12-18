using System;

class MethodGroups
{
    static void Accept(Delegate handler) { }

    static void Test()
    {
        Accept(MethodGroups.Qualified); // $ methodGroupTarget=Qualified
        Accept(Local); // $ methodGroupTarget=Local

        static void Local() { }
    }

    static void Qualified() { }
}
