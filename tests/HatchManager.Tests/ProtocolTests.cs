#nullable enable
using AcadBridge;
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

public class ProtocolTests
{
    [Fact]
    public void Events_matches_the_rust_wire_shape()
    {
        var page = new FeedPage(5, false, new[]
        {
            new FeedEvent(5, "DrawingActivated", new { drawing_id = "doc-1", display_name = "A.dwg" }),
        });
        Assert.Equal(
            "{\"type\":\"Events\",\"payload\":{\"head\":5,\"reset\":false,\"events\":[{\"seq\":5,\"type\":\"DrawingActivated\",\"payload\":{\"drawing_id\":\"doc-1\",\"display_name\":\"A.dwg\"}}]}}",
            Protocol.Events(page));
    }

    [Fact]
    public void Events_with_a_reset_and_no_events_sends_an_empty_list()
    {
        Assert.Equal(
            "{\"type\":\"Events\",\"payload\":{\"head\":9,\"reset\":true,\"events\":[]}}",
            Protocol.Events(new FeedPage(9, true, Array.Empty<FeedEvent>())));
    }

    [Fact]
    public void ActiveDrawing_matches_the_rust_wire_shape()
    {
        var json = Protocol.ActiveDrawing(new DrawingInfo("doc-1", "A.dwg", Protocol.MillimetersUnit, 1000,
            new ModelLook("#212830", new CursorLook(24, 5, "#7FFFBF", true),
                new SelectionLook("#112233", "#445566", 25), new TitleLook("#222933", "#454F61"))));
        Assert.Equal(
            "{\"type\":\"ActiveDrawing\",\"payload\":{\"drawing_id\":\"doc-1\",\"drawing_name\":\"A.dwg\",\"unit\":\"Millimeters\",\"mm_per_unit\":1000,\"background\":\"#212830\",\"cursor\":{\"size\":24,\"pick_box\":5,\"color\":\"#7FFFBF\",\"tint\":true},\"selection\":{\"window\":\"#112233\",\"crossing\":\"#445566\",\"opacity\":25},\"title\":{\"active\":\"#222933\",\"inactive\":\"#454F61\"}}}",
            json);
    }

    [Fact]
    public void ActiveDrawing_without_a_drawing_sends_a_null_payload()
    {
        Assert.Equal("{\"type\":\"ActiveDrawing\",\"payload\":null}", Protocol.ActiveDrawing(null));
    }

    [Fact]
    public void Error_has_the_same_shape_as_the_kits()
    {
        Assert.Equal("{\"type\":\"Error\",\"payload\":\"no\"}", Protocol.Error("no"));
    }

    [Fact]
    public void Pong_is_a_bare_tag()
    {
        Assert.Equal("{\"type\":\"Pong\"}", Protocol.Pong());
    }

    [Fact]
    public void Pipe_name_is_the_one_the_window_is_told()
    {
        Assert.Equal("HatchManager_IPC", Protocol.PipeName);
    }

    [Fact]
    public void Drawing_target_matches_when_the_ids_are_equal()
    {
        Assert.Null(Protocol.CheckDrawingTarget("doc-1", "doc-1", "A.dwg"));
    }

    [Fact]
    public void Drawing_target_names_the_requested_drawing_when_it_is_open()
    {
        Assert.Equal(
            "AutoCAD is working on a different drawing than the Hatch Manager window. Switch to B.dwg in AutoCAD and try again.",
            Protocol.CheckDrawingTarget("doc-2", "doc-1", "B.dwg"));
    }

    [Fact]
    public void Drawing_target_falls_back_to_the_window_when_the_drawing_is_closed()
    {
        Assert.Equal(
            "AutoCAD is working on a different drawing than the Hatch Manager window. Switch to the drawing shown in the Hatch Manager window in AutoCAD and try again.",
            Protocol.CheckDrawingTarget("doc-2", "doc-1", null));
    }

    [Fact]
    public void Drawing_target_refuses_when_no_drawing_is_active()
    {
        Assert.NotNull(Protocol.CheckDrawingTarget(null, "doc-1", "A.dwg"));
    }

    [Fact]
    public void Drawing_target_refuses_an_empty_request_id_even_with_no_active_drawing()
    {
        Assert.NotNull(Protocol.CheckDrawingTarget(null, "", null));
        Assert.NotNull(Protocol.CheckDrawingTarget("", "", null));
    }

    [Fact]
    public void A_refused_drawing_is_an_error_the_window_can_read()
    {
        Assert.Null(Protocol.RefuseDrawing("doc-1", "doc-1", "A.dwg"));
        Assert.Equal(
            "{\"type\":\"Error\",\"payload\":\"No drawing is open in AutoCAD. Open one and try again.\"}",
            Protocol.RefuseDrawing(null, "doc-1", null));
        Assert.Equal(
            Protocol.Error(Protocol.CheckDrawingTarget("doc-2", "doc-1", "B.dwg")!),
            Protocol.RefuseDrawing("doc-2", "doc-1", "B.dwg"));
    }

