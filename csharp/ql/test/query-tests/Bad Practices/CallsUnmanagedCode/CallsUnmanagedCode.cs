using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

public class Wrapped
{
    private int value;
}

public partial class Interop
{
    [DllImport("user32.dll")]
    public static extern int MessageBox(IntPtr hWnd, string text, string caption, int type);

    [LibraryImport("kernel32.dll")]
    public static partial int GetTickCount();

    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern int InternalCall();

    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern T InternalCallGeneric<T>();

    [UnsafeAccessor(UnsafeAccessorKind.Field, Name = "value")]
    public static extern ref int UnsafeValueField(Wrapped w);

    public static extern void NoAttribute();

    public static void Managed() { }
}

[ComImport, Guid("00000000-0000-0000-0000-000000000001")]
public class ComObject
{
    public extern void ComMethod();
}

public class Test
{
    public void M(Wrapped w, ComObject c)
    {
        Interop.MessageBox(IntPtr.Zero, "text", "caption", 0); // $ Alert
        Interop.GetTickCount(); // $ MISSING: Alert
        Interop.InternalCall(); // $ Alert
        Interop.InternalCallGeneric<int>(); // $ Alert
        Interop.UnsafeValueField(w); // $ SPURIOUS: Alert
        Interop.NoAttribute(); // $ SPURIOUS: Alert
        Interop.Managed();
        c.ComMethod(); // $ Alert
    }
}
