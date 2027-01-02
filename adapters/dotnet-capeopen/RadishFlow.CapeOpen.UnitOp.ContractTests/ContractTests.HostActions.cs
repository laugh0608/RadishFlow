using RadishFlow.CapeOpen.UnitOp.Results;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;

internal static partial class ContractTests
{
    public static void ConfigurationSnapshot_ExposesReadinessAndNextOperations(ContractTestContext context)
    {
        var constructedSnapshot = context.ReadConfiguration();
        ContractAssert.Equal(UnitOperationHostConfigurationState.Constructed, constructedSnapshot.State, "Configuration snapshot should expose constructed state before Initialize().");
        ContractAssert.False(constructedSnapshot.IsReadyForCalculate, "Configuration snapshot should not report ready before Initialize().");
        ContractAssert.Equal(4, constructedSnapshot.ParameterEntries.Count, "Configuration snapshot should expose parameter entries in frozen catalog order.");
        ContractAssert.Equal(2, constructedSnapshot.PortEntries.Count, "Configuration snapshot should expose port entries in frozen catalog order.");
        ContractAssert.Equal(UnitOperationHostConfigurationIssueKind.InitializeRequired, constructedSnapshot.BlockingIssues[0].Kind, "Constructed configuration snapshot should lead with InitializeRequired.");
        ContractAssert.True(constructedSnapshot.ContainsNextOperation(nameof(RadishFlowCapeOpenUnitOperation.Initialize)), "Constructed configuration snapshot should direct the host to Initialize().");
        ContractAssert.True(constructedSnapshot.ContainsNextOperation(UnitOperationParameterCatalog.FlowsheetJson.ConfigurationOperationName), "Constructed configuration snapshot should already expose the flowsheet configuration operation.");
        ContractAssert.True(constructedSnapshot.ContainsNextOperation(UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName), "Constructed configuration snapshot should already expose the package selection operation.");
        ContractAssert.True(constructedSnapshot.ContainsNextOperation(UnitOperationPortCatalog.Feed.ConnectionOperationName), "Constructed configuration snapshot should already expose the port connection operation.");
        ContractAssert.False(constructedSnapshot.GetParameter(UnitOperationParameterCatalog.FlowsheetJson.Name).IsConfigured, "Flowsheet parameter should start unconfigured in configuration snapshot.");
        ContractAssert.False(constructedSnapshot.GetPort(UnitOperationPortCatalog.Product.Name).IsConnected, "Product port should start disconnected in configuration snapshot.");

        context.Initialize();
        context.LoadFlowsheet();
        context.SelectPackage();
        context.ConnectRequiredPorts();

        var readySnapshot = context.ReadConfiguration();
        ContractAssert.Equal(UnitOperationHostConfigurationState.Ready, readySnapshot.State, "Configuration snapshot should expose ready state once minimum calculate inputs are present.");
        ContractAssert.True(readySnapshot.IsReadyForCalculate, "Configuration snapshot should report ready once minimum calculate inputs are present.");
        ContractAssert.Equal(0, readySnapshot.BlockingIssueCount, "Ready configuration snapshot should not expose blocking issues.");
        ContractAssert.Equal(0, readySnapshot.NextOperations.Count, "Ready configuration snapshot should not expose follow-up operations.");
        ContractAssert.True(readySnapshot.GetParameter(UnitOperationParameterCatalog.FlowsheetJson.Name).IsConfigured, "Flowsheet parameter should report configured in ready configuration snapshot.");
        ContractAssert.True(readySnapshot.GetParameter(UnitOperationParameterCatalog.PropertyPackageId.Name).IsConfigured, "Package id parameter should report configured in ready configuration snapshot.");
        ContractAssert.False(readySnapshot.GetParameter(UnitOperationParameterCatalog.PropertyPackageManifestPath.Name).IsConfigured, "Optional manifest parameter should remain unconfigured until explicitly loaded.");
        ContractAssert.True(readySnapshot.GetPort(UnitOperationPortCatalog.Feed.Name).IsConnected, "Feed port should report connected in ready configuration snapshot.");
        ContractAssert.True(readySnapshot.GetPort(UnitOperationPortCatalog.Product.Name).IsConnected, "Product port should report connected in ready configuration snapshot.");

        context.ManifestPathParameter.value = context.ManifestPath;
        var companionMismatchSnapshot = context.ReadConfiguration();
        ContractAssert.Equal(UnitOperationHostConfigurationState.Incomplete, companionMismatchSnapshot.State, "Configuration snapshot should downgrade to incomplete when companion parameters diverge.");
        ContractAssert.False(companionMismatchSnapshot.IsReadyForCalculate, "Companion mismatch should clear configuration readiness.");
        ContractAssert.Equal(UnitOperationHostConfigurationIssueKind.CompanionParameterMismatch, companionMismatchSnapshot.BlockingIssues[0].Kind, "Companion mismatch should expose the matching issue kind.");
        ContractAssert.True(companionMismatchSnapshot.ContainsNextOperation(UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName), "Companion mismatch should direct the host to the shared property package file operation.");

        context.UnitOperation.Terminate();

        var terminatedSnapshot = context.ReadConfiguration();
        ContractAssert.Equal(UnitOperationHostConfigurationState.Terminated, terminatedSnapshot.State, "Configuration snapshot should expose terminated state after Terminate().");
        ContractAssert.False(terminatedSnapshot.IsReadyForCalculate, "Terminated configuration snapshot should not report ready.");
        ContractAssert.Equal(1, terminatedSnapshot.BlockingIssueCount, "Terminated configuration snapshot should collapse to a single terminal issue.");
        ContractAssert.Equal(UnitOperationHostConfigurationIssueKind.Terminated, terminatedSnapshot.BlockingIssues[0].Kind, "Terminated configuration snapshot should expose the terminal issue kind.");
        ContractAssert.Equal(0, terminatedSnapshot.NextOperations.Count, "Terminated configuration snapshot should not suggest recovery operations.");
        ContractAssert.Equal(0, terminatedSnapshot.ParameterEntries.Count, "Terminated configuration snapshot should not bypass lifecycle guards to expose parameter entries.");
        ContractAssert.Equal(0, terminatedSnapshot.PortEntries.Count, "Terminated configuration snapshot should not bypass lifecycle guards to expose port entries.");
    }