    [Fact]
    public void DrawingPatterns_matches_the_rust_wire_shape()
    {
        var groups = new GroupResult(
            new[]
            {
                new PatternUse("ANSI31", 2, PatternKind.Predefined, false,
                    new[] { new SampleKey(1.0, 0.0, 7) }),
            },
            1);
        Assert.Equal(
            "{\"type\":\"DrawingPatterns\",\"payload\":{\"drawing_id\":\"doc-1\","
            + "\"patterns\":[{\"name\":\"ANSI31\",\"count\":2,\"kind\":\"Predefined\",\"solid\":false}],"
            + "\"gradients_skipped\":1}}",
            Protocol.DrawingPatterns("doc-1", groups));
    }

    [Fact]
    public void Definitions_matches_the_rust_wire_shape_and_zeroes_non_finite_numbers()
    {
        var defs = new[]
        {
            new PatternDefinitions("ANSI31", new[]
            {
                new RawSample(2.0, 0.0, new[]
                {
                    new RawLine(45.0, 0.5, double.NaN, 0.0, 0.25, new[] { 0.125, -0.0625 }),
                }),
            }),
        };
        Assert.Equal(
            "{\"type\":\"Definitions\",\"payload\":[{\"name\":\"ANSI31\",\"samples\":["
            + "{\"scale\":2,\"angle_deg\":0,\"lines\":[{\"angle_deg\":45,\"base\":[0.5,0],"
            + "\"offset\":[0,0.25],\"dashes\":[0.125,-0.0625]}]}]}]}",
            Protocol.Definitions(defs));
    }

    // The window sends back a sample in the shape Definitions gave it.
    [Fact]
    public void An_apply_reads_the_sample_it_started_from()
    {
        static RawSample? Read(string payload) => Protocol.ReadFrom(System.Text.Json.JsonDocument.Parse(payload).RootElement);
        var sample = Read("{\"read_from\":{\"scale\":2,\"angle_deg\":30,\"lines\":[{\"angle_deg\":45,"
            + "\"base\":[0.5,1],\"offset\":[0,0.25],\"dashes\":[0.125,-0.0625]}]}}")!;
        Assert.Equal((2.0, 30.0), (sample.Scale, sample.AngleDeg));
        var line = Assert.Single(sample.Lines);
        Assert.Equal((45.0, 0.5, 1.0, 0.0, 0.25), (line.AngleDeg, line.BaseX, line.BaseY, line.OffsetX, line.OffsetY));
        Assert.Equal(new[] { 0.125, -0.0625 }, line.Dashes);

        Assert.Null(Read("{}"));
        Assert.Null(Read("{\"read_from\":null}"));
        Assert.Null(Read("{\"read_from\":{\"scale\":0,\"angle_deg\":0,\"lines\":[]}}"));
    }

    [Fact]
    public void Library_and_import_messages_match_the_rust_wire_shape()
    {
        Assert.Equal("{\"type\":\"Library\",\"payload\":[{\"name\":\"BRICK\",\"pat_text\":\"*BRICK\"}]}",
            Protocol.Library(new[] { ("BRICK", "*BRICK") }));
        Assert.Equal("{\"type\":\"Imported\",\"payload\":{\"saved\":[\"A\"],\"refused\":[{\"name\":\"B\",\"reason\":\"why\"}]}}",
            Protocol.Imported(new ImportResult(new[] { "A" }, new[] { ("B", "why") })));
        var items = Protocol.ImportItems(System.Text.Json.JsonDocument.Parse(
            "{\"patterns\":[{\"name\":\"A\",\"pat_text\":\"*A\",\"expected_library_text\":null},"
            + "{\"name\":\"B\",\"pat_text\":\"*B\",\"expected_library_text\":\"*B, old\"}]}").RootElement);
        Assert.Equal(new[] { new ImportItem("A", "*A", null), new ImportItem("B", "*B", "*B, old") }, items);
    }

    [Fact]
    public void Applied_matches_the_rust_wire_shape()
    {
        Assert.Equal(
            "{\"type\":\"Applied\",\"payload\":{\"applied\":3,\"skipped_locked\":1,\"failed\":0,\"failure_reasons\":null}}",
            Protocol.Applied(new ApplyEachResult(3, 0, null), 1));
        Assert.Equal(
            "{\"type\":\"Applied\",\"payload\":{\"applied\":2,\"skipped_locked\":0,\"failed\":1,\"failure_reasons\":\"too dense\"}}",
            Protocol.Applied(new ApplyEachResult(2, 1, "too dense"), 0));
    }

    [Fact]
    public void NameTaken_matches_the_rust_wire_shape()
    {
        Assert.Equal(
            "{\"type\":\"NameTaken\",\"payload\":{\"name\":\"BRICK\",\"library_text\":\"*BRICK\\r\\n\"}}",
            Protocol.NameTaken("BRICK", "*BRICK\r\n"));
    }
}
