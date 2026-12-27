using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.Interop.Unit;
using RadishFlow.CapeOpen.UnitOp.Results;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;

internal static partial class ContractTests
{
    public static void ValidationRound_RefreshesHostViews(ContractTestContext context)
    {
        var constructedValidation = context.ValidateRound();
        ContractAssert.False(constructedValidation.IsValid, "Constructed validation round should stay invalid.");
        ContractAssert.Equal(CapeValidationStatus.Invalid, constructedValidation.ValidationStatus, "Constructed validation round should preserve invalid ValStatus.");
        ContractAssert.Equal(UnitOperationHostSessionState.Constructed, constructedValidation.Session.State, "Constructed validation round should expose constructed session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.LifecycleOperation, constructedValidation.FollowUp.Kind, "Constructed validation round should recommend Initialize().");
        ContractAssert.SequenceEqual([nameof(RadishFlowCapeOpenUnitOperation.Initialize)], constructedValidation.FollowUp.RecommendedOperations, "Constructed validation round should preserve Initialize() recommendation.");

        context.ConfigureMinimumValidInputs();

        var readyValidation = context.ValidateRound();
        ContractAssert.True(readyValidation.IsValid, "Ready validation round should succeed.");
        ContractAssert.Equal(CapeValidationStatus.Valid, readyValidation.ValidationStatus, "Ready validation round should preserve valid ValStatus.");
        ContractAssert.Equal(UnitOperationHostSessionState.Ready, readyValidation.Session.State, "Ready validation round should expose ready session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Calculate, readyValidation.FollowUp.Kind, "Ready validation round should recommend Calculate().");
        ContractAssert.True(readyValidation.FollowUp.CanValidate, "Ready validation round should still allow Validate().");
        ContractAssert.True(readyValidation.FollowUp.CanCalculate, "Ready validation round should allow Calculate().");

        context.DisconnectProductPort();

        var staleValidation = context.ValidateRound();
        ContractAssert.False(staleValidation.IsValid, "Broken required-port validation round should fail.");
        ContractAssert.Equal(UnitOperationHostSessionState.Incomplete, staleValidation.Session.State, "Broken required-port validation round should expose incomplete session state before any current results exist.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.ProvideInputs, staleValidation.FollowUp.Kind, "Broken required-port validation round should recommend providing inputs.");
        ContractAssert.True(staleValidation.FollowUp.MissingInputNames.Contains(UnitOperationPortCatalog.Product.Name), "Broken required-port validation round should surface the missing product port input.");

        context.UnitOperation.Terminate();

        var terminatedValidation = context.ValidateRound();
        ContractAssert.False(terminatedValidation.IsValid, "Terminated validation round should stay invalid.");
        ContractAssert.Equal(UnitOperationHostSessionState.Terminated, terminatedValidation.Session.State, "Terminated validation round should expose terminated session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Terminated, terminatedValidation.FollowUp.Kind, "Terminated validation round should report terminated follow-up.");
        ContractAssert.False(terminatedValidation.FollowUp.CanCalculate, "Terminated validation round should not allow Calculate().");
    }

    public static void CalculationRound_RefreshesHostViews(ContractTestContext context)
    {
        var constructedCalculation = context.CalculateRound();
        ContractAssert.False(constructedCalculation.Succeeded, "Constructed calculation round should fail before Initialize().");
        ContractAssert.NotNull(constructedCalculation.Failure, "Constructed calculation round should preserve the invocation-order failure.");
        ContractAssert.True(constructedCalculation.Failure is CapeBadInvocationOrderException, "Constructed calculation round should preserve CapeBadInvocationOrderException.");
        ContractAssert.Equal(UnitOperationHostSessionState.Constructed, constructedCalculation.Session.State, "Constructed calculation round should expose constructed session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.LifecycleOperation, constructedCalculation.FollowUp.Kind, "Constructed calculation round should recommend Initialize().");
        ContractAssert.Equal(UnitOperationCalculationReportState.None, constructedCalculation.Report.State, "Constructed calculation round should preserve empty report state before any calculation result exists.");

        context.ConfigureMinimumValidInputs();

        var successCalculation = context.CalculateRound();
        ContractAssert.True(successCalculation.Succeeded, "Ready calculation round should succeed.");
        ContractAssert.Equal(UnitOperationHostSessionState.Available, successCalculation.Session.State, "Successful calculation round should expose available session state.");
        ContractAssert.Equal(UnitOperationHostExecutionState.Available, successCalculation.Execution.State, "Successful calculation round should expose available execution snapshot.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Success, successCalculation.Report.State, "Successful calculation round should expose success report state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.CurrentResults, successCalculation.FollowUp.Kind, "Successful calculation round should report current results as the next host state.");
        ContractAssert.True(successCalculation.FollowUp.CanCalculate, "Successful calculation round should still allow Calculate().");

        context.UnitOperation.SelectPropertyPackage("missing-package-for-calculation-round");
        var nativeFailureCalculation = context.CalculateRound();
        ContractAssert.False(nativeFailureCalculation.Succeeded, "Native-failure calculation round should fail.");
        ContractAssert.NotNull(nativeFailureCalculation.Failure, "Native-failure calculation round should preserve the native failure.");
        ContractAssert.True(nativeFailureCalculation.Failure is CapeInvalidArgumentException, "Native-failure calculation round should preserve CapeInvalidArgumentException.");
        ContractAssert.Equal(UnitOperationHostSessionState.Failure, nativeFailureCalculation.Session.State, "Native-failure calculation round should expose failure session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Calculate, nativeFailureCalculation.FollowUp.Kind, "Native-failure calculation round should recommend calculate retry after recovery.");
        ContractAssert.True(nativeFailureCalculation.FollowUp.CanCalculate, "Native-failure calculation round should still allow Calculate() after recovery.");

        context.UnitOperation.Terminate();
        var terminatedCalculation = context.CalculateRound();
        ContractAssert.False(terminatedCalculation.Succeeded, "Terminated calculation round should fail.");
        ContractAssert.Equal(UnitOperationHostSessionState.Terminated, terminatedCalculation.Session.State, "Terminated calculation round should expose terminated session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Terminated, terminatedCalculation.FollowUp.Kind, "Terminated calculation round should report terminated follow-up.");
        ContractAssert.False(terminatedCalculation.FollowUp.CanValidate, "Terminated calculation round should not allow Validate().");
    }

    public static void HostRound_OrchestratesCanonicalHostPath(ContractTestContext context)
    {
        var constructedRound = context.ExecuteRound();
        ContractAssert.True(constructedRound.ExecutedActions, "Default constructed round should evaluate current host actions.");
        ContractAssert.False(constructedRound.ExecutedValidation, "Constructed round should stop before Validate() when lifecycle is still required.");
        ContractAssert.False(constructedRound.ExecutedCalculation, "Constructed round should stop before Calculate() when lifecycle is still required.");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.LifecycleOperationRequired, constructedRound.StopKind, "Constructed round should classify lifecycle gating explicitly.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.LifecycleOperation, constructedRound.FollowUp.Kind, "Constructed round should recommend Initialize().");
        ContractAssert.SequenceEqual([nameof(RadishFlowCapeOpenUnitOperation.Initialize)], constructedRound.FollowUp.RecommendedOperations, "Constructed round should preserve Initialize() recommendation.");

        context.Initialize();
        var configuredRound = context.ExecuteRound(
            new UnitOperationHostRoundRequest(
                actionInputSet: context.CreateMinimumConfigurationInputSet(
                    includePackageId: true,
                    includePackageFiles: false),
                executeReadyActions: true,
                runValidation: true,
                runCalculation: true,
                supplementalMutationCommands: context.CreateOptionalPackageFileMutationCommands()));
        ContractAssert.True(configuredRound.ExecutedActions, "Configured round should execute blocking host actions.");
        ContractAssert.True(configuredRound.ExecutedSupplementalMutations, "Configured round should apply supplemental package-file mutations.");
        ContractAssert.True(configuredRound.ExecutedValidation, "Configured round should validate current configuration.");
        ContractAssert.True(configuredRound.ExecutedCalculation, "Configured round should calculate after successful validation.");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.Completed, configuredRound.StopKind, "Configured round should complete the canonical host path.");
        ContractAssert.Equal(UnitOperationHostSessionState.Available, configuredRound.Session.State, "Configured round should reach available session state.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Success, configuredRound.Report.State, "Configured round should expose success report state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.CurrentResults, configuredRound.FollowUp.Kind, "Configured round should end at current results.");
        ContractAssert.True(configuredRound.FollowUp.CanCalculate, "Current-results round should still allow Calculate().");
        ContractAssert.True(configuredRound.ActionExecution!.AppliedMutations, "Configured round should preserve action-execution mutation summary.");
        ContractAssert.Equal(2, configuredRound.SupplementalMutations!.Batch.AppliedCount, "Configured round should apply both package-file supplemental mutations.");
        ContractAssert.True(configuredRound.Configuration.GetParameter(UnitOperationParameterCatalog.PropertyPackageManifestPath.Name).IsConfigured, "Configured round should materialize manifest path through supplemental mutations.");
        ContractAssert.True(configuredRound.Configuration.GetParameter(UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name).IsConfigured, "Configured round should materialize payload path through supplemental mutations.");

        var successRound = context.ExecuteRound(
            new UnitOperationHostRoundRequest(
                executeReadyActions: false,
                runValidation: true,
                runCalculation: true));
        ContractAssert.False(successRound.ExecutedActions, "Ready round should be able to skip host actions when configuration is already present.");
        ContractAssert.False(successRound.ExecutedSupplementalMutations, "Ready round should not require supplemental mutations once optional package files are already configured.");
        ContractAssert.True(successRound.ExecutedValidation, "Ready round should validate current configuration.");
        ContractAssert.True(successRound.ExecutedCalculation, "Ready round should calculate after successful validation.");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.Completed, successRound.StopKind, "Ready round should complete the canonical validate/calculate path.");
        ContractAssert.Equal(UnitOperationHostSessionState.Available, successRound.Session.State, "Ready round should reach available session state.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Success, successRound.Report.State, "Ready round should expose success report state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.CurrentResults, successRound.FollowUp.Kind, "Ready round should end at current results.");
        ContractAssert.True(successRound.FollowUp.CanCalculate, "Current-results round should still allow Calculate().");

        context.PayloadPathParameter.value = null;
        var missingCompanionRound = context.ExecuteRound(
            new UnitOperationHostRoundRequest(
                actionInputSet: new UnitOperationHostActionExecutionInputSet(
                    parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                    {
                        [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                    }),
                executeReadyActions: true,
                runValidation: true,
                runCalculation: true));
        ContractAssert.True(missingCompanionRound.ExecutedActions, "Companion-input round should still evaluate current host actions.");
        ContractAssert.False(missingCompanionRound.ExecutedValidation, "Companion-input round should stop before Validate() when companion values are incomplete.");
        ContractAssert.False(missingCompanionRound.ExecutedCalculation, "Companion-input round should stop before Calculate() when companion values are incomplete.");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.MissingInputs, missingCompanionRound.StopKind, "Companion-input round should classify missing inputs explicitly.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.ProvideInputs, missingCompanionRound.FollowUp.Kind, "Companion-input round should recommend additional inputs.");
        ContractAssert.True(missingCompanionRound.FollowUp.MissingInputNames.Contains(UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name), "Companion-input round should surface the missing payload path.");
        context.PayloadPathParameter.value = context.PayloadPath;

        context.UnitOperation.SelectPropertyPackage("missing-package-for-host-round");
        var nativeFailureRound = context.ExecuteRound(
            new UnitOperationHostRoundRequest(
                executeReadyActions: false,
                runValidation: false,
                runCalculation: true,
                requireSuccessfulValidationForCalculation: false));
        ContractAssert.False(nativeFailureRound.Completed, "Native-failure round should not report completion.");
        ContractAssert.True(nativeFailureRound.ExecutedCalculation, "Native-failure round should still execute Calculate().");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.CalculationFailed, nativeFailureRound.StopKind, "Native-failure round should classify calculate failure explicitly.");
        ContractAssert.Equal(UnitOperationHostSessionState.Failure, nativeFailureRound.Session.State, "Native-failure round should expose failure session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Calculate, nativeFailureRound.FollowUp.Kind, "Native-failure round should allow calculate retry after recovery.");

        context.UnitOperation.Terminate();
        var terminatedRound = context.ExecuteRound(
            new UnitOperationHostRoundRequest(
                executeReadyActions: false,
                runValidation: true,
                runCalculation: true));
        ContractAssert.False(terminatedRound.Completed, "Terminated round should not report completion.");
        ContractAssert.True(terminatedRound.ExecutedValidation, "Terminated round should still expose validation outcome.");
        ContractAssert.False(terminatedRound.ExecutedCalculation, "Terminated round should stop before Calculate().");
        ContractAssert.Equal(UnitOperationHostRoundStopKind.Terminated, terminatedRound.StopKind, "Terminated round should classify terminal state explicitly.");
        ContractAssert.Equal(UnitOperationHostSessionState.Terminated, terminatedRound.Session.State, "Terminated round should preserve terminated session state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Terminated, terminatedRound.FollowUp.Kind, "Terminated round should preserve terminated follow-up.");
    }

    public static void PortMaterialSnapshot_ExposesBoundaryStreamsAndLifecycleState(ContractTestContext context)
    {
        var constructedSnapshot = context.ReadPortMaterial();
        ContractAssert.Equal(UnitOperationHostPortMaterialState.None, constructedSnapshot.State, "Constructed port/material snapshot should start in the empty state.");
        ContractAssert.Equal(2, constructedSnapshot.PortCount, "Constructed port/material snapshot should expose host ports in frozen catalog order.");
        AssertPortMaterialEntry(
            constructedSnapshot.GetPort(UnitOperationPortCatalog.Feed.Name),
            UnitOperationPortCatalog.Feed,
            UnitOperationHostPortMaterialState.None,
            isConnected: false,
            connectedTargetName: null,
            expectedBoundStreamIds: [],
            expectedMaterialStreamIds: []);
        AssertPortMaterialEntry(
            constructedSnapshot.GetPort(UnitOperationPortCatalog.Product.Name),
            UnitOperationPortCatalog.Product,
            UnitOperationHostPortMaterialState.None,
            isConnected: false,
            connectedTargetName: null,
            expectedBoundStreamIds: [],
            expectedMaterialStreamIds: []);

        context.ConfigureMinimumValidInputs();

        var readySnapshot = context.ReadPortMaterial();
        ContractAssert.Equal(UnitOperationHostPortMaterialState.None, readySnapshot.State, "Configured but not yet calculated port/material snapshot should remain empty.");
        AssertPortMaterialEntry(
            readySnapshot.GetPort(UnitOperationPortCatalog.Feed.Name),
            UnitOperationPortCatalog.Feed,
            UnitOperationHostPortMaterialState.None,
            isConnected: true,
            connectedTargetName: "Contract Feed",
            expectedBoundStreamIds: ["stream-feed"],
            expectedMaterialStreamIds: []);
        AssertPortMaterialEntry(
            readySnapshot.GetPort(UnitOperationPortCatalog.Product.Name),
            UnitOperationPortCatalog.Product,
            UnitOperationHostPortMaterialState.None,
            isConnected: true,
            connectedTargetName: "Contract Product",
            expectedBoundStreamIds: ["stream-heated"],
            expectedMaterialStreamIds: []);

        context.UnitOperation.Calculate();

        var availableSnapshot = context.ReadPortMaterial();
        ContractAssert.Equal(UnitOperationHostPortMaterialState.Available, availableSnapshot.State, "Successful calculate should publish available port/material snapshot state.");
        var availableFeed = availableSnapshot.GetPort(UnitOperationPortCatalog.Feed.Name);
        AssertPortMaterialEntry(
            availableFeed,
            UnitOperationPortCatalog.Feed,
            UnitOperationHostPortMaterialState.Available,
            isConnected: true,
            connectedTargetName: "Contract Feed",
            expectedBoundStreamIds: ["stream-feed"],
            expectedMaterialStreamIds: ["stream-feed"]);
        ContractAssert.True(availableFeed.MaterialEntries[0].TemperatureK > 0.0d, "Available feed material entry should expose positive temperature.");
        ContractAssert.True(availableFeed.MaterialEntries[0].PressurePa > 0.0d, "Available feed material entry should expose positive pressure.");
        var availableProduct = availableSnapshot.GetPort(UnitOperationPortCatalog.Product.Name);
        AssertPortMaterialEntry(
            availableProduct,
            UnitOperationPortCatalog.Product,
            UnitOperationHostPortMaterialState.Available,
            isConnected: true,
            connectedTargetName: "Contract Product",
            expectedBoundStreamIds: ["stream-heated"],
            expectedMaterialStreamIds: ["stream-heated"]);
        ContractAssert.True(
            availableProduct.MaterialEntries.All(static entry => entry.TotalMolarFlowMolS >= 0.0d && entry.PressurePa > 0.0d),
            "Available product material entries should expose non-negative flow and positive pressure.");

        context.DisconnectProductPort();

        var staleSnapshot = context.ReadPortMaterial();
        ContractAssert.Equal(UnitOperationHostPortMaterialState.Stale, staleSnapshot.State, "Configuration invalidation after success should mark port/material snapshot stale.");
        AssertPortMaterialEntry(
            staleSnapshot.GetPort(UnitOperationPortCatalog.Feed.Name),
            UnitOperationPortCatalog.Feed,
            UnitOperationHostPortMaterialState.Stale,
            isConnected: true,
            connectedTargetName: "Contract Feed",
            expectedBoundStreamIds: ["stream-feed"],
            expectedMaterialStreamIds: []);
        AssertPortMaterialEntry(
            staleSnapshot.GetPort(UnitOperationPortCatalog.Product.Name),
            UnitOperationPortCatalog.Product,
            UnitOperationHostPortMaterialState.Stale,
            isConnected: false,
            connectedTargetName: null,
            expectedBoundStreamIds: ["stream-heated"],
            expectedMaterialStreamIds: []);

        context.UnitOperation.Terminate();

        var terminatedSnapshot = context.ReadPortMaterial();
        ContractAssert.Equal(UnitOperationHostPortMaterialState.Terminated, terminatedSnapshot.State, "Terminated unit should expose terminal port/material snapshot state.");
        ContractAssert.Equal(0, terminatedSnapshot.PortCount, "Terminated port/material snapshot should not bypass lifecycle guards to expose ports.");
    }

    public static void ExecutionSnapshot_ExposesStepAndDiagnosticShape(ContractTestContext context)
    {
        var constructedSnapshot = context.ReadExecution();
        ContractAssert.Equal(UnitOperationHostExecutionState.None, constructedSnapshot.State, "Constructed execution snapshot should start empty.");
        ContractAssert.False(constructedSnapshot.IsCurrentConfigurationExecution, "Constructed execution snapshot should not be current.");
        ContractAssert.Equal(0, constructedSnapshot.StepCount, "Constructed execution snapshot should not expose steps.");
        ContractAssert.Equal(0, constructedSnapshot.DiagnosticCount, "Constructed execution snapshot should not expose diagnostics.");

        context.ConfigureMinimumValidInputs();

        var readySnapshot = context.ReadExecution();
        ContractAssert.Equal(UnitOperationHostExecutionState.None, readySnapshot.State, "Ready-but-not-calculated execution snapshot should remain empty.");
        ContractAssert.False(readySnapshot.IsCurrentConfigurationExecution, "Ready-but-not-calculated execution snapshot should not be current.");
        ContractAssert.Equal(0, readySnapshot.StepCount, "Ready-but-not-calculated execution snapshot should not expose steps.");

        context.UnitOperation.Calculate();

        var availableSnapshot = context.ReadExecution();
        ContractAssert.Equal(UnitOperationHostExecutionState.Available, availableSnapshot.State, "Successful calculate should expose available execution snapshot state.");
        ContractAssert.True(availableSnapshot.IsCurrentConfigurationExecution, "Successful calculate should expose a current execution snapshot.");
        ContractAssert.Equal("converged", availableSnapshot.CalculationStatus, "Execution snapshot should preserve calculation status.");
        ContractAssert.NotNull(availableSnapshot.Summary, "Available execution snapshot should expose summary.");
        ContractAssert.Equal(3, availableSnapshot.DiagnosticCount, "Execution snapshot should preserve diagnostic count.");
        ContractAssert.Equal(2, availableSnapshot.StepCount, "Execution snapshot should preserve two solve steps for the sample flowsheet.");
        ContractAssert.SequenceEqual(
            ["feed-1", "heater-1"],
            availableSnapshot.StepEntries.Select(static step => step.UnitId),
            "Execution snapshot should preserve stable step unit order.");
        ContractAssert.SequenceEqual(
            ["stream-feed", "stream-heated"],
            availableSnapshot.Summary!.RelatedStreamIds,
            "Execution snapshot summary should preserve related stream ids.");
        var heaterStep = availableSnapshot.GetStep(1);
        ContractAssert.Equal(1, heaterStep.Index, "Execution snapshot should preserve zero-based native step index.");
        ContractAssert.Equal("heater-1", heaterStep.UnitId, "Execution snapshot should preserve heater step unit id.");
        ContractAssert.Equal("heater", heaterStep.UnitKind, "Execution snapshot should preserve heater step unit kind.");
        ContractAssert.SequenceEqual(["stream-feed"], heaterStep.ConsumedStreamIds, "Execution snapshot should preserve heater-step consumed streams.");
        ContractAssert.SequenceEqual(["stream-heated"], heaterStep.ProducedStreamIds, "Execution snapshot should preserve heater-step produced streams.");
        ContractAssert.Contains(heaterStep.Summary, "heater-1", "Execution snapshot should preserve step summary text.");

        context.DisconnectProductPort();

        var staleSnapshot = context.ReadExecution();
        ContractAssert.Equal(UnitOperationHostExecutionState.Stale, staleSnapshot.State, "Configuration invalidation after success should mark execution snapshot stale.");
        ContractAssert.False(staleSnapshot.IsCurrentConfigurationExecution, "Stale execution snapshot should not be current.");
        ContractAssert.Equal(0, staleSnapshot.StepCount, "Stale execution snapshot should not expose old steps as current data.");
        ContractAssert.Equal(0, staleSnapshot.DiagnosticCount, "Stale execution snapshot should not expose old diagnostics as current data.");

        context.UnitOperation.Terminate();

        var terminatedSnapshot = context.ReadExecution();
        ContractAssert.Equal(UnitOperationHostExecutionState.Terminated, terminatedSnapshot.State, "Terminated execution snapshot should expose terminal state.");
        ContractAssert.False(terminatedSnapshot.IsCurrentConfigurationExecution, "Terminated execution snapshot should not be current.");
        ContractAssert.Equal(0, terminatedSnapshot.StepCount, "Terminated execution snapshot should not expose steps.");
        ContractAssert.Equal(0, terminatedSnapshot.DiagnosticCount, "Terminated execution snapshot should not expose diagnostics.");
    }

    public static void SessionSnapshot_ExposesUnifiedHostView(ContractTestContext context)
    {
        var constructedSnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Constructed, constructedSnapshot.State, "Constructed host session should expose constructed session state.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Constructed, constructedSnapshot.Configuration.State, "Constructed host session should preserve constructed configuration state.");
        ContractAssert.True(constructedSnapshot.Summary.HasBlockingActions, "Constructed host session should report blocking actions.");
        ContractAssert.False(constructedSnapshot.Summary.IsReadyForCalculate, "Constructed host session should not be ready for Calculate().");
        ContractAssert.False(constructedSnapshot.Summary.HasFailureReport, "Constructed host session should not expose failure report state.");
        ContractAssert.False(constructedSnapshot.Summary.HasCurrentResults, "Constructed host session should not expose current results.");
        ContractAssert.False(constructedSnapshot.Summary.RequiresCalculateRefresh, "Constructed host session should not be stale.");
        ContractAssert.SequenceEqual(
            [
                nameof(RadishFlowCapeOpenUnitOperation.Initialize),
                UnitOperationParameterCatalog.FlowsheetJson.ConfigurationOperationName,
                UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName,
                UnitOperationPortCatalog.Feed.ConnectionOperationName,
            ],
            constructedSnapshot.Summary.RecommendedOperations,
            "Constructed host session should expose distinct recommended operations in action order.");
        ContractAssert.True(
            constructedSnapshot.ContainsRecommendedOperation(nameof(RadishFlowCapeOpenUnitOperation.Initialize)),
            "Constructed host session should recommend Initialize().");

        context.ConfigureMinimumValidInputs();

        var readySnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Ready, readySnapshot.State, "Ready host session should expose ready session state.");
        ContractAssert.True(readySnapshot.Summary.IsReadyForCalculate, "Ready host session should report ready-for-calculate.");
        ContractAssert.False(readySnapshot.Summary.HasBlockingActions, "Ready host session should not expose blocking actions.");
        ContractAssert.False(readySnapshot.Summary.HasFailureReport, "Ready host session should not expose failure report state.");
        ContractAssert.False(readySnapshot.Summary.HasCurrentResults, "Ready host session should not expose current results before Calculate().");
        ContractAssert.False(readySnapshot.Summary.RequiresCalculateRefresh, "Ready host session should not be stale before Calculate().");
        ContractAssert.Equal(0, readySnapshot.Summary.RecommendedOperations.Count, "Ready host session should not recommend follow-up operations.");
        ContractAssert.Equal(readySnapshot.Configuration.Headline, readySnapshot.Headline, "Ready host session should default to configuration headline.");

        context.UnitOperation.SelectPropertyPackage("missing-package-for-session-contract");
        var nativeFailure = ContractAssert.Throws<CapeInvalidArgumentException>(
            static unitOperation => unitOperation.Calculate(),
            context.UnitOperation,
            "Calculate() with missing package should fail for host-session contract.");
        ContractAssert.Equal("MissingEntity", nativeFailure.NativeStatus, "Session contract native failure should preserve MissingEntity.");

        var failureSnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Failure, failureSnapshot.State, "Failure host session should expose failure session state.");
        ContractAssert.True(failureSnapshot.Summary.IsReadyForCalculate, "Failure host session should preserve ready configuration state.");
        ContractAssert.False(failureSnapshot.Summary.HasBlockingActions, "Failure host session should not invent blocking actions.");
        ContractAssert.True(failureSnapshot.Summary.HasFailureReport, "Failure host session should expose failure report state.");
        ContractAssert.False(failureSnapshot.Summary.HasCurrentResults, "Failure host session should not expose current results.");
        ContractAssert.False(failureSnapshot.Summary.RequiresCalculateRefresh, "Failure host session should not be stale.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Failure, failureSnapshot.Report.State, "Failure host session should preserve failure report snapshot.");
        ContractAssert.Equal(failureSnapshot.Report.Headline, failureSnapshot.Headline, "Failure host session should prefer report headline.");

        context.SelectPackage();
        context.UnitOperation.Calculate();

        var availableSnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Available, availableSnapshot.State, "Successful host session should expose available session state.");
        ContractAssert.True(availableSnapshot.Summary.IsReadyForCalculate, "Successful host session should preserve ready configuration state.");
        ContractAssert.False(availableSnapshot.Summary.HasBlockingActions, "Successful host session should not expose blocking actions.");
        ContractAssert.True(availableSnapshot.Summary.HasCurrentMaterialResults, "Successful host session should expose current material results.");
        ContractAssert.True(availableSnapshot.Summary.HasCurrentExecution, "Successful host session should expose current execution.");
        ContractAssert.True(availableSnapshot.Summary.HasCurrentResults, "Successful host session should expose current combined results.");
        ContractAssert.False(availableSnapshot.Summary.HasFailureReport, "Successful host session should clear failure report state.");
        ContractAssert.False(availableSnapshot.Summary.RequiresCalculateRefresh, "Successful host session should not be stale.");
        ContractAssert.Equal(UnitOperationCalculationReportState.Success, availableSnapshot.Report.State, "Successful host session should preserve success report state.");
        ContractAssert.Equal(availableSnapshot.Execution.Headline, availableSnapshot.Headline, "Successful host session should prefer execution headline.");

        context.DisconnectProductPort();

        var staleSnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Stale, staleSnapshot.State, "Stale host session should expose stale session state.");
        ContractAssert.False(staleSnapshot.Summary.IsReadyForCalculate, "Stale host session should not remain ready when configuration is broken.");
        ContractAssert.True(staleSnapshot.Summary.HasBlockingActions, "Stale host session should expose blocking actions.");
        ContractAssert.False(staleSnapshot.Summary.HasCurrentResults, "Stale host session should not expose current combined results.");
        ContractAssert.True(staleSnapshot.Summary.RequiresCalculateRefresh, "Stale host session should request Calculate() refresh after recovery.");
        ContractAssert.True(
            staleSnapshot.ContainsRecommendedOperation(UnitOperationPortCatalog.Product.ConnectionOperationName),
            "Stale host session should recommend reconnecting the required product port.");
        ContractAssert.Equal(staleSnapshot.Execution.Headline, staleSnapshot.Headline, "Stale host session should prefer stale execution headline.");

        context.UnitOperation.Terminate();

        var terminatedSnapshot = context.ReadSession();
        ContractAssert.Equal(UnitOperationHostSessionState.Terminated, terminatedSnapshot.State, "Terminated host session should expose terminated session state.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Terminated, terminatedSnapshot.Configuration.State, "Terminated host session should preserve terminated configuration state.");
        ContractAssert.True(terminatedSnapshot.Summary.HasBlockingActions, "Terminated host session should still expose terminal blocking action.");
        ContractAssert.False(terminatedSnapshot.Summary.HasCurrentResults, "Terminated host session should not expose current results.");
        ContractAssert.False(terminatedSnapshot.Summary.HasFailureReport, "Terminated host session should not expose failure report state.");
        ContractAssert.False(terminatedSnapshot.Summary.RequiresCalculateRefresh, "Terminated host session should not report refreshable stale results.");
        ContractAssert.Equal(0, terminatedSnapshot.Summary.RecommendedOperations.Count, "Terminated host session should not recommend executable follow-up operations.");
        ContractAssert.Equal(terminatedSnapshot.Configuration.Headline, terminatedSnapshot.Headline, "Terminated host session should use configuration headline.");
    }

    private static void AssertPortMaterialEntry(
        UnitOperationHostPortMaterialEntry entry,
        UnitOperationPortDefinition definition,
        UnitOperationHostPortMaterialState expectedState,
        bool isConnected,
        string? connectedTargetName,
        IReadOnlyList<string> expectedBoundStreamIds,
        IReadOnlyList<string> expectedMaterialStreamIds)
    {
        ContractAssert.Equal(definition.Name, entry.Name, "Port/material entry should preserve canonical port name.");
        ContractAssert.Equal(definition.Description, entry.Description, "Port/material entry should preserve canonical port description.");
        ContractAssert.Equal(definition.Direction, entry.Direction, "Port/material entry should preserve port direction.");
        ContractAssert.Equal(definition.PortType, entry.PortType, "Port/material entry should preserve port type.");
        ContractAssert.Equal(definition.IsRequired, entry.IsRequired, "Port/material entry should preserve required flag.");
        ContractAssert.Equal(definition.BoundaryMaterialRole, entry.BoundaryMaterialRole, "Port/material entry should preserve boundary material role.");
        ContractAssert.Equal(expectedState, entry.MaterialState, "Port/material entry should expose the expected material state.");
        ContractAssert.Equal(isConnected, entry.IsConnected, "Port/material entry should expose the expected connection state.");
        ContractAssert.Equal(connectedTargetName, entry.ConnectedTargetName, "Port/material entry should expose the expected connected target name.");
        ContractAssert.SequenceEqual(expectedBoundStreamIds, entry.BoundStreamIds, "Port/material entry should expose the expected bound stream ids.");
        ContractAssert.SequenceEqual(expectedMaterialStreamIds, entry.MaterialEntries.Select(static entry => entry.StreamId), "Port/material entry should expose the expected current material stream ids.");
    }
}
