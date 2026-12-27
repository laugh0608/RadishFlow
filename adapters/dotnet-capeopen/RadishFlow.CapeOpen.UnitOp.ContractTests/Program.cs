using RadishFlow.CapeOpen.Interop.Errors;

Environment.ExitCode = ContractTestExecutable.Run(args);

internal static class ContractTestExecutable
{
    public static int Run(string[] args)
    {
        try
        {
            return Execute(args);
        }
        catch (CapeOpenException error)
        {
            Console.Error.WriteLine($"Contract test bootstrap failed at CAPE-OPEN operation: {error.Operation}");
            if (!string.IsNullOrWhiteSpace(error.NativeStatus))
            {
                Console.Error.WriteLine($"Native Status: {error.NativeStatus}");
            }

            Console.Error.WriteLine($"Message: {error.Message}");
            Console.Error.WriteLine(error);
            return 2;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("Contract test bootstrap failed with an unhandled exception.");
            Console.Error.WriteLine(error);
            return 2;
        }
    }

    private static int Execute(string[] args)
    {
        var options = ContractTestOptions.Parse(args);
        var tests = new (string Name, Action<ContractTestContext> Execute)[]
        {
            ("material-boundary-configuration", ContractTests.MaterialBoundary_RejectsUnsupportedConfiguration),
            ("material-boundary-mapping", ContractTests.MaterialBoundary_MapsCompleteCompoundSets),
            ("material-boundary-recovery", ContractTests.MaterialBoundary_FailureAndRecovery),
            ("material-boundary-protocol", ContractTests.MaterialBoundary_SelectsProtocolBeforeCalls),
            ("assembly-com-identity-contract", static _ => ContractTests.AssemblyComIdentity_StaysAlignedWithTypeLibraryRegistration()),
            ("registration-plan-contract", static _ => ContractTests.RegistrationPlan_ExposesGuardedExecutionBoundary()),
            ("registration-execute-confirm-contract", static _ => ContractTests.RegistrationExecution_RequiresMatchingConfirmToken()),
            ("registration-execute-preflight-contract", static _ => ContractTests.RegistrationExecution_StopsOnPreflightFailure()),
            ("pme-activation-probe-contract", static context => ContractTests.PmeActivationProbe_ExposesStandardActivationSurface(context)),
            ("pme-persistence-probe-contract", static context => ContractTests.PmePersistenceProbe_ExposesNoOpPersistStreamInit(context)),
            ("pme-ole-object-probe-contract", static context => ContractTests.PmeOleObjectProbe_ExposesNoOpOleObject(context)),
            ("collection-contract", static context => ContractTests.Collections_ExposeStableLookupAndRejectInvalidSelectors(context)),
            ("object-definition-contract", static _ => ContractTests.ObjectDefinitionSnapshot_ExposesFrozenCatalogShape()),
            ("object-runtime-contract", static context => ContractTests.ObjectRuntimeSnapshot_ExposesFrozenObjectMetadata(context)),
            ("object-mutation-contract", static context => ContractTests.ObjectMutationDispatcher_AppliesCanonicalMutations(context)),
            ("object-mutation-batch-contract", static context => ContractTests.ObjectMutationDispatcher_DispatchesCanonicalBatch(context)),
            ("action-definition-contract", static context => ContractTests.ActionDefinitionCatalog_StaysAlignedWithIssueKinds(context)),
            ("configuration-contract", static context => ContractTests.ConfigurationSnapshot_ExposesReadinessAndNextOperations(context)),
            ("action-plan-contract", static context => ContractTests.ActionPlan_ExposesCanonicalChecklistShape(context)),
            ("action-mutation-bridge-contract", static context => ContractTests.ActionMutationBridge_TranslatesCanonicalHostActions(context)),
            ("action-execution-request-plan-contract", static context => ContractTests.ActionExecutionRequestPlanner_PlansRequestsFromHostInputs(context)),
            ("action-execution-contract", static context => ContractTests.ActionExecutionDispatcher_AppliesCanonicalHostActions(context)),
            ("action-execution-orchestration-contract", static context => ContractTests.ActionExecutionOrchestrator_RefreshesHostViews(context)),
            ("validation-round-contract", static context => ContractTests.ValidationRound_RefreshesHostViews(context)),
            ("calculation-round-contract", static context => ContractTests.CalculationRound_RefreshesHostViews(context)),
            ("host-round-contract", static context => ContractTests.HostRound_OrchestratesCanonicalHostPath(context)),
            ("port-material-contract", static context => ContractTests.PortMaterialSnapshot_ExposesBoundaryStreamsAndLifecycleState(context)),
            ("execution-snapshot-contract", static context => ContractTests.ExecutionSnapshot_ExposesStepAndDiagnosticShape(context)),
            ("session-snapshot-contract", static context => ContractTests.SessionSnapshot_ExposesUnifiedHostView(context)),
            ("parameter-contract", static context => ContractTests.Parameters_ResetValidationStateAndFreezeMetadata(context)),
            ("port-contract", static context => ContractTests.Ports_RequireDisconnectBeforeReplacingConnections(context)),
            ("validate-before-initialize", static context => ContractTests.ValidateBeforeInitialize_ReturnsInvalidAndEmptyReport(context)),
            ("validation-failure-report", static context => ContractTests.CalculateValidationFailure_PopulatesFailureReport(context)),
            ("companion-validation-report", static context => ContractTests.CalculateCompanionValidationFailure_PopulatesFailureReport(context)),
            ("native-failure-report", static context => ContractTests.CalculateNativeFailure_PopulatesFailureReport(context)),
            ("native-feed-composition-diagnostic-contract", ContractTests.NativeFeedCompositionFailure_PreservesTargetsAndRecovers),
            ("success-report", static context => ContractTests.SuccessfulCalculate_PopulatesSuccessReport(context)),
            ("feed-material-overlay-contract", static context => ContractTests.ConnectedFeedMaterial_OverlaysBoundaryInputBeforeNativeSolve(context)),
            ("configuration-invalidation", static context => ContractTests.ConfigurationChange_ClearsReportAndMarksNotValidated(context)),
            ("terminate-report", static context => ContractTests.Terminate_ResetsReportAndBlocksCalculate(context)),
        };

        var selectedTests = tests
            .Where(test => string.Equals(options.TestFilter, "all", StringComparison.OrdinalIgnoreCase) ||
                           string.Equals(test.Name, options.TestFilter, StringComparison.OrdinalIgnoreCase) ||
                           (options.TestFilter == "material-boundary" && test.Name.StartsWith("material-boundary-", StringComparison.Ordinal)) ||
                           (options.TestFilter == "managed" && !test.Name.StartsWith("registration-", StringComparison.Ordinal) &&
                            !test.Name.StartsWith("pme-", StringComparison.Ordinal)))
            .ToArray();
        if (selectedTests.Length == 0)
        {
            throw new ArgumentException(
                $"Unsupported contract test `{options.TestFilter}`. Supported values: all|managed|material-boundary|{string.Join("|", tests.Select(test => test.Name))}.");
        }

        var failures = new List<string>();
        foreach (var (name, execute) in selectedTests)
        {
            using var context = new ContractTestContext(options);
            try
            {
                execute(context);
                Console.WriteLine($"[PASS] {name}");
            }
            catch (Exception error)
            {
                failures.Add($"{name}: {error.Message}");
                Console.WriteLine($"[FAIL] {name}");
                Console.WriteLine(error);
            }
        }

        if (failures.Count > 0)
        {
            return 1;
        }

        Console.WriteLine($"Executed {selectedTests.Length} contract test(s).");
        return 0;
    }
}