    public static void ActionPlan_ExposesCanonicalChecklistShape(ContractTestContext context)
    {
        var constructedPlan = context.ReadActionPlan();
        AssertActionPlan(
            constructedPlan,
            "constructed action plan",
            Action(
                UnitOperationHostActionGroupKind.Lifecycle,
                UnitOperationHostActionTargetKind.Unit,
                nameof(RadishFlowCapeOpenUnitOperation.Initialize),
                UnitOperationHostConfigurationIssueKind.InitializeRequired,
                "Initialize must be called",
                context.UnitOperation.ComponentName),
            Action(
                UnitOperationHostActionGroupKind.Parameters,
                UnitOperationHostActionTargetKind.Parameter,
                UnitOperationParameterCatalog.FlowsheetJson.ConfigurationOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredParameterMissing,
                "Required parameter",
                UnitOperationParameterCatalog.FlowsheetJson.Name),
            Action(
                UnitOperationHostActionGroupKind.Parameters,
                UnitOperationHostActionTargetKind.Parameter,
                UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredParameterMissing,
                "Required parameter",
                UnitOperationParameterCatalog.PropertyPackageId.Name),
            Action(
                UnitOperationHostActionGroupKind.Ports,
                UnitOperationHostActionTargetKind.Port,
                UnitOperationPortCatalog.Feed.ConnectionOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredPortDisconnected,
                "Required port",
                UnitOperationPortCatalog.Feed.Name),
            Action(
                UnitOperationHostActionGroupKind.Ports,
                UnitOperationHostActionTargetKind.Port,
                UnitOperationPortCatalog.Product.ConnectionOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredPortDisconnected,
                "Required port",
                UnitOperationPortCatalog.Product.Name));

        context.Initialize();
        context.LoadFlowsheet();
        context.LoadPackageFiles();
        context.ConnectRequiredPorts();

        var missingRequiredParameterPlan = context.ReadActionPlan();
        AssertActionPlan(
            missingRequiredParameterPlan,
            "missing required parameter action plan",
            Action(
                UnitOperationHostActionGroupKind.Parameters,
                UnitOperationHostActionTargetKind.Parameter,
                UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredParameterMissing,
                "Required parameter",
                UnitOperationParameterCatalog.PropertyPackageId.Name));

        context.SelectPackage();
        var readyPlan = context.ReadActionPlan();
        AssertActionPlan(readyPlan, "ready action plan");
        ContractAssert.False(readyPlan.HasBlockingActions, "Ready action plan should not expose blocking actions.");

        context.ManifestPathParameter.value = context.ManifestPath;
        context.ManifestPathParameter.value = context.ManifestPath;
        context.PayloadPathParameter.value = null;
        var companionMismatchPlan = context.ReadActionPlan();
        AssertActionPlan(
            companionMismatchPlan,
            "companion mismatch action plan",
            Action(
                UnitOperationHostActionGroupKind.Parameters,
                UnitOperationHostActionTargetKind.Parameter,
                UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName,
                UnitOperationHostConfigurationIssueKind.CompanionParameterMismatch,
                "must be configured together",
                UnitOperationParameterCatalog.PropertyPackageManifestPath.Name,
                UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name));

        context.PayloadPathParameter.value = context.PayloadPath;
        context.DisconnectProductPort();
        var disconnectedRequiredPortPlan = context.ReadActionPlan();
        AssertActionPlan(
            disconnectedRequiredPortPlan,
            "disconnected required port action plan",
            Action(
                UnitOperationHostActionGroupKind.Ports,
                UnitOperationHostActionTargetKind.Port,
                UnitOperationPortCatalog.Product.ConnectionOperationName,
                UnitOperationHostConfigurationIssueKind.RequiredPortDisconnected,
                "Required port",
                UnitOperationPortCatalog.Product.Name));

        context.UnitOperation.Terminate();
        var terminatedPlan = context.ReadActionPlan();
        AssertActionPlan(
            terminatedPlan,
            "terminated action plan",
            Action(
                UnitOperationHostActionGroupKind.Terminal,
                UnitOperationHostActionTargetKind.Unit,
                null,
                UnitOperationHostConfigurationIssueKind.Terminated,
                "Terminate has already been called",
                context.UnitOperation.ComponentName));
        ContractAssert.False(terminatedPlan.ContainsCanonicalOperation(nameof(RadishFlowCapeOpenUnitOperation.Initialize)), "Terminated action plan should not suggest Initialize().");
    }

