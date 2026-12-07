using System.Text.Json.Nodes;
using RadishFlow.CapeOpen.Adapter;
using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.UnitOp.Mvp.Results;

internal static partial class ContractTests
{
    public static void NativeFeedCompositionFailure_PreservesTargetsAndRecovers(ContractTestContext context)
    {
        var validProject = context.FlowsheetJsonText;
        var invalidProject = JsonNode.Parse(validProject)!;
        var feed = invalidProject["document"]!["flowsheet"]!["streams"]!["stream-feed"]!;
        var composition = feed["overall_mole_fractions"]!.AsObject();
        composition.Remove("ethane");
        composition["methane"] = 1.0;

        using var engine = new RadishFlowNativeEngine();
        engine.LoadPropertyPackageFiles(context.ManifestPath, context.PayloadPath);
        engine.LoadFlowsheetJson(validProject);
        engine.SolveFlowsheet(context.PackageId);
        var initialSnapshot = engine.GetFlowsheetSnapshotJson();

        engine.LoadFlowsheetJson(invalidProject.ToJsonString());
        var error = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => engine.SolveFlowsheet(context.PackageId), "Feed missing a package compound must fail in the native solve.");
        var failure = UnitOperationCalculationFailure.FromException(error);
        ContractAssert.Equal("flowsheet_solve", failure.Operation, "Native solve operation survives exception mapping.");
        ContractAssert.Equal(nameof(RfFfiStatus.InvalidInput), failure.NativeStatus, "Native status survives exception mapping.");
        ContractAssert.Equal("solver.step.execution", failure.Summary.DiagnosticCode, "Native solver diagnostic code survives projection.");
        ContractAssert.SequenceEqual(new[] { "feed-1" }, failure.Summary.RelatedUnitIds, "Diagnostic identifies the failed Feed.");
        ContractAssert.SequenceEqual(new[] { "stream-feed" }, failure.Summary.RelatedStreamIds, "Diagnostic identifies the actual Feed stream.");

        var snapshotError = ContractAssert.Throws<CapeOpenException>(
            () => engine.GetFlowsheetSnapshotJson(), "The invalid project must have no available snapshot.");
        ContractAssert.Equal("ffi.engine_state.snapshot_not_available", snapshotError.MoreInfo, "The old project's snapshot is unavailable.");

        engine.LoadFlowsheetJson(validProject);
        engine.SolveFlowsheet(context.PackageId);
        ContractAssert.Equal("null", engine.TryGetLastErrorJson(), "Recovery clears the native failure diagnostic.");
        ContractAssert.Equal(initialSnapshot, engine.GetFlowsheetSnapshotJson(), "Recovery reproduces the original flowsheet snapshot.");
    }
}
