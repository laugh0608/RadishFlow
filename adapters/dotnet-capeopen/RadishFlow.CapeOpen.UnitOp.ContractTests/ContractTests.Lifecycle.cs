using RadishFlow.CapeOpen.Interop.Common;
using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.Interop.Unit;
using RadishFlow.CapeOpen.UnitOp.Results;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;

internal static partial class ContractTests
{
    public static void Ports_RequireDisconnectBeforeReplacingConnections(ContractTestContext context)
    {
        context.Initialize();

        var firstConnection = new ContractConnectedObject("Contract Feed A");
        var replacementConnection = new ContractConnectedObject("Contract Feed B");

        context.FeedPort.Connect(firstConnection);
        AssertConnectedObjectReference(context.FeedPort.connectedObject, firstConnection, "Port should expose the live connected object.");

        context.FeedPort.Connect(firstConnection);
        AssertConnectedObjectReference(context.FeedPort.connectedObject, firstConnection, "Reconnecting the same object should keep the live connected object.");

        var replacementError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => context.FeedPort.Connect(replacementConnection),
            "Replacing a connected object without Disconnect() should be rejected.");
        ContractAssert.Equal(nameof(ICapeUnitPort.Disconnect), replacementError.RequestedOperation, "Port replacement failure should direct the host to Disconnect() first.");

        context.FeedPort.Disconnect();
        ContractAssert.Null(context.FeedPort.connectedObject, "Disconnect() should clear the connected object.");

        context.FeedPort.Connect(replacementConnection);
        AssertConnectedObjectReference(context.FeedPort.connectedObject, replacementConnection, "Port should accept a new connection after Disconnect().");