    public static void ActionMutationBridge_TranslatesCanonicalHostActions(ContractTestContext context)
    {
        var constructedPlan = context.ReadActionPlan();
        var constructedBindings = UnitOperationHostActionMutationBridge.Describe(constructedPlan);
        ContractAssert.Equal(5, constructedBindings.Count, "Constructed action plan should translate every action into a mutation binding.");

        var initializeBinding = constructedBindings[0];
        ContractAssert.Equal(UnitOperationHostActionMutationBindingKind.LifecycleOperation, initializeBinding.Kind, "InitializeRequired action should be classified as lifecycle-only.");
        ContractAssert.False(initializeBinding.CanCreateMutationCommands, "InitializeRequired action should not produce mutation commands.");
        ContractAssert.Equal(0, initializeBinding.CommandCount, "InitializeRequired action should not report mutation commands.");

        var flowsheetBinding = constructedBindings[1];
        ContractAssert.Equal(UnitOperationHostActionMutationBindingKind.ParameterValues, flowsheetBinding.Kind, "Missing flowsheet action should require parameter values.");
        ContractAssert.True(flowsheetBinding.CanCreateMutationCommands, "Missing flowsheet action should support mutation command creation.");
        ContractAssert.SequenceEqual(
            [UnitOperationHostObjectMutationKind.SetParameterValue],
            flowsheetBinding.MutationKinds,
            "Missing flowsheet action should map to SetParameterValue.");

        var flowsheetCommands = UnitOperationHostActionMutationBridge.CreateParameterCommandBatch(
            constructedPlan.Actions[1],
            new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
            {
                [UnitOperationParameterCatalog.FlowsheetJson.Name] = context.FlowsheetJsonText,
            });
        ContractAssert.Equal(1, flowsheetCommands.CommandCount, "Single-parameter action should produce one mutation command.");
        AssertMutationCommand(
            flowsheetCommands.Commands[0],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationParameterCatalog.FlowsheetJson.Name,
            context.FlowsheetJsonText);

        var packageFileAction = new UnitOperationHostActionItem(
            RecommendedOrder: 1,
            GroupKind: UnitOperationHostActionGroupKind.Parameters,
            Target: new UnitOperationHostActionTarget(
                UnitOperationHostActionTargetKind.Parameter,
                [
                    UnitOperationParameterCatalog.PropertyPackageManifestPath.Name,
                    UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name,
                ]),
            Reason: "Optional parameters must be configured together.",
            IsBlocking: true,
            CanonicalOperationName: UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName,
            IssueKind: UnitOperationHostConfigurationIssueKind.CompanionParameterMismatch);
        var companionBinding = UnitOperationHostActionMutationBridge.Describe(packageFileAction);
        ContractAssert.Equal(UnitOperationHostActionMutationBindingKind.ParameterValues, companionBinding.Kind, "Companion mismatch action should require parameter values.");
        ContractAssert.Equal(2, companionBinding.CommandCount, "Companion mismatch action should produce two parameter commands.");
        ContractAssert.SequenceEqual(
            [UnitOperationHostObjectMutationKind.SetParameterValue, UnitOperationHostObjectMutationKind.SetParameterValue],
            companionBinding.MutationKinds,
            "Companion mismatch action should map both targets to SetParameterValue.");

        var companionCommands = UnitOperationHostActionMutationBridge.CreateParameterCommandBatch(
            packageFileAction,
            new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
            {
                [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                [UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name] = context.PayloadPath,
            });
        ContractAssert.Equal(2, companionCommands.CommandCount, "Companion mismatch action should create one command per companion target.");
        AssertMutationCommand(
            companionCommands.Commands[0],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationParameterCatalog.PropertyPackageManifestPath.Name,
            context.ManifestPath);
        AssertMutationCommand(
            companionCommands.Commands[1],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name,
            context.PayloadPath);

        var productPortAction = new UnitOperationHostActionItem(
            RecommendedOrder: 1,
            GroupKind: UnitOperationHostActionGroupKind.Ports,
            Target: new UnitOperationHostActionTarget(
                UnitOperationHostActionTargetKind.Port,
                [UnitOperationPortCatalog.Product.Name]),
            Reason: "Required port is not connected.",
            IsBlocking: true,
            CanonicalOperationName: UnitOperationPortCatalog.Product.ConnectionOperationName,
            IssueKind: UnitOperationHostConfigurationIssueKind.RequiredPortDisconnected);
        var portBinding = UnitOperationHostActionMutationBridge.Describe(productPortAction);
        ContractAssert.Equal(UnitOperationHostActionMutationBindingKind.PortConnection, portBinding.Kind, "Disconnected required port action should require a port connection object.");
        ContractAssert.Equal(1, portBinding.CommandCount, "Disconnected required port action should produce one connect command.");
        ContractAssert.SequenceEqual(
            [UnitOperationHostObjectMutationKind.ConnectPort],
            portBinding.MutationKinds,
            "Disconnected required port action should map to ConnectPort.");

        var portObject = new ContractConnectedObject("Bridge Product");
        var portCommands = UnitOperationHostActionMutationBridge.CreatePortConnectionCommandBatch(productPortAction, portObject);
        ContractAssert.Equal(1, portCommands.CommandCount, "Port connection action should create one connect command.");
        AssertMutationCommand(
            portCommands.Commands[0],
            UnitOperationHostObjectMutationKind.ConnectPort,
            UnitOperationPortCatalog.Product.Name,
            portObject);

        context.UnitOperation.Terminate();
        var terminatedBinding = UnitOperationHostActionMutationBridge.Describe(context.ReadActionPlan().Actions[0]);
        ContractAssert.Equal(UnitOperationHostActionMutationBindingKind.Unsupported, terminatedBinding.Kind, "Terminated action should remain explicitly unsupported for mutation translation.");
        ContractAssert.False(terminatedBinding.CanCreateMutationCommands, "Terminated action should not create mutation commands.");

        var wrongBindingError = ContractAssert.Throws<InvalidOperationException>(
            () => UnitOperationHostActionMutationBridge.CreatePortConnectionCommandBatch(constructedPlan.Actions[1], new ContractConnectedObject("Wrong Target")),
            "Parameter action should reject port-connection translation.");
        ContractAssert.Contains(wrongBindingError.Message, "does not accept port-connection mutation translation", "Wrong bridge usage should stay explicit.");

        var missingValueError = ContractAssert.Throws<ArgumentException>(
            () => UnitOperationHostActionMutationBridge.CreateParameterCommandBatch(
                packageFileAction,
                new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                }),
            "Companion action should reject incomplete parameter payloads.");
        ContractAssert.Contains(missingValueError.Message, "Missing parameter value", "Incomplete parameter payload errors should stay explicit.");
    }

