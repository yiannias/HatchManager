using Application = Autodesk.AutoCAD.ApplicationServices.Application;
using Autodesk.AutoCAD.Colors;
using Autodesk.AutoCAD.DatabaseServices;
using Autodesk.Windows.Themes;
using Microsoft.Win32;

namespace HatchManager.Core;

// The background color of AutoCAD's model space, which the window draws patterns on, and
// AutoCAD's own cursor, which it draws with. Only Current touches AutoCAD, and it never throws.
public static class ModelBackground
{
    private static DateTime _readAt = DateTime.MinValue;
    private static ModelLook _look = new(null, null, null, null);

    // Must run on AutoCAD's thread. It is asked for after every command, so AutoCAD's own
    // answer is kept for a moment.
    public static ModelLook Current()
    {
        var now = DateTime.UtcNow;
        if (now - _readAt < TimeSpan.FromSeconds(2)) return _look;
        _readAt = now;
        // What cannot be read is null, and the window then uses its own.
        dynamic? preferences = Read<object>(() => Application.Preferences);
        _look = new ModelLook(
            Read<string>(() => FromOleColor(Convert.ToUInt32(preferences!.Display.GraphicsWinModelBackgrndColor))),
            Read<CursorLook>(() => new CursorLook(
                Convert.ToInt32(preferences!.Display.CursorSize),
                Convert.ToInt32(preferences!.Selection.PickBoxSize),
                Read<string>(() => FromOleColor(Convert.ToUInt32(preferences!.Display.ModelCrosshairColor))),
                Read<object>(TintSwitch) is 1)),
            Read<SelectionLook>(() =>
            {
                var window = Convert.ToInt32(Application.GetSystemVariable("WINDOWAREACOLOR"));
                var crossing = Convert.ToInt32(Application.GetSystemVariable("CROSSINGAREACOLOR"));
                var opacity = Convert.ToInt32(Application.GetSystemVariable("SELECTIONAREAOPACITY"));
                var fill = Convert.ToInt32(Application.GetSystemVariable("SELECTIONAREA"));
                return new SelectionLook(Aci(window), Aci(crossing), fill == 0 ? 0 : opacity);
            }),
            // The two colors AutoCAD's own title bar has.
            Read<TitleLook>(() =>
            {
                var theme = ThemeManager.PaletteSettings.CurrentTheme;
                return new TitleLook(Hex(theme.ApplicationFrameCaptionActiveGradientTopColor),
                    Hex(theme.ApplicationFrameCaptionInactiveGradientTopColor));
            }));
        return _look;
    }

    // "Tint for X, Y, Z axis" in AutoCAD's colors. Only the profile's registry key has it.
    private static object? TintSwitch()
    {
        var product = HostApplicationServices.Current.UserRegistryProductRootKey;
        var profile = Application.GetSystemVariable("CPROFILE");
        using var key = Registry.CurrentUser.OpenSubKey($@"{product}\Profiles\{profile}\Drawing Window");
        return key?.GetValue("Model Xhair use tint");
    }

    private static string? Aci(int index)
    {
        if (index is < 1 or > 255) return null;
        var color = Color.FromColorIndex(ColorMethod.ByAci, (short)index).ColorValue;
        return $"#{color.R:X2}{color.G:X2}{color.B:X2}";
    }

    private static string Hex(System.Windows.Media.Color color) => $"#{color.R:X2}{color.G:X2}{color.B:X2}";

    private static T? Read<T>(Func<T?> read) where T : class
    {
        try { return read(); }
        catch (Exception) { return null; }
    }

    // Windows keeps a color as 0x00BBGGRR. With the high bit set, the number names one of
    // Windows' own colors instead, and says nothing about how it looks.
    public static string? FromOleColor(uint color) =>
        color > 0xFFFFFF ? null : $"#{color & 0xFF:X2}{(color >> 8) & 0xFF:X2}{(color >> 16) & 0xFF:X2}";
}

// How AutoCAD's model space looks: its background as "#RRGGBB", its cursor, its
// selection rectangles, and AutoCAD's title bar.
public sealed record ModelLook(string? Background, CursorLook? Cursor, SelectionLook? Selection,
    TitleLook? Title = null);

// The title bar's color while AutoCAD is the window in use, and while it is not.
public sealed record TitleLook(string Active, string Inactive);

// CURSORSIZE, in percent of the screen, PICKBOX, in pixels, and the crosshair's color. With Tint,
// AutoCAD draws the level line reddish and the upright one greenish.
public sealed record CursorLook(int Size, int PickBox, string? Color, bool Tint = false);

// The colors of a window and of a crossing, and how strong their fill is, in percent. 0 is no fill.
public sealed record SelectionLook(string? Window, string? Crossing, int Opacity);
