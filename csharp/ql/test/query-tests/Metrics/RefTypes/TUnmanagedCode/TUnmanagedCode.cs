using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

public class Wrapped
{
    private int value;
}

public class PInvoke
{
    [DllImport("user32.dll")]
    public static extern int MessageBox(IntPtr hWnd, string text, string caption, int type);
}

public partial class LibraryImport
{
    [LibraryImport("kernel32.dll")]
    public static partial int GetTickCount();
}

public class InternalCall
{
    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern int M();
}

public class GenericInternalCall
{
    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern T MGeneric<T>();
}

public class UnsafeAccessor
{
    [UnsafeAccessor(UnsafeAccessorKind.Field, Name = "value")]
    public static extern ref int UnsafeValueField(Wrapped w);
}

public class NoAttribute
{
    public static extern void M();
}

[ComImport, Guid("00000000-0000-0000-0000-000000000001")]
public class ComObject
{
    public extern void ComMethod();
}