    public static void ActionExecutionRequestPlanner_PlansRequestsFromHostInputs(ContractTestContext context)
    {
        var emptyConstructedPlan = UnitOperationHostActionExecutionRequestPlanner.Plan(context.ReadActionPlan());
        ContractAssert.Equal(5, emptyConstructedPlan.EntryCount, "Constructed request plan should include every action.");
        ContractAssert.Equal(1, emptyConstructedPlan.RequestCount, "Constructed request plan with no inputs should only produce lifecycle request.");
        ContractAssert.True(emptyConstructedPlan.HasLifecycleOperations, "Constructed request plan should surface lifecycle-only action.");
        ContractAssert.True(emptyConstructedPlan.HasMissingInputs, "Constructed request plan should report missing parameter and port inputs.");
        ContractAssert.False(emptyConstructedPlan.HasUnsupportedActions, "Constructed request plan should not mark active actions as unsupported.");
        ContractAssert.Equal(
            UnitOperationHostActionExecutionRequestPlanningDisposition.LifecycleOperationRequired,
            emptyConstructedPlan.Entries[0].Disposition,
            "Initialize action should be planned as lifecycle-only.");
        ContractAssert.NotNull(emptyConstructedPlan.Entries[0].Request, "Lifecycle action should still produce an execution request.");
        ContractAssert.Equal(
            UnitOperationHostActionExecutionRequestPlanningDisposition.MissingInputs,
            emptyConstructedPlan.Entries[1].Disposition,
            "Missing parameter action should wait for host input.");
        ContractAssert.SequenceEqual(
            [UnitOperationParameterCatalog.FlowsheetJson.Name],
            emptyConstructedPlan.Entries[1].MissingInputNames,
            "Missing parameter entry should name the required parameter input.");

        context.Initialize();
        var initializedPlan = context.ReadActionPlan();
        var feedObject = new ContractConnectedObject("Planned Feed");
        var plannedInputs = new UnitOperationHostActionExecutionInputSet(
            parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
            {
                [UnitOperationParameterCatalog.FlowsheetJson.Name] = context.FlowsheetJsonText,
                [UnitOperationParameterCatalog.PropertyPackageId.Name] = context.PackageId,
            },
            portObjects: new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase)
            {
                [UnitOperationPortCatalog.Feed.Name] = feedObject,
            });
        var partialPlan = UnitOperationHostActionExecutionRequestPlanner.Plan(initializedPlan, plannedInputs);
        ContractAssert.Equal(4, partialPlan.EntryCount, "Initialized request plan should include all blocking configuration actions.");
        ContractAssert.Equal(3, partialPlan.RequestCount, "Partial host inputs should produce ready requests and skip the missing product port.");
        ContractAssert.Equal(1, partialPlan.MissingInputCount, "Partial host inputs should report one missing port object.");
        ContractAssert.SequenceEqual(
            [UnitOperationPortCatalog.Product.Name],
            partialPlan.Entries[3].MissingInputNames,
            "Partial request plan should report the missing product port object.");
        ContractAssert.Equal(
            UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
            partialPlan.Entries[0].Disposition,
            "Flowsheet parameter action should be ready when its value is present.");
        ContractAssert.Equal(
            UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
            partialPlan.Entries[2].Disposition,
            "Feed port action should be ready when its object is present.");
        ContractAssert.SameReference(
            feedObject,
            partialPlan.Entries[2].Request?.PortObject,
            "Port request should preserve the supplied host object instance.");

