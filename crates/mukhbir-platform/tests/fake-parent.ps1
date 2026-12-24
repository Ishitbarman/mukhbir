# Starts PING.EXE and names Explorer, or another program, as its parent. Windows allows this, and
# some malware uses it to hide where it came from. This only pings this computer.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class FakeParent {
    [StructLayout(LayoutKind.Sequential)] struct Info { public int cb; public IntPtr a, b, c; public int d, e, f, g, h, i, j, k; public short l, m; public IntPtr n, o, p, q; public IntPtr list; }
    [StructLayout(LayoutKind.Sequential)] struct Made { public IntPtr process, thread; public int pid, tid; }
    [DllImport("kernel32", SetLastError = true)] static extern IntPtr OpenProcess(int access, bool inherit, int pid);
    [DllImport("kernel32", SetLastError = true)] static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
    [DllImport("kernel32", SetLastError = true)] static extern bool UpdateProcThreadAttribute(IntPtr list, int flags, IntPtr what, IntPtr value, IntPtr size, IntPtr a, IntPtr b);
    [DllImport("kernel32", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, string line, IntPtr a, IntPtr b, bool inherit, int flags, IntPtr env, string folder, ref Info info, out Made made);
    public static int Start(int parent, string line) {
        IntPtr size = IntPtr.Zero;
        InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
        IntPtr list = Marshal.AllocHGlobal(size);
        IntPtr handle = Marshal.AllocHGlobal(IntPtr.Size);
        Marshal.WriteIntPtr(handle, OpenProcess(0x80, false, parent));
        InitializeProcThreadAttributeList(list, 1, 0, ref size);
        UpdateProcThreadAttribute(list, 0, (IntPtr)0x20000, handle, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero);
        var info = new Info(); info.cb = Marshal.SizeOf(typeof(Info)); info.list = list;
        Made made;
        if (!CreateProcessW(null, line, IntPtr.Zero, IntPtr.Zero, false, 0x08080000, IntPtr.Zero, null, ref info, out made)) throw new Exception("error " + Marshal.GetLastWin32Error());
        return made.pid;
    }
}
'@
# Any other program of the same user will do. This one is started for the purpose.
$other = Start-Process "$env:windir\System32\PING.EXE" -ArgumentList '-n 20 127.0.0.1' -WindowStyle Hidden -PassThru
[void][FakeParent]::Start($other.Id, "$env:windir\System32\PING.EXE -n 2 127.0.0.1")
Start-Sleep 1
