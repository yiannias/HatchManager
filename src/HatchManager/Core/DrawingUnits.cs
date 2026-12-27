using System.Globalization;

namespace HatchManager.Core;

// The size of a drawing's unit. Pure on purpose: the caller reads AutoCAD's INSUNITS and
// MEASUREMENT values and passes them in as numbers.
public static class DrawingUnits
{
    // Which unit the window shows sizes in, and the millimetres in one drawing unit.
    // A drawing with no usable INSUNITS falls back to MEASUREMENT: inches for an imperial
    // drawing, millimetres for a metric one.
    public static (string DisplayUnit, double MmPerUnit) From(int insunits, int measurement) =>
        insunits switch
        {
            1 => (Protocol.InchesUnit, 25.4),                      // inches
            2 => (Protocol.InchesUnit, 304.8),                     // feet
            3 => (Protocol.InchesUnit, 1609344.0),                 // miles
            4 => (Protocol.MillimetersUnit, 1.0),                  // millimetres
            5 => (Protocol.MillimetersUnit, 10.0),                 // centimetres
            6 => (Protocol.MillimetersUnit, 1000.0),               // metres
            7 => (Protocol.MillimetersUnit, 1000000.0),            // kilometres
            9 => (Protocol.InchesUnit, 0.0254),                    // mils
            10 => (Protocol.InchesUnit, 914.4),                    // yards
            14 => (Protocol.MillimetersUnit, 100.0),               // decimetres
            21 => (Protocol.InchesUnit, 1200000.0 / 3937.0),       // US survey feet
            _ => measurement == 1
                ? (Protocol.MillimetersUnit, 1.0)
                : (Protocol.InchesUnit, 25.4),
        };

    // The units as one line of text, for the active-drawing tracker to keep.
    public static string ToText((string DisplayUnit, double MmPerUnit) units) =>
        $"{units.DisplayUnit}|{units.MmPerUnit.ToString("R", CultureInfo.InvariantCulture)}";

    // The same line, with the look of model space after it (see ModelBackground).
    public static string WithLook(string unitsText, ModelLook look) => string.Join("|",
        unitsText, look.Background,
        look.Cursor?.Size.ToString(CultureInfo.InvariantCulture),
        look.Cursor?.PickBox.ToString(CultureInfo.InvariantCulture),
        look.Cursor?.Color,
        look.Selection?.Window,
        look.Selection?.Crossing,
        look.Selection?.Opacity.ToString(CultureInfo.InvariantCulture),
        look.Cursor is { Tint: true } ? "tint" : null,
        look.Title?.Active,
        look.Title?.Inactive);

    public static ModelLook LookOf(string text)
    {
        var parts = text.Split('|');
        if (parts.Length is not (6 or 9 or 10 or 12)) return new ModelLook(null, null, null);
        var known = int.TryParse(parts[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out var size)
            & int.TryParse(parts[4], NumberStyles.Integer, CultureInfo.InvariantCulture, out var pickBox);
        var selection = parts.Length >= 9
            && int.TryParse(parts[8], NumberStyles.Integer, CultureInfo.InvariantCulture, out var opacity)
                ? new SelectionLook(Named(parts[6]), Named(parts[7]), opacity)
                : null;
        return new ModelLook(Named(parts[2]), known ? new CursorLook(size, pickBox, Named(parts[5]), parts.Length >= 10 && parts[9] == "tint") : null,
            selection,
            parts.Length == 12 && Named(parts[10]) is { } active && Named(parts[11]) is { } inactive
                ? new TitleLook(active, inactive)
                : null);
    }

    private static string? Named(string part) => part.Length == 0 ? null : part;

    // Reads ToText's line back, or null when the text is something else.
    public static (string DisplayUnit, double MmPerUnit)? FromText(string text)
    {
        var parts = text.Split('|');
        return parts.Length is 2 or 6 or 9 or 10 or 12
            && double.TryParse(parts[1], NumberStyles.Float, CultureInfo.InvariantCulture, out double mm)
            ? (parts[0], mm)
            : null;
    }
}