        var portMutationError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => ((ICapeIdentification)context.FeedPort).ComponentName = "Mutated Feed",
            "Port identification should remain immutable.");
        ContractAssert.Contains(portMutationError.Description, "does not allow ComponentName mutation", "Port immutability failures should stay explicit.");
    }

    private static void AssertConnectedObjectReference(object? connectedObject, ContractConnectedObject expectedObject, string context)
    {
        ContractAssert.NotNull(connectedObject, context);
        ContractAssert.SameReference(expectedObject, connectedObject, context);
        var identification = (ICapeIdentification)connectedObject!;
        ContractAssert.Equal(expectedObject.ComponentName, identification.ComponentName, context);
    }

    public static void ValidateBeforeInitialize_ReturnsInvalidAndEmptyReport(ContractTestContext context)
    {
        var message = string.Empty;
        var isValid = context.UnitOperation.Validate(ref message);

        ContractAssert.False(isValid, "Validate() before Initialize() should be invalid.");
        ContractAssert.Equal(CapeValidationStatus.Invalid, context.UnitOperation.ValStatus, "Validate() should set ValStatus to Invalid.");
        ContractAssert.Contains(message, "Initialize must be called before Validate.", "Validate() before Initialize() should explain the required lifecycle step.");
        ContractAssert.Equal(UnitOperationCalculationReportState.None, context.UnitOperation.GetCalculationReportState(), "Report state should stay empty before any calculation.");
        ContractAssert.Equal("No calculation result is available.", context.UnitOperation.GetCalculationReportHeadline(), "Empty report headline should remain frozen.");
        ContractAssert.Equal(1, context.UnitOperation.GetCalculationReportLineCount(), "Empty report should still expose one display line.");
    }

    public static void CalculateValidationFailure_PopulatesFailureReport(ContractTestContext context)
    {
        context.Initialize();
        context.LoadFlowsheet();
        context.LoadPackageFiles();
        context.ConnectRequiredPorts();

        var error = ContractAssert.Throws<CapeBadInvocationOrderException>(
            static unitOperation => unitOperation.Calculate(),
            context.UnitOperation,
            "Calculate() without selected package should fail at the validation boundary.");

        ContractAssert.Equal(CapeValidationStatus.Invalid, context.UnitOperation.ValStatus, "Validation failure should set ValStatus to Invalid.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Failure, context.UnitOperation.GetCalculationReportState(), "Validation failure should publish failure report state.");
        ContractAssert.Equal(error.ErrorName, context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.Error), "Failure report should preserve semantic error name.");
        ContractAssert.Equal(UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName, context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.RequestedOperation), "Validation failure should point back to the package-id configuration operation frozen in the catalog.");
        ContractAssert.Null(context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.NativeStatus), "Validation failure should not invent native status.");
        ContractAssert.Null(context.UnitOperation.LastCalculationResult, "Validation failure should not preserve a stale success result.");
        ContractAssert.NotNull(context.UnitOperation.LastCalculationFailure, "Validation failure should preserve failure summary.");
    }

    public static void CalculateCompanionValidationFailure_PopulatesFailureReport(ContractTestContext context)
    {
        context.Initialize();
        context.LoadFlowsheet();
        context.SelectPackage();
        context.ManifestPathParameter.value = context.ManifestPath;
        context.ConnectRequiredPorts();

        var error = ContractAssert.Throws<CapeBadInvocationOrderException>(
            static unitOperation => unitOperation.Calculate(),
            context.UnitOperation,
            "Calculate() with only one companion file path should fail at the validation boundary.");

        ContractAssert.Equal(CapeValidationStatus.Invalid, context.UnitOperation.ValStatus, "Companion validation failure should set ValStatus to Invalid.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Failure, context.UnitOperation.GetCalculationReportState(), "Companion validation failure should publish failure report state.");
        ContractAssert.Equal(error.ErrorName, context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.Error), "Companion validation failure report should preserve semantic error name.");
        ContractAssert.Equal(UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName, context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.RequestedOperation), "Companion validation failure should point back to the shared configuration operation frozen in the catalog.");
        ContractAssert.Null(context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.NativeStatus), "Companion validation failure should not invent native status.");
        ContractAssert.Null(context.UnitOperation.LastCalculationResult, "Companion validation failure should not preserve a stale success result.");
        ContractAssert.NotNull(context.UnitOperation.LastCalculationFailure, "Companion validation failure should preserve failure summary.");
    }

    public static void CalculateNativeFailure_PopulatesFailureReport(ContractTestContext context)
    {
        context.ConfigureMinimumValidInputs();
        context.UnitOperation.SelectPropertyPackage("missing-package-for-contract");

        var error = ContractAssert.Throws<CapeInvalidArgumentException>(
            static unitOperation => unitOperation.Calculate(),
            context.UnitOperation,
            "Calculate() with missing package should fail at the native boundary.");

        ContractAssert.Equal(CapeValidationStatus.Invalid, context.UnitOperation.ValStatus, "Native failure should set ValStatus to Invalid.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Failure, context.UnitOperation.GetCalculationReportState(), "Native failure should publish failure report state.");
        ContractAssert.Equal(error.ErrorName, context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.Error), "Native failure report should preserve semantic error name.");
        ContractAssert.Equal("MissingEntity", context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.NativeStatus), "Native failure should expose native status.");
        ContractAssert.Null(context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.RequestedOperation), "Native failure should not invent requested operation.");
        var capeUser = (ECapeUser)context.UnitOperation;
        ContractAssert.Equal(error.Code, capeUser.Code, "Native failure should be exposed through the unit ECapeUser compatibility surface.");
        ContractAssert.Equal(error.Description, capeUser.Description, "Native failure description should be exposed through ECapeUser for DWSIM error handling.");
        ContractAssert.Equal(error.InterfaceName, capeUser.InterfaceName, "Native failure interface name should be exposed through ECapeUser for DWSIM error handling.");
        ContractAssert.Null(context.UnitOperation.LastCalculationResult, "Native failure should clear the last success result.");
        ContractAssert.NotNull(context.UnitOperation.LastCalculationFailure, "Native failure should preserve failure summary.");
    }

    public static void SuccessfulCalculate_PopulatesSuccessReport(ContractTestContext context)
    {
        context.ConfigureMinimumValidInputs();
        context.UnitOperation.Calculate();

        ContractAssert.Equal(CapeValidationStatus.Valid, context.UnitOperation.ValStatus, "Successful Calculate() should set ValStatus to Valid.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Success, context.UnitOperation.GetCalculationReportState(), "Success should publish success report state.");
        ContractAssert.Equal("converged", context.UnitOperation.GetCalculationReportDetailValue(UnitOperationCalculationReportDetailCatalog.Status), "Success report should expose converged status.");
        ContractAssert.True(context.UnitOperation.GetCalculationReportLineCount() > context.UnitOperation.GetCalculationReportDetailKeyCount(), "Success report should expose supplemental lines beyond stable details.");
        ContractAssert.NotNull(context.UnitOperation.LastCalculationResult, "Successful Calculate() should preserve the last success result.");
        ContractAssert.Equal(2, context.UnitOperation.LastCalculationResult!.Steps.Count, "Successful Calculate() should materialize native solve steps into the calculation result contract.");
    }

    public static void ConnectedFeedMaterial_OverlaysBoundaryInputBeforeNativeSolve(ContractTestContext context)
    {
        context.Initialize();
        context.LoadFlowsheet();
        context.LoadPackageFiles();
        context.SelectPackage();

        var componentIds = context.ReadFeedStreamComponentIds("stream-feed").ToArray();
        ContractAssert.Equal(2, componentIds.Length, "Feed material overlay contract expects the current binary example shape.");
        var feedMaterial = ContractThermoMaterial.CreateFeed(
            "Contract Feed",
            componentIds,
            componentIds,
            temperatureK: 315.0d,
            pressurePa: 135000.0d,
            totalMolarFlowMolS: 7.25d,
            overallMoleFractions: [0.25d, 0.75d]);
        var productMaterial = ContractThermoMaterial.CreateEmptyProduct(
            "Contract Product",
            componentIds,
            componentIds);

        context.FeedPort.Connect(feedMaterial);
        context.ProductPort.Connect(productMaterial);
        context.UnitOperation.Calculate();

        var result = context.UnitOperation.LastCalculationResult!;
        var feedStream = result.Streams.Single(static stream => stream.Id == "stream-feed");
        var productTotalFlow = productMaterial.GetStoredOverallScalar("totalFlow");
        var productFractions = productMaterial.GetStoredOverallVector("fraction");

        ContractAssert.Close(315.0d, feedStream.TemperatureK, 1e-12, "Feed material temperature should override the configured boundary input stream.");
        ContractAssert.Close(135000.0d, feedStream.PressurePa, 1e-9, "Feed material pressure should override the configured boundary input stream.");
        ContractAssert.Close(7.25d, feedStream.TotalMolarFlowMolS, 1e-12, "Feed material total flow should override the configured boundary input stream.");
        ContractAssert.Close(0.25d, feedStream.OverallMoleFractions[componentIds[0]], 1e-12, "First feed material fraction should override the configured boundary input stream.");
        ContractAssert.Close(0.75d, feedStream.OverallMoleFractions[componentIds[1]], 1e-12, "Second feed material fraction should override the configured boundary input stream.");
        ContractAssert.Close(7.25d, productTotalFlow, 1e-9, "Published product total flow should match the connected feed material flow.");
        ContractAssert.Close(0.25d, productFractions[0], 1e-12, "Published product first component fraction should follow the connected feed material composition.");
        ContractAssert.Close(0.75d, productFractions[1], 1e-12, "Published product second component fraction should follow the connected feed material composition.");
    }

    public static void ConfigurationChange_ClearsReportAndMarksNotValidated(ContractTestContext context)
    {
        context.ConfigureMinimumValidInputs();
        context.UnitOperation.Calculate();

        ContractAssert.True(context.IsProductPortConnected(), "Product port should be connected before the invalidation step.");
        context.DisconnectProductPort();
        ContractAssert.False(context.IsProductPortConnected(), "Product port should be disconnected after the invalidation step.");

        ContractAssert.Equal(CapeValidationStatus.NotValidated, context.UnitOperation.ValStatus, "Configuration changes after success should reset ValStatus to NotValidated.");
        ContractAssert.Equal(UnitOperationCalculationReportState.None, context.UnitOperation.GetCalculationReportState(), "Configuration changes should clear the last calculation report.");
        ContractAssert.Null(context.UnitOperation.LastCalculationResult, "Configuration changes should clear the last success result.");
        ContractAssert.Null(context.UnitOperation.LastCalculationFailure, "Configuration changes should clear the last failure result.");
    }

    public static void Terminate_ResetsReportAndBlocksCalculate(ContractTestContext context)
    {
        context.ConfigureMinimumValidInputs();
        context.UnitOperation.Calculate();

        context.UnitOperation.Terminate();

        ContractAssert.Equal(CapeValidationStatus.NotValidated, context.UnitOperation.ValStatus, "Terminate() should reset ValStatus to NotValidated.");
        ContractAssert.Equal(UnitOperationCalculationReportState.None, context.UnitOperation.GetCalculationReportState(), "Terminate() should reset report state to empty.");

        var message = string.Empty;
        var isValid = context.UnitOperation.Validate(ref message);
        ContractAssert.False(isValid, "Validate() after Terminate() should stay invalid.");
        ContractAssert.Contains(message, "Terminate has already been called", "Validate() after Terminate() should explain the terminal state.");

        var error = ContractAssert.Throws<CapeBadInvocationOrderException>(
            static unitOperation => unitOperation.Calculate(),
            context.UnitOperation,
            "Calculate() after Terminate() should be blocked.");
        ContractAssert.Equal(nameof(RadishFlowCapeOpenUnitOperation.Calculate), error.Operation, "Calculate() after Terminate() should fail at the Calculate() boundary.");
    }
}
