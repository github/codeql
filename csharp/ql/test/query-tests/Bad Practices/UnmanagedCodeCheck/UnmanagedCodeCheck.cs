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
    public static extern int MessageBox(IntPtr hWnd, string text, string caption, int type); // $ Alert

    [LibraryImport("kernel32.dll")]
    public static partial int GetTickCount(); // $ MISSING: Alert

    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern int InternalCall(); // $ Alert

    [MethodImpl(MethodImplOptions.InternalCall)]
    public static extern T InternalCallGeneric<T>(); // $ Alert

    [UnsafeAccessor(UnsafeAccessorKind.Field, Name = "value")]
    public static extern ref int UnsafeValueField(Wrapped w); // $ SPURIOUS: Alert

    public static extern void NoAttribute(); // $ SPURIOUS: Alert

    public static void Managed() { }
}

[ComImport, Guid("00000000-0000-0000-0000-000000000001")]
public class ComObject
{
    public extern void ComMethod(); // $ Alert
}