        var productObject = new ContractConnectedObject("Planned Product");
        var completePlan = UnitOperationHostActionExecutionRequestPlanner.Plan(
            initializedPlan,
            new UnitOperationHostActionExecutionInputSet(
                parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.FlowsheetJson.Name] = context.FlowsheetJsonText,
                    [UnitOperationParameterCatalog.PropertyPackageId.Name] = context.PackageId,
                },
                portObjects: new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationPortCatalog.Feed.Name] = feedObject,
                    [UnitOperationPortCatalog.Product.Name] = productObject,
                }));
        ContractAssert.Equal(4, completePlan.RequestCount, "Complete host inputs should produce one request per initialized action.");
        ContractAssert.False(completePlan.HasMissingInputs, "Complete host inputs should not report missing inputs.");
        ContractAssert.SequenceEqual(
            [
                UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
                UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
                UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
                UnitOperationHostActionExecutionRequestPlanningDisposition.RequestReady,
            ],
            completePlan.Entries.Select(static entry => entry.Disposition),
            "Complete request plan should mark every initialized action as request-ready.");

        var batchResult = UnitOperationHostActionExecutionDispatcher.ApplyActionBatch(
            context.UnitOperation,
            completePlan.Requests);
        ContractAssert.Equal(4, batchResult.AppliedActionCount, "Request plan should feed directly into action execution batch.");
        ContractAssert.Equal(4, batchResult.AppliedMutationCount, "Request plan execution should apply all required object mutations.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Ready, context.ReadConfiguration().State, "Planned requests should drive the unit into ready state.");

        context.ManifestPathParameter.value = context.ManifestPath;
        context.PayloadPathParameter.value = null;
        var companionPlan = UnitOperationHostActionExecutionRequestPlanner.Plan(
            context.ReadActionPlan(),
            new UnitOperationHostActionExecutionInputSet(
                parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                }));
        ContractAssert.Equal(1, companionPlan.EntryCount, "Companion mismatch should expose one action.");
        ContractAssert.True(companionPlan.HasMissingInputs, "Companion mismatch plan should reject incomplete companion inputs.");
        ContractAssert.SequenceEqual(
            [UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name],
            companionPlan.Entries[0].MissingInputNames,
            "Companion mismatch plan should report the missing companion parameter.");

        var completeCompanionPlan = UnitOperationHostActionExecutionRequestPlanner.Plan(
            context.ReadActionPlan(),
            new UnitOperationHostActionExecutionInputSet(
                parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                    [UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name] = context.PayloadPath,
                }));
        ContractAssert.Equal(1, completeCompanionPlan.RequestCount, "Complete companion inputs should produce one request.");
        ContractAssert.Equal(
            2,
            completeCompanionPlan.Requests[0].ParameterValues?.Count ?? 0,
            "Companion request should carry both parameter values.");

        context.UnitOperation.Terminate();
        var terminatedPlan = UnitOperationHostActionExecutionRequestPlanner.Plan(context.ReadActionPlan());
        ContractAssert.True(terminatedPlan.HasUnsupportedActions, "Terminated request plan should surface unsupported terminal action.");
        ContractAssert.Equal(0, terminatedPlan.RequestCount, "Unsupported terminal action should not produce an executable request.");
        ContractAssert.Equal(
            UnitOperationHostActionExecutionRequestPlanningDisposition.Unsupported,
            terminatedPlan.Entries[0].Disposition,
            "Terminated action should remain unsupported for request planning.");
    }

    public static void ActionExecutionDispatcher_AppliesCanonicalHostActions(ContractTestContext context)
    {
        var constructedPlan = context.ReadActionPlan();
        var initializeOutcome = UnitOperationHostActionExecutionDispatcher.ApplyAction(
            context.UnitOperation,
            UnitOperationHostActionExecutionRequest.ForAction(constructedPlan.Actions[0]));
        ContractAssert.Equal(UnitOperationHostActionExecutionDisposition.LifecycleOperationRequired, initializeOutcome.Disposition, "Initialize action should remain a lifecycle-only execution outcome.");
        ContractAssert.Equal(nameof(RadishFlowCapeOpenUnitOperation.Initialize), initializeOutcome.LifecycleOperationName, "Initialize action should surface canonical lifecycle operation name.");
        ContractAssert.False(initializeOutcome.AppliedMutations, "Initialize action should not apply object mutations.");
        ContractAssert.Equal(0, initializeOutcome.ExecutedCommands.Count, "Initialize action should not execute mutation commands.");

        context.Initialize();

        var parameterOutcome = UnitOperationHostActionExecutionDispatcher.ApplyAction(
            context.UnitOperation,
            UnitOperationHostActionExecutionRequest.ForParameterValues(
                context.ReadActionPlan().Actions[0],
                new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.FlowsheetJson.Name] = context.FlowsheetJsonText,
                }));
        ContractAssert.Equal(UnitOperationHostActionExecutionDisposition.MutationApplied, parameterOutcome.Disposition, "Required parameter action should apply object mutations.");
        ContractAssert.True(parameterOutcome.AppliedMutations, "Required parameter action should report applied mutations.");
        ContractAssert.Equal(1, parameterOutcome.AppliedMutationCount, "Single required parameter action should apply one mutation.");
        ContractAssert.True(parameterOutcome.InvalidatedValidation, "Required parameter action should invalidate validation state.");
        ContractAssert.True(context.FlowsheetParameter.IsConfigured, "Required parameter action should configure the flowsheet parameter.");
        AssertMutationCommand(
            parameterOutcome.ExecutedCommands[0],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationParameterCatalog.FlowsheetJson.Name,
            context.FlowsheetJsonText);
        AssertMutationOutcome(
            parameterOutcome.MutationOutcomes[0],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationHostActionTargetKind.Parameter,
            UnitOperationParameterCatalog.FlowsheetJson.Name);

        var currentPlan = context.ReadActionPlan();
        var batchResult = UnitOperationHostActionExecutionDispatcher.ApplyActionBatch(
            context.UnitOperation,
            [
                UnitOperationHostActionExecutionRequest.ForParameterValues(
                    currentPlan.Actions[0],
                    new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                    {
                        [UnitOperationParameterCatalog.PropertyPackageId.Name] = context.PackageId,
                    }),
                UnitOperationHostActionExecutionRequest.ForPortConnection(
                    currentPlan.Actions[1],
                    new ContractConnectedObject("Execution Feed")),
                UnitOperationHostActionExecutionRequest.ForPortConnection(
                    currentPlan.Actions[2],
                    new ContractConnectedObject("Execution Product")),
            ]);
        ContractAssert.Equal(3, batchResult.AppliedActionCount, "Action batch should report action count.");
        ContractAssert.Equal(3, batchResult.AppliedMutationCount, "Action batch should sum applied mutation commands.");
        ContractAssert.False(batchResult.HasLifecycleOperations, "Pure mutation action batch should not report lifecycle operations.");
        ContractAssert.False(batchResult.HasUnsupportedActions, "Pure mutation action batch should not report unsupported actions.");
        ContractAssert.True(batchResult.InvalidatedValidation, "Action batch should report validation invalidation.");
        ContractAssert.True(batchResult.InvalidatedCalculationReport, "Action batch should report calculation report invalidation.");
        ContractAssert.True(context.PackageIdParameter.IsConfigured, "Action batch should configure package id parameter.");
        ContractAssert.True(context.FeedPort.IsConnected, "Action batch should connect feed port.");
        ContractAssert.True(context.ProductPort.IsConnected, "Action batch should connect product port.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Ready, context.ReadConfiguration().State, "Action batch should be able to drive configuration into ready state.");

        context.UnitOperation.Terminate();

        var terminatedOutcome = UnitOperationHostActionExecutionDispatcher.ApplyAction(
            context.UnitOperation,
            UnitOperationHostActionExecutionRequest.ForAction(context.ReadActionPlan().Actions[0]));
        ContractAssert.Equal(UnitOperationHostActionExecutionDisposition.Unsupported, terminatedOutcome.Disposition, "Terminated action should remain unsupported for execution.");
        ContractAssert.False(terminatedOutcome.AppliedMutations, "Terminated action should not apply mutations.");

        var missingPayloadError = ContractAssert.Throws<InvalidOperationException>(
            () => UnitOperationHostActionExecutionDispatcher.ApplyAction(
                new RadishFlowCapeOpenUnitOperation(),
                UnitOperationHostActionExecutionRequest.ForAction(constructedPlan.Actions[1])),
            "Required parameter execution should reject missing parameter values.");
        ContractAssert.Contains(missingPayloadError.Message, "requires parameter values", "Missing parameter values should stay explicit.");
    }

    public static void ActionExecutionOrchestrator_RefreshesHostViews(ContractTestContext context)
    {
        var constructedOrchestration = UnitOperationHostActionExecutionOrchestrator.ExecutePlannedActions(context.UnitOperation);
        ContractAssert.Equal(5, constructedOrchestration.PlannedActionCount, "Constructed orchestration should include all blocking actions.");
        ContractAssert.Equal(1, constructedOrchestration.ReadyRequestCount, "Constructed orchestration should only auto-carry the lifecycle request.");
        ContractAssert.True(constructedOrchestration.HasMissingInputs, "Constructed orchestration should report missing inputs.");
        ContractAssert.True(constructedOrchestration.HasLifecycleOperations, "Constructed orchestration should preserve lifecycle-only action visibility.");
        ContractAssert.False(constructedOrchestration.HasUnsupportedActions, "Constructed orchestration should not report unsupported actions before terminate.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Constructed, constructedOrchestration.Configuration.State, "Constructed orchestration should leave configuration unchanged.");
        ContractAssert.Equal(UnitOperationHostSessionState.Constructed, constructedOrchestration.Session.State, "Constructed orchestration should leave session unchanged.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.LifecycleOperation, constructedOrchestration.FollowUp.Kind, "Constructed orchestration should recommend lifecycle follow-up.");
        ContractAssert.False(constructedOrchestration.FollowUp.CanValidate, "Constructed lifecycle follow-up should not allow validate.");
        ContractAssert.False(constructedOrchestration.FollowUp.CanCalculate, "Constructed lifecycle follow-up should not allow calculate.");
        ContractAssert.SequenceEqual([nameof(RadishFlowCapeOpenUnitOperation.Initialize)], constructedOrchestration.FollowUp.RecommendedOperations, "Constructed lifecycle follow-up should recommend Initialize().");
        ContractAssert.Equal(UnitOperationHostActionExecutionDisposition.LifecycleOperationRequired, constructedOrchestration.Execution.Outcomes[0].Disposition, "Constructed orchestration should keep initialize as lifecycle-only outcome.");

        context.Initialize();

        var feedObject = new ContractConnectedObject("Orchestration Feed");
        var productObject = new ContractConnectedObject("Orchestration Product");
        var configuredOrchestration = UnitOperationHostActionExecutionOrchestrator.ExecutePlannedActions(
            context.UnitOperation,
            new UnitOperationHostActionExecutionInputSet(
                parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.FlowsheetJson.Name] = context.FlowsheetJsonText,
                    [UnitOperationParameterCatalog.PropertyPackageId.Name] = context.PackageId,
                },
                portObjects: new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationPortCatalog.Feed.Name] = feedObject,
                    [UnitOperationPortCatalog.Product.Name] = productObject,
                }));
        ContractAssert.Equal(4, configuredOrchestration.PlannedActionCount, "Initialized orchestration should include all remaining blocking actions.");
        ContractAssert.Equal(4, configuredOrchestration.ReadyRequestCount, "Initialized orchestration should produce one ready request per action when inputs are complete.");
        ContractAssert.False(configuredOrchestration.HasMissingInputs, "Complete initialized orchestration should not report missing inputs.");
        ContractAssert.True(configuredOrchestration.AppliedMutations, "Initialized orchestration should apply mutations.");
        ContractAssert.True(configuredOrchestration.RequiresValidationRefresh, "Initialized orchestration should report validation refresh after applying mutations.");
        ContractAssert.True(configuredOrchestration.RequiresCalculationRefresh, "Initialized orchestration should report calculation refresh after applying mutations.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Ready, configuredOrchestration.Configuration.State, "Initialized orchestration should refresh configuration into ready state.");
        ContractAssert.Equal(0, configuredOrchestration.ActionPlan.ActionCount, "Initialized orchestration should refresh action plan to empty once ready.");
        ContractAssert.Equal(UnitOperationHostSessionState.Ready, configuredOrchestration.Session.State, "Initialized orchestration should refresh session into ready state.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Validate, configuredOrchestration.FollowUp.Kind, "Mutation-applied orchestration should recommend validate before calculate.");
        ContractAssert.True(configuredOrchestration.FollowUp.CanValidate, "Validate follow-up should allow validation.");
        ContractAssert.False(configuredOrchestration.FollowUp.CanCalculate, "Validate follow-up should not allow calculate yet.");

        context.ManifestPathParameter.value = context.ManifestPath;
        context.PayloadPathParameter.value = null;
        var companionOrchestration = UnitOperationHostActionExecutionOrchestrator.ExecutePlannedActions(
            context.UnitOperation,
            new UnitOperationHostActionExecutionInputSet(
                parameterValues: new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase)
                {
                    [UnitOperationParameterCatalog.PropertyPackageManifestPath.Name] = context.ManifestPath,
                }));
        ContractAssert.Equal(1, companionOrchestration.PlannedActionCount, "Companion mismatch orchestration should focus on one blocking action.");
        ContractAssert.Equal(0, companionOrchestration.ReadyRequestCount, "Incomplete companion inputs should not produce ready requests.");
        ContractAssert.True(companionOrchestration.HasMissingInputs, "Incomplete companion inputs should surface missing inputs.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Incomplete, companionOrchestration.Configuration.State, "Companion mismatch orchestration should preserve incomplete configuration state.");
        ContractAssert.Equal(UnitOperationHostSessionState.Incomplete, companionOrchestration.Session.State, "Companion mismatch orchestration should refresh session to incomplete when configuration is broken before any current results exist.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.ProvideInputs, companionOrchestration.FollowUp.Kind, "Companion mismatch orchestration should recommend providing inputs.");
        ContractAssert.SequenceEqual([UnitOperationParameterCatalog.PropertyPackagePayloadPath.Name], companionOrchestration.FollowUp.MissingInputNames, "Companion mismatch follow-up should report the missing payload input.");
        ContractAssert.False(companionOrchestration.FollowUp.CanValidate, "Provide-inputs follow-up should not allow validate.");
        ContractAssert.False(companionOrchestration.FollowUp.CanCalculate, "Provide-inputs follow-up should not allow calculate.");

        context.UnitOperation.Terminate();
        var terminatedOrchestration = UnitOperationHostActionExecutionOrchestrator.ExecutePlannedActions(context.UnitOperation);
        ContractAssert.True(terminatedOrchestration.HasUnsupportedActions, "Terminated orchestration should surface unsupported terminal action.");
        ContractAssert.Equal(0, terminatedOrchestration.ReadyRequestCount, "Terminated orchestration should not produce executable requests.");
        ContractAssert.Equal(UnitOperationHostConfigurationState.Terminated, terminatedOrchestration.Configuration.State, "Terminated orchestration should refresh configuration to terminated.");
        ContractAssert.Equal(UnitOperationHostSessionState.Terminated, terminatedOrchestration.Session.State, "Terminated orchestration should refresh session to terminated.");
        ContractAssert.Equal(UnitOperationHostFollowUpKind.Terminated, terminatedOrchestration.FollowUp.Kind, "Terminated orchestration should report terminated follow-up.");
        ContractAssert.False(terminatedOrchestration.FollowUp.CanValidate, "Terminated follow-up should not allow validate.");
        ContractAssert.False(terminatedOrchestration.FollowUp.CanCalculate, "Terminated follow-up should not allow calculate.");
    }

    private static void AssertActionPlan(
        UnitOperationHostActionPlan actionPlan,
        string scenario,
        params ContractExpectedAction[] expectedActions)
    {
        ContractAssert.Equal(expectedActions.Length, actionPlan.ActionCount, $"{scenario} should expose the expected number of actions.");
        ContractAssert.True(
            actionPlan.Groups.All(static group => !string.IsNullOrWhiteSpace(group.Title) && group.Actions.Count > 0),
            $"{scenario} should expose non-empty action-plan groups.");

        var expectedGroupKinds = expectedActions
            .Select(static action => action.GroupKind)
            .Distinct()
            .ToArray();
        ContractAssert.SequenceEqual(
            expectedGroupKinds,
            actionPlan.Groups.Select(static group => group.Kind),
            $"{scenario} should expose the expected action-plan group order.");

        for (var index = 0; index < expectedActions.Length; index++)
        {
            expectedActions[index].AssertMatches(actionPlan.Actions[index], scenario, index + 1);
        }
    }

    private static ContractExpectedAction Action(
        UnitOperationHostActionGroupKind groupKind,
        UnitOperationHostActionTargetKind targetKind,
        string? canonicalOperationName,
        UnitOperationHostConfigurationIssueKind issueKind,
        string reasonFragment,
        params string[] targetNames)
    {
        return new ContractExpectedAction(
            GroupKind: groupKind,
            TargetKind: targetKind,
            TargetNames: targetNames,
            CanonicalOperationName: canonicalOperationName,
            IssueKind: issueKind,
            ReasonFragment: reasonFragment,
            IsBlocking: true);
    }

    private static void AssertMutationOutcome(
        UnitOperationHostObjectMutationOutcome outcome,
        UnitOperationHostObjectMutationKind expectedOperation,
        UnitOperationHostActionTargetKind expectedTargetKind,
        string expectedTargetName)
    {
        ContractAssert.True(outcome.Succeeded, "Mutation outcome should report success.");
        ContractAssert.Equal(expectedOperation, outcome.Operation, "Mutation outcome should preserve operation kind.");
        ContractAssert.Equal(expectedTargetKind, outcome.Target.Kind, "Mutation outcome should preserve target kind.");
        ContractAssert.SequenceEqual([expectedTargetName], outcome.Target.Names, "Mutation outcome should preserve target name.");
        ContractAssert.True(outcome.InvalidatesValidation, "Mutation outcome should report validation invalidation.");
        ContractAssert.True(outcome.InvalidatesCalculationReport, "Mutation outcome should report calculation report invalidation.");
    }

    private static void AssertMutationCommand(
        UnitOperationHostObjectMutationCommand command,
        UnitOperationHostObjectMutationKind expectedKind,
        string expectedTargetName,
        object? expectedPayload)
    {
        ContractAssert.Equal(expectedKind, command.Kind, "Mutation command should preserve command kind.");
        ContractAssert.Equal(expectedTargetName, command.TargetName, "Mutation command should preserve target name.");
        if (expectedPayload is null)
        {
            ContractAssert.Null(command.Payload, "Mutation command should preserve null payload.");
            return;
        }

        if (expectedPayload is string expectedString)
        {
            ContractAssert.Equal(expectedString, (string?)command.Payload, "Mutation command should preserve string payload.");
            return;
        }

        ContractAssert.SameReference(expectedPayload, command.Payload, "Mutation command should preserve object payload by reference.");
    }
}
