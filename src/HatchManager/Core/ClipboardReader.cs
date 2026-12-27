using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace HatchManager.Core;

// Finds what AutoCAD's Copy put on the clipboard. It only looks: the clipboard keeps what it has.
internal static class ClipboardReader
{
    // Null when there is nothing from AutoCAD on it.
    public static CopiedFile? Find()
    {
        foreach (var data in AutoCadData())
            if (CopiedFile.Read(data) is { } copied && IsOnThisComputer(copied.Path) && File.Exists(copied.Path))
                return copied;
        return null;
    }

    // A network drive may not answer, and AutoCAD would wait for it.
    private static bool IsOnThisComputer(string path) =>
        new DriveInfo(path.Substring(0, 1)).DriveType is DriveType.Fixed or DriveType.Ram or DriveType.Removable;

    private static List<byte[]> AutoCadData()
    {
        var found = new List<byte[]>();
        // Another program may have it open for a moment.
        for (int tries = 0; !OpenClipboard(IntPtr.Zero); tries++)
        {
            if (tries == 5) throw new InvalidOperationException("Another program is using the clipboard. Try again.");
            Thread.Sleep(20);
        }
        try
        {
            var formats = new Dictionary<string, uint>();
            var name = new StringBuilder(256);
            for (uint format = EnumClipboardFormats(0); format != 0; format = EnumClipboardFormats(format))
                if (GetClipboardFormatNameW(format, name, name.Capacity) > 0) formats[name.ToString()] = format;
            foreach (var wanted in CopiedFile.FormatsIn(formats.Keys))
                if (BytesOf(GetClipboardData(formats[wanted])) is { } data) found.Add(data);
        }
        finally
        {
            CloseClipboard();
        }
        return found;
    }

    private static byte[]? BytesOf(IntPtr memory)
    {
        if (memory == IntPtr.Zero) return null;
        var start = GlobalLock(memory);
        if (start == IntPtr.Zero) return null;
        try
        {
            // The part that matters is a little over 1,000 bytes. Some programs put whole
            // drawings under the same name.
            var data = new byte[(int)Math.Min((ulong)GlobalSize(memory), 4096)];
            Marshal.Copy(start, data, 0, data.Length);
            return data;
        }
        finally
        {
            GlobalUnlock(memory);
        }
    }

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool OpenClipboard(IntPtr owner);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CloseClipboard();

    [DllImport("user32.dll")]
    private static extern uint EnumClipboardFormats(uint after);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClipboardFormatNameW(uint format, StringBuilder name, int max);

    [DllImport("user32.dll")]
    private static extern IntPtr GetClipboardData(uint format);

    [DllImport("kernel32.dll")]
    private static extern IntPtr GlobalLock(IntPtr memory);

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalUnlock(IntPtr memory);

    [DllImport("kernel32.dll")]
    private static extern UIntPtr GlobalSize(IntPtr memory);
}
