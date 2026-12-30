using System.Runtime.InteropServices;

// Simplified stand-in for the implementation generated for a LibraryImport method.
public partial class LibraryImport
{
    public static partial int GetTickCount()
    {
        return __PInvoke();

        [DllImport("kernel32.dll", EntryPoint = "GetTickCount")]
        static extern int __PInvoke();
    }
}
