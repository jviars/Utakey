# What the checks on Windows need to find a window, and to move the real mouse.

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct Box { public int Left, Top, Right, Bottom; }
public struct Dot { public int X, Y; }
public static class Desk {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Dot dot);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr window, uint what, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint more, IntPtr with);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    delegate bool Visit(IntPtr window, IntPtr what);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr what);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    // the first window of a program that can be seen
    public static IntPtr Find(uint process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, what) => {
            uint whose;
            GetWindowThreadProcessId(window, out whose);
            if (whose != process || !IsWindowVisible(window)) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
}
"@
[void][Desk]::SetProcessDPIAware()
